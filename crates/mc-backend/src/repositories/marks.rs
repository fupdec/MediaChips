//! `marks` table repository — the self-contained read + create subset of
//! `api/db/repositories/marks.ts`:
//!
//!   create              -> the inserted row
//!   findAllWithRelations -> non-deleted rows, each with `tag` (+ `meta`) and `media`
//!   findAllForVideo(id)  -> a media's non-deleted marks (time ASC) with flattened
//!                           `tag.name` / `tag.color` / `tag.metaId` and `meta`
//!
//! The clip queries (`findClipsBy*`, `countClipsBy*`) are ported too, for the
//! `POST /api/Mark/clips` endpoint. Their `time` / `selection` sorts are
//! deterministic and parity-tested; the `shuffle` sort faithfully uses
//! `ORDER BY RANDOM()`, so its row order is nondeterministic in both backends
//! (only selection / count / limit / offset are byte-compared).
//! The `findById` / `updateById` / `deleteById` write helpers are ported (the
//! `updateOne` / `deleteOne` controllers defer only the local-asset-cleanup
//! service, which never touches DB state); `bulkCreate` remains out of scope and
//! the pure-DB mark trash list / count / restore live in `entity_trash`.
//!
//! `tag` and `meta` embeds reuse the `tags` / `meta` full-row serializers so the
//! nested objects are byte-identical; `media` uses the mark media projection.

use std::collections::HashMap;

use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value};

use crate::repositories::{media, meta, tags};
use crate::validation::js_string_to_number;

#[derive(Clone, Copy)]
enum Kind {
    Int,
    Text,
}
use Kind::*;

/// `marks` columns in schema-declaration order (drives JSON key order). No
/// boolean-mode columns.
const COLUMNS: &[(&str, Kind)] = &[
    ("id", Int),
    ("type", Text),
    ("text", Text),
    ("time", Int),
    ("end", Int),
    ("tagId", Int),
    ("mediaId", Int),
    ("icon", Text),
    ("deletedAt", Text),
];

/// Non-deleted predicate: `deletedAt IS NULL OR deletedAt = ''`.
const NOT_DELETED: &str = "(deletedAt IS NULL OR deletedAt = '')";

/// Non-deleted predicate qualified to `marks` — the clip queries join `media`
/// (which has its own `deletedAt`), and drizzle's `notDeleted` is bound to
/// `marks.deletedAt`.
const NOT_DELETED_MARKS: &str = "(marks.deletedAt IS NULL OR marks.deletedAt = '')";

/// Clip projection columns, in the order `mapClipRow` reads them.
const CLIP_SELECT: &str = "marks.id, marks.time, marks.end, media.id, media.path, \
                           media.name, media.basename, media.mediaTypeId";

fn select_list() -> String {
    COLUMNS
        .iter()
        .map(|(n, _)| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    for (idx, (name, _kind)) in COLUMNS.iter().enumerate() {
        // Map by the value SQLite actually stored, exactly as better-sqlite3
        // hands it to drizzle: a REAL in an integer-affinity column (e.g.
        // `end = 15.5`) comes back as a float, not an error.
        let v = match row.get::<_, SqlValue>(idx)? {
            SqlValue::Null => Value::Null,
            SqlValue::Integer(n) => Value::from(n),
            SqlValue::Real(f) => serde_json::Number::from_f64(f)
                .map(Value::Number)
                .unwrap_or(Value::Null),
            SqlValue::Text(s) => Value::String(s),
            SqlValue::Blob(_) => Value::Null,
        };
        obj.insert((*name).to_string(), v);
    }
    Ok(Value::Object(obj))
}

/// better-sqlite3-style bind: null -> NULL, integral number -> INTEGER, other
/// number -> REAL, string -> TEXT.
fn json_to_sql(v: &Value) -> SqlValue {
    match v {
        Value::Null => SqlValue::Null,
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

/// `data.<key> ?? null`: absent/null -> NULL, else the bound value. (For the
/// numeric fields the validation schema has already dropped null/absent, so a
/// present key is a real coerced number.)
fn field(data: &Map<String, Value>, key: &str) -> SqlValue {
    match data.get(key) {
        Some(v) if !v.is_null() => json_to_sql(v),
        _ => SqlValue::Null,
    }
}

/// `create`: insert type/text/time/end/tagId/mediaId/icon (each `?? null`),
/// returning the row. `deletedAt` stays NULL and `id` auto-increments.
pub fn create(conn: &Connection, data: &Map<String, Value>) -> rusqlite::Result<Value> {
    let sql = format!(
        "INSERT INTO marks (type, text, time, end, tagId, mediaId, icon) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) RETURNING {}",
        select_list()
    );
    let params = rusqlite::params![
        field(data, "type"),
        field(data, "text"),
        field(data, "time"),
        field(data, "end"),
        field(data, "tagId"),
        field(data, "mediaId"),
        field(data, "icon"),
    ];
    let mut stmt = conn.prepare(&sql)?;
    stmt.query_row(params, row_to_json)
}

/// `bulkCreate(items)` (api/db/repositories/marks.js): no-op on empty, else
/// insert `type/text/time/end/tagId/mediaId/icon` (each `?? null`) for every
/// item, in `BULK_INSERT_CHUNK_SIZE` (200) chunks. Returns nothing (Node void).
pub fn bulk_create(conn: &Connection, items: &[Map<String, Value>]) -> rusqlite::Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    const CHUNK: usize = 200;
    for chunk in items.chunks(CHUNK) {
        let tuples: Vec<&str> = (0..chunk.len()).map(|_| "(?, ?, ?, ?, ?, ?, ?)").collect();
        let sql = format!(
            "INSERT INTO marks (type, text, time, end, tagId, mediaId, icon) VALUES {}",
            tuples.join(", ")
        );
        let mut params: Vec<SqlValue> = Vec::with_capacity(chunk.len() * 7);
        for it in chunk {
            params.push(field(it, "type"));
            params.push(field(it, "text"));
            params.push(field(it, "time"));
            params.push(field(it, "end"));
            params.push(field(it, "tagId"));
            params.push(field(it, "mediaId"));
            params.push(field(it, "icon"));
        }
        conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    }
    Ok(())
}

/// The `time` column of every non-deleted mark of one media (the subset
/// `importChapters` reads from `findAllForVideo`). The import engine only needs
/// each mark's `time` to build its `existingTimes` set; the enriched
/// `find_all_for_video` projection would be wasted work here. Each value is the
/// raw stored `time` (JSON number or null), to be run through JS `Number(x) || 0`
/// by the caller — exactly as the Node engine does.
pub fn find_existing_times_for_video(
    conn: &Connection,
    media_id: i64,
) -> rusqlite::Result<Vec<Value>> {
    let sql = format!("SELECT time FROM marks WHERE mediaId = ?1 AND {NOT_DELETED}");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([media_id], |row| {
        Ok(match row.get::<_, SqlValue>(0)? {
            SqlValue::Null => Value::Null,
            SqlValue::Integer(n) => Value::from(n),
            SqlValue::Real(f) => serde_json::Number::from_f64(f)
                .map(Value::Number)
                .unwrap_or(Value::Null),
            SqlValue::Text(s) => Value::String(s),
            SqlValue::Blob(_) => Value::Null,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// `deleteById(id)`: `DELETE FROM marks WHERE id = ?`. The id is already a
/// finite-positive integer purge target; a hard delete removes only the row
/// (no FK cascades in the schema).
pub fn delete_by_id(conn: &Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM marks WHERE id = ?", [id])?;
    Ok(())
}

/// `findIdsByMediaId(mediaId)`: the ids of the non-deleted marks of one media
/// (`deletedAt IS NULL OR deletedAt = ''`). Used by the hard-delete asset
/// cleanup to remove each mark's generated thumbnail.
pub fn find_ids_by_media_id(conn: &Connection, media_id: i64) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT id FROM marks \
         WHERE \"mediaId\" = ?1 AND (\"deletedAt\" IS NULL OR \"deletedAt\" = '')",
    )?;
    let rows = stmt.query_map([media_id], |row| row.get::<_, i64>(0))?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// `findById(id)`: `SELECT ... FROM marks WHERE id = ?`, the full row or None.
/// `id` is the raw `Number(req.params.id)`, bound as better-sqlite3 would (an
/// integral value as INTEGER, any other finite value as REAL), so a non-integral
/// id matches no row.
pub fn find_by_id(conn: &Connection, id: f64) -> rusqlite::Result<Option<Value>> {
    let sql = format!("SELECT {} FROM marks WHERE id = ?1", select_list());
    let mut stmt = conn.prepare(&sql)?;
    stmt.query_row([num_to_sql(id)], row_to_json).optional()
}

/// `findByIdAndMediaId(markId, mediaId)`: `SELECT ... FROM marks WHERE id = ?
/// AND mediaId = ? AND <notDeleted>`, the full row or None. Both ids are the raw
/// `Number(req.body.*)`, bound like `findById`.
pub fn find_by_id_and_media_id(
    conn: &Connection,
    mark_id: f64,
    media_id: f64,
) -> rusqlite::Result<Option<Value>> {
    let sql = format!(
        "SELECT {} FROM marks WHERE id = ?1 AND mediaId = ?2 AND {NOT_DELETED}",
        select_list()
    );
    let mut stmt = conn.prepare(&sql)?;
    stmt.query_row([num_to_sql(mark_id), num_to_sql(media_id)], row_to_json)
        .optional()
}

/// `updateById(id, data)`: set type/text/time/end/tagId/mediaId/icon (each
/// `?? null`) on the matching row, returning the updated row. `id` is bound like
/// `findById`. The caller only reaches here after `findById` matched, so the row
/// exists; a non-match yields None (`.returning().get()` -> undefined).
pub fn update_by_id(
    conn: &Connection,
    id: f64,
    data: &Map<String, Value>,
) -> rusqlite::Result<Option<Value>> {
    let sql = format!(
        "UPDATE marks SET type = ?1, text = ?2, time = ?3, end = ?4, \
         tagId = ?5, mediaId = ?6, icon = ?7 WHERE id = ?8 RETURNING {}",
        select_list()
    );
    let params = rusqlite::params![
        field(data, "type"),
        field(data, "text"),
        field(data, "time"),
        field(data, "end"),
        field(data, "tagId"),
        field(data, "mediaId"),
        field(data, "icon"),
        num_to_sql(id),
    ];
    let mut stmt = conn.prepare(&sql)?;
    stmt.query_row(params, row_to_json).optional()
}

/// `convertMetaMarksToBookmarksByTagId(tagId, text)`: turn every mark attached
/// to `tagId` into a standalone bookmark —
/// `UPDATE marks SET type='bookmark', text=(text||null), tagId=NULL,
/// icon='bookmark' WHERE tagId = Number(tagId)`. JS `text || null` sends NULL for
/// an empty string. The id is bound as REAL (like better-sqlite3) so a
/// non-integral id matches nothing. Pure DB; no `updatedAt` bump.
pub fn convert_meta_marks_to_bookmarks_by_tag_id(
    conn: &Connection,
    tag_id: f64,
    text: &str,
) -> rusqlite::Result<()> {
    let text_param: Option<&str> = if text.is_empty() { None } else { Some(text) };
    conn.execute(
        "UPDATE marks SET type = 'bookmark', text = ?1, tagId = NULL, icon = 'bookmark' \
         WHERE tagId = ?2",
        rusqlite::params![text_param, SqlValue::Real(tag_id)],
    )?;
    Ok(())
}

/// Distinct non-null i64 values of `key` across the JSON mark rows.
fn distinct_ids(rows: &[Value], key: &str) -> Vec<i64> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for r in rows {
        if let Some(id) = r.get(key).and_then(Value::as_i64) {
            if seen.insert(id) {
                out.push(id);
            }
        }
    }
    out
}

/// Fetch the tag-id -> full-tag map plus the meta-id -> full-meta map covering
/// every tag those rows reference (the `tag.meta` embed source).
fn load_tags_and_metas(
    conn: &Connection,
    tag_ids: &[i64],
) -> rusqlite::Result<(HashMap<i64, Value>, HashMap<i64, Value>)> {
    let tag_by_id = tags::fetch_full_by_ids(conn, tag_ids)?;
    let meta_ids: Vec<i64> = {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for tag in tag_by_id.values() {
            if let Some(id) = tag.get("metaId").and_then(Value::as_i64) {
                if seen.insert(id) {
                    out.push(id);
                }
            }
        }
        out
    };
    let meta_by_id = meta::fetch_by_ids(conn, &meta_ids)?;
    Ok((tag_by_id, meta_by_id))
}

/// `findAllWithRelations`: non-deleted marks (rowid order), each as
/// `{...mark, tag: {...tag, meta}|null, media: projection|null}`.
pub fn find_all_with_relations(conn: &Connection) -> rusqlite::Result<Value> {
    let sql = format!("SELECT {} FROM marks WHERE {NOT_DELETED}", select_list());
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map([], row_to_json)?
        .collect::<rusqlite::Result<_>>()?;
    if rows.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }

    let tag_ids = distinct_ids(&rows, "tagId");
    let media_ids = distinct_ids(&rows, "mediaId");
    let (tag_by_id, meta_by_id) = load_tags_and_metas(conn, &tag_ids)?;
    let media_by_id = media::fetch_mark_projection_by_ids(conn, &media_ids)?;

    let out: Vec<Value> = rows
        .into_iter()
        .map(|row| {
            let mut obj = row.as_object().cloned().unwrap_or_default();

            // tag: row.tagId ? {...tag, meta} : null (missing tag -> null).
            let tag = obj
                .get("tagId")
                .and_then(Value::as_i64)
                .and_then(|id| tag_by_id.get(&id))
                .map(|tag| {
                    let mut t = tag.as_object().cloned().unwrap_or_default();
                    let meta_val = t
                        .get("metaId")
                        .and_then(Value::as_i64)
                        .map(|mid| meta_by_id.get(&mid).cloned().unwrap_or(Value::Null))
                        .unwrap_or(Value::Null);
                    t.insert("meta".into(), meta_val);
                    Value::Object(t)
                })
                .unwrap_or(Value::Null);
            obj.insert("tag".into(), tag);

            // media: row.mediaId ? projection ?? null : null.
            let media_val = obj
                .get("mediaId")
                .and_then(Value::as_i64)
                .map(|id| media_by_id.get(&id).cloned().unwrap_or(Value::Null))
                .unwrap_or(Value::Null);
            obj.insert("media".into(), media_val);

            Value::Object(obj)
        })
        .collect();

    Ok(Value::Array(out))
}

/// `findRandomWithRelations(limit)`: `SELECT * FROM marks ORDER BY RANDOM()
/// LIMIT ?`, then hydrate each as `{...mark, tag: {...tag, meta}|null,
/// media: projection|null}`. Note: unlike `findAllWithRelations`, Node's
/// `findRandomWithRelations` applies **no** `notDeleted` filter — it draws from
/// every marks row. `RANDOM()` is nondeterministic, so the row set / order
/// differs run to run (the harness compares by id-set + totals, like the
/// Mark-items shuffle).
pub fn find_random_with_relations(conn: &Connection, limit: i64) -> rusqlite::Result<Value> {
    let sql = format!("SELECT {} FROM marks ORDER BY RANDOM() LIMIT ?1", select_list());
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map([limit], row_to_json)?
        .collect::<rusqlite::Result<_>>()?;
    if rows.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }

    let tag_ids = distinct_ids(&rows, "tagId");
    let media_ids = distinct_ids(&rows, "mediaId");
    let (tag_by_id, meta_by_id) = load_tags_and_metas(conn, &tag_ids)?;
    let media_by_id = media::fetch_mark_projection_by_ids(conn, &media_ids)?;

    let out: Vec<Value> = rows
        .into_iter()
        .map(|row| {
            let mut obj = row.as_object().cloned().unwrap_or_default();

            let tag = obj
                .get("tagId")
                .and_then(Value::as_i64)
                .and_then(|id| tag_by_id.get(&id))
                .map(|tag| {
                    let mut t = tag.as_object().cloned().unwrap_or_default();
                    let meta_val = t
                        .get("metaId")
                        .and_then(Value::as_i64)
                        .map(|mid| meta_by_id.get(&mid).cloned().unwrap_or(Value::Null))
                        .unwrap_or(Value::Null);
                    t.insert("meta".into(), meta_val);
                    Value::Object(t)
                })
                .unwrap_or(Value::Null);
            obj.insert("tag".into(), tag);

            let media_val = obj
                .get("mediaId")
                .and_then(Value::as_i64)
                .map(|id| media_by_id.get(&id).cloned().unwrap_or(Value::Null))
                .unwrap_or(Value::Null);
            obj.insert("media".into(), media_val);

            Value::Object(obj)
        })
        .collect();

    Ok(Value::Array(out))
}

/// `countAll()`: `SELECT COUNT(*) FROM marks WHERE notDeleted`
/// (`notDeleted = deletedAt IS NULL OR deletedAt = ''`).
pub fn count_all(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row(
        &format!("SELECT COUNT(*) FROM marks WHERE {NOT_DELETED}"),
        [],
        |row| row.get(0),
    )
}

/// `countByIds(ids)` — how many of `ids` exist as marks. Node dedups + keeps only
/// finite ids > 0, then sums `count(*)` over chunked `IN` queries (no `notDeleted`
/// filter). The per-chunk sum equals a single query's count. Empty set -> 0.
pub fn count_by_ids(conn: &Connection, ids: &[i64]) -> rusqlite::Result<i64> {
    let mut unique: Vec<i64> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for &id in ids {
        if id > 0 && seen.insert(id) {
            unique.push(id);
        }
    }
    if unique.is_empty() {
        return Ok(0);
    }
    let mut total: i64 = 0;
    for chunk in unique.chunks(900) {
        let ph = vec!["?"; chunk.len()].join(", ");
        let sql = format!("SELECT COUNT(*) FROM marks WHERE id IN ({ph})");
        let mut stmt = conn.prepare(&sql)?;
        let c: i64 = stmt.query_row(rusqlite::params_from_iter(chunk.iter()), |r| r.get(0))?;
        total += c;
    }
    Ok(total)
}

/// `findNextWithMediaAfterId(lastId)` — the lowest-id mark whose `id > lastId`
/// (NO `notDeleted` filter, so soft-deleted marks are included), hydrated as
/// `{...mark, media: {id,path,name,basename,ext,mediaTypeId}|null}`. When the mark
/// has no `mediaId`, `media` is null. Returns `None` when no mark is left.
pub fn find_next_with_media_after_id(
    conn: &Connection,
    last_id: i64,
) -> rusqlite::Result<Option<Value>> {
    let sql = format!(
        "SELECT {} FROM marks WHERE id > ?1 ORDER BY id ASC LIMIT 1",
        select_list()
    );
    let mark = {
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query_map([last_id], row_to_json)?;
        match rows.next() {
            Some(r) => r?,
            None => return Ok(None),
        }
    };
    let mut obj = match mark {
        Value::Object(m) => m,
        other => return Ok(Some(other)),
    };
    let media_id = obj.get("mediaId").and_then(|v| v.as_i64());
    let media_val = match media_id {
        Some(mid) => {
            let cols = "\"id\", \"path\", \"name\", \"basename\", \"ext\", \"mediaTypeId\"";
            let keys = ["id", "path", "name", "basename", "ext", "mediaTypeId"];
            let msql = format!("SELECT {cols} FROM media WHERE id = ?1");
            let mut mstmt = conn.prepare(&msql)?;
            let mut mrows = mstmt.query_map([mid], |row| {
                let mut mo = Map::new();
                for (idx, key) in keys.iter().enumerate() {
                    let v = match row.get::<_, SqlValue>(idx)? {
                        SqlValue::Null => Value::Null,
                        SqlValue::Integer(n) => Value::from(n),
                        SqlValue::Real(f) => serde_json::Number::from_f64(f)
                            .map(Value::Number)
                            .unwrap_or(Value::Null),
                        SqlValue::Text(s) => Value::String(s),
                        SqlValue::Blob(_) => Value::Null,
                    };
                    mo.insert((*key).to_string(), v);
                }
                Ok(Value::Object(mo))
            })?;
            match mrows.next() {
                Some(r) => r?,
                None => Value::Null,
            }
        }
        None => Value::Null,
    };
    obj.insert("media".to_string(), media_val);
    Ok(Some(Value::Object(obj)))
}

/// `findByIdsWithRelations(ids)`: fetch the (unique) rows for `ids`, hydrate each
/// as `{...mark, tag: {...tag, meta}|null, media: projection|null}`, then return
/// them in the original `ids` order (an id with no matching row is dropped, and a
/// repeated id yields the mark again — mirroring Node's
/// `ids.map(id => byId.get(id)).filter(mark => mark != null)`). `ids` are already
/// the finite page ids from `queryMarkPageIds`, so no extra finiteness filter is
/// needed beyond de-duplicating the fetch set.
pub fn find_by_ids_with_relations(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<Value>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    // unique = [...new Set(ids.filter(isFinite))] (for the inArray fetch).
    let mut seen = std::collections::HashSet::new();
    let unique: Vec<i64> = ids.iter().copied().filter(|id| seen.insert(*id)).collect();
    if unique.is_empty() {
        return Ok(Vec::new());
    }

    let placeholders: Vec<String> = (1..=unique.len()).map(|i| format!("?{i}")).collect();
    let sql = format!(
        "SELECT {} FROM marks WHERE id IN ({})",
        select_list(),
        placeholders.join(", ")
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map(rusqlite::params_from_iter(unique.iter()), row_to_json)?
        .collect::<rusqlite::Result<_>>()?;

    let tag_ids = distinct_ids(&rows, "tagId");
    let media_ids = distinct_ids(&rows, "mediaId");
    let (tag_by_id, meta_by_id) = load_tags_and_metas(conn, &tag_ids)?;
    let media_by_id = media::fetch_mark_projection_by_ids(conn, &media_ids)?;

    // byId map (same hydration as find_all_with_relations).
    let mut by_id: HashMap<i64, Value> = HashMap::new();
    for row in rows {
        let mut obj = row.as_object().cloned().unwrap_or_default();
        let id = obj.get("id").and_then(Value::as_i64);

        let tag = obj
            .get("tagId")
            .and_then(Value::as_i64)
            .and_then(|tid| tag_by_id.get(&tid))
            .map(|tag| {
                let mut t = tag.as_object().cloned().unwrap_or_default();
                let meta_val = t
                    .get("metaId")
                    .and_then(Value::as_i64)
                    .map(|mid| meta_by_id.get(&mid).cloned().unwrap_or(Value::Null))
                    .unwrap_or(Value::Null);
                t.insert("meta".into(), meta_val);
                Value::Object(t)
            })
            .unwrap_or(Value::Null);
        obj.insert("tag".into(), tag);

        let media_val = obj
            .get("mediaId")
            .and_then(Value::as_i64)
            .map(|mid| media_by_id.get(&mid).cloned().unwrap_or(Value::Null))
            .unwrap_or(Value::Null);
        obj.insert("media".into(), media_val);

        if let Some(id) = id {
            by_id.insert(id, Value::Object(obj));
        }
    }

    let out: Vec<Value> = ids.iter().filter_map(|id| by_id.get(id).cloned()).collect();
    Ok(out)
}

/// `findAllForVideo(mediaId)`: a media's non-deleted marks ordered by time ASC,
/// each as `{...mark, 'tag.name', 'tag.color', 'tag.metaId', meta}`.
pub fn find_all_for_video(conn: &Connection, media_id: i64) -> rusqlite::Result<Value> {
    let sql = format!(
        "SELECT {} FROM marks WHERE mediaId = ?1 AND {NOT_DELETED} ORDER BY time ASC",
        select_list()
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map([media_id], row_to_json)?
        .collect::<rusqlite::Result<_>>()?;

    let tag_ids = distinct_ids(&rows, "tagId");
    let (tag_by_id, meta_by_id) = load_tags_and_metas(conn, &tag_ids)?;

    let out: Vec<Value> = rows
        .into_iter()
        .map(|row| {
            let mut obj = row.as_object().cloned().unwrap_or_default();
            let tag = obj
                .get("tagId")
                .and_then(Value::as_i64)
                .and_then(|id| tag_by_id.get(&id));

            // tag?.X ?? null
            let (name, color, meta_id_val) = match tag {
                Some(t) => (
                    t.get("name").cloned().unwrap_or(Value::Null),
                    t.get("color").cloned().unwrap_or(Value::Null),
                    t.get("metaId").cloned().unwrap_or(Value::Null),
                ),
                None => (Value::Null, Value::Null, Value::Null),
            };
            // meta: tag?.metaId ? metaById.get ?? null : null
            let meta_val = tag
                .and_then(|t| t.get("metaId").and_then(Value::as_i64))
                .map(|mid| meta_by_id.get(&mid).cloned().unwrap_or(Value::Null))
                .unwrap_or(Value::Null);

            obj.insert("tag.name".into(), name);
            obj.insert("tag.color".into(), color);
            obj.insert("tag.metaId".into(), meta_id_val);
            obj.insert("meta".into(), meta_val);
            Value::Object(obj)
        })
        .collect();

    Ok(Value::Array(out))
}

// ---------------------------------------------------------------------------
// Clip queries (POST /api/Mark/clips)
// ---------------------------------------------------------------------------

/// JS `Number(value)` over a stored cell: null -> 0, numbers pass through, text
/// coerces (empty -> 0, non-numeric -> NaN), blob -> NaN.
fn js_number_sql(v: &SqlValue) -> f64 {
    match v {
        SqlValue::Null => 0.0,
        SqlValue::Integer(n) => *n as f64,
        SqlValue::Real(f) => *f,
        SqlValue::Text(s) => js_string_to_number(s).unwrap_or(f64::NAN),
        SqlValue::Blob(_) => f64::NAN,
    }
}

/// `JSON.stringify(Number)`: NaN / ±Infinity -> null, an integral value ->
/// an integer token, else a float.
fn js_number_to_json(x: f64) -> Value {
    if !x.is_finite() {
        return Value::Null;
    }
    if x.fract() == 0.0 && x.abs() < 9.007_199_254_740_992e15 {
        Value::from(x as i64)
    } else {
        serde_json::Number::from_f64(x)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

/// Pass a stored cell straight through to JSON as better-sqlite3 hands it to JS:
/// null -> null, integer -> integer, real -> number (NaN-safe), text -> string,
/// blob -> null.
fn sql_to_json(v: &SqlValue) -> Value {
    match v {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(n) => Value::from(*n),
        SqlValue::Real(f) => js_number_to_json(*f),
        SqlValue::Text(s) => Value::String(s.clone()),
        SqlValue::Blob(_) => Value::Null,
    }
}

/// JS truthiness of a stored cell (drives `row.name || row.basename`): null,
/// empty string, 0 and NaN are falsy; everything else is truthy.
fn js_truthy(v: &SqlValue) -> bool {
    match v {
        SqlValue::Null => false,
        SqlValue::Integer(n) => *n != 0,
        SqlValue::Real(f) => *f != 0.0 && !f.is_nan(),
        SqlValue::Text(s) => !s.is_empty(),
        SqlValue::Blob(_) => true,
    }
}

/// better-sqlite3 bind of a JS number: an integral value binds as INTEGER, any
/// other finite value as REAL. (Non-finite never reaches here.)
fn num_to_sql(n: f64) -> SqlValue {
    if n.fract() == 0.0 && n.abs() < 9.007_199_254_740_992e15 {
        SqlValue::Integer(n as i64)
    } else {
        SqlValue::Real(n)
    }
}

/// `mapClipRow`: projected row (markId, time, end, mediaId, path, name,
/// basename, mediaTypeId) -> the clip object, in key order
/// id, markId, path, name?, basename?, mediaTypeId?, segmentStart, segmentEnd,
/// time. `name` is `row.name || row.basename || undefined`; `basename` and
/// `mediaTypeId` are `?? undefined` (the key is dropped when nullish).
fn map_clip_row(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mark_id = row.get::<_, SqlValue>(0)?;
    let time = row.get::<_, SqlValue>(1)?;
    let end = row.get::<_, SqlValue>(2)?;
    let media_id = row.get::<_, SqlValue>(3)?;
    let path = row.get::<_, SqlValue>(4)?;
    let name = row.get::<_, SqlValue>(5)?;
    let basename = row.get::<_, SqlValue>(6)?;
    let media_type_id = row.get::<_, SqlValue>(7)?;

    // segmentStart = Number(time) || 0 (0 and NaN both collapse to 0).
    let seg_start_num = {
        let n = js_number_sql(&time);
        if n == 0.0 || n.is_nan() {
            0.0
        } else {
            n
        }
    };
    let seg_start = js_number_to_json(seg_start_num);
    let seg_end = js_number_to_json(js_number_sql(&end));

    let mut obj = Map::new();
    obj.insert("id".into(), sql_to_json(&media_id));
    obj.insert("markId".into(), sql_to_json(&mark_id));
    obj.insert("path".into(), sql_to_json(&path));
    // name: row.name || row.basename || undefined
    if js_truthy(&name) {
        obj.insert("name".into(), sql_to_json(&name));
    } else if js_truthy(&basename) {
        obj.insert("name".into(), sql_to_json(&basename));
    }
    // basename: row.basename ?? undefined
    if !matches!(basename, SqlValue::Null) {
        obj.insert("basename".into(), sql_to_json(&basename));
    }
    // mediaTypeId: row.mediaTypeId ?? undefined
    if !matches!(media_type_id, SqlValue::Null) {
        obj.insert("mediaTypeId".into(), sql_to_json(&media_type_id));
    }
    obj.insert("segmentStart".into(), seg_start.clone());
    obj.insert("segmentEnd".into(), seg_end);
    obj.insert("time".into(), seg_start);
    Ok(Value::Object(obj))
}

/// Dedup finite, > 0 ids preserving first-seen order (JS `[...new Set(...)]`).
fn dedup_positive(ids: &[f64]) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for &id in ids {
        if id.is_finite() && id > 0.0 && !out.iter().any(|&e| e == id) {
            out.push(id);
        }
    }
    out
}

/// `countClipsByTagId`: non-deleted clips (end present) for a tag.
pub fn count_clips_by_tag_id(conn: &Connection, tag_id: f64) -> rusqlite::Result<i64> {
    let sql = format!(
        "SELECT COUNT(*) FROM marks \
         INNER JOIN media ON media.id = marks.mediaId \
         WHERE marks.tagId = ?1 AND marks.end IS NOT NULL AND {NOT_DELETED_MARKS}"
    );
    conn.query_row(&sql, [num_to_sql(tag_id)], |r| r.get(0))
}

/// `countClipsByMarkIds`: non-deleted clips (end present) among the given mark
/// ids. Empty (after dedup to finite > 0) -> 0.
pub fn count_clips_by_mark_ids(conn: &Connection, mark_ids: &[f64]) -> rusqlite::Result<i64> {
    let ids = dedup_positive(mark_ids);
    if ids.is_empty() {
        return Ok(0);
    }
    let placeholders = (1..=ids.len())
        .map(|i| format!("?{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT COUNT(*) FROM marks \
         INNER JOIN media ON media.id = marks.mediaId \
         WHERE marks.id IN ({placeholders}) AND marks.end IS NOT NULL AND {NOT_DELETED_MARKS}"
    );
    let params: Vec<SqlValue> = ids.iter().map(|&n| num_to_sql(n)).collect();
    conn.query_row(
        &sql,
        rusqlite::params_from_iter(params.iter()),
        |r| r.get(0),
    )
}

/// ORDER BY clause for a non-shuffle clip query.
const CLIP_ORDER_TIME: &str =
    "marks.time ASC, LOWER(COALESCE(media.name, media.basename, '')), marks.id ASC";

/// Append the shared LIMIT/OFFSET tail (matching the Node cap rules) and bind
/// values. `limit` / `offset` are `Some` only when finite and > 0.
fn push_limit_offset(sql: &mut String, params: &mut Vec<SqlValue>, limit: Option<f64>, offset: Option<f64>) {
    let has_limit = limit.is_some();
    let has_offset = offset.is_some();
    if has_limit || has_offset {
        let eff = match limit {
            Some(l) => (l.floor() as i64).min(10000),
            None => 10000,
        };
        sql.push_str(&format!(" LIMIT ?{}", params.len() + 1));
        params.push(SqlValue::Integer(eff));
    }
    if let Some(o) = offset {
        sql.push_str(&format!(" OFFSET ?{}", params.len() + 1));
        params.push(SqlValue::Integer(o.floor() as i64));
    }
}

/// `findClipsByTagId`: tag-scoped clips. `sort` is `shuffle` or (anything else)
/// `time` — selection has no meaning without an explicit id order.
pub fn find_clips_by_tag_id(
    conn: &Connection,
    tag_id: f64,
    sort: &str,
    limit: Option<f64>,
    offset: Option<f64>,
) -> rusqlite::Result<Vec<Value>> {
    let order = if sort == "shuffle" {
        "RANDOM()".to_string()
    } else {
        CLIP_ORDER_TIME.to_string()
    };
    let mut sql = format!(
        "SELECT {CLIP_SELECT} FROM marks \
         INNER JOIN media ON media.id = marks.mediaId \
         WHERE marks.tagId = ?1 AND marks.end IS NOT NULL AND {NOT_DELETED_MARKS} \
         ORDER BY {order}"
    );
    let mut params: Vec<SqlValue> = vec![num_to_sql(tag_id)];
    push_limit_offset(&mut sql, &mut params, limit, offset);
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), map_clip_row)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

/// `findClipsByMarkIds`: clips for the given mark ids. `time` / `shuffle` sort
/// and page in SQL; `selection` fetches unordered then reorders in memory by the
/// caller's id order (then offset-slices, then limit-truncates).
pub fn find_clips_by_mark_ids(
    conn: &Connection,
    mark_ids: &[f64],
    sort: &str,
    limit: Option<f64>,
    offset: Option<f64>,
) -> rusqlite::Result<Vec<Value>> {
    let ordered_ids = dedup_positive(mark_ids);
    if ordered_ids.is_empty() {
        return Ok(Vec::new());
    }

    let placeholders = (1..=ordered_ids.len())
        .map(|i| format!("?{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let base = format!(
        "SELECT {CLIP_SELECT} FROM marks \
         INNER JOIN media ON media.id = marks.mediaId \
         WHERE marks.id IN ({placeholders}) AND marks.end IS NOT NULL AND {NOT_DELETED_MARKS}"
    );
    let id_params: Vec<SqlValue> = ordered_ids.iter().map(|&n| num_to_sql(n)).collect();

    if sort != "selection" {
        let order = if sort == "shuffle" {
            "RANDOM()".to_string()
        } else {
            CLIP_ORDER_TIME.to_string()
        };
        let mut sql = format!("{base} ORDER BY {order}");
        let mut params = id_params;
        push_limit_offset(&mut sql, &mut params, limit, offset);
        let mut stmt = conn.prepare(&sql)?;
        let rows: Vec<Value> = stmt
            .query_map(rusqlite::params_from_iter(params.iter()), map_clip_row)?
            .collect::<rusqlite::Result<_>>()?;
        return Ok(rows);
    }

    // selection: fetch unordered, key by markId, then replay the id order.
    let mut stmt = conn.prepare(&base)?;
    let clips: Vec<Value> = stmt
        .query_map(rusqlite::params_from_iter(id_params.iter()), map_clip_row)?
        .collect::<rusqlite::Result<_>>()?;
    let mut by_mark_id: HashMap<i64, Value> = HashMap::new();
    for clip in clips {
        if let Some(mid) = clip.get("markId").and_then(Value::as_i64) {
            by_mark_id.entry(mid).or_insert(clip);
        }
    }
    let mut ordered: Vec<Value> = ordered_ids
        .iter()
        .filter_map(|&id| {
            // Only an integral id can equal an integer markId (JS ===).
            if id.fract() == 0.0 {
                by_mark_id.get(&(id as i64)).cloned()
            } else {
                None
            }
        })
        .collect();

    if let Some(o) = offset {
        let start = (o.floor() as usize).min(ordered.len());
        ordered = ordered.split_off(start);
    }
    if let Some(l) = limit {
        let cap = (l.floor() as i64).min(10000).max(0) as usize;
        ordered.truncate(cap);
    } else if offset.is_some() {
        ordered.truncate(10000);
    }
    Ok(ordered)
}
