//! `tagsInMedia` join table repository — a faithful port of
//! `api/db/repositories/tagsInMedia.ts`.
//!
//! Triple composite primary key (mediaId, tagId, metaId). Mirrors TagsInTag's
//! embed (`findAllByMediaId` attaches, under `tag`, the child tag summary
//! `{ name, color, metaId, id, meta }` with the meta mini projection), and adds
//! a write side effect: after inserting rows, `touchMediaUpdatedAt` stamps
//! `media.updatedAt = nowIso()` on each inserted (deduped, truthy) mediaId.

use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::repositories::{meta, tags};
use crate::timestamps::now_iso;

const COLS: &str = "mediaId, tagId, metaId";

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    obj.insert("mediaId".into(), int_or_null(row, 0)?);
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

/// `touchMediaUpdatedAt`: set `media.updatedAt = nowIso()` for the given media
/// ids, deduped and with falsy (0/NULL) ids dropped — matching JS
/// `[...new Set(mediaIds.map(Number).filter(Boolean))]`. No-op when empty.
fn touch_media_updated_at(conn: &Connection, media_ids: &[i64]) -> rusqlite::Result<()> {
    let mut seen = std::collections::HashSet::new();
    let unique: Vec<i64> = media_ids
        .iter()
        .copied()
        .filter(|id| *id != 0) // filter(Boolean) drops 0 (NaN cannot occur here)
        .filter(|id| seen.insert(*id))
        .collect();
    if unique.is_empty() {
        return Ok(());
    }
    let updated_at = now_iso(conn)?;
    let ph = vec!["?"; unique.len()].join(", ");
    let sql = format!("UPDATE media SET updatedAt = ? WHERE id IN ({ph})");
    let mut params: Vec<rusqlite::types::Value> = Vec::with_capacity(unique.len() + 1);
    params.push(rusqlite::types::Value::Text(updated_at));
    for id in &unique {
        params.push(rusqlite::types::Value::Integer(*id));
    }
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}

/// `bulkCreate`: dedupe by (mediaId, tagId, metaId), insert ON CONFLICT DO
/// NOTHING, return the inserted rows (insertion order), then touch the inserted
/// media rows' updatedAt.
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
        "INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES {} \
         ON CONFLICT DO NOTHING RETURNING {COLS}",
        tuples.join(", ")
    );
    let mut params: Vec<i64> = Vec::with_capacity(unique.len() * 3);
    for (md, t, m) in &unique {
        params.push(*md);
        params.push(*t);
        params.push(*m);
    }
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), row_to_json)?
        .collect::<rusqlite::Result<_>>()?;
    drop(stmt);

    let inserted_media: Vec<i64> = rows
        .iter()
        .filter_map(|r| r.get("mediaId").and_then(Value::as_i64))
        .collect();
    touch_media_updated_at(conn, &inserted_media)?;

    Ok(Value::Array(rows))
}

/// `findOrCreate`: existing row -> (row, false); otherwise insert and return
/// (row, true) after touching media.updatedAt; on an insert that did nothing
/// (raced), re-select -> (row, false).
pub fn find_or_create(
    conn: &Connection,
    media_id: i64,
    tag_id: i64,
    meta_id: i64,
) -> rusqlite::Result<(Value, bool)> {
    if let Some(row) = select_one(conn, media_id, tag_id, meta_id)? {
        return Ok((row, false));
    }
    let insert = format!(
        "INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES (?1, ?2, ?3) \
         ON CONFLICT DO NOTHING RETURNING {COLS}"
    );
    let mut stmt = conn.prepare(&insert)?;
    let created = match stmt.query_row([media_id, tag_id, meta_id], row_to_json) {
        Ok(row) => Some(row),
        Err(rusqlite::Error::QueryReturnedNoRows) => None,
        Err(e) => return Err(e),
    };
    drop(stmt);
    match created {
        Some(row) => {
            touch_media_updated_at(conn, &[media_id])?;
            Ok((row, true))
        }
        None => {
            let raced = select_one(conn, media_id, tag_id, meta_id)?.unwrap_or(Value::Null);
            Ok((raced, false))
        }
    }
}

fn select_one(
    conn: &Connection,
    media_id: i64,
    tag_id: i64,
    meta_id: i64,
) -> rusqlite::Result<Option<Value>> {
    let sql = format!(
        "SELECT {COLS} FROM tagsInMedia WHERE mediaId = ?1 AND tagId = ?2 AND metaId = ?3"
    );
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([media_id, tag_id, meta_id], row_to_json) {
        Ok(v) => Ok(Some(v)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e),
    }
}

/// `findAllByMediaId`: rows for a media, each with the embedded child tag
/// summary (and its meta mini projection).
pub fn find_by_media_id(conn: &Connection, media_id: i64) -> rusqlite::Result<Value> {
    let sql = format!("SELECT {COLS} FROM tagsInMedia WHERE mediaId = ?1");
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map([media_id], row_to_json)?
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

/// `deleteByMediaId`.
pub fn delete_by_media_id(conn: &Connection, media_id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM tagsInMedia WHERE mediaId = ?1", [media_id])?;
    Ok(())
}

/// `deleteOne(mediaId, tagId)` — all metaIds for that pair.
pub fn delete_one(conn: &Connection, media_id: i64, tag_id: i64) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM tagsInMedia WHERE mediaId = ?1 AND tagId = ?2",
        [media_id, tag_id],
    )?;
    Ok(())
}

/// `deleteByMediaAndMeta(mediaId, metaId)`.
pub fn delete_by_media_and_meta(
    conn: &Connection,
    media_id: i64,
    meta_id: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM tagsInMedia WHERE mediaId = ?1 AND metaId = ?2",
        [media_id, meta_id],
    )?;
    Ok(())
}

/// `deleteByMediaIdsAndMeta(mediaIds, metaId)` — `inArray(mediaId, mediaIds) AND
/// eq(metaId)`. No-op on an empty id list (drizzle `inArray([])` matches nothing).
pub fn delete_by_media_ids_and_meta(
    conn: &Connection,
    media_ids: &[i64],
    meta_id: i64,
) -> rusqlite::Result<()> {
    if media_ids.is_empty() {
        return Ok(());
    }
    let ph = vec!["?"; media_ids.len()].join(", ");
    let sql = format!("DELETE FROM tagsInMedia WHERE mediaId IN ({ph}) AND metaId = ?");
    let mut params: Vec<i64> = media_ids.to_vec();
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
