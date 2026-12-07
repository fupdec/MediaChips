//! `metaInMediaTypes` join table repository — a faithful port of
//! `api/db/repositories/metaInMediaTypes.ts`.
//!
//! Composite primary key (metaId, mediaTypeId); columns in schema order:
//! metaId, mediaTypeId, scraper (text), show (boolean, default true), order.
//! `findByMediaTypeId` embeds the `meta` row (keyed by metaId, deduped,
//! dropping missing); `findByMetaId` embeds the `mediaType` row (keyed by
//! mediaTypeId, kept even when null); `findAll` returns plain rows.

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::repositories::{media_types, meta};

const COLS: &str = "metaId, mediaTypeId, scraper, show, \"order\"";

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    obj.insert("metaId".into(), int_or_null(row, 0)?);
    obj.insert("mediaTypeId".into(), int_or_null(row, 1)?);
    obj.insert(
        "scraper".into(),
        super::sqlval::raw_value(row, 2)?,
    );
    // drizzle boolean mode: NULL -> null; present -> Number(value) === 1.
    obj.insert(
        "show".into(),
        super::sqlval::raw_bool(row, 3)?,
    );
    obj.insert("order".into(), int_or_null(row, 4)?);
    Ok(Value::Object(obj))
}

fn int_or_null(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Value> {
    super::sqlval::raw_value(row, idx)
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

/// `create`: insert with repo defaults and return the new row.
pub fn create(
    conn: &Connection,
    meta_id: i64,
    media_type_id: i64,
    order: Option<&Value>,
) -> rusqlite::Result<Value> {
    let order_sql = match order {
        Some(v) if !v.is_null() => to_sql(v),
        _ => SqlValue::Null,
    };
    let sql = format!(
        "INSERT INTO metaInMediaTypes (metaId, mediaTypeId, scraper, show, \"order\") \
         VALUES (?1, ?2, ?3, ?4, ?5) RETURNING {COLS}"
    );
    let mut stmt = conn.prepare(&sql)?;
    stmt.query_row(
        rusqlite::params![
            SqlValue::Integer(meta_id),
            SqlValue::Integer(media_type_id),
            SqlValue::Null, // scraper ?? null
            SqlValue::Integer(1), // show ?? true
            order_sql,
        ],
        row_to_json,
    )
}

/// Number of assignment rows for a meta (controller's `hadAssignments`).
pub fn count_by_meta_id(conn: &Connection, meta_id: i64) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) FROM metaInMediaTypes WHERE metaId = ?1",
        [meta_id],
        |r| r.get(0),
    )
}

/// `findAll`: plain rows, ORDER BY "order" ASC.
pub fn find_all(conn: &Connection) -> rusqlite::Result<Value> {
    let sql = format!("SELECT {COLS} FROM metaInMediaTypes ORDER BY \"order\" ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map([], row_to_json)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Value::Array(rows))
}

/// `findByMediaTypeId`: rows for a media type, ORDER BY "order" ASC, each with
/// the embedded `meta` keyed by metaId; dedupe by metaId (first wins, unless a
/// later row adds a scraper the kept one lacks — then swap but keep the kept
/// order), drop rows whose meta is missing.
pub fn find_by_media_type_id(conn: &Connection, media_type_id: i64) -> rusqlite::Result<Value> {
    let sql = format!(
        "SELECT {COLS} FROM metaInMediaTypes WHERE mediaTypeId = ?1 ORDER BY \"order\" ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map([media_type_id], row_to_json)?
        .collect::<rusqlite::Result<_>>()?;

    let meta_ids: Vec<i64> = distinct(rows.iter().filter_map(|r| field_i64(r, "metaId")));
    let meta_map = meta::fetch_by_ids(conn, &meta_ids)?;

    // Insertion-ordered dedupe by metaId.
    let mut order: Vec<i64> = Vec::new();
    let mut by_meta: std::collections::HashMap<i64, Value> = std::collections::HashMap::new();
    for row in rows {
        let mid = match field_i64(&row, "metaId") {
            Some(m) => m,
            None => continue,
        };
        let meta_row = match meta_map.get(&mid) {
            Some(m) => m.clone(),
            None => continue, // drop rows whose meta is missing
        };
        match by_meta.get(&mid) {
            None => {
                let mut obj = as_object(row);
                obj.insert("meta".into(), meta_row);
                by_meta.insert(mid, Value::Object(obj));
                order.push(mid);
            }
            Some(existing) => {
                let existing_has_scraper = !field_is_null(existing, "scraper");
                let row_has_scraper = !field_is_null(&row, "scraper");
                if !existing_has_scraper && row_has_scraper {
                    // Swap to the row with a scraper, but keep the kept order.
                    let kept_order = existing.get("order").cloned().unwrap_or(Value::Null);
                    let mut obj = as_object(row);
                    obj.insert("order".into(), kept_order);
                    obj.insert("meta".into(), meta_row);
                    by_meta.insert(mid, Value::Object(obj));
                }
            }
        }
    }
    let out: Vec<Value> = order.into_iter().filter_map(|m| by_meta.remove(&m)).collect();
    Ok(Value::Array(out))
}

/// `findByMetaId`: rows for a meta, ORDER BY "order" ASC, each with the embedded
/// `mediaType` keyed by mediaTypeId (kept even when null).
pub fn find_by_meta_id(conn: &Connection, meta_id: i64) -> rusqlite::Result<Value> {
    let sql =
        format!("SELECT {COLS} FROM metaInMediaTypes WHERE metaId = ?1 ORDER BY \"order\" ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map([meta_id], row_to_json)?
        .collect::<rusqlite::Result<_>>()?;

    let ids: Vec<i64> = distinct(rows.iter().filter_map(|r| field_i64(r, "mediaTypeId")));
    let mt_map = media_types::fetch_by_ids(conn, &ids)?;

    let mut out = Vec::new();
    for row in rows {
        let mtid = field_i64(&row, "mediaTypeId");
        let mt = mtid.and_then(|i| mt_map.get(&i)).cloned().unwrap_or(Value::Null);
        let mut obj = as_object(row);
        obj.insert("mediaType".into(), mt);
        out.push(Value::Object(obj));
    }
    Ok(Value::Array(out))
}

/// `update`: set the present columns on the composite-key row.
pub fn update(
    conn: &Connection,
    meta_id: i64,
    media_type_id: i64,
    data: &Map<String, Value>,
) -> rusqlite::Result<()> {
    const SETTABLE: &[&str] = &["metaId", "mediaTypeId", "scraper", "show", "order"];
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
    params.push(SqlValue::Integer(meta_id));
    params.push(SqlValue::Integer(media_type_id));
    let sql = format!(
        "UPDATE metaInMediaTypes SET {} WHERE metaId = ? AND mediaTypeId = ?",
        sets.join(", ")
    );
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}

/// `delete(metaId, mediaTypeId)`: remove the composite-key row.
pub fn delete(conn: &Connection, meta_id: i64, media_type_id: i64) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM metaInMediaTypes WHERE metaId = ?1 AND mediaTypeId = ?2",
        [meta_id, media_type_id],
    )?;
    Ok(())
}

/// `deleteByMetaId(metaId)`: remove every assignment row for a meta —
/// `delete(metaInMediaTypes).where(eq(metaInMediaTypes.metaId, metaId))`.
pub fn delete_by_meta_id(conn: &Connection, meta_id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM metaInMediaTypes WHERE metaId = ?1", [meta_id])?;
    Ok(())
}

// --- helpers --------------------------------------------------------------

fn field_i64(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(Value::as_i64)
}

fn field_is_null(v: &Value, key: &str) -> bool {
    v.get(key).map(Value::is_null).unwrap_or(true)
}

fn as_object(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

fn distinct<I: Iterator<Item = i64>>(it: I) -> Vec<i64> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for x in it {
        if seen.insert(x) {
            out.push(x);
        }
    }
    out
}
