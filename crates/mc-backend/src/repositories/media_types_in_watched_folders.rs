//! `mediaTypesInWatchedFolders` table repository — a faithful port of
//! `findAllWithRelations` from
//! `api/db/repositories/mediaTypesInWatchedFolders.ts`. Each link is embedded
//! with its media type (or null) and its public watched-folder (parsed
//! `excludedPaths`); links whose folder is missing are dropped. The findOrCreate
//! helper is not ported yet (no controller endpoint needs it).

use std::collections::HashMap;

use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::repositories::media_types;

/// `parseExcludedPathsJson` for a text column: null/blank -> []; a JSON string
/// array -> its non-blank string items; anything else (non-array / parse error)
/// -> [].
fn parse_excluded_paths(raw: Option<String>) -> Value {
    let s = match raw {
        Some(s) => s,
        None => return Value::Array(Vec::new()),
    };
    if s.trim().is_empty() {
        return Value::Array(Vec::new());
    }
    match serde_json::from_str::<Value>(&s) {
        Ok(Value::Array(a)) => Value::Array(
            a.into_iter()
                .filter(|it| matches!(it, Value::String(x) if !x.trim().is_empty()))
                .collect(),
        ),
        _ => Value::Array(Vec::new()),
    }
}

/// Serialize a `watchedFolders` row to its public shape (drizzle schema key
/// order, with `excludedPaths` parsed to an array). `watch` is boolean-mode:
/// NULL -> null, 1 -> true, anything else -> false.
fn folder_to_public(row: &rusqlite::Row) -> rusqlite::Result<(i64, Value)> {
    let id: i64 = row.get(0)?;
    let mut obj = Map::new();
    obj.insert("id".into(), Value::from(id));
    obj.insert(
        "path".into(),
        match row.get::<_, Option<String>>(1)? {
            Some(s) => Value::String(s),
            None => Value::Null,
        },
    );
    obj.insert(
        "name".into(),
        match row.get::<_, Option<String>>(2)? {
            Some(s) => Value::String(s),
            None => Value::Null,
        },
    );
    obj.insert(
        "watch".into(),
        match row.get::<_, Option<i64>>(3)? {
            Some(n) => Value::Bool(n == 1),
            None => Value::Null,
        },
    );
    obj.insert(
        "icon".into(),
        match row.get::<_, Option<String>>(4)? {
            Some(s) => Value::String(s),
            None => Value::Null,
        },
    );
    obj.insert("excludedPaths".into(), parse_excluded_paths(row.get::<_, Option<String>>(5)?));
    obj.insert(
        "createdAt".into(),
        match row.get::<_, Option<String>>(6)? {
            Some(s) => Value::String(s),
            None => Value::Null,
        },
    );
    obj.insert(
        "updatedAt".into(),
        match row.get::<_, Option<String>>(7)? {
            Some(s) => Value::String(s),
            None => Value::Null,
        },
    );
    Ok((id, Value::Object(obj)))
}

/// `findOrCreate(folderId, mediaTypeId)` (api/db/repositories/
/// mediaTypesInWatchedFolders.ts): return `created=false` when a link already
/// exists for the pair, else insert it and return `created=true`. A plain
/// insert (no conflict handling), as in the Node repo.
pub fn find_or_create(
    conn: &Connection,
    folder_id: i64,
    media_type_id: i64,
) -> rusqlite::Result<bool> {
    let existing: Option<i64> = conn
        .query_row(
            "SELECT folderId FROM mediaTypesInWatchedFolders \
             WHERE folderId = ?1 AND mediaTypeId = ?2",
            [folder_id, media_type_id],
            |r| r.get(0),
        )
        .ok();
    if existing.is_some() {
        return Ok(false);
    }
    conn.execute(
        "INSERT INTO mediaTypesInWatchedFolders (folderId, mediaTypeId) VALUES (?1, ?2)",
        [folder_id, media_type_id],
    )?;
    Ok(true)
}

/// `findAllWithRelations`: every link joined with its media type and public
/// watched folder; links referencing a missing folder are dropped. Links keep
/// their table (rowid) order.
pub fn find_all_with_relations(conn: &Connection) -> rusqlite::Result<Value> {
    // links, rowid order (drizzle select().all() with no orderBy)
    let links: Vec<(i64, i64)> = {
        let mut stmt =
            conn.prepare("SELECT folderId, mediaTypeId FROM mediaTypesInWatchedFolders")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };

    // watched folders -> id -> public
    let folder_by_id: HashMap<i64, Value> = {
        let mut stmt = conn.prepare(
            "SELECT id, path, name, watch, icon, excludedPaths, createdAt, updatedAt \
             FROM watchedFolders",
        )?;
        let rows = stmt.query_map([], folder_to_public)?;
        let mut map = HashMap::new();
        for r in rows {
            let (id, v) = r?;
            map.insert(id, v);
        }
        map
    };

    // media types -> id -> row (reuse the mediaTypes serialization)
    let mt_by_id: HashMap<i64, Value> = {
        let mut map = HashMap::new();
        if let Value::Array(arr) = media_types::find_all(conn)? {
            for row in arr {
                if let Some(id) = row.get("id").and_then(Value::as_i64) {
                    map.insert(id, row);
                }
            }
        }
        map
    };

    let mut out: Vec<Value> = Vec::new();
    for (folder_id, media_type_id) in links {
        let watched_folder = match folder_by_id.get(&folder_id) {
            Some(v) => v.clone(),
            None => continue,
        };
        let media_type = mt_by_id.get(&media_type_id).cloned().unwrap_or(Value::Null);
        let mut obj = Map::new();
        obj.insert("folderId".into(), json!(folder_id));
        obj.insert("mediaTypeId".into(), json!(media_type_id));
        obj.insert("mediaType".into(), media_type);
        obj.insert("watchedFolder".into(), watched_folder);
        out.push(Value::Object(obj));
    }
    Ok(Value::Array(out))
}
