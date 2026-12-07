//! LibraryReset streaming services — ports of `iterateLibraryResetMedia` and
//! `iterateLibraryResetTags` (`api/services/libraryReset.ts`).
//!
//! Node streams these as NDJSON async generators. For a non-aborted request
//! `shouldStop()` is always `false`, so the generator runs to completion and the
//! emitted events are fully deterministic. The port therefore materializes the
//! event sequence into a `Vec<Value>` (DB + on-disk mutations happen as the
//! events are produced, exactly as in the generator) and the controller hands it
//! to `http::send_ndjson`. A pre-loop `throw` (media type / tag category not
//! found) is surfaced as `Err(message)`, which the controller turns into the
//! single `{type:'error',message}` line Node would stream (also at status 200).
//!
//! Per-row failures are caught and counted (`failed`), never propagated — matching
//! the generator's inner `try/catch`. Only the pre-loop validation and the list
//! queries can abort the whole run.

use std::path::Path;

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{json, Value};

use crate::repositories::{
    marks, media as media_repo, media_types, meta, meta_in_media_types, pinned_metas, tags,
};
use crate::repositories::entity_trash;
use crate::services::{check_files_exist, local_asset_cleanup, media_trash};

const YIELD_EVERY: i64 = 25;

/// The validated `LibraryResetScopeIdSchema` value: either the literal `'all'` or
/// a resolved numeric scope id (a positive int, or `Number("<digits>")` — which
/// can be `0`, handled by `as_positive_id`).
#[derive(Clone, Copy)]
pub enum Scope {
    All,
    Id(f64),
}

/// `asPositiveId(value)`: `Number.isFinite(id) && id > 0 ? id : null`. The scope
/// ids are always integral here, so the usable value is returned as `i64`.
fn as_positive_id(value: f64) -> Option<i64> {
    if value.is_finite() && value > 0.0 {
        Some(value as i64)
    } else {
        None
    }
}

/// A column value treated as JS-truthy: a non-empty string, else `None`.
fn non_empty(s: &Option<String>) -> Option<&str> {
    s.as_deref().filter(|x| !x.is_empty())
}

/// `rowLabel(row)` = `String(row.name || row.basename || '').trim()`. A column is
/// "truthy" when it is a non-empty string; `null`/`""` fall through to the next.
fn row_label(name: &Option<String>, basename: &Option<String>) -> String {
    non_empty(name)
        .or_else(|| non_empty(basename))
        .unwrap_or("")
        .trim()
        .to_string()
}

const MEDIA_NOT_IN_TRASH_SQL: &str = "(media.deletedAt IS NULL OR media.deletedAt = '')";
const TAGS_NOT_IN_TRASH_SQL: &str = "(tags.deletedAt IS NULL OR tags.deletedAt = '')";

struct MediaRow {
    id: i64,
    path: Option<String>,
    basename: Option<String>,
    name: Option<String>,
    media_type_id: Option<i64>,
    trash_original_path: Option<String>,
    trash_purge_file: Option<i64>,
}

struct TagRow {
    id: i64,
    meta_id: Option<i64>,
    name: Option<String>,
    trash_original_name: Option<String>,
}

/// `listMediaForReset(db, mediaTypeId, includeTrashed)` — rows ordered by id.
fn list_media_for_reset(
    conn: &Connection,
    scope: Scope,
    include_trashed: bool,
) -> rusqlite::Result<Vec<MediaRow>> {
    let type_clause = match scope {
        Scope::All => "1=1".to_string(),
        Scope::Id(_) => "media.mediaTypeId = ?1".to_string(),
    };
    let trash_clause = if include_trashed {
        "1=1"
    } else {
        MEDIA_NOT_IN_TRASH_SQL
    };
    let sql = format!(
        "SELECT id, path, basename, name, mediaTypeId, trashOriginalPath, trashPurgeFile, deletedAt \
         FROM media WHERE {type_clause} AND {trash_clause} ORDER BY id"
    );
    let mut stmt = conn.prepare(&sql)?;
    let map_row = |row: &rusqlite::Row| {
        Ok(MediaRow {
            id: row.get(0)?,
            path: row.get(1)?,
            basename: row.get(2)?,
            name: row.get(3)?,
            media_type_id: row.get(4)?,
            trash_original_path: row.get(5)?,
            trash_purge_file: row.get(6)?,
        })
    };
    let rows: Vec<MediaRow> = match scope {
        Scope::All => stmt.query_map([], map_row)?.collect::<rusqlite::Result<_>>()?,
        Scope::Id(v) => stmt
            .query_map([SqlValue::Integer(v as i64)], map_row)?
            .collect::<rusqlite::Result<_>>()?,
    };
    Ok(rows)
}

/// `listTagsForReset(db, metaIds, includeTrashed)` — rows ordered by id. `None`
/// means the `'all'` filter; `Some(ids)` an `IN (...)` filter (always one id here).
fn list_tags_for_reset(
    conn: &Connection,
    meta_ids: Option<&[i64]>,
    include_trashed: bool,
) -> rusqlite::Result<Vec<TagRow>> {
    let meta_clause = match meta_ids {
        None => "1=1".to_string(),
        Some(ids) if ids.is_empty() => "0=1".to_string(),
        Some(ids) => {
            let ph: Vec<String> = (1..=ids.len()).map(|i| format!("?{i}")).collect();
            format!("tags.metaId IN ({})", ph.join(", "))
        }
    };
    let trash_clause = if include_trashed {
        "1=1"
    } else {
        TAGS_NOT_IN_TRASH_SQL
    };
    let sql = format!(
        "SELECT id, metaId, name, trashOriginalName, deletedAt \
         FROM tags WHERE {meta_clause} AND {trash_clause} ORDER BY id"
    );
    let mut stmt = conn.prepare(&sql)?;
    let map_row = |row: &rusqlite::Row| {
        Ok(TagRow {
            id: row.get(0)?,
            meta_id: row.get(1)?,
            name: row.get(2)?,
            trash_original_name: row.get(3)?,
        })
    };
    let rows: Vec<TagRow> = match meta_ids {
        Some(ids) if !ids.is_empty() => stmt
            .query_map(rusqlite::params_from_iter(ids.iter()), map_row)?
            .collect::<rusqlite::Result<_>>()?,
        _ => stmt.query_map([], map_row)?.collect::<rusqlite::Result<_>>()?,
    };
    Ok(rows)
}

/// `hardDeleteMediaRow(db, row, { withFile, mediaType })`.
fn hard_delete_media_row(
    conn: &Connection,
    lib_dir: &Path,
    row: &MediaRow,
    with_file: bool,
    media_type: &str,
) -> rusqlite::Result<()> {
    local_asset_cleanup::delete_media_generated_assets(conn, lib_dir, row.id, media_type)?;
    // `String(row.trashOriginalPath || row.path || '')`.
    let purge_path = row
        .trash_original_path
        .as_deref()
        .filter(|s| !s.is_empty())
        .or(row.path.as_deref())
        .unwrap_or("")
        .to_string();
    let purge_flag = matches!(row.trash_purge_file, Some(n) if n != 0);
    let should_unlink = (with_file || purge_flag)
        && !purge_path.is_empty()
        && !check_files_exist::is_virtual_zip_path_raw(&purge_path);
    if should_unlink {
        // Node wraps the unlink in try/catch and logs on failure; swallow errors.
        let _ = check_files_exist::unlink_resolved_path(&purge_path);
    }
    media_repo::delete_by_id(conn, row.id)?;
    Ok(())
}

/// `hardDeleteTagRow(db, row)`.
fn hard_delete_tag_row(conn: &Connection, lib_dir: &Path, row: &TagRow) -> rusqlite::Result<()> {
    // `String(row.trashOriginalName || row.name || '').trim()`.
    let display_name = non_empty(&row.trash_original_name)
        .or_else(|| non_empty(&row.name))
        .unwrap_or("")
        .trim()
        .to_string();
    marks::convert_meta_marks_to_bookmarks_by_tag_id(conn, row.id as f64, &display_name)?;
    if let Some(meta_id) = row.meta_id.filter(|n| *n != 0) {
        local_asset_cleanup::delete_tag_generated_assets(lib_dir, meta_id, row.id);
    }
    tags::delete_by_id(conn, row.id)?;
    Ok(())
}

/// `deleteCategoryMeta(db, metaId)` — drop the category's meta row and its
/// pivot/pinned rows, then best-effort remove the `meta/<id>` folder.
fn delete_category_meta(conn: &Connection, lib_dir: &Path, meta_id: i64) -> rusqlite::Result<()> {
    meta_in_media_types::delete_by_meta_id(conn, meta_id)?;
    pinned_metas::delete_by_meta_id(conn, meta_id)?;
    meta::delete_by_id(conn, meta_id)?;
    if !lib_dir.as_os_str().is_empty() {
        let dir = lib_dir.join("meta").join(meta_id.to_string());
        // `fs.existsSync(dir) && fs.lstatSync(dir).isDirectory()` then rmSync.
        if let Ok(md) = std::fs::symlink_metadata(&dir) {
            if md.is_dir() {
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
    }
    Ok(())
}

/// Resolve `mediaTypesRepo.findById(typeId)?.type || ''` through the cache.
fn media_type_for(
    conn: &Connection,
    cache: &mut std::collections::HashMap<i64, String>,
    type_id: i64,
) -> rusqlite::Result<String> {
    if let Some(t) = cache.get(&type_id) {
        return Ok(t.clone());
    }
    let t = match media_types::find_by_id(conn, type_id)? {
        Value::Object(m) => m
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    };
    cache.insert(type_id, t.clone());
    Ok(t)
}

/// `iterateLibraryResetMedia(db, options)` collected into its NDJSON events.
pub fn iterate_library_reset_media(
    conn: &Connection,
    lib_dir: &Path,
    scope: Scope,
    permanent: bool,
    with_file: bool,
) -> Result<Vec<Value>, String> {
    // Pre-loop guard: a non-'all' scope must resolve to an existing media type.
    if let Scope::Id(v) = scope {
        let media_type_id = as_positive_id(v);
        let exists = match media_type_id {
            Some(id) => !matches!(
                media_types::find_by_id(conn, id).map_err(|e| e.to_string())?,
                Value::Null
            ),
            None => false,
        };
        if media_type_id.is_none() || !exists {
            return Err("Media type not found.".to_string());
        }
    }

    let rows = list_media_for_reset(conn, scope, permanent).map_err(|e| e.to_string())?;
    let total = rows.len() as i64;
    let mut processed: i64 = 0;
    let mut deleted: i64 = 0;
    let mut failed: i64 = 0;
    let mut events: Vec<Value> = Vec::new();
    events.push(json!({ "type": "progress", "processed": 0, "total": total, "deleted": 0, "failed": 0 }));

    let mut type_cache: std::collections::HashMap<i64, String> = std::collections::HashMap::new();
    for row in &rows {
        let result: rusqlite::Result<()> = (|| {
            if permanent {
                let mut media_type = String::new();
                if let Some(type_id) = row.media_type_id.filter(|n| *n > 0) {
                    media_type = media_type_for(conn, &mut type_cache, type_id)?;
                }
                hard_delete_media_row(conn, lib_dir, row, with_file, &media_type)?;
            } else {
                media_trash::soft_delete_media(conn, row.id, with_file)?;
            }
            Ok(())
        })();
        match result {
            Ok(()) => deleted += 1,
            Err(_) => failed += 1,
        }
        processed += 1;
        if processed % YIELD_EVERY == 0 {
            events.push(json!({
                "type": "progress",
                "processed": processed,
                "total": total,
                "deleted": deleted,
                "failed": failed,
                "current": row_label(&row.name, &row.basename),
            }));
        }
    }

    events.push(json!({
        "type": "complete",
        "processed": processed,
        "total": total,
        "deleted": deleted,
        "failed": failed,
        "mediaDeleted": deleted,
        "stopped": false,
    }));
    Ok(events)
}

/// `iterateLibraryResetTags(db, options)` collected into its NDJSON events.
pub fn iterate_library_reset_tags(
    conn: &Connection,
    lib_dir: &Path,
    scope: Scope,
    permanent: bool,
) -> Result<Vec<Value>, String> {
    let category_ids: Vec<i64>;
    let tag_meta_filter: Option<Vec<i64>>;
    match scope {
        Scope::All => {
            category_ids = meta::find_array_ids(conn).map_err(|e| e.to_string())?;
            tag_meta_filter = None;
        }
        Scope::Id(v) => {
            let meta_id = as_positive_id(v);
            let meta_row = match meta_id {
                Some(id) => meta::find_by_id(conn, id).map_err(|e| e.to_string())?,
                None => None,
            };
            let is_array = meta_row
                .as_ref()
                .and_then(|m| m.get("type"))
                .and_then(Value::as_str)
                == Some("array");
            if meta_id.is_none() || meta_row.is_none() || !is_array {
                return Err("Tag category not found.".to_string());
            }
            let id = meta_id.unwrap();
            category_ids = vec![id];
            tag_meta_filter = Some(vec![id]);
        }
    }

    let tag_rows =
        list_tags_for_reset(conn, tag_meta_filter.as_deref(), permanent).map_err(|e| e.to_string())?;
    let total = (tag_rows.len() + category_ids.len()) as i64;
    let mut processed: i64 = 0;
    let mut tags_deleted: i64 = 0;
    let mut meta_deleted: i64 = 0;
    let mut failed: i64 = 0;
    let mut events: Vec<Value> = Vec::new();
    events.push(json!({ "type": "progress", "processed": 0, "total": total, "deleted": 0, "failed": 0 }));

    for row in &tag_rows {
        let result = if permanent {
            hard_delete_tag_row(conn, lib_dir, row)
        } else {
            entity_trash::soft_delete_tag(conn, row.id).map(|_| ())
        };
        match result {
            Ok(()) => tags_deleted += 1,
            Err(_) => failed += 1,
        }
        processed += 1;
        if processed % YIELD_EVERY == 0 {
            events.push(json!({
                "type": "progress",
                "processed": processed,
                "total": total,
                "deleted": tags_deleted + meta_deleted,
                "failed": failed,
                "current": row_label(&row.name, &None),
            }));
        }
    }

    for meta_id in &category_ids {
        match delete_category_meta(conn, lib_dir, *meta_id) {
            Ok(()) => meta_deleted += 1,
            Err(_) => failed += 1,
        }
        processed += 1;
        if processed % YIELD_EVERY == 0 {
            events.push(json!({
                "type": "progress",
                "processed": processed,
                "total": total,
                "deleted": tags_deleted + meta_deleted,
                "failed": failed,
            }));
        }
    }

    events.push(json!({
        "type": "complete",
        "processed": processed,
        "total": total,
        "deleted": tags_deleted + meta_deleted,
        "failed": failed,
        "tagsDeleted": tags_deleted,
        "metaDeleted": meta_deleted,
        "stopped": false,
    }));
    Ok(events)
}
