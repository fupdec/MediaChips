//! Port of the NDJSON *stream* engine registered by `Task.routes.js` and handled
//! in `api/controllers/tasks/TasksMaintenance.controller.js`:
//!
//!   POST /api/Task/streamVideoCodecBackfill
//!
//! Faithful to `api/services/videoCodecBackfill.ts`: a pure FS + ffprobe + DB
//! loop that walks `media INNER JOIN mediaTypes LEFT JOIN videoMetadata` in `id`
//! order over the `mt.type = 'video'` rows, re-probes each video's metadata via
//! `probeVideoMetadata` (ffprobe, no decoding), and upserts the codec/metadata
//! columns into `videoMetadata`. Unlike the oshash backfill, there is no
//! `skipped` state: each item is `updated`, `missing`, or `failed`.
//!
//! `?force=true` reprocesses every video; otherwise only rows with a missing or
//! empty `videoMetadata.codec` are selected (the `LEFT JOIN` avoids correlated
//! `EXISTS` scans). The event stream is buffered through `http::send_ndjson`,
//! matching Node's framing; `shouldStop()` is always false in the migration shim.

use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::repositories::video_metadata;
use crate::services::ffprobe;
use crate::services::oshash_backfill::resolve_existing_path;

/// `FROM media m INNER JOIN mediaTypes ... LEFT JOIN videoMetadata ... WHERE
/// mt.type = 'video'` — shared by the count and find-next queries.
const VIDEO_MEDIA_SQL: &str = "FROM media m \
     INNER JOIN mediaTypes mt ON m.mediaTypeId = mt.id \
     LEFT JOIN videoMetadata vm ON vm.mediaId = m.id \
     WHERE mt.type = 'video'";

/// `AND (vm.mediaId IS NULL OR vm.codec IS NULL OR vm.codec = '')`.
const PENDING_CODEC_SQL: &str = "AND (vm.mediaId IS NULL OR vm.codec IS NULL OR vm.codec = '')";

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

struct VideoRow {
    id: i64,
    path: String,
}

/// `countVideosForCodecBackfill(db, force)`.
fn count_videos(conn: &Connection, force: bool) -> Result<i64, String> {
    let pending = if force { "" } else { PENDING_CODEC_SQL };
    let sql = format!("SELECT COUNT(*) AS count {VIDEO_MEDIA_SQL} {pending}");
    conn.query_row(&sql, [], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())
}

/// `findNextVideoForCodecBackfill(db, lastId, force)`.
fn find_next(conn: &Connection, last_id: i64, force: bool) -> Result<Option<VideoRow>, String> {
    let pending = if force { "" } else { PENDING_CODEC_SQL };
    let sql = format!(
        "SELECT m.id, m.path {VIDEO_MEDIA_SQL} AND m.id > ?1 {pending} ORDER BY m.id LIMIT 1"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows = stmt.query([last_id]).map_err(|e| e.to_string())?;
    match rows.next().map_err(|e| e.to_string())? {
        Some(row) => {
            let id: i64 = row.get(0).map_err(|e| e.to_string())?;
            let path: Option<String> = row.get(1).map_err(|e| e.to_string())?;
            Ok(Some(VideoRow {
                id,
                path: path.unwrap_or_default(),
            }))
        }
        None => Ok(None),
    }
}

/// `backfillVideoCodec(db, media)`: resolve → (missing) → probe → (failed) →
/// upsert the metadata columns, preserving the existing `time`.
fn backfill_one(conn: &Connection, row: &VideoRow) -> ItemResult {
    let media_path = row.path.clone();
    let resolved = match resolve_existing_path(&media_path) {
        Some(p) => p,
        None => {
            return ItemResult {
                status: Status::Missing,
                path: media_path,
            }
        }
    };

    let meta = match ffprobe::probe_video_metadata(&resolved) {
        Some(m) => m,
        None => {
            return ItemResult {
                status: Status::Failed,
                path: media_path,
            }
        }
    };

    // `existing?.time ?? null` — a drizzle `null` IS written (unlike `undefined`),
    // so `time` is always present in the values object.
    let existing = video_metadata::find_by_media_id(conn, row.id).unwrap_or(Value::Null);
    let time_value = match &existing {
        Value::Object(m) => match m.get("time") {
            Some(v) if !v.is_null() => v.clone(),
            _ => Value::Null,
        },
        _ => Value::Null,
    };

    // `probeVideoMetadata` always returns the keys duration/bitrate; width/
    // height/codec/fps may be `undefined`, which drizzle omits from the write.
    let mut data = Map::new();
    data.insert("mediaId".into(), json!(row.id));
    data.insert("duration".into(), json!(meta.duration));
    data.insert("bitrate".into(), json!(meta.bitrate));
    if let Some(w) = meta.width {
        data.insert("width".into(), json!(w));
    }
    if let Some(h) = meta.height {
        data.insert("height".into(), json!(h));
    }
    if let Some(c) = meta.codec {
        data.insert("codec".into(), json!(c));
    }
    if let Some(f) = meta.fps {
        data.insert("fps".into(), json!(f));
    }
    data.insert("time".into(), time_value);

    match video_metadata::upsert(conn, &data) {
        Ok(()) => ItemResult {
            status: Status::Updated,
            path: media_path,
        },
        // A write failure surfaces as the generator's `else` branch → `failed`.
        Err(_) => ItemResult {
            status: Status::Failed,
            path: media_path,
        },
    }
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
/// mirroring `iterateVideoCodecBackfill`.
pub fn run_backfill(conn: &Connection, force: bool) -> Vec<Value> {
    let total = match count_videos(conn, force) {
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
        let result = backfill_one(conn, &row);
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
