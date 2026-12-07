//! `tags` table — focused projections used by controllers that embed a tag
//! summary (e.g. TagsInTag), plus the CRUD subset the Tag controller needs
//! (findById, countAll, findAllCatalog, countAssignments, updateById).

use std::collections::HashMap;

use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Map, Value};

use crate::timestamps::now_iso;

/// Fetch the TagsInTag summary projection `{ name, color, metaId, id }` (object
/// order) for the given tag ids, as an id -> JSON map.
pub fn fetch_summary_by_ids(
    conn: &Connection,
    ids: &[i64],
) -> rusqlite::Result<HashMap<i64, Value>> {
    let mut map = HashMap::new();
    if ids.is_empty() {
        return Ok(map);
    }
    let ph = vec!["?"; ids.len()].join(", ");
    // Column list in the drizzle select-object order: name, color, metaId, id.
    let sql = format!("SELECT name, color, metaId, id FROM tags WHERE id IN ({ph})");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(ids.iter()), |row| {
        let name = opt_text(row, 0)?;
        let color = opt_text(row, 1)?;
        let meta_id = opt_int(row, 2)?;
        let id: i64 = row.get(3)?;
        let mut obj = Map::new();
        obj.insert("name".into(), name);
        obj.insert("color".into(), color);
        obj.insert("metaId".into(), meta_id);
        obj.insert("id".into(), Value::from(id));
        Ok((id, Value::Object(obj)))
    })?;
    for r in rows {
        let (id, json) = r?;
        map.insert(id, json);
    }
    Ok(map)
}

/// Raw SQLite value as JSON, the way better-sqlite3/drizzle hand it back: the
/// stored storage class wins over the declared column type. SQLite columns are
/// dynamically typed, so a library written by Node can hold e.g. a REAL
/// `rating` (4.5) or an INTEGER timestamp in a text column; a strict
/// `row.get::<i64>` / `row.get::<String>` would fail the whole query (500) and
/// empty the tag catalog in the UI.
fn raw_value(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Value> {
    super::sqlval::raw_value(row, idx)
}

fn opt_text(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Value> {
    raw_value(row, idx)
}

fn opt_int(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Value> {
    raw_value(row, idx)
}

/// drizzle boolean mode: NULL -> null; 1 -> true; anything else -> false.
fn opt_bool(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Value> {
    super::sqlval::raw_bool(row, idx)
}

// --- full-row serialization (findById) ------------------------------------

/// Columns of the full `tags` row in schema-declaration order (drives JSON key
/// order for findById).
const FULL_COLUMNS: &str = "id, oldId, name, synonyms, rating, favorite, bookmark, country, \
     color, views, viewedAt, metaId, parentTagId, deletedAt, trashOriginalName, createdAt, \
     updatedAt";

fn full_row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    obj.insert("id".into(), opt_int(row, 0)?);
    obj.insert("oldId".into(), opt_text(row, 1)?);
    obj.insert("name".into(), opt_text(row, 2)?);
    obj.insert("synonyms".into(), opt_text(row, 3)?);
    obj.insert("rating".into(), opt_int(row, 4)?);
    obj.insert("favorite".into(), opt_bool(row, 5)?);
    obj.insert("bookmark".into(), opt_text(row, 6)?);
    obj.insert("country".into(), opt_text(row, 7)?);
    obj.insert("color".into(), opt_text(row, 8)?);
    obj.insert("views".into(), opt_int(row, 9)?);
    obj.insert("viewedAt".into(), opt_text(row, 10)?);
    obj.insert("metaId".into(), opt_int(row, 11)?);
    obj.insert("parentTagId".into(), opt_int(row, 12)?);
    obj.insert("deletedAt".into(), opt_text(row, 13)?);
    obj.insert("trashOriginalName".into(), opt_text(row, 14)?);
    obj.insert("createdAt".into(), opt_text(row, 15)?);
    obj.insert("updatedAt".into(), opt_text(row, 16)?);
    Ok(Value::Object(obj))
}

/// `findAllRaw()` (api/db/repositories/tags.js): every non-deleted tag as a
/// full row — drizzle `select().from(tags).where(notDeleted)` where
/// `notDeleted = (deletedAt IS NULL OR deletedAt = '')`. No ORDER BY, so rowid
/// (insertion) order, matching drizzle's default.
/// `findOldIdMappings()`: `{id, oldId}` for every non-deleted tag (drizzle
/// `select({id, oldId}).from(tags).where(notDeleted)`), rowid order.
pub fn find_old_id_mappings(conn: &Connection) -> rusqlite::Result<Vec<(i64, Option<String>)>> {
    let mut stmt = conn.prepare(
        "SELECT \"id\", \"oldId\" FROM tags WHERE (deletedAt IS NULL OR deletedAt = '')",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, Option<String>>(1)?))
    })?;
    rows.collect()
}

pub fn find_all_raw(conn: &Connection) -> rusqlite::Result<Vec<Value>> {
    let sql = format!(
        "SELECT {FULL_COLUMNS} FROM tags WHERE (deletedAt IS NULL OR deletedAt = '')"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], full_row_to_json)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Fetch the full `tags` rows whose id is in `ids`, as an id -> full-row-JSON
/// map (used when embedding a mark's tag). Mirrors drizzle
/// `select().from(tags).where(inArray(tags.id, ...))`.
pub fn fetch_full_by_ids(conn: &Connection, ids: &[i64]) -> rusqlite::Result<HashMap<i64, Value>> {
    let mut map = HashMap::new();
    if ids.is_empty() {
        return Ok(map);
    }
    let ph = vec!["?"; ids.len()].join(", ");
    let sql = format!("SELECT {FULL_COLUMNS} FROM tags WHERE id IN ({ph})");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(ids.iter()), |row| {
        let id: i64 = row.get(0)?;
        Ok((id, full_row_to_json(row)?))
    })?;
    for r in rows {
        let (id, json) = r?;
        map.insert(id, json);
    }
    Ok(map)
}

/// `findByMetaIds(metaIds)`: the full, non-trashed `tags` rows for the given
/// meta ids, in rowid order — drizzle
/// `select().from(tags).where(and(inArray(tags.metaId, metaIds), notDeleted)).all()`
/// where `notDeleted` is `(deletedAt IS NULL OR deletedAt = '')`. An empty `ids`
/// yields `[]` (the Node repo short-circuits before querying).
pub fn find_by_meta_ids(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<Value>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let ph = vec!["?"; ids.len()].join(", ");
    let sql = format!(
        "SELECT {FULL_COLUMNS} FROM tags \
         WHERE metaId IN ({ph}) AND (deletedAt IS NULL OR deletedAt = '')"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(ids.iter()), full_row_to_json)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// `findById`: full row by id, or None (controller maps to null).
pub fn find_by_id(conn: &Connection, id: i64) -> rusqlite::Result<Option<Value>> {
    let sql = format!("SELECT {FULL_COLUMNS} FROM tags WHERE id = ?1");
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([id], full_row_to_json) {
        Ok(v) => Ok(Some(v)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e),
    }
}

/// `deleteById`: hard-delete a tag by id (`DELETE FROM tags WHERE id = ?`). With
/// `foreign_keys = ON` (set by `db::open_rw`, matching the Node pragmas) any
/// ON DELETE CASCADE link rows go with it.
pub fn delete_by_id(conn: &Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM tags WHERE id = ?1", [id])?;
    Ok(())
}

/// `findAllCatalog`: slim projection (drizzle select-object key order) of
/// non-deleted rows, in rowid order.
pub fn find_all_catalog(conn: &Connection) -> rusqlite::Result<Value> {
    // Select-object order: id, metaId, parentTagId, name, synonyms, rating,
    // favorite, bookmark, country, color, views, createdAt, updatedAt, viewedAt.
    let sql = "SELECT id, metaId, parentTagId, name, synonyms, rating, favorite, bookmark, \
         country, color, views, createdAt, updatedAt, viewedAt \
         FROM tags WHERE (deletedAt IS NULL OR deletedAt = '')";
    let mut stmt = conn.prepare(sql)?;
    let rows: Vec<Value> = stmt
        .query_map([], |row| {
            let mut obj = Map::new();
            obj.insert("id".into(), opt_int(row, 0)?);
            obj.insert("metaId".into(), opt_int(row, 1)?);
            obj.insert("parentTagId".into(), opt_int(row, 2)?);
            obj.insert("name".into(), opt_text(row, 3)?);
            obj.insert("synonyms".into(), opt_text(row, 4)?);
            obj.insert("rating".into(), opt_int(row, 5)?);
            obj.insert("favorite".into(), opt_bool(row, 6)?);
            obj.insert("bookmark".into(), opt_text(row, 7)?);
            obj.insert("country".into(), opt_text(row, 8)?);
            obj.insert("color".into(), opt_text(row, 9)?);
            obj.insert("views".into(), opt_int(row, 10)?);
            obj.insert("createdAt".into(), opt_text(row, 11)?);
            obj.insert("updatedAt".into(), opt_text(row, 12)?);
            obj.insert("viewedAt".into(), opt_text(row, 13)?);
            Ok(Value::Object(obj))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Value::Array(rows))
}

/// `findAllLookup()` (api/db/repositories/tags.js): slim `{id, name, synonyms}`
/// projection of non-deleted rows in rowid order — drizzle
/// `select({id, name, synonyms}).from(tags).where(notDeleted).all()`. Used by the
/// scene-marker importer to resolve marker titles to existing tags.
pub fn find_all_lookup(conn: &Connection) -> rusqlite::Result<Vec<Value>> {
    let sql = "SELECT id, name, synonyms FROM tags \
         WHERE (deletedAt IS NULL OR deletedAt = '')";
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |row| {
        let mut obj = Map::new();
        obj.insert("id".into(), opt_int(row, 0)?);
        obj.insert("name".into(), opt_text(row, 1)?);
        obj.insert("synonyms".into(), opt_text(row, 2)?);
        Ok(Value::Object(obj))
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// `countAll`: non-deleted row count.
pub fn count_all(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) FROM tags WHERE (deletedAt IS NULL OR deletedAt = '')",
        [],
        |r| r.get(0),
    )
}

/// `countAssignments`: `{media, tags}` counts for a tag id (binds the id as REAL
/// like better-sqlite3, so a non-integral id matches nothing).
pub fn count_assignments(conn: &Connection, tag_id: f64) -> rusqlite::Result<Value> {
    let media: i64 = conn.query_row(
        "SELECT COUNT(*) FROM tagsInMedia WHERE tagId = ?1",
        [SqlValue::Real(tag_id)],
        |r| r.get(0),
    )?;
    let tags: i64 = conn.query_row(
        "SELECT COUNT(*) FROM tagsInTags WHERE tagId = ?1",
        [SqlValue::Real(tag_id)],
        |r| r.get(0),
    )?;
    let mut obj = Map::new();
    obj.insert("media".into(), Value::from(media));
    obj.insert("tags".into(), Value::from(tags));
    Ok(Value::Object(obj))
}

// --- cooccurrence ---------------------------------------------------------

/// `findCooccurringTags(db, tagId, mediaTypeId)` — distinct tags that appear on
/// media which already carry `tagId` (excluding `tagId` itself), optionally scoped
/// to a `mediaTypeId`. Returns rows `{ id, name, metaId, color }` in the service's
/// SELECT order, ordered by `metaId ASC, name COLLATE NOCASE ASC`. `tag_id` is the
/// already-`Number()`-coerced path id; the `!finite || <= 0` guard is enforced by
/// the controller but reproduced here (empty result). Numbers are bound as REAL so
/// comparison against the INTEGER columns stays numeric, matching better-sqlite3.
pub fn find_cooccurring_tags(
    conn: &Connection,
    tag_id: f64,
    media_type_id: Option<f64>,
) -> rusqlite::Result<Value> {
    if !tag_id.is_finite() || tag_id <= 0.0 {
        return Ok(Value::Array(Vec::new()));
    }
    // `mediaType = (mediaTypeId != null && finite(Number(mediaTypeId))) ? Number : null`.
    let media_type = media_type_id.filter(|n| n.is_finite());

    let (sql, params): (String, Vec<SqlValue>) = if let Some(mt) = media_type {
        (
            "SELECT DISTINCT tags.id AS id, tags.name AS name, tags.metaId AS metaId, \
                    tags.color AS color \
             FROM tagsInMedia seed \
             INNER JOIN media ON media.id = seed.mediaId AND media.mediaTypeId = ?2 \
             INNER JOIN tagsInMedia other \
               ON other.mediaId = seed.mediaId AND other.tagId != ?1 \
             INNER JOIN tags ON tags.id = other.tagId \
             WHERE seed.tagId = ?1 \
             ORDER BY tags.metaId ASC, tags.name COLLATE NOCASE ASC"
                .to_string(),
            vec![SqlValue::Real(tag_id), SqlValue::Real(mt)],
        )
    } else {
        (
            "SELECT DISTINCT tags.id AS id, tags.name AS name, tags.metaId AS metaId, \
                    tags.color AS color \
             FROM tagsInMedia seed \
             INNER JOIN tagsInMedia other \
               ON other.mediaId = seed.mediaId AND other.tagId != ?1 \
             INNER JOIN tags ON tags.id = other.tagId \
             WHERE seed.tagId = ?1 \
             ORDER BY tags.metaId ASC, tags.name COLLATE NOCASE ASC"
                .to_string(),
            vec![SqlValue::Real(tag_id)],
        )
    };

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |row| {
            let id: i64 = row.get(0)?;
            let name = opt_text(row, 1)?;
            let meta_id = opt_int(row, 2)?;
            let color = opt_text(row, 3)?;
            let mut obj = Map::new();
            obj.insert("id".into(), Value::from(id));
            obj.insert("name".into(), name);
            obj.insert("metaId".into(), meta_id);
            obj.insert("color".into(), color);
            Ok(Value::Object(obj))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Value::Array(rows))
}

// --- updateById (pickTagFields coercion) ----------------------------------

/// Columns `pickTagFields` may write (drizzle TAG_MUTABLE_COLUMNS).
const MUTABLE: &[&str] = &[
    "name", "synonyms", "rating", "favorite", "bookmark", "country", "color", "views", "viewedAt",
    "metaId", "parentTagId", "oldId",
];

fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        other => other.to_string(),
    }
}

/// JS `Number(value)` (NaN as None-ish via f64::NAN) for the JSON scalar types.
fn js_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => crate::validation::js_string_to_number(s).unwrap_or(f64::NAN),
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

fn is_empty_string(v: &Value) -> bool {
    matches!(v, Value::String(s) if s.is_empty())
}

fn number_to_sql(n: f64) -> SqlValue {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 9.007_199_254_740_992e15 {
        SqlValue::Integer(n as i64)
    } else {
        SqlValue::Real(n)
    }
}

/// `coerceTagField`: reproduce the repo's per-column coercion.
fn coerce_tag_field(key: &str, v: &Value) -> SqlValue {
    match key {
        "rating" => {
            if v.is_null() || is_empty_string(v) {
                return SqlValue::Integer(0);
            }
            let n = js_number(v);
            if n.is_nan() {
                return SqlValue::Integer(0);
            }
            // JS Math.round (half toward +Infinity), then `|| 0`.
            let rounded = (n + 0.5).floor();
            SqlValue::Integer(if rounded == 0.0 { 0 } else { rounded as i64 })
        }
        "views" => {
            if v.is_null() || is_empty_string(v) {
                return SqlValue::Integer(0);
            }
            let n = js_number(v);
            // `Number(value) || 0`: 0 / NaN -> 0.
            if n.is_nan() || n == 0.0 {
                SqlValue::Integer(0)
            } else {
                number_to_sql(n)
            }
        }
        "favorite" => {
            // value === true || 1 || '1'
            let b = matches!(v, Value::Bool(true))
                || matches!(v, Value::Number(n) if n.as_f64() == Some(1.0))
                || matches!(v, Value::String(s) if s == "1");
            SqlValue::Integer(if b { 1 } else { 0 })
        }
        "metaId" | "parentTagId" => {
            if v.is_null() || is_empty_string(v) {
                return SqlValue::Null;
            }
            let n = js_number(v);
            // `Number(value) || null`: 0 / NaN -> null.
            if n.is_nan() || n == 0.0 {
                SqlValue::Null
            } else {
                number_to_sql(n)
            }
        }
        "name" => {
            // null -> ''
            if v.is_null() {
                SqlValue::Text(String::new())
            } else {
                SqlValue::Text(js_string(v))
            }
        }
        // synonyms, bookmark, color, country, viewedAt, oldId
        _ => {
            if v.is_null() || is_empty_string(v) {
                SqlValue::Null
            } else {
                SqlValue::Text(js_string(v))
            }
        }
    }
}

/// `updateById`: set the present mutable fields (coerced) plus updatedAt unless
/// `silent`. Unknown keys are ignored (drizzle `.set`). Does nothing when there
/// is nothing to set.
pub fn update_by_id(
    conn: &Connection,
    id: i64,
    data: &Map<String, Value>,
    silent: bool,
) -> rusqlite::Result<()> {
    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for c in MUTABLE {
        if let Some(v) = data.get(*c) {
            sets.push(format!("{c} = ?"));
            params.push(coerce_tag_field(c, v));
        }
    }
    if !silent {
        sets.push("updatedAt = ?".into());
        params.push(SqlValue::Text(now_iso(conn)?));
    }
    if sets.is_empty() {
        return Ok(());
    }
    params.push(SqlValue::Integer(id));
    let sql = format!("UPDATE tags SET {} WHERE id = ?", sets.join(", "));
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}

/// `updateByIds(ids, data)`: the batch sibling of `update_by_id` —
/// `pickTagFields` (coerced) plus `updatedAt = nowIso()` ALWAYS (this overload
/// has no `silent` option), then `update(tags).set(payload).where(inArray(tags.id,
/// ids))`. No-op on an empty id list. The appended `updatedAt` means the set is
/// never empty.
pub fn update_by_ids(
    conn: &Connection,
    ids: &[i64],
    data: &Map<String, Value>,
) -> rusqlite::Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for c in MUTABLE {
        if let Some(v) = data.get(*c) {
            sets.push(format!("{c} = ?"));
            params.push(coerce_tag_field(c, v));
        }
    }
    sets.push("updatedAt = ?".into());
    params.push(SqlValue::Text(now_iso(conn)?));
    let ph = vec!["?"; ids.len()].join(", ");
    for id in ids {
        params.push(SqlValue::Integer(*id));
    }
    let sql = format!("UPDATE tags SET {} WHERE id IN ({ph})", sets.join(", "));
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}

// --- bulkCreate (create / duplicate) --------------------------------------

/// Natural binding of a JSON scalar, as better-sqlite3 binds a JS value: null ->
/// NULL, bool -> 0/1, number -> INTEGER/REAL, string -> TEXT. SQLite column
/// affinity still applies on INSERT, so a number bound into a TEXT column stores
/// text (and vice versa), matching the Node path.
fn natural_sql(v: &Value) -> SqlValue {
    match v {
        Value::Null => SqlValue::Null,
        Value::Bool(b) => SqlValue::Integer(if *b { 1 } else { 0 }),
        Value::Number(n) => number_to_sql(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => SqlValue::Text(s.clone()),
        _ => SqlValue::Null,
    }
}

/// `value ?? null`: absent / null -> NULL, else the natural binding.
fn opt_or_null(opt: Option<&Value>) -> SqlValue {
    match opt {
        None | Some(Value::Null) => SqlValue::Null,
        Some(v) => natural_sql(v),
    }
}

/// `value ?? default`: absent / null -> the integer default, else natural.
fn num_or(opt: Option<&Value>, default: i64) -> SqlValue {
    match opt {
        None | Some(Value::Null) => SqlValue::Integer(default),
        Some(v) => natural_sql(v),
    }
}

/// `bulkCreate(items)`: insert one row per item with the repo's per-field
/// defaults (`oldId: ==null?null:String`, `name ?? ''`, `synonyms ?? null`,
/// `rating ?? 0`, `favorite ?? false` -> drizzle truthiness, `bookmark/country/
/// color/viewedAt/metaId ?? null`, `views ?? 0`, `parentTagId: null`,
/// createdAt/updatedAt = nowIso()), returning the inserted full rows in insertion
/// order. Empty input -> `[]`.
pub fn bulk_create(conn: &Connection, items: &[Map<String, Value>]) -> rusqlite::Result<Value> {
    if items.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }
    let timestamp = now_iso(conn)?;
    let cols = "oldId, name, synonyms, rating, favorite, bookmark, country, color, \
                views, viewedAt, metaId, parentTagId, createdAt, updatedAt";
    let tuples: Vec<&str> = (0..items.len())
        .map(|_| "(?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
        .collect();
    let sql = format!(
        "INSERT INTO tags ({cols}) VALUES {} RETURNING {FULL_COLUMNS}",
        tuples.join(", ")
    );
    let mut params: Vec<SqlValue> = Vec::with_capacity(items.len() * 14);
    for item in items {
        // oldId: == null ? null : String(oldId)
        params.push(match item.get("oldId") {
            None | Some(Value::Null) => SqlValue::Null,
            Some(v) => SqlValue::Text(js_string(v)),
        });
        // name: ?? ''
        params.push(match item.get("name") {
            None | Some(Value::Null) => SqlValue::Text(String::new()),
            Some(v) => natural_sql(v),
        });
        params.push(opt_or_null(item.get("synonyms")));
        params.push(num_or(item.get("rating"), 0));
        // favorite ?? false, then drizzle boolean mode `value ? 1 : 0`.
        let fav = match item.get("favorite") {
            None | Some(Value::Null) => false,
            Some(v) => crate::validation::js_boolean(v),
        };
        params.push(SqlValue::Integer(if fav { 1 } else { 0 }));
        params.push(opt_or_null(item.get("bookmark")));
        params.push(opt_or_null(item.get("country")));
        params.push(opt_or_null(item.get("color")));
        params.push(num_or(item.get("views"), 0));
        params.push(opt_or_null(item.get("viewedAt")));
        params.push(opt_or_null(item.get("metaId")));
        params.push(SqlValue::Null); // parentTagId
        params.push(SqlValue::Text(timestamp.clone()));
        params.push(SqlValue::Text(timestamp.clone()));
    }
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), full_row_to_json)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Value::Array(rows))
}

// --- duplicate support ----------------------------------------------------

/// `normalizeTagLookupName(value)` = `String(value ?? '').trim().toLowerCase()`.
pub fn normalize_tag_lookup_name(value: &str) -> String {
    value.trim().to_lowercase()
}

/// `findTagIdByNormalizedName(sqlite, name)` (no exclude): first non-deleted tag
/// whose normalized name matches, else None.
pub fn find_tag_id_by_normalized_name(
    conn: &Connection,
    name: &str,
) -> rusqlite::Result<Option<i64>> {
    let key = normalize_tag_lookup_name(name);
    if key.is_empty() {
        return Ok(None);
    }
    conn.query_row(
        "SELECT id FROM tags \
         WHERE lower(trim(name)) = ?1 \
           AND (?2 IS NULL OR id != ?2) \
           AND (deletedAt IS NULL OR deletedAt = '') \
         LIMIT 1",
        rusqlite::params![key, SqlValue::Null],
        |r| r.get(0),
    )
    .optional()
}

fn has_table(conn: &Connection, name: &str) -> rusqlite::Result<bool> {
    let found: Option<String> = conn
        .query_row(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name = ?1 LIMIT 1",
            [name],
            |r| r.get(0),
        )
        .optional()?;
    Ok(found.is_some())
}

/// `findDefaultTagCategoryId(sqlite)`: configured setting (if valid & present),
/// else parser-enabled category, else a category named "tags", else the first
/// array category by id; None when there is no `meta` table or no array category.
pub fn find_default_tag_category_id(conn: &Connection) -> rusqlite::Result<Option<i64>> {
    if !has_table(conn, "meta")? {
        return Ok(None);
    }
    let mut stmt =
        conn.prepare("SELECT id, name, parser FROM meta WHERE type = 'array' ORDER BY id ASC")?;
    let rows: Vec<(i64, Option<String>, Option<i64>)> = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<i64>>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    if rows.is_empty() {
        return Ok(None);
    }
    if has_table(conn, "settings")? {
        // Number(configured?.value): no row -> NaN; value NULL -> 0; else Number(string).
        let configured: Option<Option<String>> = conn
            .query_row(
                "SELECT value FROM settings WHERE option = ?1 LIMIT 1",
                ["defaultTagCategoryId"],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?;
        let configured_id: f64 = match configured {
            None => f64::NAN,
            Some(None) => 0.0,
            Some(Some(s)) => crate::validation::js_string_to_number(&s).unwrap_or(f64::NAN),
        };
        if configured_id.is_finite() && configured_id > 0.0 {
            if let Some((id, _, _)) = rows.iter().find(|(id, _, _)| (*id as f64) == configured_id) {
                return Ok(Some(*id));
            }
        }
    }
    // findHeuristicDefaultTagCategoryId: Boolean(parser), then name === 'tags', then first.
    if let Some((id, _, _)) = rows
        .iter()
        .find(|(_, _, parser)| matches!(parser, Some(n) if *n != 0))
    {
        return Ok(Some(*id));
    }
    if let Some((id, _, _)) = rows.iter().find(|(_, name, _)| {
        name.as_deref().map(|s| s.trim().to_lowercase()).as_deref() == Some("tags")
    }) {
        return Ok(Some(*id));
    }
    Ok(Some(rows[0].0))
}

/// `allocateCopyName(base, isTaken, fallback)`: "X (copy)", "X (copy 2)", … until
/// an unused normalized name is found.
fn allocate_copy_name(conn: &Connection, base: &str, fallback: &str) -> rusqlite::Result<String> {
    let t = base.trim();
    let trimmed = if t.is_empty() { fallback } else { t };
    let first = format!("{trimmed} (copy)");
    if find_tag_id_by_normalized_name(conn, &first)?.is_none() {
        return Ok(first);
    }
    for n in 2..10000 {
        let candidate = format!("{trimmed} (copy {n})");
        if find_tag_id_by_normalized_name(conn, &candidate)?.is_none() {
            return Ok(candidate);
        }
    }
    // Unreachable in practice: fall back to a millisecond timestamp suffix.
    let ms: i64 =
        conn.query_row("SELECT CAST(strftime('%s','now') AS INTEGER) * 1000", [], |r| r.get(0))?;
    Ok(format!("{trimmed} (copy {ms})"))
}

/// Outcome of `duplicateTag`: an `HttpError`-shaped rejection (status + message,
/// no body code) or a propagated database error (-> 500 fallback).
pub enum DupErr {
    Http { status: u16, message: String },
    Db(rusqlite::Error),
}

impl From<rusqlite::Error> for DupErr {
    fn from(e: rusqlite::Error) -> Self {
        DupErr::Db(e)
    }
}

fn dup(status: u16, message: &str) -> DupErr {
    DupErr::Http {
        status,
        message: message.to_string(),
    }
}

/// `duplicateTag(db, { id, name })`: clone a tag (new copy-name, same category and
/// scalar fields, views reset), then copy its `valuesInTags` rows and remapped
/// `tagsInTags` links onto the clone, then (when `db_path` — Node's `db.path`,
/// the library dir — is known) copies the source's images in `meta/<metaId>/`
/// via `copyTagImages`. Returns `{ tag, copied }`.
pub fn duplicate_tag(
    conn: &Connection,
    id: f64,
    name: Option<&Value>,
    db_path: Option<&std::path::Path>,
) -> Result<Value, DupErr> {
    let source_id = id;
    if !source_id.is_finite() || source_id <= 0.0 {
        return Err(dup(400, "Tag id is required"));
    }
    // findById(sourceId): bind the raw number so a non-integral id matches no row.
    let sql = format!("SELECT {FULL_COLUMNS} FROM tags WHERE id = ?1");
    let source: Option<Value> = conn
        .query_row(&sql, [number_to_sql(source_id)], full_row_to_json)
        .optional()?;
    let source = match source {
        Some(s) => s,
        None => return Err(dup(404, "Tag not found")),
    };
    let meta_f = js_number(&source.get("metaId").cloned().unwrap_or(Value::Null));
    if !meta_f.is_finite() || meta_f <= 0.0 {
        return Err(dup(400, "Tag category is required"));
    }
    let meta_id = meta_f as i64;

    // requestedName = typeof input.name === 'string' ? input.name.trim() : ''
    let requested = match name {
        Some(Value::String(s)) => s.trim().to_string(),
        _ => String::new(),
    };
    let chosen = if !requested.is_empty() {
        if find_tag_id_by_normalized_name(conn, &requested)?.is_some() {
            allocate_copy_name(conn, &requested, "Untitled")?
        } else {
            requested
        }
    } else {
        let base = source.get("name").and_then(Value::as_str).unwrap_or("");
        allocate_copy_name(conn, base, "Tag")?
    };

    // bulkCreate([{ name, metaId, synonyms, rating, favorite, bookmark, country,
    // color, views: 0, parentTagId: null }])
    let mut item: Map<String, Value> = Map::new();
    item.insert("name".into(), Value::String(chosen));
    item.insert("metaId".into(), Value::from(meta_id));
    item.insert(
        "synonyms".into(),
        source.get("synonyms").cloned().unwrap_or(Value::Null),
    );
    item.insert(
        "rating".into(),
        source.get("rating").cloned().unwrap_or(Value::Null),
    );
    item.insert(
        "favorite".into(),
        source.get("favorite").cloned().unwrap_or(Value::Null),
    );
    item.insert(
        "bookmark".into(),
        source.get("bookmark").cloned().unwrap_or(Value::Null),
    );
    item.insert(
        "country".into(),
        source.get("country").cloned().unwrap_or(Value::Null),
    );
    item.insert(
        "color".into(),
        source.get("color").cloned().unwrap_or(Value::Null),
    );
    item.insert("views".into(), Value::from(0));
    item.insert("parentTagId".into(), Value::Null);

    let created_arr = bulk_create(conn, std::slice::from_ref(&item))?;
    let created = match created_arr
        .as_array()
        .and_then(|a| a.first())
        .cloned()
        .filter(|c| !c.is_null())
    {
        Some(c) => c,
        None => return Err(dup(500, "Failed to create duplicated tag")),
    };
    let created_id = created.get("id").and_then(Value::as_i64).unwrap_or(0);

    // copy valuesInTags rows (eq tagId, sourceId)
    let value_rows: Vec<(i64, Option<String>)> = {
        let mut vstmt = conn.prepare("SELECT metaId, value FROM valuesInTags WHERE tagId = ?1")?;
        let rows = vstmt
            .query_map([number_to_sql(source_id)], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        rows
    };
    let values_len = value_rows.len();
    if values_len > 0 {
        let items: Vec<(i64, i64, Option<Value>)> = value_rows
            .iter()
            .map(|(m, v)| (created_id, *m, v.clone().map(Value::String)))
            .collect();
        crate::repositories::values_in_tags::bulk_create(conn, &items)?;
    }

    // copy tagsInTags links (or parentTagId==source, tagId==source), remapped.
    let link_rows: Vec<(i64, i64, i64)> = {
        let mut lstmt = conn.prepare(
            "SELECT parentTagId, tagId, metaId FROM tagsInTags \
             WHERE parentTagId = ?1 OR tagId = ?1",
        )?;
        let rows = lstmt
            .query_map([number_to_sql(source_id)], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        rows
    };
    let mut remapped: Vec<(i64, i64, i64)> = Vec::new();
    for (p, t, m) in &link_rows {
        let np = if (*p as f64) == source_id { created_id } else { *p };
        let nt = if (*t as f64) == source_id { created_id } else { *t };
        if np == nt {
            continue;
        }
        remapped.push((np, nt, *m));
    }
    let nested_len = remapped.len();
    if nested_len > 0 {
        crate::repositories::tags_in_tags::bulk_create(conn, &remapped)?;
    }

    // images: `db.path ? copyTagImages(db.path, metaId, sourceId, created.id) : 0`.
    let images = match db_path {
        Some(dir) => crate::services::local_asset_cleanup::copy_tag_images(
            dir,
            meta_id,
            source_id as i64,
            created_id,
        ),
        None => 0,
    };
    // photos: `db.path ? copyTagPhotos(db, sourceId, created.id) : 0`.
    let photos = match db_path.and_then(|d| d.to_str()) {
        Some(dir) => crate::services::tag_photos::copy_tag_photos(conn, dir, source_id as i64, created_id)?,
        None => 0,
    };

    Ok(json!({
        "tag": created,
        "copied": {
            "values": values_len,
            "nestedLinks": nested_len,
            "images": images,
            "photos": photos,
        }
    }))
}
