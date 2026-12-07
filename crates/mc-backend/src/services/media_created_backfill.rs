//! Port of the NDJSON *stream* engine registered by `Task.routes.js` and handled
//! in `api/controllers/tasks/TasksMaintenance.controller.js`:
//!
//!   POST /api/Task/streamMediaCreatedBackfill
//!
//! Faithful to `api/services/mediaCreatedBackfill.ts`: a pure FS + EXIF/ffprobe
//! + DB loop that walks `media LEFT JOIN mediaTypes` in `id` order over ALL
//! media, resolves each item's "created" date via `resolveMediaCreatedAt`
//! (embedded EXIF for images, container tags for video/audio, else the
//! filesystem birthtime/mtime fallback), and writes `media.mediaCreatedAt`.
//! Like the video-codec backfill there is no `skipped` state: each item is
//! `updated`, `missing`, or `failed`.
//!
//! `?force=true` reprocesses every media; otherwise only rows whose
//! `mediaCreatedAt` is NULL or blank are selected. The event stream is buffered
//! through `http::send_ndjson`, matching Node's framing; `shouldStop()` is
//! always false in the migration shim.

use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::repositories::media;
use crate::services::ffprobe;
use crate::services::oshash_backfill::resolve_existing_path;

/// `FROM media m LEFT JOIN mediaTypes mt ON m.mediaTypeId = mt.id` — shared by
/// the count and find-next queries. Note: unlike the video-codec backfill there
/// is no base `WHERE` clause (all media are in scope).
const MEDIA_SQL: &str = "FROM media m LEFT JOIN mediaTypes mt ON m.mediaTypeId = mt.id";

/// `AND (m.mediaCreatedAt IS NULL OR TRIM(m.mediaCreatedAt) = '')`.
const PENDING_SQL: &str = "AND (m.mediaCreatedAt IS NULL OR TRIM(m.mediaCreatedAt) = '')";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Updated,
    Missing,
    Failed,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Status::Updated => "updated",
            Status::Missing => "missing",
            Status::Failed => "failed",
        }
    }
}

struct ItemResult {
    status: Status,
    path: String,
}

struct MediaRow {
    id: i64,
    path: String,
    media_type: Option<String>,
}

/// `mediaKindFromType(mediaType)`: `String(mediaType||'').toLowerCase()` mapped to
/// `image`/`video`/`audio`, else `other`.
fn media_kind_from_type(media_type: Option<&str>) -> &'static str {
    match media_type.unwrap_or("").to_lowercase().as_str() {
        "image" => "image",
        "video" => "video",
        "audio" => "audio",
        _ => "other",
    }
}

/// `countMediaForCreatedBackfill(db, force)`.
fn count_media(conn: &Connection, force: bool) -> Result<i64, String> {
    let sql = if force {
        format!("SELECT COUNT(*) AS count {MEDIA_SQL}")
    } else {
        format!("SELECT COUNT(*) AS count {MEDIA_SQL} WHERE 1=1 {PENDING_SQL}")
    };
    conn.query_row(&sql, [], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())
}

/// `findNextMediaForCreatedBackfill(db, lastId, force)`.
fn find_next(conn: &Connection, last_id: i64, force: bool) -> Result<Option<MediaRow>, String> {
    let pending = if force { "" } else { PENDING_SQL };
    let sql = format!(
        "SELECT m.id, m.path, mt.type AS mediaType {MEDIA_SQL} WHERE m.id > ?1 {pending} ORDER BY m.id LIMIT 1"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows = stmt.query([last_id]).map_err(|e| e.to_string())?;
    match rows.next().map_err(|e| e.to_string())? {
        Some(row) => {
            let id: i64 = row.get(0).map_err(|e| e.to_string())?;
            let path: Option<String> = row.get(1).map_err(|e| e.to_string())?;
            let media_type: Option<String> = row.get(2).map_err(|e| e.to_string())?;
            Ok(Some(MediaRow {
                id,
                path: path.unwrap_or_default(),
                media_type,
            }))
        }
        None => Ok(None),
    }
}

/// `backfillMediaCreatedAt(db, media)`: resolve → (missing) → resolve the date
/// by media kind → (failed) → `updateById(id, { mediaCreatedAt })`.
fn backfill_one(conn: &Connection, row: &MediaRow) -> Result<ItemResult, String> {
    let media_path = row.path.clone();
    let resolved = match resolve_existing_path(&media_path) {
        Some(p) => p,
        None => {
            return Ok(ItemResult {
                status: Status::Missing,
                path: media_path,
            })
        }
    };

    let kind = media_kind_from_type(row.media_type.as_deref());
    let created_at = match ffprobe::resolve_media_created_at(&resolved, kind) {
        Some(v) => v,
        None => {
            return Ok(ItemResult {
                status: Status::Failed,
                path: media_path,
            })
        }
    };

    // `mediaRepo.updateById(id, { mediaCreatedAt })` (no `silent`) → sets the
    // column and bumps `updatedAt = nowIso()`. Node has no try/catch here: a
    // throw propagates out of the generator, which the controller turns into a
    // terminal `error` event; mirror that via `Err`.
    let mut data = Map::new();
    data.insert("mediaCreatedAt".into(), json!(created_at));
    media::update_by_id(conn, row.id, &data, false)?;

    Ok(ItemResult {
        status: Status::Updated,
        path: media_path,
    })
}

fn progress_initial(total: i64) -> Value {
    json!({
        "type": "progress",
        "processed": 0,
        "total": total,
        "remaining": total,
        "updated": 0,
        "missing": 0,
        "failed": 0,
    })
}

fn progress_item(
    processed: i64,
    total: i64,
    updated: i64,
    missing: i64,
    failed: i64,
    result: &ItemResult,
) -> Value {
    let remaining = (total - processed).max(0);
    json!({
        "type": "progress",
        "processed": processed,
        "total": total,
        "remaining": remaining,
        "updated": updated,
        "missing": missing,
        "failed": failed,
        "current": result.path,
        "lastStatus": result.status.as_str(),
    })
}

fn complete_event(processed: i64, total: i64, updated: i64, missing: i64, failed: i64) -> Value {
    json!({
        "type": "complete",
        "processed": processed,
        "total": total,
        "updated": updated,
        "missing": missing,
        "failed": failed,
        "stopped": false,
    })
}

fn error_event(message: &str) -> Value {
    json!({ "type": "error", "message": message })
}

/// Run the full backfill and return the buffered NDJSON event sequence,
/// mirroring `iterateMediaCreatedBackfill`.
pub fn run_backfill(conn: &Connection, force: bool) -> Vec<Value> {
    let total = match count_media(conn, force) {
        Ok(n) => n,
        Err(e) => return vec![error_event(&e)],
    };

    let mut events: Vec<Value> = Vec::new();
    let (mut processed, mut updated, mut missing, mut failed) = (0i64, 0i64, 0i64, 0i64);
    let mut last_id = 0i64;

    events.push(progress_initial(total));

    loop {
        let row = match find_next(conn, last_id, force) {
            Ok(Some(r)) => r,
            Ok(None) => break,
            Err(e) => {
                events.push(error_event(&e));
                return events;
            }
        };
        last_id = row.id;
        let result = match backfill_one(conn, &row) {
            Ok(r) => r,
            Err(e) => {
                events.push(error_event(&e));
                return events;
            }
        };
        processed += 1;
        match result.status {
            Status::Updated => updated += 1,
            Status::Missing => missing += 1,
            Status::Failed => failed += 1,
        }
        events.push(progress_item(processed, total, updated, missing, failed, &result));
    }

    events.push(complete_event(processed, total, updated, missing, failed));
    events
}
