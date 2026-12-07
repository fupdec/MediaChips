//! Tag moveToCategory — a faithful port of `moveTagsToCategory` from
//! `api/services/tagMoveToCategory.js`, together with the helpers it uses from
//! `api/services/tagNameConflictDetect.js`, `api/services/tagLinkRemap.js`,
//! `shared/tagLookupName.js` and `api/utils/uniqueIds.js`.
//!
//! `move_tags_to_category` moves one or more tags into a target tag category in
//! a single transaction: tags whose name does not collide in the target are
//! re-homed (their media / folder / nested / filter-row links remapped to the
//! target metaId, parent links cleared); tags whose name collides are either
//! rejected (`onConflict = "abort"`) or moved and then folded into the existing
//! same-name survivor via `tag_merge::merge_core` (`onConflict = "merge"`). The
//! refreshed survivors, the moved ids and the merged-away ids are returned.
//!
//! The async tail's on-disk asset work is driven by the [`AssetPlan`] returned
//! next to the result (Node's `assetMoves` / `mergedAssetCleanups`, built the
//! same way inside the transaction): the controller replays it after commit via
//! `local_asset_cleanup::move_tag_assets_between_categories` and
//! `delete_tag_generated_assets`. It never touches the DB or the returned body.
//!
//! Non-integer ids are out of scope (as in the other ported write paths): ids
//! are coerced through `Number()` / `uniquePositiveIds` and truncated to i64,
//! matching how the harness exercises them.
//!
//! Error surfacing mirrors `sendControllerError` for `TagMoveToCategoryError`
//! (own enumerable `code` / `conflicts` / `unassignedMediaTypes` are included in
//! the body when defined; `name` / `status` are omitted) and for the
//! `TagCategoryTreeError`/`TagMergeError` that `assertMetaIsTagLeaf` and
//! `mergeTagsInCategoryTx` can throw. `MoveErr::Move` carries the rendered body;
//! `MoveErr::Db` maps to 500.

use std::collections::HashSet;

use rusqlite::{Connection, Transaction};
use serde_json::{Map, Value};

use crate::repositories::tag_category_tree::{assert_meta_is_tag_leaf, TreeErr};
use crate::repositories::tag_merge::{self, js_number, unique_positive_ids, MergeErr};
use crate::repositories::tags;

/// Outcome of a move: a rejection (status + message, plus any `code` /
/// `conflicts` / `unassignedMediaTypes` body extras) or a propagated DB error.
pub enum MoveErr {
    Move {
        status: u16,
        message: String,
        code: Option<String>,
        conflicts: Option<Value>,
        unassigned: Option<Value>,
    },
    Db(rusqlite::Error),
}

impl From<rusqlite::Error> for MoveErr {
    fn from(e: rusqlite::Error) -> Self {
        MoveErr::Db(e)
    }
}

/// `assertMetaIsTagLeaf` throws a `TagCategoryTreeError extends HttpError`
/// (body `{ code }`), rendered as `{ message, code }` at its status.
impl From<TreeErr> for MoveErr {
    fn from(e: TreeErr) -> Self {
        match e {
            TreeErr::Http {
                status,
                message,
                code,
            } => MoveErr::Move {
                status,
                message,
                code,
                conflicts: None,
                unassigned: None,
            },
            TreeErr::Db(e) => MoveErr::Db(e),
        }
    }
}

/// `mergeTagsInCategoryTx` throws a `TagMergeError` (duck-typed, `name`/`status`
/// omitted, no extras), rendered as `{ message }` at its status.
impl From<MergeErr> for MoveErr {
    fn from(e: MergeErr) -> Self {
        match e {
            MergeErr::Merge { status, message } => MoveErr::Move {
                status,
                message,
                code: None,
                conflicts: None,
                unassigned: None,
            },
            MergeErr::Db(e) => MoveErr::Db(e),
        }
    }
}

/// Node's `assetMoves` / `mergedAssetCleanups`: the on-disk work to replay after
/// the transaction commits, in insertion order.
#[derive(Default)]
pub struct AssetPlan {
    /// `{ sourceMetaId, tagIds }` — every moved tag (plain and merged), grouped
    /// by its source category.
    pub moves: Vec<(i64, Vec<i64>)>,
    /// `{ metaId, tagIds }` — tags merged away into a same-name survivor in the
    /// target category (their images are deleted).
    pub merged_cleanups: Vec<(i64, Vec<i64>)>,
}

fn move_err(message: &str, status: u16) -> MoveErr {
    MoveErr::Move {
        status,
        message: message.to_string(),
        code: None,
        conflicts: None,
        unassigned: None,
    }
}

fn in_clause(n: usize) -> String {
    (0..n).map(|_| "?".to_string()).collect::<Vec<_>>().join(", ")
}

/// `uniquePositiveIds` over a list of stored integer ids (null -> dropped):
/// positive, finite, first-seen-unique.
fn unique_positive_i64(ids: &[Option<i64>]) -> Vec<i64> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in ids {
        match raw {
            Some(n) if *n > 0 => {
                if seen.insert(*n) {
                    out.push(*n);
                }
            }
            _ => {}
        }
    }
    out
}

/// `normalizeTagName` = `normalizeTagLookupName` = `String(v??'').trim().toLowerCase()`.
fn normalize_tag_name(name: Option<&str>) -> String {
    tags::normalize_tag_lookup_name(name.unwrap_or(""))
}

// --- name-conflict detection (category scope) -------------------------------

/// `findTagNameConflicts(tx, { candidates, excludeTagIds, scope: 'category',
/// metaId })` specialised to the category scope used by the move. Returns
/// `(tagId, name, existingTagId)` triples, in candidate order, first match per
/// candidate tagId.
fn find_tag_name_conflicts_category(
    tx: &Transaction,
    candidates: &[(i64, String)],
    exclude: &HashSet<i64>,
    meta_id: i64,
) -> Result<Vec<(i64, String, i64)>, MoveErr> {
    // candidateKeys: keep normalized key, drop empty-key candidates.
    let candidate_keys: Vec<(i64, String, String)> = candidates
        .iter()
        .map(|(tag_id, name)| (*tag_id, name.clone(), normalize_tag_name(Some(name))))
        .filter(|(_, _, key)| !key.is_empty())
        .collect();
    if candidate_keys.is_empty() {
        return Ok(Vec::new());
    }

    // Node guards metaId finite>0 for the category scope; the caller always
    // passes the validated target, so this is defensive only.
    if meta_id <= 0 {
        return Err(move_err("metaId is required for category scope", 400));
    }

    // buildExistingNameIndex: key -> id over tags in the category, skipping
    // excluded ids and empty keys, first key wins.
    let existing_rows: Vec<(i64, Option<String>)> = {
        let mut stmt = tx.prepare("SELECT id, name FROM tags WHERE metaId = ?1")?;
        let rows = stmt.query_map([meta_id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?))
        })?;
        let mut v = Vec::new();
        for row in rows {
            v.push(row?);
        }
        v
    };
    let mut by_name: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    for (id, name) in &existing_rows {
        if exclude.contains(id) {
            continue;
        }
        let key = normalize_tag_name(name.as_deref());
        if key.is_empty() || by_name.contains_key(&key) {
            continue;
        }
        by_name.insert(key, *id);
    }

    // detectTagNameConflicts: first match per candidate tagId, skip self-match.
    let mut seen: HashSet<i64> = HashSet::new();
    let mut conflicts = Vec::new();
    for (tag_id, name, key) in &candidate_keys {
        if seen.contains(tag_id) {
            continue;
        }
        let existing = match by_name.get(key) {
            Some(e) if *e != *tag_id => *e,
            _ => continue,
        };
        seen.insert(*tag_id);
        conflicts.push((*tag_id, name.clone(), existing));
    }
    Ok(conflicts)
}

// --- unassigned media types -------------------------------------------------

/// `findUnassignedMediaTypesForTags(tx, tagIds, targetMetaId)` -> `{ id, name }`
/// rows (name trimmed, `Media type <id>` fallback), in media-type id order.
fn find_unassigned_media_types_for_tags(
    tx: &Transaction,
    tag_ids: &[i64],
    target_meta_id: i64,
) -> Result<Vec<Value>, MoveErr> {
    if tag_ids.is_empty() {
        return Ok(Vec::new());
    }
    // media ids linked to these tags.
    let media_ids = {
        let sql = format!(
            "SELECT mediaId FROM tagsInMedia WHERE tagId IN ({})",
            in_clause(tag_ids.len())
        );
        let mut stmt = tx.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(tag_ids.iter()), |r| {
            r.get::<_, Option<i64>>(0)
        })?;
        let mut v = Vec::new();
        for row in rows {
            v.push(row?);
        }
        unique_positive_i64(&v)
    };
    if media_ids.is_empty() {
        return Ok(Vec::new());
    }
    // media-type ids of those media.
    let media_type_ids = {
        let sql = format!(
            "SELECT mediaTypeId FROM media WHERE id IN ({})",
            in_clause(media_ids.len())
        );
        let mut stmt = tx.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(media_ids.iter()), |r| {
            r.get::<_, Option<i64>>(0)
        })?;
        let mut v = Vec::new();
        for row in rows {
            v.push(row?);
        }
        unique_positive_i64(&v)
    };
    if media_type_ids.is_empty() {
        return Ok(Vec::new());
    }
    // which of those the target category is already assigned to.
    let assigned: HashSet<i64> = {
        let sql = format!(
            "SELECT mediaTypeId FROM metaInMediaTypes WHERE metaId = ? AND mediaTypeId IN ({})",
            in_clause(media_type_ids.len())
        );
        let mut params: Vec<i64> = Vec::with_capacity(media_type_ids.len() + 1);
        params.push(target_meta_id);
        params.extend(media_type_ids.iter().copied());
        let mut stmt = tx.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), |r| {
            r.get::<_, i64>(0)
        })?;
        let mut s = HashSet::new();
        for row in rows {
            s.insert(row?);
        }
        s
    };
    let missing: Vec<i64> = media_type_ids
        .into_iter()
        .filter(|id| !assigned.contains(id))
        .collect();
    if missing.is_empty() {
        return Ok(Vec::new());
    }
    // names (trimmed, fallback), in id order.
    let sql = format!(
        "SELECT id, name FROM mediaTypes WHERE id IN ({}) ORDER BY id",
        in_clause(missing.len())
    );
    let mut stmt = tx.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(missing.iter()), |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, name) = row?;
        let trimmed = name.unwrap_or_default().trim().to_string();
        let display = if trimmed.is_empty() {
            format!("Media type {id}")
        } else {
            trimmed
        };
        let mut m = Map::new();
        m.insert("id".into(), Value::from(id));
        m.insert("name".into(), Value::from(display));
        out.push(Value::Object(m));
    }
    Ok(out)
}

// --- link remap + metaId move ----------------------------------------------

/// Remap one link table's rows for `tag_ids` from `source_meta` to
/// `target_meta`: insert the retargeted rows (deduped, PK collisions dropped)
/// then delete the source-meta rows. `col_a` / `col_b` are the table's two
/// non-metaId columns in insert order; the filter is always on `tagId`.
fn remap_one(
    tx: &Transaction,
    table: &str,
    col_a: &str,
    col_b: &str,
    tag_ids: &[i64],
    source_meta: i64,
    target_meta: i64,
) -> Result<(), MoveErr> {
    let select_sql = format!(
        "SELECT {col_a}, {col_b} FROM {table} WHERE tagId IN ({}) AND metaId = ?",
        in_clause(tag_ids.len())
    );
    let pairs: Vec<(i64, i64)> = {
        let mut params: Vec<i64> = Vec::with_capacity(tag_ids.len() + 1);
        params.extend(tag_ids.iter().copied());
        params.push(source_meta);
        let mut stmt = tx.prepare(&select_sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })?;
        let mut v = Vec::new();
        for row in rows {
            v.push(row?);
        }
        v
    };
    if pairs.is_empty() {
        return Ok(());
    }
    // uniqueByKey `${a}:${b}:${metaId}` — metaId is the constant target, so
    // dedupe by (a, b).
    let mut seen = HashSet::new();
    let insert_sql = format!(
        "INSERT INTO {table} ({col_a}, {col_b}, metaId) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING"
    );
    for (a, b) in &pairs {
        if !seen.insert((*a, *b)) {
            continue;
        }
        tx.execute(&insert_sql, rusqlite::params![a, b, target_meta])?;
    }
    let delete_sql = format!(
        "DELETE FROM {table} WHERE tagId IN ({}) AND metaId = ?",
        in_clause(tag_ids.len())
    );
    let mut dparams: Vec<i64> = Vec::with_capacity(tag_ids.len() + 1);
    dparams.extend(tag_ids.iter().copied());
    dparams.push(source_meta);
    tx.execute(&delete_sql, rusqlite::params_from_iter(dparams.iter()))?;
    Ok(())
}

/// `remapLinksForTags(tx, tagIds, sourceMetaId, targetMetaId)` — remap the four
/// link tables (media / folders / nested-as-child / filter rows). A no-op when
/// there are no tags or the source and target categories coincide.
fn remap_links_for_tags(
    tx: &Transaction,
    tag_ids: &[i64],
    source_meta: i64,
    target_meta: i64,
) -> Result<(), MoveErr> {
    if tag_ids.is_empty() || source_meta == target_meta {
        return Ok(());
    }
    remap_one(tx, "tagsInMedia", "mediaId", "tagId", tag_ids, source_meta, target_meta)?;
    remap_one(tx, "tagsInFolders", "folderId", "tagId", tag_ids, source_meta, target_meta)?;
    remap_one(tx, "tagsInTags", "parentTagId", "tagId", tag_ids, source_meta, target_meta)?;
    remap_one(tx, "tagsInFilterRows", "tagId", "rowId", tag_ids, source_meta, target_meta)?;
    Ok(())
}

/// `moveTagMetaId(tx, tagIds, sourceMetaId, targetMetaId)`: remap links, then
/// move the tags into the target (parent cleared) and clear parent links on
/// anything parented to them. The two `UPDATE`s run even when source == target
/// (only the link remap guards that), matching Node.
fn move_tag_meta_id(
    tx: &Transaction,
    tag_ids: &[i64],
    source_meta: i64,
    target_meta: i64,
) -> Result<(), MoveErr> {
    if tag_ids.is_empty() {
        return Ok(());
    }
    remap_links_for_tags(tx, tag_ids, source_meta, target_meta)?;

    {
        let ts = crate::timestamps::now_iso(tx)?;
        let sql = format!(
            "UPDATE tags SET metaId = ?, parentTagId = NULL, updatedAt = ? WHERE id IN ({}) AND metaId = ?",
            in_clause(tag_ids.len())
        );
        let mut params: Vec<rusqlite::types::Value> = Vec::new();
        params.push(rusqlite::types::Value::Integer(target_meta));
        params.push(rusqlite::types::Value::Text(ts));
        for id in tag_ids {
            params.push(rusqlite::types::Value::Integer(*id));
        }
        params.push(rusqlite::types::Value::Integer(source_meta));
        tx.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    }
    {
        let ts = crate::timestamps::now_iso(tx)?;
        let sql = format!(
            "UPDATE tags SET parentTagId = NULL, updatedAt = ? WHERE parentTagId IN ({})",
            in_clause(tag_ids.len())
        );
        let mut params: Vec<rusqlite::types::Value> = Vec::new();
        params.push(rusqlite::types::Value::Text(ts));
        for id in tag_ids {
            params.push(rusqlite::types::Value::Integer(*id));
        }
        tx.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    }
    Ok(())
}

// --- the move ---------------------------------------------------------------

/// A tag row's fields needed by the move.
struct MoveRow {
    id: i64,
    meta_id: Option<i64>,
    name: String,
}

/// Insertion-ordered grouping by source metaId (small, linear).
fn group_push<'a>(groups: &mut Vec<(i64, Vec<&'a MoveRow>)>, key: i64, row: &'a MoveRow) {
    if let Some(entry) = groups.iter_mut().find(|(k, _)| *k == key) {
        entry.1.push(row);
    } else {
        groups.push((key, vec![row]));
    }
}

/// `moveTagsToCategory(db, input)`.
///
/// Returns the result body plus the [`AssetPlan`] (`assetMoves` /
/// `mergedAssetCleanups`) for the caller's post-commit disk work.
pub fn move_tags_to_category(
    conn: &mut Connection,
    tag_ids_raw: &[Value],
    target_meta_raw: &Value,
    on_conflict: &str,
) -> Result<(Value, AssetPlan), MoveErr> {
    let target_meta_f = js_number(target_meta_raw);
    let target_meta_id = target_meta_f as i64;
    let tag_ids = unique_positive_ids(tag_ids_raw);
    let on_conflict = if on_conflict == "merge" { "merge" } else { "abort" };

    if !target_meta_f.is_finite() || target_meta_f <= 0.0 {
        return Err(move_err("targetMetaId is required", 400));
    }
    if tag_ids.is_empty() {
        return Err(move_err("At least one tag is required", 400));
    }

    let tx = conn.transaction()?;

    // Target category must exist and be a tag category (type array)...
    let target_type: Option<Option<String>> = tx
        .query_row(
            "SELECT type FROM meta WHERE id = ?1",
            [target_meta_id],
            |r| r.get::<_, Option<String>>(0),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(MoveErr::Db(other)),
        })?;
    match target_type {
        None => return Err(move_err("Target category was not found", 404)),
        Some(ty) => {
            if ty.as_deref() != Some("array") {
                return Err(move_err("Target must be a tag category (type array)", 400));
            }
        }
    }
    // ...and a leaf (no child categories). Default message, as Node passes none.
    assert_meta_is_tag_leaf(
        &tx,
        target_meta_id,
        "Parent tag categories cannot hold tags or be assigned to media",
    )?;

    // Load the candidate tags (rowid order). All must exist.
    let tag_rows: Vec<MoveRow> = {
        let sql = format!(
            "SELECT id, metaId, name FROM tags WHERE id IN ({})",
            in_clause(tag_ids.len())
        );
        let mut stmt = tx.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(tag_ids.iter()), |r| {
            Ok(MoveRow {
                id: r.get(0)?,
                meta_id: r.get(1)?,
                name: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            })
        })?;
        let mut v = Vec::new();
        for row in rows {
            v.push(row?);
        }
        v
    };
    if tag_rows.len() != tag_ids.len() {
        return Err(move_err("One or more tags were not found", 404));
    }

    // Only tags not already in the target move.
    let to_move: Vec<&MoveRow> = tag_rows
        .iter()
        .filter(|r| r.meta_id.map(|m| m as f64).unwrap_or(0.0) != target_meta_f)
        .collect();
    if to_move.is_empty() {
        tx.commit()?;
        let mut result = Map::new();
        result.insert("movedIds".into(), Value::Array(Vec::new()));
        result.insert("mergedIds".into(), Value::Array(Vec::new()));
        result.insert("targetMetaId".into(), Value::from(target_meta_id));
        result.insert("survivors".into(), Value::Array(Vec::new()));
        return Ok((Value::Object(result), AssetPlan::default()));
    }
    let to_move_ids: Vec<i64> = to_move.iter().map(|r| r.id).collect();

    // Target must be assigned to every media type the moved tags are used on.
    let unassigned = find_unassigned_media_types_for_tags(&tx, &to_move_ids, target_meta_id)?;
    if !unassigned.is_empty() {
        let names: Vec<String> = unassigned
            .iter()
            .map(|v| {
                v.get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            })
            .collect();
        return Err(MoveErr::Move {
            status: 409,
            message: format!(
                "Target category is not assigned to media type(s): {}",
                names.join(", ")
            ),
            code: Some("unassigned_media_types".into()),
            conflicts: None,
            unassigned: Some(Value::Array(unassigned)),
        });
    }

    // Name collisions in the target category.
    let candidates: Vec<(i64, String)> =
        to_move.iter().map(|r| (r.id, r.name.clone())).collect();
    let exclude: HashSet<i64> = to_move_ids.iter().copied().collect();
    let conflicts =
        find_tag_name_conflicts_category(&tx, &candidates, &exclude, target_meta_id)?;
    if !conflicts.is_empty() && on_conflict == "abort" {
        let arr: Vec<Value> = conflicts
            .iter()
            .map(|(tag_id, name, existing)| {
                let mut m = Map::new();
                m.insert("tagId".into(), Value::from(*tag_id));
                m.insert("name".into(), Value::from(name.clone()));
                m.insert("existingTagId".into(), Value::from(*existing));
                Value::Object(m)
            })
            .collect();
        return Err(MoveErr::Move {
            status: 409,
            message: "One or more tags already exist in the target category".into(),
            code: Some("name_conflicts".into()),
            conflicts: Some(Value::Array(arr)),
            unassigned: None,
        });
    }

    // conflictByTagId: tagId -> existingTagId.
    let conflict_by_tag_id: std::collections::HashMap<i64, i64> =
        conflicts.iter().map(|(t, _, e)| (*t, *e)).collect();

    let plain_move: Vec<&MoveRow> = to_move
        .iter()
        .copied()
        .filter(|r| !conflict_by_tag_id.contains_key(&r.id))
        .collect();
    let merge_move: Vec<&MoveRow> = to_move
        .iter()
        .copied()
        .filter(|r| conflict_by_tag_id.contains_key(&r.id))
        .collect();

    let mut moved_ids: Vec<i64> = Vec::new();
    let mut merged_ids: Vec<i64> = Vec::new();
    let mut survivors: Vec<Value> = Vec::new();
    let mut survivor_ids: HashSet<i64> = HashSet::new();
    let mut plan = AssetPlan::default();

    // Plain moves, grouped by source category.
    let mut plain_by_source: Vec<(i64, Vec<&MoveRow>)> = Vec::new();
    for row in &plain_move {
        let source_meta_f = row.meta_id.map(|m| m as f64).unwrap_or(0.0);
        if !source_meta_f.is_finite() || source_meta_f <= 0.0 {
            return Err(move_err(&format!("Tag {} has no category", row.id), 400));
        }
        group_push(&mut plain_by_source, source_meta_f as i64, row);
    }
    for (source_meta, rows) in &plain_by_source {
        let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
        move_tag_meta_id(&tx, &ids, *source_meta, target_meta_id)?;
        moved_ids.extend(ids.iter().copied());
        plan.moves.push((*source_meta, ids));
    }

    // Conflicting moves, grouped by source category, then merged per survivor.
    let mut merge_by_source: Vec<(i64, Vec<&MoveRow>)> = Vec::new();
    for row in &merge_move {
        let source_meta_f = row.meta_id.map(|m| m as f64).unwrap_or(0.0);
        if !source_meta_f.is_finite() || source_meta_f <= 0.0 {
            return Err(move_err(&format!("Tag {} has no category", row.id), 400));
        }
        group_push(&mut merge_by_source, source_meta_f as i64, row);
    }
    for (source_meta, rows) in &merge_by_source {
        let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
        move_tag_meta_id(&tx, &ids, *source_meta, target_meta_id)?;
        plan.moves.push((*source_meta, ids));

        // Group the moved sources by the survivor they collided with.
        let mut by_survivor: Vec<(i64, Vec<i64>)> = Vec::new();
        for row in rows {
            let survivor_id = conflict_by_tag_id[&row.id];
            if let Some(entry) = by_survivor.iter_mut().find(|(k, _)| *k == survivor_id) {
                entry.1.push(row.id);
            } else {
                by_survivor.push((survivor_id, vec![row.id]));
            }
        }
        for (survivor_id, source_ids) in &by_survivor {
            let source_ids_val: Vec<Value> =
                source_ids.iter().map(|id| Value::from(*id)).collect();
            let merge_result = tag_merge::merge_core(
                &tx,
                &Value::from(target_meta_id),
                &Value::from(*survivor_id),
                &source_ids_val,
            )?;
            merged_ids.extend(merge_result.deleted_ids.iter().copied());
            if survivor_ids.insert(*survivor_id) {
                survivors.push(merge_result.survivor);
            }
            plan.merged_cleanups
                .push((target_meta_id, merge_result.deleted_ids.clone()));
        }
    }

    // Plain-moved tags that landed in the target become survivors too (id order).
    if !moved_ids.is_empty() {
        let sql = format!(
            "SELECT id FROM tags WHERE id IN ({}) AND metaId = ? ORDER BY id",
            in_clause(moved_ids.len())
        );
        let remaining_ids: Vec<i64> = {
            let mut params: Vec<i64> = Vec::with_capacity(moved_ids.len() + 1);
            params.extend(moved_ids.iter().copied());
            params.push(target_meta_id);
            let mut stmt = tx.prepare(&sql)?;
            let rows = stmt
                .query_map(rusqlite::params_from_iter(params.iter()), |r| r.get::<_, i64>(0))?;
            let mut v = Vec::new();
            for row in rows {
                v.push(row?);
            }
            v
        };
        for id in remaining_ids {
            if !survivor_ids.contains(&id) {
                let row = tags::find_by_id(&tx, id)?.unwrap_or(Value::Null);
                survivors.push(row);
            }
        }
    }

    tx.commit()?;

    // Result field order: movedIds, mergedIds, targetMetaId, survivors.
    let mut result = Map::new();
    result.insert(
        "movedIds".into(),
        Value::Array(moved_ids.iter().map(|id| Value::from(*id)).collect()),
    );
    result.insert(
        "mergedIds".into(),
        Value::Array(merged_ids.iter().map(|id| Value::from(*id)).collect()),
    );
    result.insert("targetMetaId".into(), Value::from(target_meta_id));
    result.insert("survivors".into(), Value::Array(survivors));
    Ok((Value::Object(result), plan))
}
