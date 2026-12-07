//! Port of `api/services/videoImagesGeneration.ts` — the engine behind
//! `GET /api/Task/videoImagesGenerationStatus` and the NDJSON
//! `POST /api/Task/streamVideoImagesGeneration`.
//!
//! Both endpoints walk the library's video media (or its marks) and (re)generate
//! one of three JPG families under `<dbPath>/media/videos/`:
//!
//!   preview -> thumbs/<mediaId>.jpg   (extractVideoThumbnail, height 320)
//!   grid    -> grids/<mediaId>.jpg    (generateVideoGrid, 3x3 sprite)
//!   marks   -> marks/<markId>.jpg     (extractVideoFrame at the mark's time)
//!
//! This composes already-ported engines (`extract_video_thumbnail`,
//! `extract_video_frame`, `generate_video_grid`, `resolve_existing_path`). The
//! generator yields a byte-identical NDJSON event stream; the final body is the
//! same whether the events are streamed (Node) or buffered then written (here),
//! since `send_ndjson` emits `JSON.stringify(event) + "\n"` per event.
//!
//! After a `grid` is `created`, Node awaits `upsertVisualHashForMedia` +
//! `upsertClipEmbeddingForMedia` inside a swallowing try/catch; both are ported
//! inline (errors swallowed, no event, no counter change). The `shouldStop` abort wiring is likewise irrelevant to a complete
//! run: a non-aborted Node run ends with `stopped: false`, reproduced here.

use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::controllers::tasks_video_preview::format_mark_timestamp;
use crate::paths::win32_join;
use crate::repositories::{marks, media, media_types};
use crate::services::ffmpeg;
use crate::services::oshash_backfill::resolve_existing_path;

// shared/videoPreview.ts constants (inlined, as in the Node callers).
const VIDEO_THUMB_HEIGHT: f64 = 320.0;
const VIDEO_THUMB_JPEG_QUALITY: f64 = 4.0;
const VIDEO_MARK_HEIGHT: i64 = 180;
const VIDEO_MARK_JPEG_QUALITY: f64 = 4.0;

const IMAGE_TYPES: &[&str] = &["preview", "grid", "marks"];

/// `getVideoMediaTypeId(db)` → `mediaTypesRepo.findByType('video')?.id || null`.
/// A missing row, or an `id` of 0, yields `None` (Node's `|| null`).
fn get_video_media_type_id(conn: &Connection) -> rusqlite::Result<Option<i64>> {
    let row = media_types::find_by_type(conn, "video")?;
    Ok(row.get("id").and_then(|v| v.as_i64()).filter(|&id| id != 0))
}

fn preview_path(db_path: &str, id: i64) -> String {
    win32_join(&[db_path, "media/videos/thumbs", &format!("{id}.jpg")])
}
fn grid_path(db_path: &str, id: i64) -> String {
    win32_join(&[db_path, "media/videos/grids", &format!("{id}.jpg")])
}
fn mark_path(db_path: &str, id: i64) -> String {
    win32_join(&[db_path, "media/videos/marks", &format!("{id}.jpg")])
}

fn ensure_dir(dir: &str) {
    if !std::path::Path::new(dir).exists() {
        let _ = std::fs::create_dir_all(dir);
    }
}

/// `hasGeneratedImage(dbPath, imageType, item)` — `fs.existsSync` of the item's
/// target path for this type (`item.id` is the media id for preview/grid and the
/// mark id for marks).
fn has_generated_image(db_path: &str, image_type: &str, id: i64) -> bool {
    let p = match image_type {
        "preview" => preview_path(db_path, id),
        "grid" => grid_path(db_path, id),
        "marks" => mark_path(db_path, id),
        _ => return false,
    };
    std::path::Path::new(&p).exists()
}

/// A JSON string value as `Some(s)` (empty string included), anything else `None`
/// — mirrors JS reading `obj.key` where only a present string is a string.
fn as_string_value(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) => Some(s.clone()),
        _ => None,
    }
}

/// `item.media?.path` (or `item.Media?.path`) as a JSON string, else `None`.
fn media_path_of(item: &Value) -> Option<String> {
    let media = item
        .get("media")
        .filter(|v| !v.is_null())
        .or_else(|| item.get("Media").filter(|v| !v.is_null()));
    media.and_then(|m| as_string_value(m.get("path")))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GenStatus {
    Created,
    Skipped,
    Missing,
    Failed,
}

impl GenStatus {
    fn as_str(self) -> &'static str {
        match self {
            GenStatus::Created => "created",
            GenStatus::Skipped => "skipped",
            GenStatus::Missing => "missing",
            GenStatus::Failed => "failed",
        }
    }
}

/// `generateVideoImage(dbPath, imageType, item, { force })` → `{ status, path }`.
/// `path` is the pre-resolve video path (the `current` field of the yielded
/// event); `None` means the key is omitted from the event JSON.
fn generate_video_image(
    db_path: &str,
    image_type: &str,
    item: &Value,
    force: bool,
) -> (GenStatus, Option<String>) {
    let id = item.get("id").and_then(|v| v.as_i64()).unwrap_or(0);

    // The loop already applied the `!force && hasGeneratedImage` skip, but
    // generateVideoImage repeats it; harmless and faithful.
    if !force && has_generated_image(db_path, image_type, id) {
        let path = as_string_value(item.get("path")).or_else(|| media_path_of(item));
        return (GenStatus::Skipped, path);
    }

    // videoPath = imageType === 'marks' ? item.media?.path : item.path
    let video_path = if image_type == "marks" {
        media_path_of(item)
    } else {
        as_string_value(item.get("path"))
    };

    // `if (!videoPath)` — null/absent/"" is falsy.
    let truthy = video_path.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
    if !truthy {
        return (GenStatus::Missing, video_path);
    }
    let raw_video_path = video_path.clone().unwrap();

    let resolved = match resolve_existing_path(&raw_video_path) {
        Some(p) => p,
        None => return (GenStatus::Missing, video_path),
    };

    let result: Result<(), String> = (|| {
        match image_type {
            "preview" => {
                let thumbs_dir = win32_join(&[db_path, "media/videos/thumbs"]);
                ensure_dir(&thumbs_dir);
                let out = preview_path(db_path, id);
                ffmpeg::extract_video_thumbnail(
                    &resolved,
                    &out,
                    VIDEO_THUMB_HEIGHT,
                    0.5,
                    Some(VIDEO_THUMB_JPEG_QUALITY),
                )
                .map(|_| ())
            }
            "grid" => {
                let gp = grid_path(db_path, id);
                if force && std::path::Path::new(&gp).exists() {
                    let _ = std::fs::remove_file(&gp);
                }
                match ffmpeg::generate_video_grid(&resolved, &format!("{id}.jpg"), 3, 3, db_path) {
                    Ok(Some(_)) => Ok(()),
                    // `if (!gridResult)` → failed 'Unable to probe video duration'.
                    Ok(None) => Err("__grid_unprobe__".to_string()),
                    Err(e) => Err(e),
                }
            }
            "marks" => {
                let marks_dir = win32_join(&[db_path, "media/videos/marks"]);
                ensure_dir(&marks_dir);
                let out = mark_path(db_path, id);
                if force && std::path::Path::new(&out).exists() {
                    let _ = std::fs::remove_file(&out);
                }
                // `formatMarkTimestamp(Number(item.time))`: null/absent → Number(..)=0.
                let time = item.get("time").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let ts = format_mark_timestamp(time)?;
                let vf = format!("scale=-1:{VIDEO_MARK_HEIGHT}");
                ffmpeg::extract_video_frame(
                    &resolved,
                    &out,
                    Some(&ts),
                    Some(&vf),
                    Some(VIDEO_MARK_JPEG_QUALITY),
                )
                .map(|_| ())
            }
            other => Err(format!("Unknown image type: {other}")),
        }
    })();

    match result {
        Ok(()) => (GenStatus::Created, video_path),
        Err(_) => (GenStatus::Failed, video_path),
    }
}

// ---------------------------------------------------------------------------
// Status: getVideoImagesGenerationStatus
// ---------------------------------------------------------------------------

/// `collectJpgStemIds(readdir(dir))` + `parsePositiveStemIds(...)` → the positive
/// integer ids of `<n>.jpg` files directly under `<dbPath>/<relative>`. A missing
/// directory yields an empty list.
fn load_generated_ids(db_path: &str, relative: &str) -> Vec<i64> {
    let dir = win32_join(&[db_path, relative]);
    let read = match std::fs::read_dir(&dir) {
        Ok(r) => r,
        Err(_) => return Vec::new(),
    };
    // A Set of stems (dedup), then parse the numeric ones > 0.
    let mut seen = std::collections::HashSet::new();
    let mut stems: Vec<String> = Vec::new();
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".jpg") {
            let stem = name[..name.len() - 4].to_string();
            if seen.insert(stem.clone()) {
                stems.push(stem);
            }
        }
    }
    let mut ids = Vec::new();
    for stem in stems {
        if !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_digit()) {
            // Number.isSafeInteger && id > 0.
            if let Ok(n) = stem.parse::<i64>() {
                if n > 0 && n <= 9_007_199_254_740_991 {
                    ids.push(n);
                }
            }
        }
    }
    ids
}

fn build_status(total: i64, generated: i64) -> Value {
    let pending = (total - generated).max(0);
    let mut m = Map::new();
    m.insert("total".to_string(), Value::from(total));
    m.insert("generated".to_string(), Value::from(generated));
    m.insert("pending".to_string(), Value::from(pending));
    Value::Object(m)
}

/// `getVideoImagesGenerationStatus(db, dbPath)` → `{ preview, grid, marks }`, each
/// `{ total, generated, pending }`.
pub fn get_video_images_generation_status(
    conn: &Connection,
    db_path: &str,
) -> rusqlite::Result<Value> {
    let video_type_id = get_video_media_type_id(conn)?;

    let preview_ids = load_generated_ids(db_path, "media/videos/thumbs");
    let grid_ids = load_generated_ids(db_path, "media/videos/grids");
    let mark_ids = load_generated_ids(db_path, "media/videos/marks");

    let video_total = match video_type_id {
        Some(tid) => media::count_by_media_type(conn, tid)?,
        None => 0,
    };
    let marks_total = marks::count_all(conn)?;

    let preview_generated = match video_type_id {
        Some(tid) => media::count_by_ids_and_media_type(conn, tid, &preview_ids)?,
        None => 0,
    };
    let grid_generated = match video_type_id {
        Some(tid) => media::count_by_ids_and_media_type(conn, tid, &grid_ids)?,
        None => 0,
    };
    let marks_generated = marks::count_by_ids(conn, &mark_ids)?;

    let mut out = Map::new();
    out.insert("preview".to_string(), build_status(video_total, preview_generated));
    out.insert("grid".to_string(), build_status(video_total, grid_generated));
    out.insert("marks".to_string(), build_status(marks_total, marks_generated));
    Ok(Value::Object(out))
}

// ---------------------------------------------------------------------------
// Stream: iterateVideoImagesGeneration
// ---------------------------------------------------------------------------

/// `normalizeMediaIds(mediaIds)` — dedup the finite `> 0` ids (in order), or
/// `None` when the input is absent/empty or has no valid id.
fn normalize_media_ids(media_ids: Option<&[Value]>) -> Option<Vec<i64>> {
    let arr = media_ids?;
    if arr.is_empty() {
        return None;
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for v in arr {
        // Number(v): numbers and numeric strings coerce; others → NaN (dropped).
        let n = match v {
            Value::Number(num) => num.as_f64(),
            Value::String(s) => s.trim().parse::<f64>().ok().or_else(|| {
                if s.trim().is_empty() {
                    Some(0.0)
                } else {
                    None
                }
            }),
            Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Value::Null => Some(0.0),
            _ => None,
        };
        if let Some(f) = n {
            if f.is_finite() && f > 0.0 {
                let id = f as i64;
                if f == id as f64 && seen.insert(id) {
                    out.push(id);
                }
            }
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Build a `progress` event in Node's exact key order. `current`/`last_status`
/// are omitted when `None`.
fn progress_event(
    processed: i64,
    total: i64,
    created: i64,
    skipped: i64,
    missing: i64,
    failed: i64,
    remaining: i64,
    current: Option<&str>,
    last_status: Option<&str>,
) -> Value {
    let mut m = Map::new();
    m.insert("type".to_string(), Value::from("progress"));
    m.insert("processed".to_string(), Value::from(processed));
    m.insert("total".to_string(), Value::from(total));
    m.insert("remaining".to_string(), Value::from(remaining));
    m.insert("created".to_string(), Value::from(created));
    m.insert("skipped".to_string(), Value::from(skipped));
    m.insert("missing".to_string(), Value::from(missing));
    m.insert("failed".to_string(), Value::from(failed));
    if let Some(c) = current {
        m.insert("current".to_string(), Value::from(c));
    }
    if let Some(ls) = last_status {
        m.insert("lastStatus".to_string(), Value::from(ls));
    }
    Value::Object(m)
}

/// `iterateVideoImagesGeneration(db, dbPath, imageType, { force, mediaIds })`
/// materialized as the full NDJSON event vector (no mid-stream abort; `stopped`
/// is always `false` for a run that reaches the end).
pub fn iterate_video_images_generation(
    conn: &Connection,
    db_path: &str,
    image_type: &str,
    force: bool,
    media_ids: Option<&[Value]>,
) -> Vec<Value> {
    // requestedIds = imageType === 'marks' ? null : normalizeMediaIds(mediaIds)
    let requested_ids = if image_type == "marks" {
        None
    } else {
        normalize_media_ids(media_ids)
    };

    if !IMAGE_TYPES.contains(&image_type) {
        let mut m = Map::new();
        m.insert("type".to_string(), Value::from("error"));
        m.insert(
            "message".to_string(),
            Value::from(format!("Unknown image type: {image_type}")),
        );
        return vec![Value::Object(m)];
    }

    let mut events: Vec<Value> = Vec::new();

    // total
    let total: i64 = if let Some(ids) = &requested_ids {
        ids.len() as i64
    } else if image_type == "marks" {
        marks::count_all(conn).unwrap_or(0)
    } else {
        match get_video_media_type_id(conn).ok().flatten() {
            Some(tid) => media::count_by_media_type(conn, tid).unwrap_or(0),
            None => {
                // Early complete (NO `stopped` field).
                let mut m = Map::new();
                m.insert("type".to_string(), Value::from("complete"));
                m.insert("processed".to_string(), Value::from(0));
                m.insert("total".to_string(), Value::from(0));
                m.insert("created".to_string(), Value::from(0));
                m.insert("skipped".to_string(), Value::from(0));
                m.insert("missing".to_string(), Value::from(0));
                m.insert("failed".to_string(), Value::from(0));
                events.push(Value::Object(m));
                return events;
            }
        }
    };

    let mut processed: i64 = 0;
    let mut created: i64 = 0;
    let mut skipped: i64 = 0;
    let mut missing: i64 = 0;
    let mut failed: i64 = 0;
    let mut last_id: i64 = 0;
    let mut request_index: usize = 0;

    // Initial progress (no current / lastStatus).
    events.push(progress_event(
        processed, total, created, skipped, missing, failed, total, None, None,
    ));

    // Resolve the video type id once for the default (non-marks, non-requested)
    // branch — Node re-reads it each iteration, but it is constant.
    let video_type_id = if requested_ids.is_none() && image_type != "marks" {
        get_video_media_type_id(conn).ok().flatten()
    } else {
        None
    };

    loop {
        let item: Value;

        if let Some(ids) = &requested_ids {
            if request_index >= ids.len() {
                break;
            }
            let id = ids[request_index];
            request_index += 1;
            match media::find_by_id(conn, id).ok().flatten() {
                Some(row) => item = row,
                None => {
                    processed += 1;
                    missing += 1;
                    let remaining = (total - processed).max(0);
                    events.push(progress_event(
                        processed, total, created, skipped, missing, failed, remaining, None,
                        Some("missing"),
                    ));
                    continue;
                }
            }
        } else if image_type == "marks" {
            match marks::find_next_with_media_after_id(conn, last_id).ok().flatten() {
                Some(row) => item = row,
                None => break,
            }
        } else {
            let tid = match video_type_id {
                Some(t) => t,
                None => break,
            };
            match media::find_next_by_media_type_after_id(conn, tid, last_id)
                .ok()
                .flatten()
            {
                Some(row) => item = row,
                None => break,
            }
        }

        last_id = item.get("id").and_then(|v| v.as_i64()).unwrap_or(0);

        // `if (!force && hasGeneratedImage(...))` → skip.
        if !force && has_generated_image(db_path, image_type, last_id) {
            processed += 1;
            skipped += 1;
            let remaining = (total - processed).max(0);
            // current = item.path || item.media?.path
            let current = as_string_value(item.get("path"))
                .filter(|s| !s.is_empty())
                .or_else(|| media_path_of(&item));
            events.push(progress_event(
                processed,
                total,
                created,
                skipped,
                missing,
                failed,
                remaining,
                current.as_deref(),
                Some("skipped"),
            ));
            continue;
        }

        let (status, current) = generate_video_image(db_path, image_type, &item, force);
        processed += 1;
        match status {
            GenStatus::Created => {
                created += 1;
                // grid: `upsertVisualHashForMedia` + `upsertClipEmbeddingForMedia`
                // awaited-but-swallowed.
                if image_type == "grid" {
                    if let Some(id) = item.get("id").and_then(Value::as_i64) {
                        let _ = crate::services::visual_hash_backfill::upsert_visual_hash_for_media(
                            conn, db_path, id,
                        );
                        let root = std::path::Path::new(db_path)
                            .parent()
                            .map(|p| p.to_path_buf())
                            .unwrap_or_default();
                        let _ = crate::services::clip_embeddings::upsert_clip_embedding_for_media(
                            conn, db_path, &root, id,
                        );
                    }
                }
            }
            GenStatus::Skipped => skipped += 1,
            GenStatus::Missing => missing += 1,
            GenStatus::Failed => failed += 1,
        }
        let remaining = (total - processed).max(0);
        events.push(progress_event(
            processed,
            total,
            created,
            skipped,
            missing,
            failed,
            remaining,
            current.as_deref(),
            Some(status.as_str()),
        ));
    }

    // Final complete (WITH `stopped`, always false for a non-aborted run).
    let mut m = Map::new();
    m.insert("type".to_string(), Value::from("complete"));
    m.insert("processed".to_string(), Value::from(processed));
    m.insert("total".to_string(), Value::from(total));
    m.insert("created".to_string(), Value::from(created));
    m.insert("skipped".to_string(), Value::from(skipped));
    m.insert("missing".to_string(), Value::from(missing));
    m.insert("failed".to_string(), Value::from(failed));
    m.insert("stopped".to_string(), Value::from(false));
    events.push(Value::Object(m));

    events
}
