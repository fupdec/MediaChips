//! Tag-category merge — a faithful port of `api/services/metaCategoryMerge.ts`
//! together with the helpers it uses from `api/services/tagLinkRemap.ts` and
//! `api/utils/uniqueIds.ts`.
//!
//! `merge_tag_categories` folds one or more source categories into a survivor
//! inside a single transaction: capability flags are OR-merged, every tag link
//! (media / folders / nested / filter rows), filter row, tab, saved filter,
//! page setting, media-type assignment, pinned field and tag is retargeted to
//! the survivor, child categories are re-parented, the source metaSettings and
//! meta rows are deleted, and the refreshed survivor is returned together with
//! the migration counts. After the transaction commits, each source category's
//! on-disk asset directory is folded into the survivor's and removed.
//!
//! Validation failures surface as `MergeErr::Merge { status, message }`, which
//! the controller renders as `{ message }` at `status` (matching
//! `MetaCategoryMergeError`, whose `name` and `status` are omitted). Database
//! errors surface as `MergeErr::Db` -> 500.

use std::path::Path;

use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, Transaction};
use serde_json::{Map, Value};

use crate::repositories::{meta, tag_category_tree};

/// Capability flags OR-merged on the `meta` row.
const OR_META_FLAGS: &[&str] = &[
    "synonyms",
    "nested",
    "marks",
    "bookmark",
    "parser",
    "country",
    "career",
    "scraper",
    "rating",
    "favorite",
    "chipLabel",
    "color",
    "autoColorFromImage",
    "isLink",
];

/// Capability flags OR-merged on the `metaSettings` row.
const OR_SETTING_FLAGS: &[&str] = &[
    "synonyms",
    "nested",
    "marks",
    "bookmark",
    "parser",
    "country",
    "career",
    "scraper",
    "rating",
    "favorite",
    "chipOutlined",
    "chipLabel",
    "color",
    "isLink",
];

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

// --- id helpers (api/utils/uniqueIds.ts) -----------------------------------

/// JS `Number(value)` for the numeric/string ids these inputs carry.
fn js_number(v: &Value) -> f64 {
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
fn unique_positive_ids(ids: &[Value]) -> Vec<i64> {
    let mut seen = std::collections::HashSet::new();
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

// --- small query helpers ----------------------------------------------------

fn exists(conn: &Connection, sql: &str, params: &[i64]) -> Result<bool, MergeErr> {
    let found: Option<i64> = match conn.query_row(
        sql,
        rusqlite::params_from_iter(params.iter()),
        |r| r.get(0),
    ) {
        Ok(v) => Some(v),
        Err(rusqlite::Error::QueryReturnedNoRows) => None,
        Err(e) => return Err(MergeErr::Db(e)),
    };
    Ok(found.is_some())
}

/// `metaHasActiveTags(tx, metaId)` (tagCategoryTree): any non-deleted tag.
fn meta_has_active_tags(conn: &Connection, meta_id: i64) -> Result<bool, MergeErr> {
    exists(
        conn,
        "SELECT id FROM tags WHERE metaId = ?1 AND (deletedAt IS NULL OR deletedAt = '') LIMIT 1",
        &[meta_id],
    )
}

fn in_clause(ids: &[i64]) -> String {
    (0..ids.len())
        .map(|_| "?".to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

// --- link remap (tagLinkRemap.ts) ------------------------------------------

/// Retarget a two-key tag-link join table's `metaId` from `source` to
/// `survivor`: read the source rows, dedupe the retargeted keys (last wins,
/// first-seen order), `INSERT ... ON CONFLICT DO NOTHING`, delete the source
/// rows, and return the deduped count (what Node adds to the migration totals,
/// regardless of how many inserts actually landed).
fn remap_two_key(
    tx: &Transaction,
    table: &str,
    key_a: &str,
    key_b: &str,
    source_meta_id: i64,
    survivor_meta_id: i64,
) -> Result<usize, MergeErr> {
    let select = format!("SELECT {key_a}, {key_b} FROM {table} WHERE metaId = ?1");
    let pairs: Vec<(i64, i64)> = {
        let mut stmt = tx.prepare(&select)?;
        let rows = stmt.query_map([source_meta_id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })?;
        let mut v = Vec::new();
        for row in rows {
            v.push(row?);
        }
        v
    };
    if pairs.is_empty() {
        return Ok(0);
    }
    // uniqueByKey over `${a}:${b}:${survivor}` — survivor is constant, so dedupe
    // by (a, b), preserving first-seen order.
    let mut seen = std::collections::HashSet::new();
    let mut deduped: Vec<(i64, i64)> = Vec::new();
    for p in pairs {
        if seen.insert(p) {
            deduped.push(p);
        }
    }
    let insert = format!(
        "INSERT INTO {table} ({key_a}, {key_b}, metaId) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING"
    );
    for (a, b) in &deduped {
        tx.execute(&insert, rusqlite::params![a, b, survivor_meta_id])?;
    }
    tx.execute(
        &format!("DELETE FROM {table} WHERE metaId = ?1"),
        [source_meta_id],
    )?;
    Ok(deduped.len())
}

// --- the merge --------------------------------------------------------------

/// `mergeTagCategories(db, input)`.
///
/// `db_path` is the `?path=` sqlite file. Node's `db.path` is the DIRECTORY
/// holding it (`app/server/database.ts`), so the asset folders live under
/// `<dirname(db_path)>/meta`; when `db_path` is non-empty, they are reconciled
/// after the transaction commits.
pub fn merge_tag_categories(
    conn: &mut Connection,
    db_path: &str,
    survivor_raw: &Value,
    source_ids_raw: &[Value],
) -> Result<Value, MergeErr> {
    let survivor_f = js_number(survivor_raw);
    let survivor_id = survivor_f as i64;
    let source_ids: Vec<i64> = unique_positive_ids(source_ids_raw)
        .into_iter()
        .filter(|id| *id != survivor_id)
        .collect();

    if !survivor_f.is_finite() || survivor_f <= 0.0 {
        return Err(merge_err("survivorId is required", 400));
    }
    if source_ids.is_empty() {
        return Err(merge_err("At least one source category is required", 400));
    }

    let mut all_ids: Vec<i64> = Vec::with_capacity(source_ids.len() + 1);
    all_ids.push(survivor_id);
    all_ids.extend(source_ids.iter().copied());

    // source -> its moved tag ids, in source-iteration order (for FS moves).
    let mut moved_tag_ids_by_source: Vec<(i64, Vec<i64>)> = Vec::new();

    let tx = conn.transaction()?;

    // All categories must exist and be type 'array'.
    let present: i64 = {
        let sql = format!(
            "SELECT COUNT(*) FROM meta WHERE id IN ({})",
            in_clause(&all_ids)
        );
        tx.query_row(&sql, rusqlite::params_from_iter(all_ids.iter()), |r| {
            r.get(0)
        })?
    };
    if present != all_ids.len() as i64 {
        return Err(merge_err("One or more categories were not found", 404));
    }
    let non_array = {
        let sql = format!(
            "SELECT COUNT(*) FROM meta WHERE id IN ({}) AND (type IS NULL OR type <> 'array')",
            in_clause(&all_ids)
        );
        let c: i64 = tx.query_row(&sql, rusqlite::params_from_iter(all_ids.iter()), |r| {
            r.get(0)
        })?;
        c > 0
    };
    if non_array {
        return Err(merge_err(
            "Only tag categories (type array) can be merged",
            400,
        ));
    }

    // Group/tags compatibility across every source.
    let survivor_is_group = meta::has_child_categories(&tx, survivor_id)?;
    let survivor_has_tags = meta_has_active_tags(&tx, survivor_id)?;
    for source in &source_ids {
        let source_is_group = meta::has_child_categories(&tx, *source)?;
        let source_has_tags = meta_has_active_tags(&tx, *source)?;
        if survivor_is_group && source_has_tags {
            return Err(merge_err(
                "Cannot merge a tag category into a group that does not hold tags",
                409,
            ));
        }
        if source_is_group && survivor_has_tags {
            return Err(merge_err(
                "Cannot merge a group into a tag category that already has tags",
                409,
            ));
        }
    }

    // Re-parent child categories of the sources onto the survivor.
    tag_category_tree::reparent_meta_children_to(&tx, &source_ids, Some(survivor_id))?;

    let mut m_tags: i64 = 0;
    let mut m_media_links: usize = 0;
    let mut m_nested_links: usize = 0;
    let mut m_filter_rows: i64 = 0;
    let mut m_filter_row_tags: usize = 0;
    let mut m_tabs: i64 = 0;
    let mut m_saved_filters: i64 = 0;
    let mut m_page_settings: i64 = 0;
    let mut m_media_type_assignments: i64 = 0;
    let mut m_pinned_fields: i64 = 0;

    // OR-merge capability flags onto survivor, then bump updatedAt.
    let meta_flag_cols = flags_to_set(&tx, "meta", OR_META_FLAGS, &all_ids)?;
    {
        let ts = crate::timestamps::now_iso(&tx)?;
        let mut sets: Vec<String> = meta_flag_cols
            .iter()
            .map(|c| format!("\"{c}\" = 1"))
            .collect();
        sets.push("updatedAt = ?1".to_string());
        let sql = format!("UPDATE meta SET {} WHERE id = ?2", sets.join(", "));
        tx.execute(&sql, rusqlite::params![ts, survivor_id])?;
    }

    // OR-merge metaSettings flags when the survivor has a settings row and at
    // least one source does too.
    let survivor_settings = exists(
        &tx,
        "SELECT metaId FROM metaSettings WHERE metaId = ?1",
        &[survivor_id],
    )?;
    let source_settings_count: i64 = {
        let sql = format!(
            "SELECT COUNT(*) FROM metaSettings WHERE metaId IN ({})",
            in_clause(&source_ids)
        );
        tx.query_row(&sql, rusqlite::params_from_iter(source_ids.iter()), |r| {
            r.get(0)
        })?
    };
    if survivor_settings && source_settings_count > 0 {
        let setting_cols = flags_to_set(&tx, "metaSettings", OR_SETTING_FLAGS, &all_ids)?;
        if !setting_cols.is_empty() {
            let sets: Vec<String> = setting_cols
                .iter()
                .map(|c| format!("\"{c}\" = 1"))
                .collect();
            let sql = format!(
                "UPDATE metaSettings SET {} WHERE metaId = ?1",
                sets.join(", ")
            );
            tx.execute(&sql, [survivor_id])?;
        }
    }

    for &source_meta_id in &source_ids {
        m_media_links += remap_two_key(
            &tx,
            "tagsInMedia",
            "mediaId",
            "tagId",
            source_meta_id,
            survivor_id,
        )?;
        // folders remap: result intentionally discarded (not counted in Node).
        remap_two_key(
            &tx,
            "tagsInFolders",
            "folderId",
            "tagId",
            source_meta_id,
            survivor_id,
        )?;
        m_nested_links += remap_two_key(
            &tx,
            "tagsInTags",
            "parentTagId",
            "tagId",
            source_meta_id,
            survivor_id,
        )?;
        m_filter_row_tags += remap_two_key(
            &tx,
            "tagsInFilterRows",
            "tagId",
            "rowId",
            source_meta_id,
            survivor_id,
        )?;

        m_filter_rows += tx.execute(
            "UPDATE filterRows SET metaId = ?1 WHERE metaId = ?2",
            [survivor_id, source_meta_id],
        )? as i64;
        m_tabs += tx.execute(
            "UPDATE tabs SET metaId = ?1 WHERE metaId = ?2",
            [survivor_id, source_meta_id],
        )? as i64;
        m_saved_filters += tx.execute(
            "UPDATE savedFilters SET metaId = ?1 WHERE metaId = ?2",
            [survivor_id, source_meta_id],
        )? as i64;
        m_page_settings += tx.execute(
            "UPDATE pageSettings SET metaId = ?1 WHERE metaId = ?2",
            [survivor_id, source_meta_id],
        )? as i64;

        // media type assignments: union onto survivor (re-encode `show`).
        let assignments = select_show_rows(
            &tx,
            "SELECT mediaTypeId, scraper, show, \"order\" FROM metaInMediaTypes WHERE metaId = ?1",
            source_meta_id,
        )?;
        if !assignments.is_empty() {
            for a in &assignments {
                tx.execute(
                    "INSERT INTO metaInMediaTypes (metaId, mediaTypeId, scraper, show, \"order\") \
                     VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO NOTHING",
                    rusqlite::params![survivor_id, a.id_col, a.scraper, a.show, a.order_col],
                )?;
            }
            m_media_type_assignments += assignments.len() as i64;
            tx.execute(
                "DELETE FROM metaInMediaTypes WHERE metaId = ?1",
                [source_meta_id],
            )?;
        }

        // pinned fields hosted on the category: union onto survivor.
        let pins = select_pin_rows(
            &tx,
            "SELECT pinnedMetaId, scraper, show, \"order\" FROM pinnedMetas WHERE metaId = ?1",
            source_meta_id,
        )?;
        if !pins.is_empty() {
            for p in &pins {
                tx.execute(
                    "INSERT INTO pinnedMetas (metaId, pinnedMetaId, scraper, show, \"order\") \
                     VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO NOTHING",
                    rusqlite::params![survivor_id, p.id_col, p.scraper, p.show, p.order_col],
                )?;
            }
            m_pinned_fields += pins.len() as i64;
            tx.execute("DELETE FROM pinnedMetas WHERE metaId = ?1", [source_meta_id])?;
        }

        // category itself pinned onto something else: retarget pinnedMetaId.
        let pinned_as_field = select_pin_rows(
            &tx,
            "SELECT metaId, scraper, show, \"order\" FROM pinnedMetas WHERE pinnedMetaId = ?1",
            source_meta_id,
        )?;
        if !pinned_as_field.is_empty() {
            for p in &pinned_as_field {
                tx.execute(
                    "INSERT INTO pinnedMetas (metaId, pinnedMetaId, scraper, show, \"order\") \
                     VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO NOTHING",
                    rusqlite::params![p.id_col, survivor_id, p.scraper, p.show, p.order_col],
                )?;
            }
            tx.execute(
                "DELETE FROM pinnedMetas WHERE pinnedMetaId = ?1",
                [source_meta_id],
            )?;
        }

        // tags: move to survivor.
        let source_tag_ids: Vec<i64> = {
            let mut stmt = tx.prepare("SELECT id FROM tags WHERE metaId = ?1")?;
            let rows = stmt.query_map([source_meta_id], |r| r.get::<_, i64>(0))?;
            let mut v = Vec::new();
            for row in rows {
                v.push(row?);
            }
            v
        };
        if !source_tag_ids.is_empty() {
            moved_tag_ids_by_source.push((source_meta_id, source_tag_ids));
            let ts = crate::timestamps::now_iso(&tx)?;
            m_tags += tx.execute(
                "UPDATE tags SET metaId = ?1, updatedAt = ?2 WHERE metaId = ?3",
                rusqlite::params![survivor_id, ts, source_meta_id],
            )? as i64;
        }

        tx.execute("DELETE FROM metaSettings WHERE metaId = ?1", [source_meta_id])?;
    }

    // Delete the source meta rows.
    {
        let sql = format!("DELETE FROM meta WHERE id IN ({})", in_clause(&source_ids));
        tx.execute(&sql, rusqlite::params_from_iter(source_ids.iter()))?;
    }

    let updated_survivor = meta::find_by_id(&tx, survivor_id)?.unwrap_or(Value::Null);

    tx.commit()?;

    // Build the result (field order: survivor, deletedIds, migrated).
    let mut migrated = Map::new();
    migrated.insert("tags".into(), Value::from(m_tags));
    migrated.insert("mediaLinks".into(), Value::from(m_media_links as i64));
    migrated.insert("nestedLinks".into(), Value::from(m_nested_links as i64));
    migrated.insert("filterRows".into(), Value::from(m_filter_rows));
    migrated.insert("filterRowTags".into(), Value::from(m_filter_row_tags as i64));
    migrated.insert("tabs".into(), Value::from(m_tabs));
    migrated.insert("savedFilters".into(), Value::from(m_saved_filters));
    migrated.insert("pageSettings".into(), Value::from(m_page_settings));
    migrated.insert(
        "mediaTypeAssignments".into(),
        Value::from(m_media_type_assignments),
    );
    migrated.insert("pinnedFields".into(), Value::from(m_pinned_fields));

    let mut result = Map::new();
    result.insert("survivor".into(), updated_survivor);
    result.insert(
        "deletedIds".into(),
        Value::Array(source_ids.iter().map(|id| Value::from(*id)).collect()),
    );
    result.insert("migrated".into(), Value::Object(migrated));

    // Reconcile on-disk assets after the transaction commits. Node's db.path is
    // the directory holding the sqlite file, so the meta folder is its parent.
    if !db_path.is_empty() {
        let meta_base = Path::new(db_path)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default()
            .join("meta");
        for (source_meta_id, tag_ids) in &moved_tag_ids_by_source {
            move_tag_assets_to_survivor(&meta_base, *source_meta_id, survivor_id, tag_ids);
        }
        for source_meta_id in &source_ids {
            let dir = meta_base.join(source_meta_id.to_string());
            let _ = std::fs::remove_dir_all(&dir); // rmSync({ recursive, force })
        }
    }

    Ok(Value::Object(result))
}

/// For each flag column, decide whether it must be set to 1 on the survivor:
/// true when any row among `all_ids` has that column stored as exactly 1
/// (drizzle boolean decode), matching `orBooleanFlags`.
fn flags_to_set(
    conn: &Connection,
    table: &str,
    flags: &[&str],
    all_ids: &[i64],
) -> Result<Vec<String>, MergeErr> {
    let key_col = if table == "metaSettings" { "metaId" } else { "id" };
    let placeholders = in_clause(all_ids);
    let mut cols = Vec::new();
    for flag in flags {
        let sql = format!(
            "SELECT 1 FROM {table} WHERE {key_col} IN ({placeholders}) AND \"{flag}\" = 1 LIMIT 1"
        );
        let found: Option<i64> = match conn.query_row(
            &sql,
            rusqlite::params_from_iter(all_ids.iter()),
            |r| r.get(0),
        ) {
            Ok(v) => Some(v),
            Err(rusqlite::Error::QueryReturnedNoRows) => None,
            Err(e) => return Err(MergeErr::Db(e)),
        };
        if found.is_some() {
            cols.push((*flag).to_string());
        }
    }
    Ok(cols)
}

/// A row carrying a boolean-mode `show`, an identity `scraper`/`order`, and one
/// identity integer key column (`mediaTypeId` or `pinnedMetaId`/`metaId`).
struct ShowRow {
    id_col: i64,
    scraper: SqlValue,
    show: SqlValue,
    order_col: SqlValue,
}

/// Read assignment rows and re-encode `show` the way a drizzle round-trip does:
/// stored 1 -> 1, NULL -> NULL, anything else -> 0.
fn select_show_rows(conn: &Connection, sql: &str, source: i64) -> Result<Vec<ShowRow>, MergeErr> {
    read_show_rows(conn, sql, source)
}

fn select_pin_rows(conn: &Connection, sql: &str, source: i64) -> Result<Vec<ShowRow>, MergeErr> {
    read_show_rows(conn, sql, source)
}

fn read_show_rows(conn: &Connection, sql: &str, source: i64) -> Result<Vec<ShowRow>, MergeErr> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([source], |r| {
        let id_col: i64 = r.get(0)?;
        let scraper: Option<String> = r.get(1)?;
        let show_raw: Option<i64> = r.get(2)?;
        let order_col: Option<i64> = r.get(3)?;
        Ok((id_col, scraper, show_raw, order_col))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id_col, scraper, show_raw, order_col) = row?;
        let show = match show_raw {
            None => SqlValue::Null,
            Some(1) => SqlValue::Integer(1),
            Some(_) => SqlValue::Integer(0),
        };
        out.push(ShowRow {
            id_col,
            scraper: scraper.map(SqlValue::Text).unwrap_or(SqlValue::Null),
            show,
            order_col: order_col.map(SqlValue::Integer).unwrap_or(SqlValue::Null),
        });
    }
    Ok(out)
}

/// `moveTagAssetsToSurvivor`: fold a source category's `<tagId>_*.{jpg,…}`
/// assets into the survivor's directory, skipping (and removing the source of)
/// files the survivor already has. Best-effort; filesystem errors are ignored,
/// matching how the endpoint tolerates a missing asset tree.
fn move_tag_assets_to_survivor(meta_base: &Path, source_meta_id: i64, survivor_meta_id: i64, tag_ids: &[i64]) {
    if tag_ids.is_empty() {
        return;
    }
    let source_dir = meta_base.join(source_meta_id.to_string());
    let survivor_dir = meta_base.join(survivor_meta_id.to_string());
    if !source_dir.exists() {
        return;
    }
    if !survivor_dir.exists() {
        let _ = std::fs::create_dir_all(&survivor_dir);
    }
    let prefixes: Vec<String> = tag_ids.iter().map(|id| format!("{id}_")).collect();
    let entries = match std::fs::read_dir(&source_dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !prefixes.iter().any(|p| name.starts_with(p)) {
            continue;
        }
        if !is_image_file(&name) {
            continue;
        }
        let from = source_dir.join(&name);
        let to = survivor_dir.join(&name);
        if to.exists() {
            let _ = std::fs::remove_file(&from);
            continue;
        }
        let _ = std::fs::rename(&from, &to);
    }
}

fn is_image_file(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".png")
        || lower.ends_with(".webp")
}
