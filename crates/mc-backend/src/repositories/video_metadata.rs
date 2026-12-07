//! `videoMetadata` table repository — a faithful port of
//! `api/db/repositories/videoMetadata.ts`.
//!
//! Keyed by mediaId, no timestamps. Columns in schema order: mediaId, duration,
//! width, height, bitrate, fps, time, codec, title, artist, album. Integers as
//! JSON numbers, text/NULL as string/null. `updateByMediaId` is an upsert:
//! insert `{mediaId, ...data}` when the row is missing, otherwise update.

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{Map, Value};

#[derive(Clone, Copy)]
enum Kind {
    Int,
    Text,
}
use Kind::*;

const COLUMNS: &[(&str, Kind)] = &[
    ("mediaId", Int),
    ("duration", Int),
    ("width", Int),
    ("height", Int),
    ("bitrate", Int),
    ("fps", Int),
    ("time", Int),
    ("codec", Text),
    ("title", Text),
    ("artist", Text),
    ("album", Text),
];

/// Columns an update/insert may set (everything except the mediaId key), in
/// schema order.
const SETTABLE: &[&str] = &[
    "duration", "width", "height", "bitrate", "fps", "time", "codec", "title", "artist", "album",
];

fn select_list() -> String {
    COLUMNS
        .iter()
        .map(|(n, _)| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    for (idx, (name, kind)) in COLUMNS.iter().enumerate() {
        let v = match kind {
            Int => match row.get::<_, Option<i64>>(idx)? {
                Some(n) => Value::from(n),
                None => Value::Null,
            },
            Text => match row.get::<_, Option<String>>(idx)? {
                Some(s) => Value::String(s),
                None => Value::Null,
            },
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

/// `findByMediaId`: the row or `null`.
pub fn find_by_media_id(conn: &Connection, media_id: i64) -> rusqlite::Result<Value> {
    let sql = format!("SELECT {} FROM videoMetadata WHERE mediaId = ?1", select_list());
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([media_id], row_to_json) {
        Ok(v) => Ok(v),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(Value::Null),
        Err(e) => Err(e),
    }
}

/// `updateByMediaId`: insert `{mediaId, ...data}` if no row exists, else update
/// the present `data` columns.
pub fn update_by_media_id(
    conn: &Connection,
    media_id: i64,
    data: &Map<String, Value>,
) -> rusqlite::Result<()> {
    let exists: Option<i64> = conn
        .query_row(
            "SELECT mediaId FROM videoMetadata WHERE mediaId = ?1",
            [media_id],
            |r| r.get(0),
        )
        .ok();

    // Present settable columns, in schema order.
    let present: Vec<(&str, SqlValue)> = SETTABLE
        .iter()
        .filter_map(|c| data.get(*c).map(|v| (*c, to_sql(v))))
        .collect();

    if exists.is_none() {
        // INSERT (mediaId, present columns)
        let mut cols = vec!["mediaId".to_string()];
        let mut params: Vec<SqlValue> = vec![SqlValue::Integer(media_id)];
        for (c, v) in &present {
            cols.push(format!("\"{c}\""));
            params.push(v.clone());
        }
        let placeholders: Vec<String> = (1..=params.len()).map(|i| format!("?{i}")).collect();
        let sql = format!(
            "INSERT INTO videoMetadata ({}) VALUES ({})",
            cols.join(", "),
            placeholders.join(", ")
        );
        conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
        return Ok(());
    }

    if present.is_empty() {
        return Ok(());
    }
    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for (c, v) in present {
        sets.push(format!("\"{c}\" = ?"));
        params.push(v);
    }
    params.push(SqlValue::Integer(media_id));
    let sql = format!(
        "UPDATE videoMetadata SET {} WHERE mediaId = ?",
        sets.join(", ")
    );
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}

/// `upsert(data)` (api/db/repositories/videoMetadata.js): drizzle
/// `insert(videoMetadata).values(data).onConflictDoUpdate({ target: mediaId,
/// set: data })`. Insert exactly the schema columns present in `data`, and on a
/// mediaId conflict overwrite every present column except the key with the
/// inserted (`excluded`) value — identical resulting state to `set: data`.
pub fn upsert(conn: &Connection, data: &Map<String, Value>) -> rusqlite::Result<()> {
    let present: Vec<(&str, SqlValue)> = COLUMNS
        .iter()
        .filter_map(|(c, _)| data.get(*c).map(|v| (*c, to_sql(v))))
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
            "INSERT INTO videoMetadata ({}) VALUES ({}) ON CONFLICT(mediaId) DO NOTHING",
            cols.join(", "),
            placeholders.join(", ")
        )
    } else {
        format!(
            "INSERT INTO videoMetadata ({}) VALUES ({}) ON CONFLICT(mediaId) DO UPDATE SET {}",
            cols.join(", "),
            placeholders.join(", "),
            update_sets.join(", ")
        )
    };
    let params: Vec<SqlValue> = present.into_iter().map(|(_, v)| v).collect();
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}

/// `bulkCreate(items)` (api/db/repositories/videoMetadata.ts): plain bulk insert
/// of each item's present schema columns (drizzle `insert(videoMetadata)
/// .values(chunk)`), no conflict handling. Each row inserts exactly the schema
/// columns present in its object, in schema order. `void` in Node.
pub fn bulk_create(conn: &Connection, items: &[Map<String, Value>]) -> rusqlite::Result<()> {
    for item in items {
        let present: Vec<(&str, SqlValue)> = COLUMNS
            .iter()
            .filter_map(|(c, _)| item.get(*c).map(|v| (*c, to_sql(v))))
            .collect();
        if present.is_empty() {
            continue;
        }
        let cols: Vec<String> = present.iter().map(|(c, _)| format!("\"{c}\"")).collect();
        let placeholders: Vec<String> = (1..=present.len()).map(|i| format!("?{i}")).collect();
        let sql = format!(
            "INSERT INTO videoMetadata ({}) VALUES ({})",
            cols.join(", "),
            placeholders.join(", ")
        );
        let params: Vec<SqlValue> = present.into_iter().map(|(_, v)| v).collect();
        conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    }
    Ok(())
}
