//! `mediaTypes` table repository — a faithful port of
//! `api/db/repositories/mediaTypes.ts` (the drizzle repository the Node backend
//! uses). Each function takes an already-open read/write `Connection`.
//!
//! JSON shape parity: rows are emitted as an object whose keys are in the exact
//! schema/column order drizzle returns (id, name, icon, extensions, order,
//! hidden, custom, type, createdAt, updatedAt), with the two boolean-mode
//! columns (`hidden`, `custom`) mapped to JSON booleans (1 -> true, other
//! present values -> false, NULL -> null),
//! integers as JSON numbers, text/NULL as string/null — matching what
//! `JSON.stringify(row)` produces on the Node side.

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::timestamps::now_iso;

/// Columns in schema order. Used verbatim in SELECT / INSERT ... RETURNING so
/// the row object key order matches drizzle's.
const RETURNING: &str =
    "id, name, icon, extensions, \"order\", hidden, custom, type, createdAt, updatedAt";

/// Build a JSON object from a row whose columns are, in order, the ten columns
/// of `RETURNING`.
fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    obj.insert("id".into(), int_or_null(row, 0)?);
    obj.insert("name".into(), text_or_null(row, 1)?);
    obj.insert("icon".into(), text_or_null(row, 2)?);
    obj.insert("extensions".into(), text_or_null(row, 3)?);
    obj.insert("order".into(), int_or_null(row, 4)?);
    obj.insert("hidden".into(), bool_of(row, 5)?);
    obj.insert("custom".into(), bool_of(row, 6)?);
    obj.insert("type".into(), text_or_null(row, 7)?);
    obj.insert("createdAt".into(), text_or_null(row, 8)?);
    obj.insert("updatedAt".into(), text_or_null(row, 9)?);
    Ok(Value::Object(obj))
}

fn text_or_null(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Value> {
    Ok(match row.get::<_, Option<String>>(idx)? {
        Some(s) => Value::String(s),
        None => Value::Null,
    })
}

fn int_or_null(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Value> {
    // `id` and `order` are stored as integers; `order` may also be NULL.
    Ok(match row.get::<_, Option<i64>>(idx)? {
        Some(n) => Value::from(n),
        None => Value::Null,
    })
}

/// drizzle boolean mode: NULL passes through as null; a present value maps via
/// `Number(value) === 1` (1 -> true, anything else -> false). These columns are
/// nullable in the schema, so NULL can occur.
fn bool_of(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Value> {
    Ok(match row.get::<_, Option<i64>>(idx)? {
        Some(n) => Value::Bool(n == 1),
        None => Value::Null,
    })
}

/// Read a key from the normalized controller payload the way the Node repo does
/// (`data.<key> ?? null`): an absent key and an explicit `null` both become
/// SQL NULL; a string becomes TEXT.
fn text_field(map: &Map<String, Value>, key: &str) -> SqlValue {
    match map.get(key) {
        Some(Value::String(s)) => SqlValue::Text(s.clone()),
        _ => SqlValue::Null,
    }
}

/// `data.order ?? null`: absent/null -> NULL; a JSON number is stored as an
/// INTEGER when it is integral (matching better-sqlite3, which binds integral
/// JS numbers as INTEGER) and as REAL otherwise.
fn number_field(map: &Map<String, Value>, key: &str) -> SqlValue {
    match map.get(key) {
        Some(Value::Number(n)) => number_to_sql(n),
        _ => SqlValue::Null,
    }
}

fn number_to_sql(n: &serde_json::Number) -> SqlValue {
    if let Some(i) = n.as_i64() {
        SqlValue::Integer(i)
    } else if let Some(f) = n.as_f64() {
        // Integral float (e.g. 10.0) -> INTEGER, like better-sqlite3.
        if f.fract() == 0.0 && f.is_finite() && f.abs() < 9.007_199_254_740_992e15 {
            SqlValue::Integer(f as i64)
        } else {
            SqlValue::Real(f)
        }
    } else {
        SqlValue::Null
    }
}

/// `data.hidden ?? false` / `data.custom ?? true`: in the normalized payload
/// these are either absent or a JSON boolean. Stored as 0/1.
fn bool_field(map: &Map<String, Value>, key: &str, default: bool) -> SqlValue {
    let b = match map.get(key) {
        Some(Value::Bool(b)) => *b,
        _ => default,
    };
    SqlValue::Integer(if b { 1 } else { 0 })
}

/// `create`: insert with the repo's defaults and return the new row.
pub fn create(conn: &Connection, data: &Map<String, Value>) -> rusqlite::Result<Value> {
    let ts = now_iso(conn)?;
    let sql = format!(
        "INSERT INTO mediaTypes \
         (name, icon, extensions, \"order\", hidden, custom, type, createdAt, updatedAt) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) RETURNING {RETURNING}"
    );
    let params = rusqlite::params![
        text_field(data, "name"),
        text_field(data, "icon"),
        text_field(data, "extensions"),
        number_field(data, "order"),
        bool_field(data, "hidden", false),
        bool_field(data, "custom", true),
        text_field(data, "type"),
        ts,
        ts,
    ];
    let mut stmt = conn.prepare(&sql)?;
    stmt.query_row(params, row_to_json)
}

/// `findAll`: every row, in rowid order (drizzle's default `select().all()`).
pub fn find_all(conn: &Connection) -> rusqlite::Result<Value> {
    let sql = format!("SELECT {RETURNING} FROM mediaTypes");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], row_to_json)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(Value::Array(out))
}

/// `findById`: one row or `null`.
pub fn find_by_id(conn: &Connection, id: i64) -> rusqlite::Result<Value> {
    let sql = format!("SELECT {RETURNING} FROM mediaTypes WHERE id = ?1");
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([id], row_to_json) {
        Ok(v) => Ok(v),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(Value::Null),
        Err(e) => Err(e),
    }
}

/// `findByType(type)` (api/db/repositories/mediaTypes.ts): the first row whose
/// `type` matches, or `null`. drizzle `.where(eq(type, ?)).get()`.
pub fn find_by_type(conn: &Connection, type_name: &str) -> rusqlite::Result<Value> {
    let sql = format!("SELECT {RETURNING} FROM mediaTypes WHERE type = ?1 LIMIT 1");
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([type_name], row_to_json) {
        Ok(v) => Ok(v),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(Value::Null),
        Err(e) => Err(e),
    }
}

/// `updateById`: set exactly the columns present in the normalized payload,
/// plus `updatedAt`. Unknown/passthrough keys that are not columns are ignored,
/// matching drizzle's `.set({...data})`.
pub fn update_by_id(conn: &Connection, id: i64, data: &Map<String, Value>) -> rusqlite::Result<()> {
    let mut sets: Vec<String> = Vec::new();
    let mut vals: Vec<SqlValue> = Vec::new();

    // Column order here only affects the SET clause order, which has no effect
    // on the stored result; we follow schema order for readability.
    if data.contains_key("name") {
        sets.push("name = ?".into());
        vals.push(text_field(data, "name"));
    }
    if data.contains_key("icon") {
        sets.push("icon = ?".into());
        vals.push(text_field(data, "icon"));
    }
    if data.contains_key("extensions") {
        sets.push("extensions = ?".into());
        vals.push(text_field(data, "extensions"));
    }
    if data.contains_key("order") {
        sets.push("\"order\" = ?".into());
        vals.push(number_field(data, "order"));
    }
    if data.contains_key("hidden") {
        sets.push("hidden = ?".into());
        vals.push(bool_field(data, "hidden", false));
    }
    if data.contains_key("custom") {
        sets.push("custom = ?".into());
        vals.push(bool_field(data, "custom", true));
    }
    if data.contains_key("type") {
        sets.push("type = ?".into());
        vals.push(text_field(data, "type"));
    }

    sets.push("updatedAt = ?".into());
    vals.push(SqlValue::Text(now_iso(conn)?));

    vals.push(SqlValue::Integer(id)); // WHERE id = ?

    let sql = format!(
        "UPDATE mediaTypes SET {} WHERE id = ?",
        sets.join(", ")
    );
    let params = rusqlite::params_from_iter(vals.iter());
    conn.execute(&sql, params)?;
    Ok(())
}

/// `deleteById`: delete the media-type's watched-folder links then the row, in
/// one transaction (mirrors the drizzle `db.transaction`).
pub fn delete_by_id(conn: &mut Connection, id: i64) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    tx.execute(
        "DELETE FROM mediaTypesInWatchedFolders WHERE mediaTypeId = ?1",
        [id],
    )?;
    tx.execute("DELETE FROM mediaTypes WHERE id = ?1", [id])?;
    tx.commit()
}

/// Fetch mediaTypes rows by id, as an id -> JSON map (for embedding). Mirrors
/// drizzle `select().from(mediaTypes).where(inArray(mediaTypes.id, ids))`.
pub fn fetch_by_ids(
    conn: &Connection,
    ids: &[i64],
) -> rusqlite::Result<std::collections::HashMap<i64, Value>> {
    let mut map = std::collections::HashMap::new();
    if ids.is_empty() {
        return Ok(map);
    }
    let placeholders: Vec<String> = (1..=ids.len()).map(|i| format!("?{i}")).collect();
    let sql = format!(
        "SELECT {RETURNING} FROM mediaTypes WHERE id IN ({})",
        placeholders.join(", ")
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(ids.iter()), |row| {
        let id: i64 = row.get(0)?;
        Ok((id, row_to_json(row)?))
    })?;
    for r in rows {
        let (id, json) = r?;
        map.insert(id, json);
    }
    Ok(map)
}
