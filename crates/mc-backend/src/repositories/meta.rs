//! `meta` table — reusable row serialization, ported from the drizzle `meta`
//! schema (`api/db/schema/meta.ts`). Several controllers embed a full meta row
//! (PinnedMeta, MetaInMediaType, Meta); this module centralizes reading one in
//! the exact column order and JSON types drizzle produces so those embeds are
//! byte-identical. Boolean-mode columns serialize as JSON booleans (1 -> true,
//! other present values -> false, NULL -> null), the REAL `imageAspectRatio`
//! prints as an integer when integral, and text/NULL as string/null.

use std::collections::HashMap;

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{Map, Value};

#[derive(Clone, Copy)]
pub enum Kind {
    Int,
    Bool,
    Real,
    Text,
}
use Kind::*;

/// (column, kind) in schema order.
pub const COLUMNS: &[(&str, Kind)] = &[
    ("id", Int),
    ("type", Text),
    ("name", Text),
    ("icon", Text),
    ("hint", Text),
    ("order", Int),
    ("views", Int),
    ("oldId", Text),
    ("parentMetaId", Int),
    ("synonyms", Bool),
    ("hidden", Bool),
    ("nested", Bool),
    ("marks", Bool),
    ("bookmark", Bool),
    ("parser", Bool),
    ("pathRegex", Text),
    ("pathRegexReplace", Text),
    ("pathRegexCreateTags", Bool),
    ("pathRegexEnabled", Bool),
    ("country", Bool),
    ("career", Bool),
    ("scraper", Bool),
    ("rating", Bool),
    ("favorite", Bool),
    ("chipVariant", Text),
    ("chipLabel", Bool),
    ("color", Bool),
    ("autoColorFromImage", Bool),
    ("imageAspectRatio", Real),
    ("tagPageDesign", Text),
    ("measurementUnit", Text),
    ("isLink", Bool),
    ("ratingIcon", Text),
    ("ratingIconEmpty", Text),
    ("ratingIconHalf", Text),
    ("ratingMax", Int),
    ("ratingColor", Text),
    ("ratingHalf", Bool),
    ("sortBy", Text),
    ("sortDir", Text),
    ("createdAt", Text),
    ("updatedAt", Text),
];

/// Comma-separated, quoted column list in schema order (for SELECT).
pub fn select_list() -> String {
    COLUMNS
        .iter()
        .map(|(n, _)| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Serialize a row whose columns are exactly `COLUMNS` (in order) to JSON.
pub fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    for (idx, (name, kind)) in COLUMNS.iter().enumerate() {
        let v = match kind {
            Int => super::sqlval::raw_value(row, idx)?,
            // drizzle boolean mode: NULL passes through as null; a present value
            // maps via Number(value) === 1 (1 -> true, anything else -> false).
            Bool => super::sqlval::raw_bool(row, idx)?,
            Real => super::sqlval::raw_value(row, idx)?,
            Text => super::sqlval::raw_value(row, idx)?,
        };
        obj.insert((*name).to_string(), v);
    }
    Ok(Value::Object(obj))
}

/// Fetch the meta rows whose id is in `ids`, returned as an id -> JSON map (for
/// embedding). Mirrors drizzle `select().from(meta).where(inArray(meta.id,...))`.
pub fn fetch_by_ids(conn: &Connection, ids: &[i64]) -> rusqlite::Result<HashMap<i64, Value>> {
    let mut map = HashMap::new();
    if ids.is_empty() {
        return Ok(map);
    }
    let placeholders: Vec<String> = (1..=ids.len()).map(|i| format!("?{i}")).collect();
    let sql = format!(
        "SELECT {} FROM meta WHERE id IN ({})",
        select_list(),
        placeholders.join(", ")
    );
    let mut stmt = conn.prepare(&sql)?;
    let params = rusqlite::params_from_iter(ids.iter());
    let rows = stmt.query_map(params, |row| {
        let id: i64 = row.get(0)?;
        let json = row_to_json(row)?;
        Ok((id, json))
    })?;
    for r in rows {
        let (id, json) = r?;
        map.insert(id, json);
    }
    Ok(map)
}

/// Fetch one meta row by id (full JSON) or None.
pub fn find_by_id(conn: &Connection, id: i64) -> rusqlite::Result<Option<Value>> {
    let sql = format!("SELECT {} FROM meta WHERE id = ?1", select_list());
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([id], row_to_json) {
        Ok(v) => Ok(Some(v)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e),
    }
}

/// `findArrayIds`: the ids of every tag-category meta (`type = 'array'`), in
/// rowid order (drizzle `select({id}).from(meta).where(eq(type,'array')).all()`;
/// no explicit ORDER BY). Used by LibraryReset to enumerate the meta/<id> image
/// folders to remove.
pub fn find_array_ids(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare("SELECT id FROM meta WHERE type = 'array'")?;
    let ids: Vec<i64> = stmt
        .query_map([], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

/// `findAll`: every meta row (full JSON), in rowid order (drizzle
/// `select().from(meta).all()`).
/// `findOldIdMappings()`: `{id, oldId, type}` for every meta row (no filter).
pub fn find_old_id_mappings(
    conn: &Connection,
) -> rusqlite::Result<Vec<(i64, Option<String>, Option<String>)>> {
    let mut stmt = conn.prepare("SELECT \"id\", \"oldId\", \"type\" FROM meta")?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            super::sqlval::opt_string(row, 1)?,
            super::sqlval::opt_string(row, 2)?,
        ))
    })?;
    rows.collect()
}

pub fn find_all(conn: &Connection) -> rusqlite::Result<Value> {
    let sql = format!("SELECT {} FROM meta", select_list());
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map([], row_to_json)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Value::Array(rows))
}

/// `findLatest(limit)`: rows ordered by createdAt DESC, capped at `limit`
/// (drizzle `orderBy(desc(meta.createdAt)).limit(limit)`).
pub fn find_latest(conn: &Connection, limit: i64) -> rusqlite::Result<Value> {
    let sql = format!(
        "SELECT {} FROM meta ORDER BY createdAt DESC LIMIT ?1",
        select_list()
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map([limit], row_to_json)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Value::Array(rows))
}

/// `metaHasChildCategories`: any meta whose parentMetaId equals this id.
pub fn has_child_categories(conn: &Connection, meta_id: i64) -> rusqlite::Result<bool> {
    let found: Option<i64> = conn
        .query_row(
            "SELECT id FROM meta WHERE parentMetaId = ?1 LIMIT 1",
            [meta_id],
            |r| r.get(0),
        )
        .ok();
    Ok(found.is_some())
}

/// Enable path parsing for a meta: `updateById(id, {parser: true})`, which also
/// bumps updatedAt (drizzle `.set({...data, updatedAt: nowIso()})`).
pub fn set_parser_true(conn: &Connection, meta_id: i64) -> rusqlite::Result<()> {
    let ts = crate::timestamps::now_iso(conn)?;
    conn.execute(
        "UPDATE meta SET parser = 1, updatedAt = ?1 WHERE id = ?2",
        rusqlite::params![ts, meta_id],
    )?;
    Ok(())
}

// --- writes (create / update / delete) ------------------------------------

/// JS truthiness for drizzle boolean-mode encoding of unvalidated values:
/// false/0/""/null/NaN are falsy; everything else (non-empty strings,
/// arrays/objects) is truthy.
fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `String(value)` for the `oldId` coercion (`value != null ? String(value)`).
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        other => other.to_string(),
    }
}

/// Generic better-sqlite3-style bind for a non-boolean meta column: null -> NULL,
/// bool -> 0/1, integral number -> INTEGER, other number -> REAL, string -> TEXT,
/// array/object -> NULL (defensive; Node would throw).
fn generic_sql(v: &Value) -> SqlValue {
    match v {
        Value::Null => SqlValue::Null,
        Value::Bool(b) => SqlValue::Integer(if *b { 1 } else { 0 }),
        Value::String(s) => SqlValue::Text(s.clone()),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                SqlValue::Integer(i)
            } else if let Some(f) = n.as_f64() {
                if f.fract() == 0.0 && f.is_finite() && f.abs() < 9.007_199_254_740_992e15 {
                    SqlValue::Integer(f as i64)
                } else {
                    SqlValue::Real(f)
                }
            } else {
                SqlValue::Null
            }
        }
        _ => SqlValue::Null,
    }
}

/// Encode a write value for a `meta` column. Boolean-mode columns follow
/// drizzle's customType (NULL short-circuits to SQL NULL; otherwise
/// `value ? 1 : 0` via JS truthiness); other columns bind generically.
fn encode_write(kind: Kind, v: &Value) -> SqlValue {
    match kind {
        Bool => match v {
            Value::Null => SqlValue::Null,
            _ => SqlValue::Integer(if js_truthy(v) { 1 } else { 0 }),
        },
        _ => generic_sql(v),
    }
}

/// `pickMetaFields`: a meta column is writable iff it is in `META_COLUMNS`, i.e.
/// every column except `id`, `createdAt`, `updatedAt`.
fn is_write_column(name: &str) -> bool {
    name != "id" && name != "createdAt" && name != "updatedAt"
}

/// drizzle `meta` schema static column defaults (`api/db/schema/meta.ts`). On an
/// INSERT, drizzle inlines these values for any defaulted column absent from the
/// `.values({...})` object — it does NOT rely on the SQL table's own DEFAULT,
/// which can (and for `parser` does) drift from the drizzle schema. So `create`
/// must inject these to stay byte-for-byte with the Node repo. Returns None for
/// columns with no drizzle default (`type`/`name`/`icon`/`hint`/`order`/`oldId`/
/// `parentMetaId`/`pathRegex`/`measurementUnit`), which drizzle leaves to SQL.
fn drizzle_default(name: &str) -> Option<SqlValue> {
    let b = |v: bool| SqlValue::Integer(if v { 1 } else { 0 });
    let i = SqlValue::Integer;
    let t = |s: &str| SqlValue::Text(s.to_string());
    Some(match name {
        "views" => i(0),
        "synonyms" => b(false),
        "hidden" => b(false),
        "nested" => b(false),
        "marks" => b(false),
        "bookmark" => b(false),
        "parser" => b(true),
        "pathRegexReplace" => t("$1"),
        "pathRegexCreateTags" => b(true),
        "pathRegexEnabled" => b(false),
        "country" => b(false),
        "career" => b(false),
        "scraper" => b(false),
        "rating" => b(false),
        "favorite" => b(true),
        "chipVariant" => t("flat"),
        "chipLabel" => b(false),
        "color" => b(false),
        "autoColorFromImage" => b(false),
        "imageAspectRatio" => i(1),
        "tagPageDesign" => t("profile"),
        "isLink" => b(false),
        "ratingIcon" => t("star"),
        "ratingIconEmpty" => t("star-outline"),
        "ratingIconHalf" => t("star-half-full"),
        "ratingMax" => i(5),
        "ratingColor" => t("#ffab00"),
        "ratingHalf" => b(false),
        "sortBy" => t("createdAt"),
        "sortDir" => t("asc"),
        _ => return None,
    })
}

/// `rest.createdAt ?? timestamp` / `rest.updatedAt ?? timestamp`: a present,
/// non-null value binds generically; null/absent falls back to the timestamp.
fn timestamp_or(v: Option<&Value>, ts: &str) -> SqlValue {
    match v {
        None | Some(Value::Null) => SqlValue::Text(ts.to_string()),
        Some(other) => generic_sql(other),
    }
}

/// `nestedPageSetting = pageSetting ?? (Array.isArray(pageSettings) ?
/// pageSettings[0] : null)`, then only used `if (… && typeof === 'object')`.
/// Returns the object to insert, or None (arrays are treated as non-objects
/// here; array-shaped nested settings are a documented deferral).
fn nested_page_setting(body: &Map<String, Value>) -> Option<&Map<String, Value>> {
    match body.get("pageSetting") {
        Some(Value::Null) | None => match body.get("pageSettings") {
            Some(Value::Array(arr)) => match arr.first() {
                Some(Value::Object(m)) => Some(m),
                _ => None,
            },
            _ => None,
        },
        Some(Value::Object(m)) => Some(m),
        Some(_) => None, // present, non-null, non-object: guard fails -> no insert
    }
}

/// `create(body)`: insert the picked meta fields (plus createdAt/updatedAt),
/// returning the new row; then insert the nested `metaSetting` and
/// `pageSetting` rows when present (both faithful to the Node repo).
pub fn create(conn: &Connection, body: &Map<String, Value>) -> rusqlite::Result<Value> {
    let ts = crate::timestamps::now_iso(conn)?;

    let mut cols: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for (name, kind) in COLUMNS.iter() {
        if !is_write_column(name) {
            continue;
        }
        if let Some(v) = body.get(*name) {
            cols.push(format!("\"{name}\""));
            if *name == "oldId" && !v.is_null() {
                params.push(SqlValue::Text(js_string(v)));
            } else {
                params.push(encode_write(*kind, v));
            }
        } else if let Some(def) = drizzle_default(name) {
            // drizzle inlines its static default for an omitted defaulted column.
            cols.push(format!("\"{name}\""));
            params.push(def);
        }
    }
    cols.push("\"createdAt\"".into());
    params.push(timestamp_or(body.get("createdAt"), &ts));
    cols.push("\"updatedAt\"".into());
    params.push(timestamp_or(body.get("updatedAt"), &ts));

    let placeholders: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
    let sql = format!(
        "INSERT INTO meta ({}) VALUES ({}) RETURNING {}",
        cols.join(", "),
        placeholders.join(", "),
        select_list()
    );
    let row = {
        let mut stmt = conn.prepare(&sql)?;
        stmt.query_row(rusqlite::params_from_iter(params.iter()), row_to_json)?
    };
    let row_id = row.get("id").and_then(Value::as_i64).unwrap_or(0);

    if let Some(Value::Object(ms)) = body.get("metaSetting") {
        crate::repositories::meta_settings::insert_from_meta_create(conn, row_id, ms)?;
    }
    if let Some(ps) = nested_page_setting(body) {
        crate::repositories::page_settings::insert_from_meta_create(conn, row_id, ps)?;
    }
    Ok(row)
}

/// `updateById(id, body)`: set the picked meta fields plus `updatedAt = nowIso()`
/// on the matching row (drizzle `.set({ ...pickMetaFields(body), updatedAt })`).
pub fn update_by_id(conn: &Connection, id: i64, body: &Map<String, Value>) -> rusqlite::Result<()> {
    let ts = crate::timestamps::now_iso(conn)?;
    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for (name, kind) in COLUMNS.iter() {
        if !is_write_column(name) {
            continue;
        }
        if let Some(v) = body.get(*name) {
            sets.push(format!("\"{name}\" = ?"));
            if *name == "oldId" && !v.is_null() {
                params.push(SqlValue::Text(js_string(v)));
            } else {
                params.push(encode_write(*kind, v));
            }
        }
    }
    sets.push("\"updatedAt\" = ?".into());
    params.push(SqlValue::Text(ts));
    params.push(SqlValue::Integer(id));
    let sql = format!("UPDATE meta SET {} WHERE id = ?", sets.join(", "));
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}

/// `deleteById(id)`: `delete(meta).where(eq(meta.id, id))`.
pub fn delete_by_id(conn: &Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM meta WHERE id = ?1", [id])?;
    Ok(())
}

/// `ensureArrayMetaResources(metaId)`: ensure an array meta has its unnamed
/// `savedFilter`. If one exists, return `(filterId, created=false)`; otherwise
/// create it, point the meta's `pageSettings` rows at it, and return
/// `(filterId, created=true)`.
pub fn ensure_array_meta_resources(
    conn: &Connection,
    meta_id: i64,
) -> rusqlite::Result<(i64, bool)> {
    let existing: Option<i64> = match conn.query_row(
        "SELECT id FROM savedFilters WHERE metaId = ?1 AND name IS NULL LIMIT 1",
        [meta_id],
        |r| r.get(0),
    ) {
        Ok(v) => Some(v),
        Err(rusqlite::Error::QueryReturnedNoRows) => None,
        Err(e) => return Err(e),
    };
    if let Some(id) = existing {
        return Ok((id, false));
    }

    let ts = crate::timestamps::now_iso(conn)?;
    let filter_id: i64 = conn.query_row(
        "INSERT INTO savedFilters (name, metaId, createdAt, updatedAt) \
         VALUES (NULL, ?1, ?2, ?2) RETURNING id",
        rusqlite::params![meta_id, ts],
        |r| r.get(0),
    )?;
    conn.execute(
        "UPDATE pageSettings SET filterId = ?1 WHERE metaId = ?2",
        rusqlite::params![filter_id, meta_id],
    )?;
    Ok((filter_id, true))
}

/// Fetch the mini projection `{ id, name, icon }` (object order) for the given
/// meta ids, as an id -> JSON map (used when embedding a tag's meta).
pub fn fetch_mini_by_ids(conn: &Connection, ids: &[i64]) -> rusqlite::Result<HashMap<i64, Value>> {
    let mut map = HashMap::new();
    if ids.is_empty() {
        return Ok(map);
    }
    let ph = vec!["?"; ids.len()].join(", ");
    let sql = format!("SELECT id, name, icon FROM meta WHERE id IN ({ph})");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(ids.iter()), |row| {
        let id: i64 = row.get(0)?;
        let mut obj = Map::new();
        obj.insert("id".into(), Value::from(id));
        obj.insert(
            "name".into(),
            super::sqlval::raw_value(row, 1)?,
        );
        obj.insert(
            "icon".into(),
            super::sqlval::raw_value(row, 2)?,
        );
        Ok((id, Value::Object(obj)))
    })?;
    for r in rows {
        let (id, json) = r?;
        map.insert(id, json);
    }
    Ok(map)
}
