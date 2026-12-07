//! `valuesInTags` join table repository — a faithful port of
//! `api/db/repositories/valuesInTags.ts`.
//!
//! Composite primary key (tagId, metaId); columns: tagId, metaId, value
//! (text). `bulkCreate` dedupes by (tagId, metaId) keeping the last value,
//! normalizes each value for storage, and inserts ON CONFLICT DO NOTHING,
//! returning only the rows actually inserted. `findAllByMediaId` embeds the
//! full meta row keyed by metaId (kept when null).

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::repositories::meta;

const COLS: &str = "tagId, metaId, value";

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    obj.insert("tagId".into(), int_or_null(row, 0)?);
    obj.insert("metaId".into(), int_or_null(row, 1)?);
    obj.insert(
        "value".into(),
        match row.get::<_, Option<String>>(2)? {
            Some(s) => Value::String(s),
            None => Value::Null,
        },
    );
    Ok(Value::Object(obj))
}

fn int_or_null(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Value> {
    Ok(match row.get::<_, Option<i64>>(idx)? {
        Some(n) => Value::from(n),
        None => Value::Null,
    })
}

/// `serializeMetaValueForStorage` (shared/schemas/coercion.ts): null/undefined
/// -> NULL, boolean -> 'true'/'false', otherwise `String(value)`.
fn serialize_value(v: Option<&Value>) -> Option<String> {
    match v {
        None | Some(Value::Null) => None,
        Some(Value::Bool(b)) => Some(if *b { "true".into() } else { "false".into() }),
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => Some(other.to_string()), // best-effort for array/object
    }
}

/// `bulkCreate`: dedupe by (tagId, metaId) keeping the last value, insert ON
/// CONFLICT DO NOTHING, and return the inserted rows (in insertion order).
pub fn bulk_create(
    conn: &Connection,
    items: &[(i64, i64, Option<Value>)],
) -> rusqlite::Result<Value> {
    if items.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }
    // Dedupe preserving first-occurrence order; value is the last seen.
    let mut order: Vec<(i64, i64)> = Vec::new();
    let mut by_key: std::collections::HashMap<(i64, i64), Option<String>> =
        std::collections::HashMap::new();
    for (tag_id, meta_id, value) in items {
        let key = (*tag_id, *meta_id);
        if !by_key.contains_key(&key) {
            order.push(key);
        }
        by_key.insert(key, serialize_value(value.as_ref()));
    }

    let tuples: Vec<String> = (0..order.len()).map(|_| "(?, ?, ?)".to_string()).collect();
    let sql = format!(
        "INSERT INTO valuesInTags (tagId, metaId, value) VALUES {} \
         ON CONFLICT DO NOTHING RETURNING {COLS}",
        tuples.join(", ")
    );
    let mut params: Vec<SqlValue> = Vec::with_capacity(order.len() * 3);
    for key in &order {
        params.push(SqlValue::Integer(key.0));
        params.push(SqlValue::Integer(key.1));
        params.push(match by_key.get(key).unwrap() {
            Some(s) => SqlValue::Text(s.clone()),
            None => SqlValue::Null,
        });
    }
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), row_to_json)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Value::Array(rows))
}

/// `findAllByMediaId`: rows for a tag, each with the embedded full meta row
/// keyed by metaId (kept when null).
pub fn find_by_tag_id(conn: &Connection, tag_id: i64) -> rusqlite::Result<Value> {
    let sql = format!("SELECT {COLS} FROM valuesInTags WHERE tagId = ?1");
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map([tag_id], row_to_json)?
        .collect::<rusqlite::Result<_>>()?;

    let ids: Vec<i64> = {
        let mut seen = std::collections::HashSet::new();
        rows.iter()
            .filter_map(|r| r.get("metaId").and_then(Value::as_i64))
            .filter(|id| seen.insert(*id))
            .collect()
    };
    let meta_map = meta::fetch_by_ids(conn, &ids)?;

    let mut out = Vec::new();
    for row in rows {
        let mid = row.get("metaId").and_then(Value::as_i64);
        let m = mid.and_then(|i| meta_map.get(&i)).cloned().unwrap_or(Value::Null);
        if let Value::Object(mut obj) = row {
            obj.insert("meta".into(), m);
            out.push(Value::Object(obj));
        }
    }
    Ok(Value::Array(out))
}

/// `deleteOne`: delete the composite-key row.
pub fn delete_one(conn: &Connection, tag_id: i64, meta_id: i64) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM valuesInTags WHERE tagId = ?1 AND metaId = ?2",
        [tag_id, meta_id],
    )?;
    Ok(())
}

/// `deleteByMediaId`: delete all rows for a tag.
pub fn delete_by_tag_id(conn: &Connection, tag_id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM valuesInTags WHERE tagId = ?1", [tag_id])?;
    Ok(())
}

/// `deleteByTagIdsAndMeta(tagIds, metaId)` — `inArray(tagId, tagIds) AND
/// eq(metaId)`. No-op on an empty id list.
pub fn delete_by_tag_ids_and_meta(
    conn: &Connection,
    tag_ids: &[i64],
    meta_id: i64,
) -> rusqlite::Result<()> {
    if tag_ids.is_empty() {
        return Ok(());
    }
    let ph = vec!["?"; tag_ids.len()].join(", ");
    let sql = format!("DELETE FROM valuesInTags WHERE tagId IN ({ph}) AND metaId = ?");
    let mut params: Vec<i64> = tag_ids.to_vec();
    params.push(meta_id);
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}

/// `findAllByMetaId`: plain rows for a meta (no embed) —
/// `select().from(valuesInTags).where(eq(valuesInTags.metaId, metaId)).all()`.
pub fn find_all_by_meta_id(conn: &Connection, meta_id: i64) -> rusqlite::Result<Value> {
    let sql = format!("SELECT {COLS} FROM valuesInTags WHERE metaId = ?1");
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map([meta_id], row_to_json)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Value::Array(rows))
}

/// `updateValue(tagId, metaId, value)`: set the storage-normalized value on the
/// composite-key row — `update(valuesInTags).set({ value:
/// normalizeStoredMetaValue(value) }).where(and(eq(tagId), eq(metaId)))`.
pub fn update_value(
    conn: &Connection,
    tag_id: i64,
    meta_id: i64,
    value: &Value,
) -> rusqlite::Result<()> {
    let bound = match serialize_value(Some(value)) {
        Some(s) => SqlValue::Text(s),
        None => SqlValue::Null,
    };
    conn.execute(
        "UPDATE valuesInTags SET value = ?1 WHERE tagId = ?2 AND metaId = ?3",
        rusqlite::params![bound, tag_id, meta_id],
    )?;
    Ok(())
}
