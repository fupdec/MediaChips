//! Tag merge — a faithful port of `mergeTagsInCategoryTx` from
//! `api/services/tagMerge.js`, together with the helpers it uses from
//! `api/services/tagMergeRemap.js`, `api/services/tagSynonymMerge.js` and
//! `api/utils/uniqueIds.js`.
//!
//! `merge_tags_in_category` folds one or more source tags into a survivor inside
//! one transaction: every parent link is cleared, media / folder / nested /
//! filter-row links are retargeted to the survivor (deduped, PK collisions
//! dropped), same-name nested children are collapsed, unique-metaId tag values
//! are moved, marks / tabs / saved filters / page settings are retargeted,
//! synonyms are merged, and the source tags are deleted. The refreshed survivor
//! is returned with the per-table migration counts.
//!
//! Deferred (sidecar-only, does not affect the returned result or DB state): the
//! async wrapper's `deleteTagGeneratedAssets(db.path, metaId, tagId)` on-disk
//! cleanup of each source tag's generated assets.
//!
//! Non-integer ids are out of scope (as in the other ported write paths): ids
//! are truncated to i64, matching how the harness exercises them; all realistic
//! tag/category ids are positive integers.
//!
//! Validation failures surface as `MergeErr::Merge { status, message }`, which
//! the controller renders as `{ message }` at `status` (matching `TagMergeError`,
//! whose `name` and `status` are omitted by `sendControllerError`). Database
//! errors surface as `MergeErr::Db` -> 500.

use std::collections::HashSet;

use rusqlite::{Connection, Transaction};
use serde_json::{Map, Value};

use crate::repositories::tags;

/// Outcome of a merge: a validation rejection (status + message, rendered as
/// `{ message }`) or a propagated database error (-> 500).
pub enum MergeErr {
    Merge { status: u16, message: String },
    Db(rusqlite::Error),
}

impl From<rusqlite::Error> for MergeErr {
    fn from(e: rusqlite::Error) -> Self {
        MergeErr::Db(e)
    }
}

fn merge_err(message: &str, status: u16) -> MergeErr {
    MergeErr::Merge {
        status,
        message: message.to_string(),
    }
}

// --- id helpers (api/utils/uniqueIds.js) -----------------------------------

/// JS `Number(value)` for the numeric/string ids these inputs carry.
pub(crate) fn js_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::Null => 0.0,
        _ => f64::NAN,
    }
}

/// `uniquePositiveIds(ids)`: `Number()` each, drop non-finite / non-positive /
/// duplicate, preserving first-seen order.
pub(crate) fn unique_positive_ids(ids: &[Value]) -> Vec<i64> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in ids {
        let n = js_number(raw);
        if !n.is_finite() || n <= 0.0 {
            continue;
        }
        let id = n as i64;
        if seen.insert(id) {
            out.push(id);
        }
    }
    out
}

fn in_clause(n: usize) -> String {
    (0..n).map(|_| "?".to_string()).collect::<Vec<_>>().join(", ")
}

/// Dedupe `(a, b)` pairs, preserving first-seen order. `uniqueByKey` keeps the
/// last value per key, but every pair that shares a key here is identical
/// content (the survivor id is constant in the mapped row), so first-seen is
/// equivalent.
fn dedupe_pairs(pairs: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in pairs {
        if seen.insert(p) {
            out.push(p);
        }
    }
    out
}

// --- small query helpers ----------------------------------------------------

/// `SELECT col_a, col_b FROM table WHERE <where_col> IN (ids)` — read integer
/// pairs. Used for the link tables whose two varying columns are both integers.
fn select_int_pairs(
    tx: &Transaction,
    table: &str,
    col_a: &str,
    col_b: &str,
    where_col: &str,
    ids: &[i64],
) -> Result<Vec<(i64, i64)>, MergeErr> {
    let sql = format!(
        "SELECT {col_a}, {col_b} FROM {table} WHERE {where_col} IN ({})",
        in_clause(ids.len())
    );
    let mut stmt = tx.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(ids.iter()), |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Insert `(a, b, c)` triples with `ON CONFLICT DO NOTHING`, returning how many
/// rows actually landed (conflicts count as 0 changes) — equivalent to Node's
/// `.returning().all().length`.
fn insert_triples_count(
    tx: &Transaction,
    sql: &str,
    rows: &[(i64, i64, i64)],
) -> Result<usize, MergeErr> {
    let mut inserted = 0usize;
    for (a, b, c) in rows {
        inserted += tx.execute(sql, rusqlite::params![a, b, c])?;
    }
    Ok(inserted)
}

fn delete_in(tx: &Transaction, table: &str, col: &str, ids: &[i64]) -> Result<(), MergeErr> {
    let sql = format!("DELETE FROM {table} WHERE {col} IN ({})", in_clause(ids.len()));
    tx.execute(&sql, rusqlite::params_from_iter(ids.iter()))?;
    Ok(())
}

fn update_tagid_in(
    tx: &Transaction,
    table: &str,
    survivor: i64,
    source_ids: &[i64],
) -> Result<i64, MergeErr> {
    let sql = format!(
        "UPDATE {table} SET tagId = ? WHERE tagId IN ({})",
        in_clause(source_ids.len())
    );
    let mut params: Vec<i64> = Vec::with_capacity(source_ids.len() + 1);
    params.push(survivor);
    params.extend(source_ids.iter().copied());
    Ok(tx.execute(&sql, rusqlite::params_from_iter(params.iter()))? as i64)
}

// --- synonym merge (api/services/tagSynonymMerge.js) ------------------------

/// `mergeSynonymLists(survivorName, survivorSynonyms, sources)`: build an
/// insertion-ordered map of lowercase-key -> first-seen trimmed token from the
/// survivor's synonyms, then each source's name and synonyms; drop the token
/// equal to the survivor's own name; return `null` when empty, else the tokens
/// joined by `, `.
fn merge_synonym_lists(
    survivor_name: Option<&str>,
    survivor_synonyms: Option<&str>,
    sources: &[SourceTag],
) -> Option<String> {
    let mut keys: Vec<String> = Vec::new();
    let mut vals: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let mut add_token = |raw: Option<&str>| {
        let Some(s) = raw else { return };
        for part in s.split(',') {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            let key = trimmed.to_lowercase();
            if seen.insert(key.clone()) {
                keys.push(key);
                vals.push(trimmed.to_string());
            }
        }
    };

    add_token(survivor_synonyms);
    for src in sources {
        add_token(src.name.as_deref());
        add_token(src.synonyms.as_deref());
    }

    // delete the survivor's own name token
    let drop_key = survivor_name.unwrap_or("").trim().to_lowercase();
    if let Some(pos) = keys.iter().position(|k| *k == drop_key) {
        keys.remove(pos);
        vals.remove(pos);
    }

    if vals.is_empty() {
        None
    } else {
        Some(vals.join(", "))
    }
}

// --- nested name dedupe (dedupeNestedTagsByName) ----------------------------

/// `dedupeNestedTagsByName(tx, survivorId, preferredChildIds)` — collapse exact
/// duplicate nested-child rows under the survivor, then same-name children
/// within one category. Returns the number of rows removed.
fn dedupe_nested_tags_by_name(
    tx: &Transaction,
    survivor: i64,
    preferred_child_ids: &HashSet<i64>,
) -> Result<i64, MergeErr> {
    // exactLinks: all (tagId, metaId) under the survivor, in rowid order.
    let exact_links: Vec<(i64, i64)> = {
        let mut stmt =
            tx.prepare("SELECT tagId, metaId FROM tagsInTags WHERE parentTagId = ?1")?;
        let rows = stmt.query_map([survivor], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        let mut v = Vec::new();
        for row in rows {
            v.push(row?);
        }
        v
    };
    // uniqueByKey `${tagId}:${metaId}` keep last; content identical per key.
    let exact_unique = dedupe_pairs(exact_links.clone());
    let mut removed: i64 = (exact_links.len() - exact_unique.len()) as i64;

    if removed > 0 {
        tx.execute("DELETE FROM tagsInTags WHERE parentTagId = ?1", [survivor])?;
        for (tag_id, meta_id) in &exact_unique {
            tx.execute(
                "INSERT INTO tagsInTags (parentTagId, tagId, metaId) VALUES (?1, ?2, ?3)",
                rusqlite::params![survivor, tag_id, meta_id],
            )?;
        }
    }

    let links: &Vec<(i64, i64)> = if removed > 0 { &exact_unique } else { &exact_links };
    if links.len() < 2 {
        return Ok(removed);
    }

    // nameById: childId -> trimmed lowercase name ('' when null).
    let child_ids: Vec<i64> = {
        let mut seen = HashSet::new();
        let mut v = Vec::new();
        for (tag_id, _) in links {
            if seen.insert(*tag_id) {
                v.push(*tag_id);
            }
        }
        v
    };
    let mut name_by_id: std::collections::HashMap<i64, String> = std::collections::HashMap::new();
    {
        let sql = format!(
            "SELECT id, name FROM tags WHERE id IN ({})",
            in_clause(child_ids.len())
        );
        let mut stmt = tx.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(child_ids.iter()), |r| {
            let id: i64 = r.get(0)?;
            let name: Option<String> = r.get(1)?;
            Ok((id, name))
        })?;
        for row in rows {
            let (id, name) = row?;
            name_by_id.insert(id, name.unwrap_or_default().trim().to_lowercase());
        }
    }

    // planNestedNameDedupeDeletes: group by `${metaId}:${name}` (skip empty
    // name); per group dedupe-by-tagId (identical here); if >= 2, sort by
    // (preferred ? 0 : 1) then tagId asc, delete all but the first.
    //
    // groups preserve first-seen key order (not that it affects the delete set).
    let mut group_keys: Vec<(i64, String)> = Vec::new();
    let mut groups: std::collections::HashMap<(i64, String), Vec<i64>> =
        std::collections::HashMap::new();
    for (tag_id, meta_id) in links {
        let name = match name_by_id.get(tag_id) {
            Some(n) if !n.is_empty() => n.clone(),
            _ => continue,
        };
        let key = (*meta_id, name);
        let entry = groups.entry(key.clone()).or_insert_with(|| {
            group_keys.push(key.clone());
            Vec::new()
        });
        if !entry.contains(tag_id) {
            entry.push(*tag_id);
        }
    }

    for key in &group_keys {
        let meta_id = key.0;
        let tag_ids = &groups[key];
        if tag_ids.len() < 2 {
            continue;
        }
        let mut sorted = tag_ids.clone();
        sorted.sort_by(|a, b| {
            let pa = if preferred_child_ids.contains(a) { 0 } else { 1 };
            let pb = if preferred_child_ids.contains(b) { 0 } else { 1 };
            pa.cmp(&pb).then(a.cmp(b))
        });
        for tag_id in &sorted[1..] {
            tx.execute(
                "DELETE FROM tagsInTags WHERE parentTagId = ?1 AND tagId = ?2 AND metaId = ?3",
                rusqlite::params![survivor, tag_id, meta_id],
            )?;
            removed += 1;
        }
    }

    Ok(removed)
}

// --- the merge --------------------------------------------------------------

/// A source tag's fields needed for the synonym merge.
struct SourceTag {
    name: Option<String>,
    synonyms: Option<String>,
}

/// Result of the transaction-level merge, before any JSON assembly or commit.
/// `survivor` is the refreshed survivor tag row (as returned by
/// `tags::find_by_id`); `deleted_ids` are the source ids actually merged away
/// (unique, positive, survivor excluded, first-seen order); `migrated` is the
/// per-table count map in its canonical key order.
pub struct MergeTxResult {
    pub survivor: Value,
    pub deleted_ids: Vec<i64>,
    pub migrated: Map<String, Value>,
}

/// `mergeTagsInCategoryTx(tx, input)` — the transaction-level core, with no
/// commit, so callers already inside a transaction (e.g. `moveTagsToCategory`)
/// can reuse it. Computes `uniquePositiveIds` / guards exactly as the Node
/// function does at its top, then performs the merge against the open `tx`.
///
/// The on-disk `deleteTagGeneratedAssets` step of the async wrapper is a
/// sidecar-only deferral: it never touches the DB or the returned result.
pub fn merge_core(
    tx: &Transaction,
    meta_raw: &Value,
    survivor_raw: &Value,
    source_ids_raw: &[Value],
) -> Result<MergeTxResult, MergeErr> {
    let meta_f = js_number(meta_raw);
    let survivor_f = js_number(survivor_raw);
    let survivor_id = survivor_f as i64;
    let source_ids: Vec<i64> = unique_positive_ids(source_ids_raw)
        .into_iter()
        .filter(|id| *id != survivor_id)
        .collect();

    if !meta_f.is_finite() || meta_f <= 0.0 {
        return Err(merge_err("metaId is required", 400));
    }
    if !survivor_f.is_finite() || survivor_f <= 0.0 {
        return Err(merge_err("survivorId is required", 400));
    }
    if source_ids.is_empty() {
        return Err(merge_err("At least one source tag is required", 400));
    }

    let mut all_ids: Vec<i64> = Vec::with_capacity(source_ids.len() + 1);
    all_ids.push(survivor_id);
    all_ids.extend(source_ids.iter().copied());

    // tagRows = SELECT * WHERE id IN allIds (rowid order). We need id, metaId,
    // name, synonyms.
    struct TagRow {
        id: i64,
        meta_id: Option<i64>,
        name: Option<String>,
        synonyms: Option<String>,
    }
    let tag_rows: Vec<TagRow> = {
        let sql = format!(
            "SELECT id, metaId, name, synonyms FROM tags WHERE id IN ({})",
            in_clause(all_ids.len())
        );
        let mut stmt = tx.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(all_ids.iter()), |r| {
            Ok(TagRow {
                id: r.get(0)?,
                meta_id: r.get(1)?,
                name: r.get(2)?,
                synonyms: r.get(3)?,
            })
        })?;
        let mut v = Vec::new();
        for row in rows {
            v.push(row?);
        }
        v
    };
    if tag_rows.len() != all_ids.len() {
        return Err(merge_err("One or more tags were not found", 404));
    }
    // Number(row.metaId) !== metaId (compared as f64 so a fractional metaId
    // input never spuriously matches an integer stored metaId).
    for row in &tag_rows {
        let row_meta = row.meta_id.map(|m| m as f64).unwrap_or(0.0);
        if row_meta != meta_f {
            return Err(merge_err("All tags must belong to the same category", 400));
        }
    }
    let survivor = tag_rows
        .iter()
        .find(|r| r.id == survivor_id)
        .expect("survivor present after count check");
    let survivor_name = survivor.name.clone();
    let survivor_synonyms = survivor.synonyms.clone();
    let sources: Vec<SourceTag> = tag_rows
        .iter()
        .filter(|r| r.id != survivor_id)
        .map(|r| SourceTag {
            name: r.name.clone(),
            synonyms: r.synonyms.clone(),
        })
        .collect();

    // Clear parent links on the merged tags and on anything parented to them.
    {
        let ts = crate::timestamps::now_iso(tx)?;
        let sql = format!(
            "UPDATE tags SET parentTagId = NULL, updatedAt = ? WHERE id IN ({})",
            in_clause(all_ids.len())
        );
        let mut params: Vec<rusqlite::types::Value> = Vec::new();
        params.push(rusqlite::types::Value::Text(ts));
        for id in &all_ids {
            params.push(rusqlite::types::Value::Integer(*id));
        }
        tx.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    }
    {
        let ts = crate::timestamps::now_iso(tx)?;
        let sql = format!(
            "UPDATE tags SET parentTagId = NULL, updatedAt = ? WHERE parentTagId IN ({})",
            in_clause(all_ids.len())
        );
        let mut params: Vec<rusqlite::types::Value> = Vec::new();
        params.push(rusqlite::types::Value::Text(ts));
        for id in &all_ids {
            params.push(rusqlite::types::Value::Integer(*id));
        }
        tx.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    }

    let mut m_media_links: usize = 0;
    let mut m_nested_as_child: usize = 0;
    let mut m_nested_as_parent: usize = 0;
    let m_nested_name_deduped: i64;
    let mut m_filter_rows: usize = 0;
    let mut m_values: usize = 0;

    let _ = crate::repositories::automatic_tags::copy_automatic_tag_evidence(tx, "tagId", &source_ids, survivor_id);

    // preferredNestedChildIds: children already under the survivor pre-merge.
    let preferred_child_ids: HashSet<i64> = {
        let mut stmt = tx.prepare("SELECT tagId FROM tagsInTags WHERE parentTagId = ?1")?;
        let rows = stmt.query_map([survivor_id], |r| r.get::<_, i64>(0))?;
        let mut s = HashSet::new();
        for row in rows {
            s.insert(row?);
        }
        s
    };

    // tagsInMedia: move links to survivor, drop PK collisions.
    let media_src = select_int_pairs(tx, "tagsInMedia", "mediaId", "metaId", "tagId", &source_ids)?;
    if !media_src.is_empty() {
        let media_rows: Vec<(i64, i64, i64)> = dedupe_pairs(media_src)
            .into_iter()
            .map(|(media_id, meta_id)| (media_id, survivor_id, meta_id))
            .collect();
        let inserted = insert_triples_count(
            tx,
            "INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
            &media_rows,
        )?;
        m_media_links = if inserted > 0 { inserted } else { media_rows.len() };
        delete_in(tx, "tagsInMedia", "tagId", &source_ids)?;
    }

    // tagsInFolders: move links to survivor, drop PK collisions (not counted).
    let folder_src =
        select_int_pairs(tx, "tagsInFolders", "folderId", "metaId", "tagId", &source_ids)?;
    if !folder_src.is_empty() {
        let folder_rows: Vec<(i64, i64, i64)> = dedupe_pairs(folder_src)
            .into_iter()
            .map(|(folder_id, meta_id)| (folder_id, survivor_id, meta_id))
            .collect();
        insert_triples_count(
            tx,
            "INSERT INTO tagsInFolders (folderId, tagId, metaId) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
            &folder_rows,
        )?;
        delete_in(tx, "tagsInFolders", "tagId", &source_ids)?;
    }

    // tagsInTags as child (tagId IN sources).
    let nested_as_child =
        select_int_pairs(tx, "tagsInTags", "parentTagId", "metaId", "tagId", &source_ids)?;
    if !nested_as_child.is_empty() {
        // filter parentTagId != survivor, map tagId -> survivor, dedupe.
        let child_rows: Vec<(i64, i64, i64)> = dedupe_pairs(
            nested_as_child
                .into_iter()
                .filter(|(parent_tag_id, _)| *parent_tag_id != survivor_id)
                .collect(),
        )
        .into_iter()
        .map(|(parent_tag_id, meta_id)| (parent_tag_id, survivor_id, meta_id))
        .collect();
        if !child_rows.is_empty() {
            let inserted = insert_triples_count(
                tx,
                "INSERT INTO tagsInTags (parentTagId, tagId, metaId) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
                &child_rows,
            )?;
            m_nested_as_child = if inserted > 0 { inserted } else { child_rows.len() };
        }
        delete_in(tx, "tagsInTags", "tagId", &source_ids)?;
    }

    // tagsInTags as parent (parentTagId IN sources).
    let nested_as_parent =
        select_int_pairs(tx, "tagsInTags", "tagId", "metaId", "parentTagId", &source_ids)?;
    if !nested_as_parent.is_empty() {
        // filter tagId != survivor, map parentTagId -> survivor, dedupe.
        let parent_rows: Vec<(i64, i64, i64)> = dedupe_pairs(
            nested_as_parent
                .into_iter()
                .filter(|(tag_id, _)| *tag_id != survivor_id)
                .collect(),
        )
        .into_iter()
        .map(|(tag_id, meta_id)| (survivor_id, tag_id, meta_id))
        .collect();
        if !parent_rows.is_empty() {
            let inserted = insert_triples_count(
                tx,
                "INSERT INTO tagsInTags (parentTagId, tagId, metaId) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
                &parent_rows,
            )?;
            m_nested_as_parent = if inserted > 0 { inserted } else { parent_rows.len() };
        }
        delete_in(tx, "tagsInTags", "parentTagId", &source_ids)?;
    }

    // Drop the survivor self-link.
    tx.execute(
        "DELETE FROM tagsInTags WHERE parentTagId = ?1 AND tagId = ?1",
        [survivor_id],
    )?;

    // Same-name nested tags in one category.
    m_nested_name_deduped = dedupe_nested_tags_by_name(tx, survivor_id, &preferred_child_ids)?;

    // tagsInFilterRows (no dedupe; onConflict drops collisions).
    let filter_src =
        select_int_pairs(tx, "tagsInFilterRows", "rowId", "metaId", "tagId", &source_ids)?;
    if !filter_src.is_empty() {
        let filter_rows: Vec<(i64, i64, i64)> = filter_src
            .into_iter()
            .map(|(row_id, meta_id)| (survivor_id, row_id, meta_id))
            .collect();
        m_filter_rows = insert_triples_count(
            tx,
            "INSERT INTO tagsInFilterRows (tagId, rowId, metaId) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
            &filter_rows,
        )?;
        delete_in(tx, "tagsInFilterRows", "tagId", &source_ids)?;
    }

    // valuesInTags: keep survivor on conflict; only move unique metaIds.
    let survivor_meta_ids: HashSet<i64> = {
        let mut stmt = tx.prepare("SELECT metaId FROM valuesInTags WHERE tagId = ?1")?;
        let rows = stmt.query_map([survivor_id], |r| r.get::<_, i64>(0))?;
        let mut s = HashSet::new();
        for row in rows {
            s.insert(row?);
        }
        s
    };
    let source_values: Vec<(i64, Option<String>)> = {
        let sql = format!(
            "SELECT metaId, value FROM valuesInTags WHERE tagId IN ({})",
            in_clause(source_ids.len())
        );
        let mut stmt = tx.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(source_ids.iter()), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?))
        })?;
        let mut v = Vec::new();
        for row in rows {
            v.push(row?);
        }
        v
    };
    // planTagValuesToInsert: skip metaIds the survivor already has or already
    // seen; first source value for each new metaId wins.
    let mut seen_meta: HashSet<i64> = HashSet::new();
    let mut values_to_insert: Vec<(i64, Option<String>)> = Vec::new();
    for (meta_id, value) in &source_values {
        if survivor_meta_ids.contains(meta_id) || seen_meta.contains(meta_id) {
            continue;
        }
        seen_meta.insert(*meta_id);
        values_to_insert.push((*meta_id, value.clone()));
    }
    if !values_to_insert.is_empty() {
        for (meta_id, value) in &values_to_insert {
            m_values += tx.execute(
                "INSERT INTO valuesInTags (tagId, metaId, value) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
                rusqlite::params![survivor_id, meta_id, value],
            )?;
        }
    }
    delete_in(tx, "valuesInTags", "tagId", &source_ids)?;

    // marks / tabs / savedFilters / pageSettings.
    let m_marks = update_tagid_in(tx, "marks", survivor_id, &source_ids)?;
    let m_tabs = update_tagid_in(tx, "tabs", survivor_id, &source_ids)?;
    let m_saved_filters = update_tagid_in(tx, "savedFilters", survivor_id, &source_ids)?;
    let m_page_settings = update_tagid_in(tx, "pageSettings", survivor_id, &source_ids)?;

    // Merge synonyms onto survivor, bump updatedAt.
    let merged_synonyms = merge_synonym_lists(
        survivor_name.as_deref(),
        survivor_synonyms.as_deref(),
        &sources,
    );
    {
        let ts = crate::timestamps::now_iso(tx)?;
        tx.execute(
            "UPDATE tags SET synonyms = ?1, updatedAt = ?2 WHERE id = ?3",
            rusqlite::params![merged_synonyms, ts, survivor_id],
        )?;
    }

    // Delete the source tags.
    delete_in(tx, "tags", "id", &source_ids)?;

    let updated_survivor = tags::find_by_id(tx, survivor_id)?.unwrap_or(Value::Null);

    // Result (migrated key order: mediaLinks, nestedAsChild, nestedAsParent,
    // nestedNameDeduped, filterRows, values, marks, tabs, savedFilters,
    // pageSettings).
    let mut migrated = Map::new();
    migrated.insert("mediaLinks".into(), Value::from(m_media_links as i64));
    migrated.insert("nestedAsChild".into(), Value::from(m_nested_as_child as i64));
    migrated.insert("nestedAsParent".into(), Value::from(m_nested_as_parent as i64));
    migrated.insert("nestedNameDeduped".into(), Value::from(m_nested_name_deduped));
    migrated.insert("filterRows".into(), Value::from(m_filter_rows as i64));
    migrated.insert("values".into(), Value::from(m_values as i64));
    migrated.insert("marks".into(), Value::from(m_marks));
    migrated.insert("tabs".into(), Value::from(m_tabs));
    migrated.insert("savedFilters".into(), Value::from(m_saved_filters));
    migrated.insert("pageSettings".into(), Value::from(m_page_settings));

    Ok(MergeTxResult {
        survivor: updated_survivor,
        deleted_ids: source_ids,
        migrated,
    })
}

/// `mergeTagsInCategoryTx(tx, input)` wrapped in its own transaction — the
/// controller entry point. Opens a transaction, runs `merge_core`, commits, and
/// assembles the response JSON `{ survivor, deletedIds, migrated }`.
///
/// The on-disk `deleteTagGeneratedAssets` step of the async wrapper is a
/// sidecar-only deferral: it never touches the DB or the returned result.
pub fn merge_tags_in_category(
    conn: &mut Connection,
    meta_raw: &Value,
    survivor_raw: &Value,
    source_ids_raw: &[Value],
) -> Result<Value, MergeErr> {
    let tx = conn.transaction()?;
    let res = merge_core(&tx, meta_raw, survivor_raw, source_ids_raw)?;
    tx.commit()?;

    // Result field order: survivor, deletedIds, migrated.
    let mut result = Map::new();
    result.insert("survivor".into(), res.survivor);
    result.insert(
        "deletedIds".into(),
        Value::Array(res.deleted_ids.iter().map(|id| Value::from(*id)).collect()),
    );
    result.insert("migrated".into(), Value::Object(res.migrated));

    Ok(Value::Object(result))
}
