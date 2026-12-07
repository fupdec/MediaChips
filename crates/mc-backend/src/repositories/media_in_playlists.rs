//! `mediaInPlaylists` join table repository — a faithful port of
//! `api/db/repositories/mediaInPlaylists.ts`.
//!
//! Composite primary key (mediaId, playlistId); columns in schema order:
//! mediaId, playlistId, order. `findByPlaylistId` embeds a media projection
//! keyed by mediaId (kept even when null), ordered by `order` ASC.

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::repositories::media;

const COLS: &str = "mediaId, playlistId, \"order\"";

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    obj.insert("mediaId".into(), int_or_null(row, 0)?);
    obj.insert("playlistId".into(), int_or_null(row, 1)?);
    obj.insert("order".into(), int_or_null(row, 2)?);
    Ok(Value::Object(obj))
}

fn int_or_null(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Value> {
    Ok(match row.get::<_, Option<i64>>(idx)? {
        Some(n) => Value::from(n),
        None => Value::Null,
    })
}

fn order_sql(order: Option<&Value>) -> SqlValue {
    match order {
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                SqlValue::Integer(i)
            } else if let Some(f) = n.as_f64() {
                if f.fract() == 0.0 {
                    SqlValue::Integer(f as i64)
                } else {
                    SqlValue::Real(f)
                }
            } else {
                SqlValue::Null
            }
        }
        _ => SqlValue::Null, // absent/null -> order ?? null
    }
}

/// `findByPlaylistId`: links for a playlist, ORDER BY "order" ASC, each with the
/// embedded media projection keyed by mediaId (kept when null).
pub fn find_by_playlist_id(conn: &Connection, playlist_id: i64) -> rusqlite::Result<Value> {
    let sql = format!(
        "SELECT {COLS} FROM mediaInPlaylists WHERE playlistId = ?1 ORDER BY \"order\" ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let links: Vec<Value> = stmt
        .query_map([playlist_id], row_to_json)?
        .collect::<rusqlite::Result<_>>()?;

    let ids: Vec<i64> = {
        let mut seen = std::collections::HashSet::new();
        links
            .iter()
            .filter_map(|l| l.get("mediaId").and_then(Value::as_i64))
            .filter(|id| seen.insert(*id))
            .collect()
    };
    let media_map = media::fetch_playlist_projection_by_ids(conn, &ids)?;

    let mut out = Vec::new();
    for link in links {
        let mid = link.get("mediaId").and_then(Value::as_i64);
        let m = mid.and_then(|i| media_map.get(&i)).cloned().unwrap_or(Value::Null);
        if let Value::Object(mut obj) = link {
            obj.insert("media".into(), m);
            out.push(Value::Object(obj));
        }
    }
    Ok(Value::Array(out))
}

/// `create(payload)` (api/db/repositories/mediaInPlaylists.ts): plain insert of
/// `{mediaId, playlistId, order ?? null}`, no conflict handling. `void` in Node.
pub fn create(
    conn: &Connection,
    media_id: i64,
    playlist_id: i64,
    order: Option<&Value>,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO mediaInPlaylists (mediaId, playlistId, \"order\") VALUES (?1, ?2, ?3)",
        rusqlite::params![
            SqlValue::Integer(media_id),
            SqlValue::Integer(playlist_id),
            order_sql(order),
        ],
    )?;
    Ok(())
}

/// `findOrCreate`: existing row (and created=false) or a new one (created=true).
pub fn find_or_create(
    conn: &Connection,
    media_id: i64,
    playlist_id: i64,
    order: Option<&Value>,
) -> rusqlite::Result<(Value, bool)> {
    let sql = format!(
        "SELECT {COLS} FROM mediaInPlaylists WHERE mediaId = ?1 AND playlistId = ?2"
    );
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([media_id, playlist_id], row_to_json) {
        Ok(row) => Ok((row, false)),
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            let insert = format!(
                "INSERT INTO mediaInPlaylists (mediaId, playlistId, \"order\") \
                 VALUES (?1, ?2, ?3) RETURNING {COLS}"
            );
            let mut ins = conn.prepare(&insert)?;
            let row = ins.query_row(
                rusqlite::params![
                    SqlValue::Integer(media_id),
                    SqlValue::Integer(playlist_id),
                    order_sql(order),
                ],
                row_to_json,
            )?;
            Ok((row, true))
        }
        Err(e) => Err(e),
    }
}

/// `updateByKeys`: set the present columns on the composite-key row.
pub fn update_by_keys(
    conn: &Connection,
    media_id: i64,
    playlist_id: i64,
    data: &Map<String, Value>,
) -> rusqlite::Result<()> {
    const SETTABLE: &[&str] = &["mediaId", "playlistId", "order"];
    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for col in SETTABLE {
        if let Some(value) = data.get(*col) {
            sets.push(format!("\"{col}\" = ?"));
            params.push(to_sql(value));
        }
    }
    if sets.is_empty() {
        return Ok(());
    }
    params.push(SqlValue::Integer(media_id));
    params.push(SqlValue::Integer(playlist_id));
    let sql = format!(
        "UPDATE mediaInPlaylists SET {} WHERE mediaId = ? AND playlistId = ?",
        sets.join(", ")
    );
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}

/// `deleteByKeys`: remove the composite-key row.
pub fn delete_by_keys(conn: &Connection, media_id: i64, playlist_id: i64) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM mediaInPlaylists WHERE mediaId = ?1 AND playlistId = ?2",
        [media_id, playlist_id],
    )?;
    Ok(())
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
