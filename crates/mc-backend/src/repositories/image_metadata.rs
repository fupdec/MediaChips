//! `imageMetadata` table repository — a faithful port of
//! `api/db/repositories/imageMetadata.ts`.
//!
//! Keyed by mediaId, no timestamps. Columns in schema order: mediaId, width,
//! height, orientation. `width`/`height` default 0, `orientation` defaults 1.
//! `upsert` mirrors drizzle `insert(...).values(data).onConflictDoUpdate({
//! target: mediaId, set: data })`.

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{Map, Value};

const COLUMNS: &[&str] = &["mediaId", "width", "height", "orientation"];

fn select_list() -> String {
    COLUMNS
        .iter()
        .map(|n| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    for (idx, name) in COLUMNS.iter().enumerate() {
        let v = match row.get::<_, Option<i64>>(idx)? {
            Some(n) => Value::from(n),
            None => Value::Null,
        };
        obj.insert((*name).to_string(), v);
    }
    Ok(Value::Object(obj))
}

fn to_sql(v: &Value) -> SqlValue {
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

/// `findByMediaId(mediaId)`: the row or `null`.
pub fn find_by_media_id(conn: &Connection, media_id: i64) -> rusqlite::Result<Value> {
    let sql = format!(
        "SELECT {} FROM imageMetadata WHERE mediaId = ?1",
        select_list()
    );
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([media_id], row_to_json) {
        Ok(v) => Ok(v),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(Value::Null),
        Err(e) => Err(e),
    }
}

/// `upsert(data)` (api/db/repositories/imageMetadata.ts): drizzle
/// `insert(imageMetadata).values(data).onConflictDoUpdate({ target: mediaId,
/// set: data })`. Insert the schema columns present in `data`, and on a mediaId
/// conflict overwrite every present column except the key with the inserted
/// (`excluded`) value — identical resulting state to `set: data`.
pub fn upsert(conn: &Connection, data: &Map<String, Value>) -> rusqlite::Result<()> {
    let present: Vec<(&str, SqlValue)> = COLUMNS
        .iter()
        .filter_map(|c| data.get(*c).map(|v| (*c, to_sql(v))))
        .collect();
    if present.is_empty() {
        return Ok(());
    }
    let cols: Vec<String> = present.iter().map(|(c, _)| format!("\"{c}\"")).collect();
    let placeholders: Vec<String> = (1..=present.len()).map(|i| format!("?{i}")).collect();
    let update_sets: Vec<String> = present
        .iter()
        .filter(|(c, _)| *c != "mediaId")
        .map(|(c, _)| format!("\"{c}\" = excluded.\"{c}\""))
        .collect();
    let sql = if update_sets.is_empty() {
        format!(
            "INSERT INTO imageMetadata ({}) VALUES ({}) ON CONFLICT(mediaId) DO NOTHING",
            cols.join(", "),
            placeholders.join(", ")
        )
    } else {
        format!(
            "INSERT INTO imageMetadata ({}) VALUES ({}) ON CONFLICT(mediaId) DO UPDATE SET {}",
            cols.join(", "),
            placeholders.join(", "),
            update_sets.join(", ")
        )
    };
    let params: Vec<SqlValue> = present.into_iter().map(|(_, v)| v).collect();
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}
