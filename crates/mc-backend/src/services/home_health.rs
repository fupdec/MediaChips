//! Home health — port of `getHomeHealthLite` and `getHomeHealth` from
//! `api/services/homeHealth.ts`, plus the `tagImageAiUpscale` helpers they lean
//! on (`isTagImageAiUpscaleDone`, `hasAnyUpscaleCandidateFiles`,
//! `getTagImageAiUpscaleStatus`), the CLIP backfill status
//! (`getClipEmbeddingBackfillStatus`) and the face detection status.
//!
//! The full health never loads an ML model: CLIP / face parts are DB counts plus
//! generated-asset folder scans, and the CLIP `modelStatus` is the on-disk check
//! (`downloaded` / `not_downloaded`) since no in-process runtime exists here.
//!
//! `getHomeHealthLite` is different: four of its five fields are the pure COUNT
//! backfill readers already ported in `services::backfill_status`, and the fifth
//! (`tagImageAiUpscale`) is only a settings read plus a shallow walk of the
//! library `meta/` folder matching tag-image file names. No model, no ffmpeg, no
//! image decode (the lite hint never calls `probeImageDimensions`).
//!
//! Shape (key order mirrors the JS object literal, preserved by
//! `serde_json`'s `preserve_order`):
//!
//! ```json
//! { "fingerprint": …, "contentHash": …, "oshash": …, "videoCodec": …,
//!   "tagImageAiUpscale": { "done": bool, "suggested": bool, "downloadSizeMb": 50 } }
//! ```

use std::path::Path;

use regex::Regex;
use rusqlite::Connection;
use serde_json::{json, Value};

use crate::repositories::settings;
use crate::services::backfill_status;

/// `api/services/tagImageAiUpscale.ts`: `TAG_IMAGES_AI_UPSCALED_SETTING`.
const TAG_IMAGES_AI_UPSCALED_SETTING: &str = "migrations.tagImagesAiUpscaledV5";
/// `TAG_AI_UPSCALE_DOWNLOAD_SIZE_MB`.
const TAG_AI_UPSCALE_DOWNLOAD_SIZE_MB: i64 = 50;

/// `getHomeHealthLite(db)`.
///
/// `sqlite_path` is the active `path` query value (`…/<id>/db.sqlite`); the
/// library folder (`db.path` in Node, which `meta/` hangs off) is its parent.
pub fn get_home_health_lite(conn: &Connection, sqlite_path: &str) -> rusqlite::Result<Value> {
    let fingerprint = backfill_status::get_fingerprint_backfill_status(conn)?;
    let content_hash = backfill_status::get_content_hash_backfill_status();
    let oshash = backfill_status::get_oshash_backfill_status(conn)?;
    let video_codec = backfill_status::get_video_codec_backfill_status(conn)?;
    let tag_image_ai_upscale = tag_image_ai_upscale_lite_hint(conn, sqlite_path)?;

    Ok(json!({
        "fingerprint": fingerprint,
        "contentHash": content_hash,
        "oshash": oshash,
        "videoCodec": video_codec,
        "tagImageAiUpscale": tag_image_ai_upscale,
    }))
}

/// `getTagImageAiUpscaleLiteHint(db)`: when the one-time V5 migration is already
/// marked done the hint is a constant; otherwise it reports whether any tag image
/// slot exists on disk (a cheap "offer the migration?" signal).
fn tag_image_ai_upscale_lite_hint(
    conn: &Connection,
    sqlite_path: &str,
) -> rusqlite::Result<Value> {
    if is_tag_image_ai_upscale_done(conn)? {
        return Ok(json!({
            "done": true,
            "suggested": false,
            "downloadSizeMb": TAG_AI_UPSCALE_DOWNLOAD_SIZE_MB,
        }));
    }

    // Node: `const dbPath = db.path; suggested = dbPath ? await hasAny… : false`.
    // The active library always has a path, so this always scans. The folder
    // `meta/` lives under is the parent of the sqlite file.
    let lib_dir = Path::new(sqlite_path)
        .parent()
        .unwrap_or_else(|| Path::new(""));
    let suggested = has_any_upscale_candidate_files(lib_dir);

    Ok(json!({
        "done": false,
        "suggested": suggested,
        "downloadSizeMb": TAG_AI_UPSCALE_DOWNLOAD_SIZE_MB,
    }))
}

/// `isTagImageAiUpscaleDone(db)`: `settings.findByOption(TAG_IMAGES_AI_UPSCALED_SETTING)`
/// then `parseBooleanSetting(row?.value)` (default `false`).
pub(crate) fn is_tag_image_ai_upscale_done(conn: &Connection) -> rusqlite::Result<bool> {
    let row = settings::find_by_option(conn, TAG_IMAGES_AI_UPSCALED_SETTING)?;
    let value = row.get("value");
    Ok(parse_boolean_setting(value))
}

/// Port of `shared/parseBooleanSetting.ts` (fallback `false`), applied to the
/// settings `value` field. In practice `settings.value` is TEXT or NULL, but the
/// bool / number arms mirror the JS `=== true/1`, `=== false/0` fast paths.
fn parse_boolean_setting(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => match n.as_i64() {
            Some(1) => true,
            Some(0) => false,
            // Any other number: JS falls through to `String(n).toLowerCase()`,
            // which never matches a TRUE/FALSE token → fallback false.
            _ => false,
        },
        Some(Value::String(s)) => {
            if s.is_empty() {
                return false;
            }
            matches!(s.to_lowercase().as_str(), "1" | "true" | "yes" | "on")
        }
        // Arrays / objects: JS `String(value)` never matches a token → false.
        Some(_) => false,
    }
}

/// `hasAnyUpscaleCandidateFiles(dbPath)`: true as soon as any `meta/<id>/` holds a
/// tag-image file whose name parses as an AI-upscale slot. A missing `meta/` root,
/// or any directory that cannot be read, yields `false` / is skipped (matching the
/// Node `fs.existsSync` guard and per-dir try/catch). Order is irrelevant — the
/// result is a boolean over existence.
fn has_any_upscale_candidate_files(lib_dir: &Path) -> bool {
    let meta_root = lib_dir.join("meta");
    if !meta_root.exists() {
        return false;
    }

    let name_re = tag_image_name_regex();

    let meta_dirs = match std::fs::read_dir(&meta_root) {
        Ok(entries) => entries,
        Err(_) => return false,
    };
    for entry in meta_dirs.flatten() {
        // Only directories (`entry.isDirectory()`).
        match entry.file_type() {
            Ok(ft) if ft.is_dir() => {}
            _ => continue,
        }
        let dir = entry.path();
        let files = match std::fs::read_dir(&dir) {
            Ok(f) => f,
            Err(_) => continue, // Node: `try { readdir } catch { continue }`.
        };
        for file in files.flatten() {
            let file_name = file.file_name().to_string_lossy().into_owned();
            if is_upscale_candidate_name(&name_re, &file_name) {
                return true;
            }
        }
    }
    false
}

/// `parseTagImageFileName`'s regex:
/// `^(\d+)_(main|alt|custom1|custom2|avatar|header)\.(jpe?g|png|webp)$` (i).
fn tag_image_name_regex() -> Regex {
    Regex::new(r"(?i)^(\d+)_(main|alt|custom1|custom2|avatar|header)\.(jpe?g|png|webp)$").unwrap()
}

/// A file name is a candidate when it parses AND the slot type is an AI-upscale
/// type (`isTagAiUpscaleType` — the five slots minus `header`). The regex above
/// already allows `header`, so the explicit membership check drops it, exactly as
/// the Node pipeline does (`parseTagImageFileName` then `isTagAiUpscaleType`).
fn is_upscale_candidate_name(re: &Regex, file_name: &str) -> bool {
    match re.captures(file_name) {
        Some(caps) => {
            let ty = caps.get(2).map(|m| m.as_str().to_lowercase()).unwrap_or_default();
            matches!(ty.as_str(), "main" | "alt" | "custom1" | "custom2" | "avatar")
        }
        None => false,
    }
}

// ===========================================================================
// Full `getHomeHealth(db)`
// ===========================================================================

/// `TAG_IMAGE_SAVE_WIDTH` / `TAG_AVATAR_SAVE_WIDTH` (`shared/tagImages.ts`).
const TAG_IMAGE_SAVE_WIDTH: i64 = 600;
const TAG_AVATAR_SAVE_WIDTH: i64 = 320;
/// `TAG_AI_UPSCALE_TYPES`, in declaration order (the `byType` key order).
const TAG_AI_UPSCALE_TYPES: [&str; 5] = ["main", "alt", "custom1", "custom2", "avatar"];
/// `STATUS_CACHE_TTL_MS`.
const STATUS_CACHE_TTL_MS: u128 = 60_000;

/// `getHomeHealth(db)`.
///
/// `sqlite_path` is the `?path=` value; `db.path` (the library folder) is its
/// parent and `db.path_databases` its grandparent. The CLIP part reads the
/// in-process runtime state (`services::clip_runtime`: loaded / loading / error,
/// else the on-disk downloaded / not_downloaded); the face detector is still a
/// status read only.
pub fn get_home_health(conn: &Connection, sqlite_path: &str) -> rusqlite::Result<Value> {
    let lib_dir = Path::new(sqlite_path).parent().unwrap_or_else(|| Path::new(""));
    let lib_dir_str = lib_dir.to_str().unwrap_or("").to_string();
    let databases_root = lib_dir.parent().unwrap_or_else(|| Path::new(""));

    let duplicates = get_duplicate_counts(conn)?;
    let fingerprint = backfill_status::get_fingerprint_backfill_status(conn)?;
    let content_hash = backfill_status::get_content_hash_backfill_status();
    let oshash = backfill_status::get_oshash_backfill_status(conn)?;
    let video_codec = backfill_status::get_video_codec_backfill_status(conn)?;
    let video_images =
        crate::services::video_images_generation::get_video_images_generation_status(
            conn,
            &lib_dir_str,
        )?;
    let image_thumbs =
        crate::services::image_thumbs_generation::get_image_thumbs_generation_status(
            conn,
            &lib_dir_str,
        )?;
    let database = get_active_database_size(lib_dir);
    let tag_upscale = get_tag_image_ai_upscale_status(conn, &lib_dir_str)?;
    let clip_status =
        crate::services::clip_embeddings::get_backfill_status(conn, &lib_dir_str, databases_root)?;
    let faces_status = get_face_detection_status(conn)?;

    // summarizeGeneratedImagesStatus({...videoImages, 'image-thumbs': imageThumbs})
    let mut by_type = match &video_images {
        Value::Object(m) => m.clone(),
        _ => serde_json::Map::new(),
    };
    by_type.insert("image-thumbs".into(), image_thumbs.clone());
    let total_pending: f64 = by_type.values().map(|v| num(v.get("pending"))).sum();
    let generated_images =
        json!({ "byType": Value::Object(by_type), "totalPending": total_pending as i64 });

    let clip = json!({
        "total": num(clip_status.get("total")) as i64,
        "pending": num(clip_status.get("pending")) as i64,
        "hashed": num(clip_status.get("hashed")) as i64,
        "modelStatus": clip_status["modelStatus"],
        "model": clip_status["model"],
    });
    let faces = json!({
        "total": num(faces_status.get("total")) as i64,
        "pending": num(faces_status.get("pending")) as i64,
        "generated": num(faces_status.get("generated")) as i64,
        "faces": num(faces_status.get("faces")) as i64,
    });
    let tag_payload = json!({
        "done": tag_upscale["done"],
        "pendingCount": tag_upscale["pendingCount"],
        "suggested": tag_upscale["suggested"],
        "downloadSizeMb": tag_upscale["downloadSizeMb"],
    });

    let score = compute_health_score(
        &generated_images,
        &image_thumbs,
        &clip,
        &fingerprint,
        &faces,
        &video_codec,
        &duplicates,
        &tag_payload,
    );
    let queue = build_health_queue(
        &generated_images,
        &image_thumbs,
        &fingerprint,
        &video_codec,
        &clip,
        &faces,
        &duplicates,
        &tag_payload,
    );

    Ok(json!({
        "score": score,
        "queue": queue,
        "duplicates": duplicates,
        "fingerprint": fingerprint,
        "contentHash": content_hash,
        "oshash": oshash,
        "videoCodec": video_codec,
        "generatedImages": generated_images,
        "imageThumbs": image_thumbs,
        "clip": clip,
        "faces": faces,
        "database": database,
        "tagImageAiUpscale": tag_payload,
    }))
}

/// `Number(x || 0)` over a JSON value (numbers only; anything else -> 0).
fn num(v: Option<&Value>) -> f64 {
    v.and_then(|v| v.as_f64()).unwrap_or(0.0)
}

/// `getDuplicateCounts(db)`.
fn get_duplicate_counts(conn: &Connection) -> rusqlite::Result<Value> {
    let count = |sql: &str| -> rusqlite::Result<i64> { conn.query_row(sql, [], |r| r.get(0)) };
    let by_filesize = count(
        "SELECT COUNT(*) AS count FROM media m WHERE m.filesize > 0 AND m.filesize IN (\
           SELECT filesize FROM media WHERE filesize > 0 GROUP BY filesize HAVING COUNT(*) > 1)",
    )?;
    let by_oshash = count(
        "SELECT COUNT(*) AS count FROM media m WHERE m.oshash IS NOT NULL AND m.oshash != '' \
           AND m.oshash IN (SELECT oshash FROM media WHERE oshash IS NOT NULL AND oshash != '' \
           GROUP BY oshash HAVING COUNT(*) > 1)",
    )?;
    let by_visual_hash = count(
        "SELECT COUNT(*) AS count FROM media m WHERE m.visualHash IS NOT NULL AND m.visualHash != '' \
           AND m.visualHash IN (SELECT visualHash FROM media WHERE visualHash IS NOT NULL \
           AND visualHash != '' GROUP BY visualHash HAVING COUNT(*) > 1)",
    )?;
    Ok(json!({
        "byFilesize": by_filesize,
        "byContentHash": 0,
        "byOshash": by_oshash,
        "byFingerprint": by_oshash,
        "byVisualHash": by_visual_hash,
    }))
}

/// `getActiveDatabaseSize(db)`: `{ id: db.config?.id || null, name: db.config?.name
/// || null, bytes }`. `db.config` is the server `config.json` `databases` entry the
/// active library was opened from; its `id` is the library folder name, so the
/// entry is looked up by that name (read-only, no normalization side effects).
fn get_active_database_size(lib_dir: &Path) -> Value {
    let bytes = crate::services::directory_size::get_directory_size(lib_dir);
    let folder = lib_dir.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let entry = std::fs::read_to_string(crate::services::config_file::get_app_config_path())
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|cfg| {
            cfg.get("databases")?
                .as_array()?
                .iter()
                .find(|d| match d.get("id") {
                    Some(Value::String(s)) => s == folder,
                    Some(Value::Number(n)) => n.to_string() == folder,
                    _ => false,
                })
                .cloned()
        });
    let truthy = |v: Option<&Value>| -> Value {
        match v {
            None | Some(Value::Null) | Some(Value::Bool(false)) => Value::Null,
            Some(Value::String(s)) if s.is_empty() => Value::Null,
            Some(Value::Number(n)) if n.as_f64() == Some(0.0) => Value::Null,
            Some(v) => v.clone(),
        }
    };
    let (id, name) = match &entry {
        Some(e) => (truthy(e.get("id")), truthy(e.get("name"))),
        None => (Value::Null, Value::Null),
    };
    json!({ "id": id, "name": name, "bytes": bytes })
}

// ---------------------------------------------------------------------------
// getTagImageAiUpscaleStatus
// ---------------------------------------------------------------------------

struct StatusCache {
    db_path: String,
    at: std::time::Instant,
    value: Value,
}

static TAG_STATUS_CACHE: std::sync::Mutex<Option<StatusCache>> = std::sync::Mutex::new(None);

/// `clearTagImageAiUpscaleStatusCache(dbPath)`: drops the cache when `db_path` is
/// empty or matches the cached library.
pub(crate) fn clear_tag_image_ai_upscale_status_cache(db_path: &str) {
    let mut guard = TAG_STATUS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if db_path.is_empty() || guard.as_ref().map(|c| c.db_path == db_path).unwrap_or(false) {
        *guard = None;
    }
}

fn empty_by_type() -> serde_json::Map<String, Value> {
    TAG_AI_UPSCALE_TYPES.iter().map(|t| (t.to_string(), Value::from(0))).collect()
}

/// `getTagImageAiUpscaleStatus(db)`: constant when the V5 migration is done;
/// otherwise the first undersized tag image (60 s module cache per library).
pub(crate) fn get_tag_image_ai_upscale_status(conn: &Connection, lib_dir: &str) -> rusqlite::Result<Value> {
    if is_tag_image_ai_upscale_done(conn)? {
        return Ok(json!({
            "done": true, "pendingCount": 0, "byType": empty_by_type(),
            "downloadSizeMb": TAG_AI_UPSCALE_DOWNLOAD_SIZE_MB, "suggested": false,
        }));
    }
    if lib_dir.is_empty() {
        return Ok(json!({
            "done": false, "pendingCount": 0, "byType": empty_by_type(),
            "downloadSizeMb": TAG_AI_UPSCALE_DOWNLOAD_SIZE_MB, "suggested": false,
        }));
    }
    {
        let guard = TAG_STATUS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = guard.as_ref() {
            if c.db_path == lib_dir && c.at.elapsed().as_millis() < STATUS_CACHE_TTL_MS {
                return Ok(c.value.clone());
            }
        }
    }
    let first = find_first_pending_tag_image(Path::new(lib_dir));
    let mut by_type = empty_by_type();
    if let Some(ty) = &first {
        by_type.insert(ty.clone(), Value::from(1));
    }
    let value = json!({
        "done": false,
        "pendingCount": if first.is_some() { 1 } else { 0 },
        "byType": by_type,
        "downloadSizeMb": TAG_AI_UPSCALE_DOWNLOAD_SIZE_MB,
        "suggested": first.is_some(),
    });
    *TAG_STATUS_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some(StatusCache {
        db_path: lib_dir.to_string(),
        at: std::time::Instant::now(),
        value: value.clone(),
    });
    Ok(value)
}

/// `findFirstPendingTagImage(dbPath)` -> the slot type of the first tag image whose
/// display size is below its AI-upscale target (`needsTagAiUpscale`), in
/// `readdir` order over `meta/<id>/`.
fn find_first_pending_tag_image(lib_dir: &Path) -> Option<String> {
    let meta_root = lib_dir.join("meta");
    if !meta_root.exists() {
        return None;
    }
    let re = tag_image_name_regex();
    for entry in std::fs::read_dir(&meta_root).ok()?.flatten() {
        match entry.file_type() {
            Ok(ft) if ft.is_dir() => {}
            _ => continue,
        }
        let files = match std::fs::read_dir(entry.path()) {
            Ok(f) => f,
            Err(_) => continue,
        };
        for file in files.flatten() {
            let file_name = file.file_name().to_string_lossy().into_owned();
            let ty = match re.captures(&file_name) {
                Some(c) => c.get(2).map(|m| m.as_str().to_lowercase()).unwrap_or_default(),
                None => continue,
            };
            let target = match ty.as_str() {
                "avatar" => TAG_AVATAR_SAVE_WIDTH,
                "main" | "alt" | "custom1" | "custom2" => TAG_IMAGE_SAVE_WIDTH,
                _ => continue,
            };
            let path = file.path();
            let dims =
                match crate::services::image_dims::get_image_metadata(path.to_str().unwrap_or("")) {
                    Some(d) => d,
                    None => continue,
                };
            if dims.width <= 0 || dims.height <= 0 {
                continue;
            }
            if dims.width.max(dims.height) < target {
                return Some(ty);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// getFaceDetectionStatus
// ---------------------------------------------------------------------------

fn get_face_detection_status(conn: &Connection) -> rusqlite::Result<Value> {
    use rusqlite::OptionalExtension;
    let video_type_id: Option<i64> = conn
        .query_row("SELECT id FROM mediaTypes WHERE type = 'video' LIMIT 1", [], |r| r.get(0))
        .optional()?
        .filter(|&id: &i64| id != 0);
    let total = match video_type_id {
        Some(tid) => crate::repositories::media::count_by_media_type(conn, tid)?,
        None => 0,
    };
    let generated: i64 =
        conn.query_row("SELECT count(distinct mediaId) FROM faces", [], |r| r.get(0))?;
    let faces: i64 = conn.query_row("SELECT count(*) FROM faces", [], |r| r.get(0))?;
    Ok(json!({
        "total": total,
        "generated": generated,
        "pending": (total - generated).max(0),
        "faces": faces,
    }))
}

// ---------------------------------------------------------------------------
// computeHealthScore / buildHealthQueue
// ---------------------------------------------------------------------------

fn pending_ratio(pending: f64, total: f64) -> f64 {
    if pending <= 0.0 {
        return 0.0;
    }
    if total <= 0.0 {
        return 1.0;
    }
    (pending / total).min(1.0)
}

fn visuals_totals(generated_images: &Value, image_thumbs: &Value) -> (f64, f64) {
    let mut pending = 0.0;
    let mut total = 0.0;
    for key in ["preview", "grid", "marks"] {
        let item = generated_images.get("byType").and_then(|b| b.get(key));
        pending += num(item.and_then(|i| i.get("pending")));
        total += num(item.and_then(|i| i.get("total")));
    }
    pending += num(image_thumbs.get("pending"));
    total += num(image_thumbs.get("total"));
    (pending, total)
}

fn duplicate_signal_count(d: &Value) -> f64 {
    num(d.get("byFilesize"))
        .max(num(d.get("byFingerprint")))
        .max(num(d.get("byVisualHash")))
}

fn tag_upscale_flag(t: &Value) -> bool {
    let done = t.get("done").and_then(|v| v.as_bool()).unwrap_or(false);
    let suggested = t.get("suggested").and_then(|v| v.as_bool()).unwrap_or(false);
    !done && (suggested || num(t.get("pendingCount")) > 0.0)
}

#[allow(clippy::too_many_arguments)]
fn compute_health_score(
    generated_images: &Value,
    image_thumbs: &Value,
    clip: &Value,
    fingerprint: &Value,
    faces: &Value,
    video_codec: &Value,
    duplicates: &Value,
    tag: &Value,
) -> i64 {
    // JS Math.round == f64::round for the non-negative values seen here.
    let r = |v: &Value| pending_ratio(num(v.get("pending")), num(v.get("total")));
    let mut score = 100.0;
    let (vp, vt) = visuals_totals(generated_images, image_thumbs);
    score -= (25.0 * pending_ratio(vp, vt)).round();
    score -= (20.0 * r(clip)).round();
    score -= (15.0 * r(fingerprint)).round();
    score -= (10.0 * r(faces)).round();
    score -= (10.0 * r(video_codec)).round();
    let dup = duplicate_signal_count(duplicates);
    if dup >= 50.0 {
        score -= 15.0;
    } else if dup >= 10.0 {
        score -= 10.0;
    } else if dup > 0.0 {
        score -= 5.0;
    }
    if tag_upscale_flag(tag) {
        score -= 5.0;
    }
    f64::clamp(score, 0.0, 100.0) as i64
}

fn queue_item(id: &str, severity: &str, count: f64, auto: bool, section: &str) -> Value {
    json!({
        "id": id,
        "severity": severity,
        "count": count as i64,
        "autoFixable": auto,
        "settingsSection": section,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_health_queue(
    generated_images: &Value,
    image_thumbs: &Value,
    fingerprint: &Value,
    video_codec: &Value,
    clip: &Value,
    faces: &Value,
    duplicates: &Value,
    tag: &Value,
) -> Value {
    let mut q = Vec::new();
    let (vp, _) = visuals_totals(generated_images, image_thumbs);
    if vp > 0.0 {
        q.push(queue_item("visuals", "info", vp, true, "generate_video_images"));
    }
    let p = |v: &Value| num(v.get("pending"));
    if p(fingerprint) > 0.0 {
        q.push(queue_item("fingerprint", "info", p(fingerprint), true, "oshash_backfill"));
    }
    if p(video_codec) > 0.0 {
        q.push(queue_item("codec", "info", p(video_codec), true, "video_codec_backfill"));
    }
    if p(clip) > 0.0 {
        let ready = matches!(
            clip.get("modelStatus").and_then(|v| v.as_str()),
            Some("downloaded" | "loaded" | "loading")
        );
        q.push(queue_item("clip", "info", p(clip), ready, "clip_embedding_backfill"));
    }
    if p(faces) > 0.0 {
        q.push(queue_item("faces", "info", p(faces), false, "detect_faces"));
    }
    let dup = duplicate_signal_count(duplicates);
    if dup > 0.0 {
        q.push(queue_item("duplicates", "warning", dup, false, "find_duplicates"));
    }
    if tag_upscale_flag(tag) {
        let count = num(tag.get("pendingCount"));
        q.push(queue_item("tagUpscale", "info", count, false, "tag_image_ai_upscale"));
    }
    // Navigate-only tip; never scored. Always present.
    q.push(queue_item("missing", "info", 0.0, false, "find_missing"));
    Value::Array(q)
}
