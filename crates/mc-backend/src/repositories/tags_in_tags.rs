//! `tagsInTags` join table repository — a faithful port of
//! `api/db/repositories/tagsInTag.ts`.
//!
//! Triple composite primary key (parentTagId, tagId, metaId).
//! `findAllByParentTagId` embeds, under `tag`, the child tag's summary
//! `{ name, color, metaId, id, meta }`, where `meta` is the tag's meta mini
//! projection `{ id, name, icon }` (or null).

use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::repositories::{meta, tags};

const COLS: &str = "parentTagId, tagId, metaId";

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    obj.insert("parentTagId".into(), int_or_null(row, 0)?);
    obj.insert("tagId".into(), int_or_null(row, 1)?);
    obj.insert("metaId".into(), int_or_null(row, 2)?);
    Ok(Value::Object(obj))
}

fn int_or_null(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Value> {
    Ok(match row.get::<_, Option<i64>>(idx)? {
        Some(n) => Value::from(n),
        None => Value::Null,
    })
}

/// `bulkCreate`: dedupe by (parentTagId, tagId, metaId), insert ON CONFLICT DO
/// NOTHING, return the inserted rows (in insertion order).
pub fn bulk_create(conn: &Connection, items: &[(i64, i64, i64)]) -> rusqlite::Result<Value> {
    if items.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }
    let mut seen = std::collections::HashSet::new();
    let mut unique: Vec<(i64, i64, i64)> = Vec::new();
    for it in items {
        if seen.insert(*it) {
            unique.push(*it);
        }
    }
    let tuples: Vec<String> = (0..unique.len()).map(|_| "(?, ?, ?)".to_string()).collect();
    let sql = format!(
        "INSERT INTO tagsInTags (parentTagId, tagId, metaId) VALUES {} \
         ON CONFLICT DO NOTHING RETURNING {COLS}",
        tuples.join(", ")
    );
    let mut params: Vec<i64> = Vec::with_capacity(unique.len() * 3);
    for (p, t, m) in &unique {
        params.push(*p);
        params.push(*t);
        params.push(*m);
    }
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), row_to_json)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Value::Array(rows))
}

/// `findOrCreate`: existing row -> (row, false); otherwise insert and return
/// (row, true); on an insert that did nothing (raced), re-select -> (row, false).
pub fn find_or_create(
    conn: &Connection,
    parent_tag_id: i64,
    tag_id: i64,
    meta_id: i64,
) -> rusqlite::Result<(Value, bool)> {
    if let Some(row) = select_one(conn, parent_tag_id, tag_id, meta_id)? {
        return Ok((row, false));
    }
    let insert = format!(
        "INSERT INTO tagsInTags (parentTagId, tagId, metaId) VALUES (?1, ?2, ?3) \
         ON CONFLICT DO NOTHING RETURNING {COLS}"
    );
    let mut stmt = conn.prepare(&insert)?;
    match stmt.query_row([parent_tag_id, tag_id, meta_id], row_to_json) {
        Ok(row) => Ok((row, true)),
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            let raced = select_one(conn, parent_tag_id, tag_id, meta_id)?
                .unwrap_or(Value::Null);
            Ok((raced, false))
        }
        Err(e) => Err(e),
    }
}

fn select_one(
    conn: &Connection,
    parent_tag_id: i64,
    tag_id: i64,
    meta_id: i64,
) -> rusqlite::Result<Option<Value>> {
    let sql = format!(
        "SELECT {COLS} FROM tagsInTags WHERE parentTagId = ?1 AND tagId = ?2 AND metaId = ?3"
    );
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([parent_tag_id, tag_id, meta_id], row_to_json) {
        Ok(v) => Ok(Some(v)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e),
    }
}

/// `findAllByParentTagId`: rows for a parent tag, each with the embedded child
/// tag summary (and its meta mini projection).
pub fn find_by_parent_tag_id(conn: &Connection, parent_tag_id: i64) -> rusqlite::Result<Value> {
    let sql = format!("SELECT {COLS} FROM tagsInTags WHERE parentTagId = ?1");
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map([parent_tag_id], row_to_json)?
        .collect::<rusqlite::Result<_>>()?;

    let tag_ids: Vec<i64> = distinct(rows.iter().filter_map(|r| r.get("tagId").and_then(Value::as_i64)));
    let tag_map = tags::fetch_summary_by_ids(conn, &tag_ids)?;

    let meta_ids: Vec<i64> = distinct(
        tag_map
            .values()
            .filter_map(|t| t.get("metaId").and_then(Value::as_i64)),
    );
    let meta_map = meta::fetch_mini_by_ids(conn, &meta_ids)?;

    let mut out = Vec::new();
    for row in rows {
        let tid = row.get("tagId").and_then(Value::as_i64);
        let tag_val = match tid.and_then(|t| tag_map.get(&t)) {
            Some(tag) => {
                let mut tag_obj = match tag.clone() {
                    Value::Object(m) => m,
                    _ => Map::new(),
                };
                // tag.meta = tag.metaId ? metaById.get(tag.metaId) ?? null : null
                let meta_val = match tag_obj.get("metaId").and_then(Value::as_i64) {
                    Some(mid) => meta_map.get(&mid).cloned().unwrap_or(Value::Null),
                    None => Value::Null,
                };
                tag_obj.insert("meta".into(), meta_val);
                Value::Object(tag_obj)
            }
            None => Value::Null,
        };
        if let Value::Object(mut obj) = row {
            obj.insert("tag".into(), tag_val);
            out.push(Value::Object(obj));
        }
    }
    Ok(Value::Array(out))
}

/// `deleteByParentTagId`.
pub fn delete_by_parent_tag_id(conn: &Connection, parent_tag_id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM tagsInTags WHERE parentTagId = ?1", [parent_tag_id])?;
    Ok(())
}

/// `deleteOne(parentTagId, tagId)` — all metaIds for that pair.
pub fn delete_one(conn: &Connection, parent_tag_id: i64, tag_id: i64) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM tagsInTags WHERE parentTagId = ?1 AND tagId = ?2",
        [parent_tag_id, tag_id],
    )?;
    Ok(())
}

/// `deleteByParentTagAndMeta(parentTagId, metaId)`.
pub fn delete_by_parent_and_meta(
    conn: &Connection,
    parent_tag_id: i64,
    meta_id: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM tagsInTags WHERE parentTagId = ?1 AND metaId = ?2",
        [parent_tag_id, meta_id],
    )?;
    Ok(())
}

/// `deleteByParentTagIdsAndMeta(parentTagIds, metaId)` — `inArray(parentTagId,
/// parentTagIds) AND eq(metaId)`. No-op on an empty id list.
pub fn delete_by_parent_ids_and_meta(
    conn: &Connection,
    parent_tag_ids: &[i64],
    meta_id: i64,
) -> rusqlite::Result<()> {
    if parent_tag_ids.is_empty() {
        return Ok(());
    }
    let ph = vec!["?"; parent_tag_ids.len()].join(", ");
    let sql = format!("DELETE FROM tagsInTags WHERE parentTagId IN ({ph}) AND metaId = ?");
    let mut params: Vec<i64> = parent_tag_ids.to_vec();
    params.push(meta_id);
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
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
