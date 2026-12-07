//! `tagsInFolders` join table repository — a faithful port of
//! `api/db/repositories/tagsInFolders.ts` (the subset reached by the
//! TagsInFolder routes).
//!
//! Composite primary key (folderId, tagId, metaId). `hydrateTagRows` embeds,
//! under `tag`, the tag summary `{ name, color, metaId, id, meta }`, where
//! `meta` is the tag's meta mini projection `{ id, name, icon }` (or null) —
//! the same shape as tagsInTags.
//!
//! `findAllWithTags` (GET /list) is ported, including its
//! `path.localeCompare(...)` sort (ICU collation via `services::locale_collate`).
//! `deleteByFolderId` / `reassignFolderId` are not reached by these
//! routes (the folderPaths repo does its own merge) and are omitted.

use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::repositories::folder_paths::{self as folders, FolderResult};
use crate::repositories::{meta, tags};
use crate::services::locale_collate;

const COLS: &str = "folderId, tagId, metaId";

fn int_or_null(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Value> {
    Ok(match row.get::<_, Option<i64>>(idx)? {
        Some(n) => Value::from(n),
        None => Value::Null,
    })
}

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    obj.insert("folderId".into(), int_or_null(row, 0)?);
    obj.insert("tagId".into(), int_or_null(row, 1)?);
    obj.insert("metaId".into(), int_or_null(row, 2)?);
    Ok(Value::Object(obj))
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

/// `hydrateTagRows`: attach each row's tag summary (and its meta mini
/// projection) under `tag`. Row order is preserved; the tag/meta lookups are
/// order-independent.
fn hydrate_tag_rows(conn: &Connection, rows: Vec<Value>) -> rusqlite::Result<Vec<Value>> {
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
    Ok(out)
}

fn select_one(
    conn: &Connection,
    folder_id: i64,
    tag_id: i64,
    meta_id: i64,
) -> FolderResult<Option<Value>> {
    let sql =
        format!("SELECT {COLS} FROM tagsInFolders WHERE folderId = ?1 AND tagId = ?2 AND metaId = ?3");
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([folder_id, tag_id, meta_id], row_to_json) {
        Ok(v) => Ok(Some(v)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// `bulkCreate`: for each item find-or-create its folder, dedupe by
/// (folderId, tagId, metaId) in insertion order, then chunk-insert
/// (ON CONFLICT DO NOTHING) and return the inserted rows.
pub fn bulk_create(conn: &Connection, items: &[(String, i64, i64)]) -> FolderResult<Value> {
    if items.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }
    let mut seen = std::collections::HashSet::new();
    let mut unique: Vec<(i64, i64, i64)> = Vec::new();
    for (path, tag_id, meta_id) in items {
        let folder = folders::find_or_create_by_path(conn, path)?;
        let key = (folder.id, *tag_id, *meta_id);
        if seen.insert(key) {
            unique.push(key);
        }
    }
    let mut out: Vec<Value> = Vec::new();
    for chunk in unique.chunks(200) {
        let tuples: Vec<String> = (0..chunk.len()).map(|_| "(?, ?, ?)".to_string()).collect();
        let sql = format!(
            "INSERT INTO tagsInFolders (folderId, tagId, metaId) VALUES {} \
             ON CONFLICT DO NOTHING RETURNING {COLS}",
            tuples.join(", ")
        );
        let mut params: Vec<i64> = Vec::with_capacity(chunk.len() * 3);
        for (f, t, m) in chunk {
            params.push(*f);
            params.push(*t);
            params.push(*m);
        }
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), row_to_json)?;
        for r in rows {
            out.push(r?);
        }
    }
    Ok(Value::Array(out))
}

/// `findOrCreate`: existing -> (row, false); else insert -> (row, true); raced
/// insert -> re-select -> (row, false).
pub fn find_or_create(
    conn: &Connection,
    folder_path: &str,
    tag_id: i64,
    meta_id: i64,
) -> FolderResult<(Value, bool)> {
    let folder = folders::find_or_create_by_path(conn, folder_path)?;
    if let Some(row) = select_one(conn, folder.id, tag_id, meta_id)? {
        return Ok((row, false));
    }
    let insert = format!(
        "INSERT INTO tagsInFolders (folderId, tagId, metaId) VALUES (?1, ?2, ?3) \
         ON CONFLICT DO NOTHING RETURNING {COLS}"
    );
    let mut stmt = conn.prepare(&insert)?;
    match stmt.query_row([folder.id, tag_id, meta_id], row_to_json) {
        Ok(row) => Ok((row, true)),
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            let raced = select_one(conn, folder.id, tag_id, meta_id)?.unwrap_or(Value::Null);
            Ok((raced, false))
        }
        Err(e) => Err(e.into()),
    }
}

/// `findAllByPath`: the hydrated tag rows for a single folder path (empty array
/// when the folder is unknown).
pub fn find_all_by_path(conn: &Connection, folder_path: &str) -> FolderResult<Value> {
    let folder = match folders::find_by_path(conn, folder_path)? {
        Some(f) => f,
        None => return Ok(Value::Array(Vec::new())),
    };
    let sql = format!("SELECT {COLS} FROM tagsInFolders WHERE folderId = ?1");
    let rows: Vec<Value> = {
        let mut stmt = conn.prepare(&sql)?;
        let mapped = stmt.query_map([folder.id], row_to_json)?;
        let mut v = Vec::new();
        for r in mapped {
            v.push(r?);
        }
        v
    };
    Ok(Value::Array(hydrate_tag_rows(conn, rows)?))
}

/// `findAllByPaths`: a map keyed by each resolved folder path (in the
/// folders-query order) to its hydrated tag rows. Empty object when no folders
/// resolve.
pub fn find_all_by_paths(conn: &Connection, paths: &[String]) -> FolderResult<Value> {
    let folder_rows = folders::find_all_by_paths(conn, paths)?;
    if folder_rows.is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    let folder_ids: Vec<i64> = folder_rows.iter().map(|f| f.id).collect();
    let ph = vec!["?"; folder_ids.len()].join(", ");
    let sql = format!("SELECT {COLS} FROM tagsInFolders WHERE folderId IN ({ph})");
    let rows: Vec<Value> = {
        let mut stmt = conn.prepare(&sql)?;
        let mapped = stmt.query_map(rusqlite::params_from_iter(folder_ids.iter()), row_to_json)?;
        let mut v = Vec::new();
        for r in mapped {
            v.push(r?);
        }
        v
    };
    let hydrated = hydrate_tag_rows(conn, rows)?;

    let mut by_folder: std::collections::HashMap<i64, Vec<Value>> = std::collections::HashMap::new();
    for row in hydrated {
        if let Some(fid) = row.get("folderId").and_then(Value::as_i64) {
            by_folder.entry(fid).or_default().push(row);
        }
    }
    let mut result = Map::new();
    for folder in &folder_rows {
        let list = by_folder.remove(&folder.id).unwrap_or_default();
        result.insert(folder.path.clone(), Value::Array(list));
    }
    Ok(Value::Object(result))
}

/// `findAllWithTags` (GET /list): every folder that has at least one tag, as
/// `{ id, path, tags }`, sorted (stable) by `a.path.localeCompare(b.path)`.
pub fn find_all_with_tags(conn: &Connection) -> FolderResult<Value> {
    let folder_rows = folders::find_all(conn)?;
    if folder_rows.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }
    let folder_ids: Vec<i64> = folder_rows.iter().map(|f| f.id).collect();
    let ph = vec!["?"; folder_ids.len()].join(", ");
    let sql = format!("SELECT {COLS} FROM tagsInFolders WHERE folderId IN ({ph})");
    let rows: Vec<Value> = {
        let mut stmt = conn.prepare(&sql)?;
        let mapped = stmt.query_map(rusqlite::params_from_iter(folder_ids.iter()), row_to_json)?;
        let mut v = Vec::new();
        for r in mapped {
            v.push(r?);
        }
        v
    };
    if rows.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }
    let hydrated = hydrate_tag_rows(conn, rows)?;

    let mut by_folder: std::collections::HashMap<i64, Vec<Value>> = std::collections::HashMap::new();
    for row in hydrated {
        if let Some(fid) = row.get("folderId").and_then(Value::as_i64) {
            by_folder.entry(fid).or_default().push(row);
        }
    }

    // folders.map(...).filter(tags.length > 0).sort(path)
    let mut out: Vec<(String, Value)> = Vec::new();
    for folder in &folder_rows {
        let list = by_folder.remove(&folder.id).unwrap_or_default();
        if list.is_empty() {
            continue;
        }
        let mut obj = Map::new();
        obj.insert("id".into(), Value::from(folder.id));
        obj.insert("path".into(), Value::from(folder.path.clone()));
        obj.insert("tags".into(), Value::Array(list));
        out.push((folder.path.clone(), Value::Object(obj)));
    }
    out.sort_by(|a, b| locale_collate::locale_compare(&a.0, &b.0));
    Ok(Value::Array(out.into_iter().map(|(_, v)| v).collect()))
}

/// `deleteOne(folderPath, tagId)`: all metaIds for that folder/tag (no-op when
/// the folder is unknown).
pub fn delete_one(conn: &Connection, folder_path: &str, tag_id: i64) -> FolderResult<()> {
    if let Some(folder) = folders::find_by_path(conn, folder_path)? {
        conn.execute(
            "DELETE FROM tagsInFolders WHERE folderId = ?1 AND tagId = ?2",
            [folder.id, tag_id],
        )?;
    }
    Ok(())
}

/// `deleteByPathAndMeta(folderPath, metaId)` (no-op when the folder is unknown).
pub fn delete_by_path_and_meta(
    conn: &Connection,
    folder_path: &str,
    meta_id: i64,
) -> FolderResult<()> {
    if let Some(folder) = folders::find_by_path(conn, folder_path)? {
        conn.execute(
            "DELETE FROM tagsInFolders WHERE folderId = ?1 AND metaId = ?2",
            [folder.id, meta_id],
        )?;
    }
    Ok(())
}

/// `clearAllByPath`: delete all tag links for the folder and the folderPaths row
/// itself. Returns whether a folder row existed.
pub fn clear_all_by_path(conn: &Connection, folder_path: &str) -> FolderResult<bool> {
    let folder = match folders::find_by_path(conn, folder_path)? {
        Some(f) => f,
        None => return Ok(false),
    };
    conn.execute("DELETE FROM tagsInFolders WHERE folderId = ?1", [folder.id])?;
    folders::delete_by_id(conn, folder.id)?;
    Ok(true)
}

/// `replaceForPathAndMeta`: find-or-create the folder, drop its links for this
/// meta, then insert the deduped, truthy tag ids (ON CONFLICT DO NOTHING) and
/// return the inserted rows. `tag_ids` carries the controller's
/// `tagIds.map(Number)` results; `filter(Boolean)` drops 0 / NaN, and the Set
/// dedupes in insertion order. Tag ids are integral in practice; an integral
/// value binds as INTEGER so RETURNING matches the stored row.
pub fn replace_for_path_and_meta(
    conn: &Connection,
    folder_path: &str,
    meta_id: i64,
    tag_ids: &[f64],
) -> FolderResult<Value> {
    let folder = folders::find_or_create_by_path(conn, folder_path)?;
    conn.execute(
        "DELETE FROM tagsInFolders WHERE folderId = ?1 AND metaId = ?2",
        [folder.id, meta_id],
    )?;

    // uniqueTagIds = [...new Set(tagIds.map(Number).filter(Boolean))]
    let mut unique: Vec<f64> = Vec::new();
    for &v in tag_ids {
        if v == 0.0 || v.is_nan() {
            continue;
        }
        if !unique.iter().any(|&u| u == v) {
            unique.push(v);
        }
    }
    if unique.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }

    let tuples: Vec<String> = (0..unique.len()).map(|_| "(?, ?, ?)".to_string()).collect();
    let sql = format!(
        "INSERT INTO tagsInFolders (folderId, tagId, metaId) VALUES {} \
         ON CONFLICT DO NOTHING RETURNING {COLS}",
        tuples.join(", ")
    );
    let mut params: Vec<rusqlite::types::Value> = Vec::with_capacity(unique.len() * 3);
    for &tag_id in &unique {
        params.push(rusqlite::types::Value::Integer(folder.id));
        // Match better-sqlite3: an integral JS number binds as INTEGER.
        if tag_id.is_finite() && tag_id.fract() == 0.0 {
            params.push(rusqlite::types::Value::Integer(tag_id as i64));
        } else {
            params.push(rusqlite::types::Value::Real(tag_id));
        }
        params.push(rusqlite::types::Value::Integer(meta_id));
    }
    let mut out: Vec<Value> = Vec::new();
    {
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), row_to_json)?;
        for r in rows {
            out.push(r?);
        }
    }
    Ok(Value::Array(out))
}
