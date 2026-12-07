//! WatchedFolders repository ported from `api/db/repositories/watchedFolders.ts`.
//!
//! `deleteById` is pure SQL. `findOrCreateByPath`, `updateById`,
//! `replaceMediaTypes` and `upsertFolderWithTypes` run user paths through
//! `normalizeMediaPath` / `normalizeExcludedPaths` and the `normalizeIcon`
//! helper, all ported here. Timestamps come from `now_iso`.

use std::collections::HashSet;

use rusqlite::types::Value as SqlValue;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::{Map, Value};

use crate::paths::{is_path_inside_folder, js_trim, normalize_media_path, paths_equivalent};
use crate::timestamps::now_iso;

/// `normalizeIcon(icon)`: non-string -> null; otherwise trim, strip a single
/// leading `mdi-`, and null when the result is empty.
fn normalize_icon(icon: &Value) -> Option<String> {
    let s = match icon {
        Value::String(s) => s,
        _ => return None,
    };
    let trimmed = js_trim(s);
    let stripped = trimmed.strip_prefix("mdi-").unwrap_or(trimmed);
    if stripped.is_empty() {
        None
    } else {
        Some(stripped.to_string())
    }
}

/// `String.prototype.replace(/[\\/]+$/, '')`.
fn strip_trailing_seps(s: &str) -> String {
    s.trim_end_matches(|c| c == '\\' || c == '/').to_string()
}

/// `parseExcludedPathsJson(value)` for a JSON string: parse it and keep the
/// non-blank string items; a non-array, a parse error, or a blank string -> [].
fn parse_excluded_paths_json_str(value: &str) -> Vec<String> {
    if value.trim().is_empty() {
        return Vec::new();
    }
    match serde_json::from_str::<Value>(value) {
        Ok(Value::Array(a)) => a
            .into_iter()
            .filter_map(|it| match it {
                Value::String(s) if !s.trim().is_empty() => Some(s),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// `normalizeExcludedPaths(rootPath, paths)`: keep the unique normalized paths
/// that are strict children of `rootPath`; the root itself, blanks, and paths
/// outside the root are dropped. Order is first-seen; the dedupe key is the
/// lowercased path.
pub fn normalize_excluded_paths(root_path: &str, paths: &Value) -> Vec<String> {
    let root = normalize_media_path(root_path);
    if root.is_empty() {
        return Vec::new();
    }

    // `incoming`: an array is used as-is; a string is JSON-parsed; anything else
    // yields no entries.
    let incoming: Vec<Value> = match paths {
        Value::Array(a) => a.clone(),
        Value::String(s) => parse_excluded_paths_json_str(s)
            .into_iter()
            .map(Value::String)
            .collect(),
        _ => Vec::new(),
    };

    let mut seen: HashSet<String> = HashSet::new();
    let mut order: Vec<String> = Vec::new();
    for raw in &incoming {
        let raw_s = match raw {
            Value::String(s) => s,
            _ => continue,
        };
        let mut normalized = normalize_media_path(js_trim(raw_s));
        if normalized.is_empty() {
            continue;
        }
        // Drop trailing separators so `/tmp` and `/tmp/` collide. The length
        // guard is a UTF-16 code-unit length, as in Node.
        if normalized.encode_utf16().count() > 1 {
            normalized = strip_trailing_seps(&normalized);
        }
        if !is_path_inside_folder(&normalized, &root) {
            continue;
        }
        let key = normalized.to_lowercase();
        if seen.insert(key) {
            order.push(normalized);
        }
    }
    order
}

/// `isPathUnderExcluded(filePath, excludedPaths)`
/// (`api/utils/watchedFolderExcludes.ts`): true when `filePath` equals one of the
/// excluded paths (`pathsEquivalent`) or is nested under it (`isPathInsideFolder`).
/// The excluded list is expected pre-normalized; `filePath` is normalized here.
pub fn is_path_under_excluded(file_path: &str, excluded_paths: &[String]) -> bool {
    if excluded_paths.is_empty() {
        return false;
    }
    let target = normalize_media_path(file_path);
    if target.is_empty() {
        return false;
    }
    for excluded in excluded_paths {
        if excluded.is_empty() {
            continue;
        }
        if paths_equivalent(&target, excluded) {
            return true;
        }
        if is_path_inside_folder(&target, excluded) {
            return true;
        }
    }
    false
}

/// `serializeExcludedPaths(normalizeExcludedPaths(rootPath, paths))`: the stored
/// text column, a compact JSON array, or null when empty.
fn build_excluded_paths_column(root_path: &str, paths: &Value) -> Option<String> {
    let normalized = normalize_excluded_paths(root_path, paths);
    if normalized.is_empty() {
        None
    } else {
        Some(Value::Array(normalized.into_iter().map(Value::String).collect()).to_string())
    }
}

/// JS `String(value)` for the value kinds `name` can hold here (string / null /
/// number / boolean). `null` is handled by the caller before this is reached.
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Null => "null".to_string(),
        _ => v.to_string(),
    }
}

/// `updateById(id, data)`: apply the present fields to the row, re-normalizing
/// path / icon / excludedPaths the way drizzle's repository does. `data` key
/// presence mirrors JS `hasOwnProperty`. A no-op patch touches nothing (not even
/// `updatedAt`).
fn update_by_id_tx(tx: &Transaction, id: i64, data: &Map<String, Value>) -> rusqlite::Result<()> {
    // patch.path: only a non-blank string path.
    let set_path: Option<String> = match data.get("path") {
        Some(Value::String(s)) if !js_trim(s).is_empty() => Some(normalize_media_path(js_trim(s))),
        _ => None,
    };

    // Ordered (column, value) assignments, excluding the always-set updatedAt.
    let mut cols: Vec<(&str, SqlValue)> = Vec::new();

    if let Some(ref p) = set_path {
        cols.push(("path", SqlValue::Text(p.clone())));
    }
    if data.contains_key("name") {
        let nv = &data["name"];
        let col = if nv.is_null() {
            SqlValue::Null
        } else {
            SqlValue::Text(js_string(nv))
        };
        cols.push(("name", col));
    }
    if let Some(Value::Bool(b)) = data.get("watch") {
        cols.push(("watch", SqlValue::Integer(if *b { 1 } else { 0 })));
    }
    if data.contains_key("icon") {
        let col = match normalize_icon(&data["icon"]) {
            Some(s) => SqlValue::Text(s),
            None => SqlValue::Null,
        };
        cols.push(("icon", col));
    }

    // nextPath = patch.path ?? existing row path ?? ''
    let next_path: String = match &set_path {
        Some(p) => p.clone(),
        None => tx
            .query_row(
                "SELECT path FROM watchedFolders WHERE id = ?1",
                [id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten()
            .unwrap_or_default(),
    };

    if data.contains_key("excludedPaths") {
        let col = match build_excluded_paths_column(&next_path, &data["excludedPaths"]) {
            Some(s) => SqlValue::Text(s),
            None => SqlValue::Null,
        };
        cols.push(("excludedPaths", col));
    }

    if cols.is_empty() {
        return Ok(());
    }

    let ts = now_iso(tx)?;
    let mut assignments: Vec<String> = Vec::new();
    let mut binds: Vec<SqlValue> = Vec::new();
    for (i, (name, val)) in cols.iter().enumerate() {
        assignments.push(format!("{name} = ?{}", i + 1));
        binds.push(val.clone());
    }
    assignments.push(format!("updatedAt = ?{}", cols.len() + 1));
    binds.push(SqlValue::Text(ts));
    binds.push(SqlValue::Integer(id));

    let sql = format!(
        "UPDATE watchedFolders SET {} WHERE id = ?{}",
        assignments.join(", "),
        cols.len() + 2
    );
    tx.execute(&sql, rusqlite::params_from_iter(binds.iter()))?;
    Ok(())
}

/// `replaceMediaTypes(folderId, mediaTypeIds)`: clear the folder's media-type
/// links, then insert each id (`onConflictDoNothing`). Ids are `Number()`-coerced
/// doubles bound as INTEGER when integral, else REAL (mirroring better-sqlite3's
/// numeric binding).
fn replace_media_types(tx: &Transaction, folder_id: i64, media_type_ids: &[f64]) -> rusqlite::Result<()> {
    tx.execute(
        "DELETE FROM mediaTypesInWatchedFolders WHERE folderId = ?1",
        params![folder_id],
    )?;
    for mt in media_type_ids {
        if mt.is_finite() && mt.fract() == 0.0 {
            tx.execute(
                "INSERT INTO mediaTypesInWatchedFolders (folderId, mediaTypeId) VALUES (?1, ?2) \
                 ON CONFLICT DO NOTHING",
                params![folder_id, *mt as i64],
            )?;
        } else {
            tx.execute(
                "INSERT INTO mediaTypesInWatchedFolders (folderId, mediaTypeId) VALUES (?1, ?2) \
                 ON CONFLICT DO NOTHING",
                params![folder_id, *mt],
            )?;
        }
    }
    Ok(())
}

/// `upsertFolderWithTypes(folder, mediaTypeIds)` in one transaction:
/// find-or-create the folder by its normalized path, apply an update patch when
/// it already existed, then replace its media-type links. `name`/`icon` are the
/// raw request values (Null stands in for JS `undefined`); `excluded_present`
/// mirrors `hasOwnProperty(folder, 'excludedPaths')`; `watch` is `Some` only when
/// the request field was a boolean.
#[allow(clippy::too_many_arguments)]
pub fn upsert_folder_with_types(
    conn: &mut Connection,
    folder_path: &str,
    name: &Value,
    icon: &Value,
    excluded: &Value,
    excluded_present: bool,
    watch: Option<bool>,
    media_type_ids: &[f64],
) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    let path = normalize_media_path(folder_path);

    let existing_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM watchedFolders WHERE path = ?1",
            params![path],
            |r| r.get(0),
        )
        .optional()?;

    let folder_id = match existing_id {
        Some(id) => {
            // Existing: build the update patch the way Node's upsert does. The
            // `icon` key is always present on the upsert input object, so
            // `hasOwnProperty(folder, 'icon')` is always true -> icon is always
            // part of the patch (re-creating a folder without an icon nulls it).
            let mut patch: Map<String, Value> = Map::new();
            if !name.is_null() {
                patch.insert("name".into(), name.clone());
            }
            patch.insert("icon".into(), icon.clone());
            if excluded_present {
                patch.insert("excludedPaths".into(), excluded.clone());
            }
            if let Some(w) = watch {
                patch.insert("watch".into(), Value::Bool(w));
            }
            if !patch.is_empty() {
                update_by_id_tx(&tx, id, &patch)?;
            }
            id
        }
        None => {
            // New: `watch` is hard-coded true (the request's watch is ignored on
            // create); name is stored raw; icon and excludedPaths are normalized.
            let ts = now_iso(&tx)?;
            let name_col = if name.is_null() {
                SqlValue::Null
            } else {
                SqlValue::Text(js_string(name))
            };
            let icon_col = match normalize_icon(icon) {
                Some(s) => SqlValue::Text(s),
                None => SqlValue::Null,
            };
            let excl_col = match build_excluded_paths_column(&path, excluded) {
                Some(s) => SqlValue::Text(s),
                None => SqlValue::Null,
            };
            tx.execute(
                "INSERT INTO watchedFolders (path, name, watch, icon, excludedPaths, createdAt, updatedAt) \
                 VALUES (?1, ?2, 1, ?3, ?4, ?5, ?5)",
                params![path, name_col, icon_col, excl_col, ts],
            )?;
            tx.last_insert_rowid()
        }
    };

    replace_media_types(&tx, folder_id, media_type_ids)?;
    tx.commit()
}

/// `findOrCreateByPath(path, name, extras={})` (api/db/repositories/
/// watchedFolders.ts): return the existing row's id for an exact `path` match
/// (created=false), else insert `{path, name ?? null, watch:true, icon:
/// normalizeIcon(extras.icon), excludedPaths: buildExcludedPathsColumn(path,
/// extras.excludedPaths), createdAt/updatedAt: nowIso}` and return its id
/// (created=true). The LowDB importer calls it with no extras, so `icon` and
/// `excludedPaths` normalize to NULL. The `path` is stored verbatim (the caller
/// supplies `String(folder.path ?? '')`, not a filesystem-normalized value).
pub fn find_or_create_by_path(
    conn: &Connection,
    path: &str,
    name: Option<&str>,
) -> rusqlite::Result<(i64, bool)> {
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM watchedFolders WHERE path = ?1",
            params![path],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        return Ok((id, false));
    }
    let ts = now_iso(conn)?;
    let name_col = match name {
        Some(s) => SqlValue::Text(s.to_string()),
        None => SqlValue::Null,
    };
    conn.execute(
        "INSERT INTO watchedFolders (path, name, watch, icon, excludedPaths, createdAt, updatedAt) \
         VALUES (?1, ?2, 1, NULL, NULL, ?3, ?3)",
        params![path, name_col, ts],
    )?;
    Ok((conn.last_insert_rowid(), true))
}

/// `updateById(id, data)` as called directly by the controller's `update`. Runs
/// in its own transaction (the `nextPath` lookup and the UPDATE are one unit).
pub fn update_by_id(conn: &mut Connection, id: i64, data: &Map<String, Value>) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    update_by_id_tx(&tx, id, data)?;
    tx.commit()
}

/// `deleteById(id)` — delete the folder's media-type links then the folder row,
/// in one transaction (mirrors the drizzle `db.transaction`).
pub fn delete_by_id(conn: &mut Connection, id: i64) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    tx.execute(
        "DELETE FROM mediaTypesInWatchedFolders WHERE folderId = ?1",
        [id],
    )?;
    tx.execute("DELETE FROM watchedFolders WHERE id = ?1", [id])?;
    tx.commit()
}
