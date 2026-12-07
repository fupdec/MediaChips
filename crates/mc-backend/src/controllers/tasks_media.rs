//! Port of the two "quiet, no-thumb" media-metadata backfill routes in
//! `api/controllers/tasks/TasksMedia.controller.ts`:
//!
//!   POST /api/Task/ensureImageDimensions   (UpdateMediaInfoRequestSchema)
//!        -> { width, height[, orientation] }
//!   POST /api/Task/ensureMediaMetadataBulk (EnsureMediaMetadataBulkRequestSchema)
//!        -> { items: [...] }
//!
//! These mirror `mediaPostProcess.ensureImageDimensions` /
//! `mediaPostProcess.ensureMediaMetadata`: they persist width/height/orientation
//! (images) or duration/bitrate/codec/fps + `mediaCreatedAt` (video/audio) using
//! the `ffprobe` + `image`-crate engines, with no thumbnail generation. Both
//! write to the DB, so each takes the migration `confirm=1` gate. The catch path
//! reproduces `sendAsClientError(err, fallback)` (HTTP 400 with
//! `err.message || fallback`); per-item failures inside the bulk pass are
//! swallowed (the item is dropped, as Node's inner `try/catch` returns `null`).

use axum::body::Bytes;
use axum::extract::Query;
use axum::response::Response;
use rusqlite::Connection;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

use crate::controllers::media::WriteQuery;
use crate::controllers::tasks_video_preview::{library_folder, win32_parse_name};
use crate::db;
use crate::http;
use crate::paths::{
    build_path_lookup_variants, normalize_media_path, paths_equivalent, win32_basename, win32_join,
};
use crate::repositories::image_metadata;
use crate::repositories::media as media_repo;
use crate::repositories::media_types as media_types_repo;
use crate::repositories::tags_in_media;
use crate::repositories::video_metadata;
use crate::services::add_media_dedup;
use crate::services::check_files_exist;
use crate::services::cloud_metadata_backfill;
use crate::services::ffmpeg;
use crate::services::ffprobe;
use crate::services::folder_thumb;
use crate::services::image_dims;
use crate::services::image_thumbs_generation;
use crate::services::media_items_loader;
use crate::services::missing_media;
use crate::services::nas_media_assets;
use crate::services::media_type::{
    is_audio_media_type, is_image_media_type, is_text_media_type, is_video_media_type,
};
use crate::services::oshash_backfill;
use crate::services::text_content_index;
use crate::services::zip_gallery;
use crate::validation::{js_boolean, js_number_to_string, js_string_non_null, js_to_number, type_name};

type Issues = Vec<(String, String)>;

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// `req.body` as a JSON value (`express.json()` yields `{}` for an empty body).
fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// `sendAsClientError` fallback: `apiErrorMessage(err) || fallback`.
fn client_error(message: String, fallback: &str) -> String {
    if message.is_empty() {
        fallback.to_string()
    } else {
        message
    }
}

/// `Number(x)` is integral and fits an i64 (the only ids/type-ids that can match
/// an INTEGER column). A non-integral / NaN value matches no row, exactly as a
/// float bound against drizzle's integer `eq`.
fn integral_i64(f: f64) -> Option<i64> {
    if f.is_finite() && f.fract() == 0.0 && f >= i64::MIN as f64 && f <= i64::MAX as f64 {
        Some(f as i64)
    } else {
        None
    }
}

/// Read a key from a possibly-`Null` JSON value (`value?.key`): `None` when the
/// value is not an object or the key is absent.
fn field<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.as_object().and_then(|m| m.get(key))
}

/// `Number(x) || 0` for a field read as an integer response value.
fn num_or_zero(v: Option<&Value>) -> i64 {
    let n = match v {
        Some(x) => js_to_number(x),
        None => f64::NAN,
    };
    if n.is_finite() && n != 0.0 {
        n.trunc() as i64
    } else {
        0
    }
}

/// `Number(x) || 1` (orientation).
fn num_or_one(v: Option<&Value>) -> i64 {
    let n = match v {
        Some(x) => js_to_number(x),
        None => f64::NAN,
    };
    if n.is_finite() && n != 0.0 {
        n.trunc() as i64
    } else {
        1
    }
}

/// A finite JS number → an integral JSON number when integral, else a float.
fn num_value(f: f64) -> Value {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 9.007_199_254_740_992e15 {
        Value::from(f as i64)
    } else {
        Value::from(f)
    }
}

/// `value ?? null`: an absent key or an explicit `null` → `Null`, else the value.
fn coalesce_null(v: Option<&Value>) -> Value {
    match v {
        Some(x) if !x.is_null() => x.clone(),
        _ => Value::Null,
    }
}

/// `field || null` for an id3 tag: `None`/empty → `Null`, else the string.
fn opt_str_value(s: &Option<String>) -> Value {
    match s {
        Some(v) if !v.is_empty() => Value::from(v.clone()),
        _ => Value::Null,
    }
}

/// `String(media[key] || '')`: a falsy value (`null`/`''`/`0`/absent) → `""`,
/// else `String(value)`.
fn string_or_empty(v: Option<&Value>) -> String {
    match v {
        Some(x) if js_boolean(x) => js_string_non_null(x),
        _ => String::new(),
    }
}

/// `Number(row?.filesize) || Number(media.filesize) || 0`.
fn filesize_resolve(row: &Option<Value>, media: &Value) -> i64 {
    let from_row = match row {
        Some(r) => js_to_number(field(r, "filesize").unwrap_or(&Value::Null)),
        None => f64::NAN,
    };
    if from_row.is_finite() && from_row != 0.0 {
        return from_row.trunc() as i64;
    }
    let from_media = js_to_number(field(media, "filesize").unwrap_or(&Value::Null));
    if from_media.is_finite() && from_media != 0.0 {
        return from_media.trunc() as i64;
    }
    0
}

/// `fileExists(path)` (api/services/contentHash.ts): a virtual-zip path checks
/// the archive entry; otherwise a filesystem-variant lookup.
fn file_exists(path: &str) -> bool {
    if path.contains("!/") && zip_gallery::is_virtual_zip_path(path) {
        return zip_gallery::zip_entry_exists(path);
    }
    oshash_backfill::resolve_existing_path(path).is_some()
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

/// `UpdateMediaInfoRequestSchema = z.object({ id: z.union([z.number(),
/// z.string()]) })`. A union field never emits "Required": an absent or
/// wrong-typed `id` → `invalid_union` ("Invalid input"). Returns the raw id.
fn validate_update_media_info(body: Value) -> Result<Value, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    match obj.get("id") {
        Some(v @ Value::Number(_)) | Some(v @ Value::String(_)) => Ok(v.clone()),
        _ => Err(vec![("id".into(), "Invalid input".into())]),
    }
}

/// `EnsureMediaMetadataBulkRequestSchema = z.object({ ids:
/// z.array(z.union([z.number(), z.string()])).min(1).max(64) })`. Issue order
/// mirrors zod: root, then `ids` type / length (min/max), then each element.
fn validate_ensure_bulk(body: Value) -> Result<Vec<Value>, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let arr = match obj.get("ids") {
        None => return Err(vec![("ids".into(), "Required".into())]),
        Some(Value::Array(a)) => a,
        Some(other) => {
            return Err(vec![(
                "ids".into(),
                format!("Expected array, received {}", type_name(other)),
            )])
        }
    };

    let mut issues: Issues = Vec::new();
    if arr.is_empty() {
        issues.push((
            "ids".into(),
            "Array must contain at least 1 element(s)".into(),
        ));
    }
    if arr.len() > 64 {
        issues.push((
            "ids".into(),
            "Array must contain at most 64 element(s)".into(),
        ));
    }
    for (i, el) in arr.iter().enumerate() {
        match el {
            Value::Number(_) | Value::String(_) => {}
            _ => issues.push((format!("ids.{i}"), "Invalid input".into())),
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(arr.clone())
}

// ---------------------------------------------------------------------------
// POST /api/Task/updateMediaInfo
// ---------------------------------------------------------------------------

/// `updateMediaInfo`: re-probe a media's metadata (`refreshMediaInfo`), then
/// refresh its `filesize` (stat, or the zip entry size for a virtual zip path).
/// Unknown id / missing file → quiet `"success"`.
pub async fn update_media_info(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update media info");
    }
    let raw = parse_body(&body);
    let force = raw.get("force") == Some(&Value::Bool(true));
    let id_val = match validate_update_media_info(raw) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let remote = match remote_media_of(&conn, js_to_number(&id_val)) {
        Ok(r) => r,
        Err(e) => {
            return http::send_bad_request(client_error(e, "Some error occurred while updating media info."))
        }
    };
    if let Some((id, kind)) = remote {
        drop(conn);
        let db_file = q.path.clone();
        let run = move || -> Result<(), String> {
            match kind {
                // "Update file info": the user waits for the new values, so probe now even if the card looks complete.
                RemoteMedia::Nas if force => nas_media_assets::refresh(id).map(|_| ()),
                // Automatic refreshes (inspector, card backfill): a NAS probe reads the file over the network and can
                // take a minute, so answer now and let the metadata snapshot poll pick the result up.
                RemoteMedia::Nas => {
                    nas_media_assets::request(id);
                    Ok(())
                }
                RemoteMedia::Cloud => cloud_metadata_backfill::refresh_cloud_media_metadata(&db_file, id, false).map(|_| ()),
            }
        };
        return match tokio::task::spawn_blocking(run).await {
            Ok(Ok(())) => http::send_text_html("success"),
            Ok(Err(e)) => http::send_bad_request(client_error(e, "Some error occurred while updating media info.")),
            Err(e) => http::send_server_error(e.to_string()),
        };
    }
    let db_path = library_folder(&q.path);
    match update_media_info_inner(&conn, js_to_number(&id_val), &db_path) {
        Ok(()) => http::send_text_html("success"),
        Err(e) => http::send_bad_request(client_error(
            e,
            "Some error occurred while updating media info.",
        )),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum RemoteMedia {
    /// `isNasMediaPath`: probed by `nas/mediaAssets`.
    Nas,
    /// `isCloudMediaPath || isDriveMediaPath`: `refreshCloudMediaMetadata`.
    Cloud,
}

fn remote_media_kind(path: &str) -> Option<RemoteMedia> {
    if crate::controllers::media_relink::parse_nas_media_path(path).is_some() {
        return Some(RemoteMedia::Nas);
    }
    let cloud = crate::controllers::media_copies_bulk::parse_cloud_media_path_full(path).is_some()
        || crate::controllers::media_copies_bulk::parse_drive_media_path(path).is_some();
    cloud.then_some(RemoteMedia::Cloud)
}

/// The card `Number(media_id)` names when its path is a remote source.
fn remote_media_of(conn: &Connection, media_id_f: f64) -> Result<Option<(i64, RemoteMedia)>, String> {
    let Some(iid) = integral_i64(media_id_f) else { return Ok(None) };
    let Some(media) = media_repo::find_by_id(conn, iid).map_err(|e| e.to_string())? else { return Ok(None) };
    let path = string_or_empty(field(&media, "path"));
    Ok(remote_media_kind(&path).map(|kind| (media_id_of(&media), kind)))
}

fn update_media_info_inner(conn: &Connection, media_id_f: f64, db_path: &str) -> Result<(), String> {
    let media = match integral_i64(media_id_f) {
        Some(iid) => media_repo::find_by_id(conn, iid).map_err(|e| e.to_string())?,
        None => None,
    };
    let media = match media {
        Some(m) => m,
        None => return Ok(()),
    };
    let media_path = string_or_empty(field(&media, "path"));
    if media_path.is_empty() || !file_exists(&media_path) {
        return Ok(());
    }
    let mt_val = field(&media, "mediaTypeId").cloned().unwrap_or(Value::Null);
    let media_type = if js_boolean(&mt_val) {
        match integral_i64(js_to_number(&mt_val)) {
            Some(tid) => media_types_repo::find_by_id(conn, tid).map_err(|e| e.to_string())?,
            None => Value::Null,
        }
    } else {
        Value::Null
    };
    let id = media_id_of(&media);
    refresh_media_info(conn, id, &media_path, &media_type, db_path)?;

    // `media_id` from the body is `Number(media_id)`: always integral here
    // (the row was found by it).
    let mut d = Map::new();
    if !zip_gallery::is_virtual_zip_path(&media_path) {
        if let Some(resolved) = oshash_backfill::resolve_existing_path(&media_path) {
            let size = std::fs::metadata(&resolved).map_err(|e| e.to_string())?.len();
            d.insert("filesize".into(), Value::from(size));
        }
    } else if let Some(info) = zip_gallery::get_zip_entry_info(&media_path) {
        d.insert("filesize".into(), Value::from(info.filesize));
    }
    if !d.is_empty() {
        media_repo::update_by_id(conn, id, &d, false).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// `mediaPostProcess.refreshMediaInfo(media, mediaType)`.
fn refresh_media_info(
    conn: &Connection,
    media_id: i64,
    media_path: &str,
    media_type: &Value,
    db_path: &str,
) -> Result<(), String> {
    if is_video_media_type(media_type) {
        return refresh_video_media(conn, media_id, media_path);
    }
    if is_image_media_type(media_type) {
        // refreshImageMedia: getImageMetadata → upsert, createdAt, thumb regen.
        if let Some(meta) = image_dims::get_image_metadata(media_path) {
            let mut d = Map::new();
            d.insert("mediaId".into(), Value::from(media_id));
            d.insert("width".into(), Value::from(meta.width));
            d.insert("height".into(), Value::from(meta.height));
            d.insert("orientation".into(), Value::from(meta.orientation));
            image_metadata::upsert(conn, &d).map_err(|e| e.to_string())?;
        }
        apply_media_created_at_kind(conn, media_id, media_path, "image");
        let _ = image_thumbs_generation::create_image_thumb(media_path, media_id, db_path);
        return Ok(());
    }
    if is_audio_media_type(media_type) {
        // refreshAudioMedia: id3 upsert (no rename), createdAt, cover regen
        // via createAudioThumb only (no folder cover).
        if let Some(am) = ffprobe::probe_audio_metadata(media_path) {
            let mut d = Map::new();
            d.insert("mediaId".into(), Value::from(media_id));
            d.insert("duration".into(), Value::from(am.duration));
            if let Some(b) = am.bitrate {
                d.insert("bitrate".into(), Value::from(b));
            }
            if let Some(c) = &am.codec {
                d.insert("codec".into(), Value::from(c.clone()));
            }
            d.insert("title".into(), opt_str_value(&am.title));
            d.insert("artist".into(), opt_str_value(&am.artist));
            d.insert("album".into(), opt_str_value(&am.album));
            video_metadata::upsert(conn, &d).map_err(|e| e.to_string())?;
        }
        apply_media_created_at_kind(conn, media_id, media_path, "audio");
        let out = win32_join(&[db_path, "media/audios/thumbs", &format!("{media_id}.jpg")]);
        let _ = ffmpeg::extract_audio_cover_art(media_path, &out, 320.0, 4.0);
        return Ok(());
    }
    if is_text_media_type(media_type) {
        let indexed = match text_content_index::extract_text_index_from_path(media_path) {
            Some(p) => p,
            None => return Ok(()),
        };
        let _ = text_content_upsert(conn, media_id, &indexed);
        apply_media_created_at_kind(conn, media_id, media_path, "other");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// POST /api/Task/ensureImageDimensions
// ---------------------------------------------------------------------------

pub async fn ensure_image_dimensions(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("read image dimensions");
    }
    let id_val = match validate_update_media_info(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let media_id_f = js_to_number(&id_val);
    match ensure_image_dimensions_inner(&conn, media_id_f) {
        Ok(v) => http::send_ok(&v),
        Err(e) => http::send_bad_request(client_error(
            e,
            "Some error occurred while reading image dimensions.",
        )),
    }
}

/// The controller body of `ensureImageDimensions` (everything inside the Node
/// `try`): `null` media / non-image type → `{width:0,height:0}`.
fn ensure_image_dimensions_inner(conn: &Connection, media_id_f: f64) -> Result<Value, String> {
    let media = match integral_i64(media_id_f) {
        Some(iid) => media_repo::find_by_id(conn, iid).map_err(|e| e.to_string())?,
        None => None,
    };
    let media = match media {
        Some(m) => m,
        None => return Ok(json!({ "width": 0, "height": 0 })),
    };

    // `media.mediaTypeId ? mediaTypesRepo.findById(media.mediaTypeId) : undefined`.
    let mt_val = field(&media, "mediaTypeId").cloned().unwrap_or(Value::Null);
    let media_type = if js_boolean(&mt_val) {
        match integral_i64(js_to_number(&mt_val)) {
            Some(tid) => media_types_repo::find_by_id(conn, tid).map_err(|e| e.to_string())?,
            None => Value::Null,
        }
    } else {
        Value::Null
    };

    if !is_image_media_type(&media_type) {
        return Ok(json!({ "width": 0, "height": 0 }));
    }

    match ensure_image_dimensions_core(conn, &media)? {
        Some(d) => Ok(json!({
            "width": d.width,
            "height": d.height,
            "orientation": d.orientation,
        })),
        None => Ok(json!({ "width": 0, "height": 0 })),
    }
}

struct DimsResult {
    width: i64,
    height: i64,
    orientation: i64,
}

/// `mediaPostProcess.ensureImageDimensions(media)`: reuse persisted dims when
/// both are > 0, else probe via the `image` crate and upsert. No thumb regen.
fn ensure_image_dimensions_core(
    conn: &Connection,
    media: &Value,
) -> Result<Option<DimsResult>, String> {
    let media_id_f = js_to_number(field(media, "id").unwrap_or(&Value::Null));
    let media_path = string_or_empty(field(media, "path"));
    // `!mediaId || !mediaPath` → null.
    if !(media_id_f.is_finite() && media_id_f != 0.0) || media_path.is_empty() {
        return Ok(None);
    }
    let iid = match integral_i64(media_id_f) {
        Some(i) => i,
        None => return Ok(None),
    };

    let existing = image_metadata::find_by_media_id(conn, iid).map_err(|e| e.to_string())?;
    let existing_w = num_or_zero(field(&existing, "width"));
    let existing_h = num_or_zero(field(&existing, "height"));
    if existing_w > 0 && existing_h > 0 {
        return Ok(Some(DimsResult {
            width: existing_w,
            height: existing_h,
            orientation: num_or_one(field(&existing, "orientation")),
        }));
    }

    let (width, height, orientation) = match image_dims::get_image_metadata(&media_path) {
        Some(m) => {
            let o = if m.orientation != 0 { m.orientation } else { 1 };
            (m.width, m.height, o)
        }
        None => (0, 0, 1),
    };
    if width <= 0 || height <= 0 {
        return Ok(None);
    }

    let mut d = Map::new();
    d.insert("mediaId".into(), Value::from(iid));
    d.insert("width".into(), Value::from(width));
    d.insert("height".into(), Value::from(height));
    d.insert("orientation".into(), Value::from(orientation));
    image_metadata::upsert(conn, &d).map_err(|e| e.to_string())?;

    Ok(Some(DimsResult {
        width,
        height,
        orientation,
    }))
}

// ---------------------------------------------------------------------------
// POST /api/Task/ensureMediaMetadataBulk
// ---------------------------------------------------------------------------

pub async fn ensure_media_metadata_bulk(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("backfill media metadata");
    }
    let arr = match validate_ensure_bulk(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };

    // `[...new Set(rawIds.map(Number).filter(finite && > 0))].slice(0, 64)`: the
    // schema already caps the array at 64, so only the finite/positive/dedup
    // steps matter. Non-integral ids match no INTEGER row, so they are dropped
    // here (they would produce a dropped `null` item anyway).
    let mut int_ids: Vec<i64> = Vec::new();
    for v in &arr {
        let n = js_to_number(v);
        if n.is_finite() && n > 0.0 {
            if let Some(i) = integral_i64(n) {
                if !int_ids.contains(&i) {
                    int_ids.push(i);
                }
            }
        }
    }
    if int_ids.is_empty() {
        return http::send_ok(&json!({ "items": [] }));
    }

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match ensure_media_metadata_bulk_inner(&conn, &int_ids, &q.path) {
        Ok(items) => http::send_ok(&json!({ "items": items })),
        Err(e) => http::send_bad_request(client_error(
            e,
            "Some error occurred while backfilling media metadata.",
        )),
    }
}

fn ensure_media_metadata_bulk_inner(
    conn: &Connection,
    int_ids: &[i64],
    db_file: &str,
) -> Result<Vec<Value>, String> {
    let started_at = std::time::Instant::now();
    let rows = media_repo::find_by_ids(conn, int_ids).map_err(|e| e.to_string())?;
    let mut media_by_id: HashMap<i64, Value> = HashMap::new();
    for row in rows {
        let idf = js_to_number(field(&row, "id").unwrap_or(&Value::Null));
        if let Some(iid) = integral_i64(idf) {
            media_by_id.insert(iid, row);
        }
    }

    let mut type_cache: HashMap<i64, Value> = HashMap::new();
    let mut items: Vec<Value> = Vec::new();
    // Quiet backfill for cards on screen: a hung or unplugged network share would hold
    // every file check, stat and probe of it for minutes. Ask each drive once and skip
    // the files of one that does not answer.
    let mut drives: HashMap<String, bool> = HashMap::new();
    let mut skipped_offline = 0u64;
    let drive_responsive = |media_path: &str, drives: &mut HashMap<String, bool>| -> bool {
        let normalized = normalize_media_path(media_path);
        let Some(root) = crate::services::volume_root::get_volume_root(&normalized) else {
            return true;
        };
        if let Some(cached) = drives.get(&root) {
            return *cached;
        }
        let ok = check_files_exist::is_media_volume_responsive(
            media_path,
            std::time::Duration::from_millis(2_000),
        );
        drives.insert(root, ok);
        ok
    };

    for &id in int_ids {
        let media = match media_by_id.get(&id) {
            Some(m) => m.clone(),
            None => continue,
        };
        let media_path = string_or_empty(field(&media, "path"));
        if let Some(kind) = remote_media_kind(&media_path) {
            match kind {
                // Scroll prefetch: reply with what is known, probe in the background (see updateMediaInfo).
                RemoteMedia::Nas => nas_media_assets::request(id),
                // Keep known metadata while a source is offline.
                RemoteMedia::Cloud => {
                    let _ = cloud_metadata_backfill::refresh_cloud_media_metadata(db_file, id, false);
                }
            }
            let lib = std::path::Path::new(db_file).parent().map(std::path::Path::to_path_buf).unwrap_or_default();
            if let Some(item) = crate::controllers::cloud_accounts::read_cloud_media_metadata(conn, &lib, id) {
                items.push(item);
            }
            continue;
        }
        if media_path.is_empty() {
            continue;
        }
        if !drive_responsive(&media_path, &mut drives) {
            skipped_offline += 1;
            continue;
        }
        if !file_exists(&media_path) {
            continue;
        }

        // `typeId = Number(media.mediaTypeId) || 0`; look up (and cache) only a
        // truthy type id.
        let type_id_f = js_to_number(field(&media, "mediaTypeId").unwrap_or(&Value::Null));
        let type_id = if type_id_f.is_finite() && type_id_f != 0.0 {
            integral_i64(type_id_f).unwrap_or(0)
        } else {
            0
        };
        let media_type = if type_id != 0 {
            if let Some(cached) = type_cache.get(&type_id) {
                cached.clone()
            } else {
                let mt = media_types_repo::find_by_id(conn, type_id).map_err(|e| e.to_string())?;
                type_cache.insert(type_id, mt.clone());
                mt
            }
        } else {
            Value::Null
        };

        // Per-item failures are swallowed (Node's inner `try/catch` → null).
        if let Ok(Some(v)) = process_bulk_item(conn, media, &media_path, &media_type) {
            items.push(v);
        }
    }

    let elapsed_ms = started_at.elapsed().as_millis();
    if skipped_offline > 0 || elapsed_ms >= 5_000 {
        eprintln!(
            "[ensureMediaMetadataBulk] {elapsed_ms}ms ids={} skippedOfflineDrive={skipped_offline}",
            int_ids.len()
        );
    }

    Ok(items)
}

/// One bulk item: refresh `filesize` from disk / the zip entry, then run the
/// metadata backfill with the patched `{...media, filesize}`.
fn process_bulk_item(
    conn: &Connection,
    media: Value,
    media_path: &str,
    media_type: &Value,
) -> Result<Option<Value>, String> {
    let media_id_f = js_to_number(field(&media, "id").unwrap_or(&Value::Null));
    let iid = match integral_i64(media_id_f) {
        Some(i) => i,
        None => return Ok(None),
    };

    // `let filesize = Number(media.filesize) || 0`.
    let mut filesize = js_to_number(field(&media, "filesize").unwrap_or(&Value::Null));
    if !(filesize.is_finite() && filesize != 0.0) {
        filesize = 0.0;
    }

    if !zip_gallery::is_virtual_zip_path(media_path) {
        if let Some(resolved) = oshash_backfill::resolve_existing_path(media_path) {
            let meta = std::fs::metadata(&resolved).map_err(|e| e.to_string())?;
            filesize = meta.len() as f64;
            let mut d = Map::new();
            d.insert("filesize".into(), num_value(filesize));
            media_repo::update_by_id(conn, iid, &d, false)?;
        }
    } else if let Some(sz) = zip_gallery::get_zip_entry_size(media_path) {
        filesize = sz as f64;
        let mut d = Map::new();
        d.insert("filesize".into(), num_value(filesize));
        media_repo::update_by_id(conn, iid, &d, false)?;
    }

    // `{...media, filesize}`.
    let mut media_patched = media;
    if let Value::Object(m) = &mut media_patched {
        m.insert("filesize".into(), num_value(filesize));
    }

    ensure_media_metadata_core(conn, &media_patched, media_type)
}

/// `mediaPostProcess.ensureMediaMetadata(media, mediaType)` — metadata-only
/// backfill, no thumb generation. Preserves the response object key order.
fn ensure_media_metadata_core(
    conn: &Connection,
    media: &Value,
    media_type: &Value,
) -> Result<Option<Value>, String> {
    let media_id_f = js_to_number(field(media, "id").unwrap_or(&Value::Null));
    let media_path = string_or_empty(field(media, "path"));
    if !(media_id_f.is_finite() && media_id_f != 0.0) || media_path.is_empty() {
        return Ok(None);
    }
    let iid = match integral_i64(media_id_f) {
        Some(i) => i,
        None => return Ok(None),
    };

    if is_image_media_type(media_type) {
        let d = match ensure_image_dimensions_core(conn, media)? {
            Some(x) => x,
            None => return Ok(None),
        };
        let row = media_repo::find_by_id(conn, iid).map_err(|e| e.to_string())?;
        let mut out = Map::new();
        out.insert("id".into(), Value::from(iid));
        out.insert("width".into(), Value::from(d.width));
        out.insert("height".into(), Value::from(d.height));
        out.insert("duration".into(), Value::from(0));
        out.insert("filesize".into(), Value::from(filesize_resolve(&row, media)));
        out.insert("orientation".into(), Value::from(d.orientation));
        return Ok(Some(Value::Object(out)));
    }

    if is_video_media_type(media_type) || is_audio_media_type(media_type) {
        if is_video_media_type(media_type) {
            refresh_video_media(conn, iid, &media_path)?;
        } else {
            // Duration/codec only — no cover extraction for quiet bulk passes.
            if let Some(am) = ffprobe::probe_audio_metadata(&media_path) {
                let mut d = Map::new();
                d.insert("mediaId".into(), Value::from(iid));
                d.insert("duration".into(), Value::from(am.duration));
                if let Some(b) = am.bitrate {
                    d.insert("bitrate".into(), Value::from(b));
                }
                if let Some(c) = &am.codec {
                    d.insert("codec".into(), Value::from(c.clone()));
                }
                d.insert("title".into(), opt_str_value(&am.title));
                d.insert("artist".into(), opt_str_value(&am.artist));
                d.insert("album".into(), opt_str_value(&am.album));
                video_metadata::upsert(conn, &d).map_err(|e| e.to_string())?;
            }
            apply_media_created_at(conn, iid, &media_path);
        }

        let meta = video_metadata::find_by_media_id(conn, iid).map_err(|e| e.to_string())?;
        let row = media_repo::find_by_id(conn, iid).map_err(|e| e.to_string())?;
        let mut out = Map::new();
        out.insert("id".into(), Value::from(iid));
        out.insert("width".into(), Value::from(num_or_zero(field(&meta, "width"))));
        out.insert("height".into(), Value::from(num_or_zero(field(&meta, "height"))));
        out.insert(
            "duration".into(),
            Value::from(num_or_zero(field(&meta, "duration"))),
        );
        out.insert("filesize".into(), Value::from(filesize_resolve(&row, media)));
        out.insert("codec".into(), coalesce_null(field(&meta, "codec")));
        out.insert("bitrate".into(), coalesce_null(field(&meta, "bitrate")));
        out.insert("fps".into(), coalesce_null(field(&meta, "fps")));
        return Ok(Some(Value::Object(out)));
    }

    Ok(None)
}

/// `refreshVideoMedia(mediaId, mediaPath)`: probe + `updateByMediaId` (omitting
/// absent fields, as drizzle `.set()` drops `undefined`), then
/// `applyMediaCreatedAt`.
fn refresh_video_media(conn: &Connection, media_id: i64, media_path: &str) -> Result<(), String> {
    if let Some(vm) = ffprobe::probe_video_metadata(media_path) {
        let mut d = Map::new();
        d.insert("duration".into(), Value::from(vm.duration));
        d.insert("bitrate".into(), Value::from(vm.bitrate));
        if let Some(w) = vm.width {
            d.insert("width".into(), Value::from(w));
        }
        if let Some(h) = vm.height {
            d.insert("height".into(), Value::from(h));
        }
        if let Some(c) = &vm.codec {
            d.insert("codec".into(), Value::from(c.clone()));
        }
        if let Some(f) = vm.fps {
            d.insert("fps".into(), Value::from(f));
        }
        video_metadata::update_by_media_id(conn, media_id, &d).map_err(|e| e.to_string())?;
    }
    apply_media_created_at(conn, media_id, media_path);
    Ok(())
}

/// `applyMediaCreatedAt(mediaId, mediaPath, 'video'|'audio')`: resolve the
/// embedded/FS creation date and persist it; any write error is swallowed.
fn apply_media_created_at(conn: &Connection, media_id: i64, media_path: &str) {
    if media_path.is_empty() {
        return;
    }
    if let Some(iso) = ffprobe::resolve_media_created_at_av(media_path) {
        if !iso.is_empty() {
            let mut d = Map::new();
            d.insert("mediaCreatedAt".into(), Value::from(iso));
            let _ = media_repo::update_by_id(conn, media_id, &d, false);
        }
    }
}

// ===========================================================================
// POST /api/Task/addMedia (+ addMediaVideo/Image/Audio/Text aliases)
// ---------------------------------------------------------------------------
// Port of `addMediaToDb` + the single-file `addMedia` handler from
// `api/controllers/tasks/TasksMedia.controller.ts`. This is the "capa 1"
// foundation: the DB/dedup core and the HTTP response contract (201 created
// media row / 202 `Media already added.` / 400 `File not found` / validation
// 400). The post-add side effects the handler fires on a freshly-created row —
// `mediaPostProcess.processNewMedia` (thumbnails + metadata) and
// `applyFolderTagsOnMediaAdd` — are NOT part of this layer; they do not touch
// the response body (Node captures `media` before running them) and are ported
// in later capas.
// ===========================================================================

/// The validated `AddMediaRequestSchema` body the handler consumes. `type_value`
/// is the raw (passthrough) `type` union value — `Null` marks an absent key
/// (schema-optional, but then `mediaType.id` throws in Node; replicated below).
struct AddMediaInput {
    path: String,
    type_value: Value,
    is_check_duplicates: bool,
}

/// `AddMediaRequestSchema = z.object({ path: z.string().min(1), type:
/// z.union([z.string(), z.number(), z.record(z.unknown())]).optional(),
/// is_check_duplicates: z.boolean().optional() }).passthrough()`. Issues are
/// emitted in zod shape order (path, type, is_check_duplicates).
fn validate_add_media(body: Value) -> Result<AddMediaInput, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };

    let mut issues: Issues = Vec::new();

    // path: z.string().min(1)
    let mut path_out = String::new();
    match obj.get("path") {
        None => issues.push(("path".into(), "Required".into())),
        Some(Value::String(s)) => {
            if s.is_empty() {
                issues.push((
                    "path".into(),
                    "String must contain at least 1 character(s)".into(),
                ));
            } else {
                path_out = s.clone();
            }
        }
        Some(other) => issues.push((
            "path".into(),
            format!("Expected string, received {}", type_name(other)),
        )),
    }

    // type: z.union([string, number, record]).optional()
    // Absent -> ok (undefined). Present null/boolean/array -> invalid_union.
    let type_value = match obj.get("type") {
        None => Value::Null,
        Some(v @ Value::String(_)) | Some(v @ Value::Number(_)) | Some(v @ Value::Object(_)) => {
            v.clone()
        }
        Some(_) => {
            issues.push(("type".into(), "Invalid input".into()));
            Value::Null
        }
    };

    // is_check_duplicates: z.boolean().optional()
    let mut is_check_duplicates = false;
    match obj.get("is_check_duplicates") {
        None => {}
        Some(Value::Bool(b)) => is_check_duplicates = *b,
        Some(other) => issues.push((
            "is_check_duplicates".into(),
            format!("Expected boolean, received {}", type_name(other)),
        )),
    }

    if !issues.is_empty() {
        return Err(issues);
    }

    Ok(AddMediaInput {
        path: path_out,
        type_value,
        is_check_duplicates,
    })
}

/// The validated `addMediaBulk` body (`AddMediaBulkRequestSchema`): `type` plus
/// the optional thin-import inputs the handler reads.
struct AddMediaBulkInput {
    type_value: Value,
    files: Option<Vec<String>>,
    roots: Option<Vec<String>>,
    excluded: Option<Vec<String>>,
    expand_zips: bool,
}

/// `z.array(z.string()[.min(1)]).max(n?).optional()` for one key. Collects zod
/// issues into `issues` (element issues in index order, then the length cap) and
/// returns the string values (used only on the all-valid path). Absent -> None.
fn validate_string_array(
    obj: &Map<String, Value>,
    key: &str,
    max: Option<usize>,
    min1: bool,
    issues: &mut Issues,
) -> Option<Vec<String>> {
    match obj.get(key) {
        None => None,
        Some(Value::Array(arr)) => {
            let mut out: Vec<String> = Vec::new();
            for (i, el) in arr.iter().enumerate() {
                match el {
                    Value::String(s) => {
                        if min1 && s.is_empty() {
                            issues.push((
                                format!("{key}.{i}"),
                                "String must contain at least 1 character(s)".into(),
                            ));
                        } else {
                            out.push(s.clone());
                        }
                    }
                    other => issues.push((
                        format!("{key}.{i}"),
                        format!("Expected string, received {}", type_name(other)),
                    )),
                }
            }
            if let Some(mx) = max {
                if arr.len() > mx {
                    issues.push((
                        key.into(),
                        format!("Array must contain at most {mx} element(s)"),
                    ));
                }
            }
            Some(out)
        }
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected array, received {}", type_name(other)),
            ));
            None
        }
    }
}

/// `validateBody(AddMediaBulkRequestSchema)`. Matches zod's observed behaviour:
/// a non-object body yields the single `(root)` issue; otherwise field issues
/// (shape order: mode, type, files, roots, excluded, expandZips) are collected,
/// and the `.refine` ("Provide files and/or roots") runs ONLY when there are no
/// field issues.
fn validate_add_media_bulk(body: Value) -> Result<AddMediaBulkInput, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };

    let mut issues: Issues = Vec::new();

    // mode: z.literal('lite').optional().default('lite')
    if let Some(v) = obj.get("mode") {
        if v != &Value::String("lite".into()) {
            issues.push((
                "mode".into(),
                "Invalid literal value, expected \"lite\"".into(),
            ));
        }
    }

    // type: z.union([string, number, record])  (required)
    let type_value = match obj.get("type") {
        Some(v @ Value::String(_)) | Some(v @ Value::Number(_)) | Some(v @ Value::Object(_)) => {
            v.clone()
        }
        _ => {
            issues.push(("type".into(), "Invalid input".into()));
            Value::Null
        }
    };

    // files: z.array(z.string().min(1)).max(5000).optional()
    let files = validate_string_array(&obj, "files", Some(5000), true, &mut issues);
    // roots: z.array(z.string().min(1)).max(200).optional()
    let roots = validate_string_array(&obj, "roots", Some(200), true, &mut issues);
    // excluded: z.array(z.string()).optional()
    let excluded = validate_string_array(&obj, "excluded", None, false, &mut issues);

    // expandZips: z.boolean().optional()
    let mut expand_zips = false;
    match obj.get("expandZips") {
        None => {}
        Some(Value::Bool(b)) => expand_zips = *b,
        Some(other) => issues.push((
            "expandZips".into(),
            format!("Expected boolean, received {}", type_name(other)),
        )),
    }

    if !issues.is_empty() {
        return Err(issues);
    }

    // .refine: at least one of files/roots must be non-empty.
    let files_len = files.as_ref().map(|f| f.len()).unwrap_or(0);
    let roots_len = roots.as_ref().map(|r| r.len()).unwrap_or(0);
    if files_len == 0 && roots_len == 0 {
        return Err(vec![("(root)".into(), "Provide files and/or roots".into())]);
    }

    Ok(AddMediaBulkInput {
        type_value,
        files,
        roots,
        excluded,
        expand_zips,
    })
}

/// A `buildDuplicateResponse` payload (`{parameter, path, id[, reason,
/// new_path]}`), preserving Node's key order.
struct DuplicateInfo {
    parameter: &'static str,
    path: Value,
    id: Value,
    reason: Option<&'static str>,
    new_path: Option<String>,
}

impl DuplicateInfo {
    fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("parameter".into(), Value::from(self.parameter));
        m.insert("path".into(), self.path.clone());
        m.insert("id".into(), self.id.clone());
        if let Some(reason) = self.reason {
            m.insert("reason".into(), Value::from(reason));
            m.insert(
                "new_path".into(),
                Value::from(self.new_path.clone().unwrap_or_default()),
            );
        }
        Value::Object(m)
    }
}

/// The result of `addMediaToDb` as the handler maps it: either a freshly created
/// media row (201) or a duplicate payload (202).
enum AddOutcome {
    Created(Value),
    Duplicate(DuplicateInfo),
}

/// `buildDuplicateResponse(existing, pathToFile, parameter, reason?)`.
fn build_duplicate(
    existing_path: Value,
    existing_id: Value,
    path_to_file: &str,
    parameter: &'static str,
    reason: Option<&'static str>,
) -> DuplicateInfo {
    DuplicateInfo {
        parameter,
        path: existing_path,
        id: existing_id,
        reason,
        new_path: reason.map(|_| path_to_file.to_string()),
    }
}

/// `findMediaByPath(pathToFile)`: `buildPathLookupVariants` → `findByPathVariants`.
fn find_media_by_path(conn: &Connection, path_to_file: &str) -> rusqlite::Result<Option<Value>> {
    let variants = build_path_lookup_variants(path_to_file);
    if variants.is_empty() {
        return Ok(None);
    }
    media_repo::find_by_path_variants(conn, &variants)
}

/// `addMediaToDb(rawPathToFile, mediaType, is_check_duplicates)` — the non-HTTP
/// core. Returns `Ok(AddOutcome)` or `Err(message)` for a thrown error (mapped
/// to a 400 by the handler, as Node's `sendAsClientError` does).
fn add_media_to_db(
    conn: &Connection,
    raw_path: &str,
    type_value: &Value,
    is_check_duplicates: bool,
) -> Result<AddOutcome, String> {
    let path_to_file = normalize_media_path(raw_path);
    let virtual_zip = zip_gallery::is_virtual_zip_path(&path_to_file);

    // `mediaType.id`: object -> `.id`; a string/number media type has no `.id`
    // (JS yields `undefined`, no throw); an absent `type` is `undefined.id`,
    // which throws a TypeError that Node's handler maps to a 400.
    let raw_type_id: Option<&Value> = match type_value {
        Value::Object(m) => m.get("id"),
        Value::Null => {
            return Err("Cannot read properties of undefined (reading 'id')".to_string());
        }
        _ => None,
    };
    let type_id_num = raw_type_id.map(js_to_number).unwrap_or(f64::NAN);
    let type_id_i64 = integral_i64(type_id_num);

    let filesize: f64;
    let basename: String;
    let stored_path: String;
    let ext: String;
    let resolved_path: Option<String>;

    if virtual_zip {
        match zip_gallery::get_zip_entry_info(&path_to_file) {
            Some(info) => {
                filesize = info.filesize as f64;
                basename = info.basename;
                ext = info.ext;
                stored_path = path_to_file.clone();
                resolved_path = Some(info.zip_path);
            }
            None => return Err(format!("File not found: {path_to_file}")),
        }
    } else {
        match oshash_backfill::resolve_existing_path(&path_to_file) {
            Some(resolved) => {
                let meta = std::fs::metadata(&resolved)
                    .map_err(|e| format!("File not found: {path_to_file}. ({e})"))?;
                filesize = meta.len() as f64;
                basename = win32_basename(&resolved);
                stored_path = resolved.clone();
                // `path.extname(storedPath)` == basename minus `path.parse().name`.
                let name = win32_parse_name(&basename);
                ext = basename.strip_prefix(&name).unwrap_or("").to_string();
                resolved_path = Some(resolved);
            }
            None => {
                // `process.env.MEDIA_CHIPS_DATA_DIR` docker hint is unset here.
                return Err(format!("File not found: {path_to_file}."));
            }
        }
    }

    let duplicate_key = add_media_dedup::build_media_duplicate_key(type_id_num, filesize, &basename);

    // `is_check_duplicates ? withDuplicateLookupLock(duplicateKey, processAdd)
    // : processAdd()` — the guard spans the whole processAdd body below.
    let _in_flight = is_check_duplicates.then(|| add_media_dedup::lock_duplicate_key(&duplicate_key));

    // ---- processAdd ----
    // 1. existing-by-path duplicate.
    if let Some(existing) = find_media_by_path(conn, &path_to_file).map_err(|e| e.to_string())? {
        return Ok(AddOutcome::Duplicate(build_duplicate(
            field(&existing, "path").cloned().unwrap_or(Value::Null),
            field(&existing, "id").cloned().unwrap_or(Value::Null),
            &path_to_file,
            "path",
            None,
        )));
    }

    let mut computed_fingerprint: Option<String> = None;

    if is_check_duplicates {
        // 2a. fast duplicate (registry, then basename+filesize+type).
        if let Some(dup) = find_fast_duplicate(conn, &basename, filesize, type_id_i64, &path_to_file)
            .map_err(|e| e.to_string())?
        {
            let exists = file_exists(&dup.path_str);
            return Ok(AddOutcome::Duplicate(build_duplicate(
                dup.path_val,
                dup.id_val,
                &path_to_file,
                "basename_filesize",
                Some(if exists { "duplicate" } else { "moved" }),
            )));
        }

        // 2b. fingerprint (oshash) duplicate — only for real files.
        if !virtual_zip {
            if let Some(resolved) = resolved_path.as_deref() {
                match find_fingerprint_duplicate(conn, &path_to_file, resolved, filesize, type_id_i64)
                {
                    Ok(m) => {
                        computed_fingerprint = m.fingerprint.clone();
                        if let Some(dup) = m.duplicate {
                            let exists = file_exists(&dup.path_str);
                            return Ok(AddOutcome::Duplicate(build_duplicate(
                                dup.path_val,
                                dup.id_val,
                                &path_to_file,
                                "oshash",
                                Some(if exists { "duplicate" } else { "moved" }),
                            )));
                        }
                    }
                    Err(_) => {
                        // computeFingerprint failure -> null (logged in Node).
                    }
                }
            }
        }
    }

    // 3. find-or-create.
    let name = win32_parse_name(&basename);
    let (media, created) = media_repo::find_or_create_by_path(
        conn,
        &stored_path,
        Some(&basename),
        Some(&name),
        Some(&ext),
        Some(filesize),
        None,
        type_id_i64,
    )
    .map_err(|e| e.to_string())?;

    if !created {
        // Race: path matched between the lookup miss and the insert attempt.
        return Ok(AddOutcome::Duplicate(build_duplicate(
            field(&media, "path").cloned().unwrap_or(Value::Null),
            field(&media, "id").cloned().unwrap_or(Value::Null),
            &path_to_file,
            "path",
            None,
        )));
    }

    let media_id = js_to_number(field(&media, "id").unwrap_or(&Value::Null)).trunc() as i64;

    if is_check_duplicates {
        add_media_dedup::register_duplicate_media(
            &duplicate_key,
            media_id,
            &string_or_empty(field(&media, "path")),
        );
    }

    // Fingerprint patch (oshash). Errors are swallowed, as in Node.
    if !virtual_zip {
        if let Some(resolved) = resolved_path.as_deref() {
            let fingerprint = match computed_fingerprint {
                Some(v) => Some(v),
                None => compute_fingerprint(resolved, filesize),
            };
            if let Some(value) = fingerprint {
                let mut patch = Map::new();
                patch.insert("oshash".into(), Value::from(value));
                let _ = media_repo::update_by_id(conn, media_id, &patch, false);
            }
        }
    }

    Ok(AddOutcome::Created(media))
}

/// `computeFingerprint({path, filesize})`: `Number(filesize) || 0 <= 8` → no
/// fingerprint; otherwise the OSHash of the resolved file, or `None` on error.
fn compute_fingerprint(resolved: &str, filesize: f64) -> Option<String> {
    let size = if filesize.is_finite() { filesize } else { 0.0 };
    if size <= 8.0 {
        return None;
    }
    oshash_backfill::compute_oshash(resolved).ok()
}

struct FastDuplicate {
    id_val: Value,
    path_val: Value,
    path_str: String,
}

/// `findFastDuplicate(basename, filesize, mediaType, pathToFile)`: the
/// process-registry hit first, then `findByBasenameFilesizeAndMediaType`, each
/// gated by `!pathsEquivalent(existing.path, pathToFile)`.
fn find_fast_duplicate(
    conn: &Connection,
    basename: &str,
    filesize: f64,
    type_id_i64: Option<i64>,
    path_to_file: &str,
) -> rusqlite::Result<Option<FastDuplicate>> {
    let duplicate_key = add_media_dedup::build_media_duplicate_key(
        type_id_i64.map(|v| v as f64).unwrap_or(f64::NAN),
        filesize,
        basename,
    );
    if let Some(reg) = add_media_dedup::find_registered_duplicate(&duplicate_key) {
        if !paths_equivalent(&reg.path, path_to_file) {
            return Ok(Some(FastDuplicate {
                id_val: Value::from(reg.id),
                path_val: Value::from(reg.path.clone()),
                path_str: reg.path,
            }));
        }
    }

    if let Some(row) =
        media_repo::find_by_basename_filesize_and_media_type(conn, basename, filesize, type_id_i64)?
    {
        let path_str = string_or_empty(field(&row, "path"));
        if !paths_equivalent(&path_str, path_to_file) {
            return Ok(Some(FastDuplicate {
                id_val: field(&row, "id").cloned().unwrap_or(Value::Null),
                path_val: field(&row, "path").cloned().unwrap_or(Value::Null),
                path_str,
            }));
        }
    }

    Ok(None)
}

struct FingerprintMatch {
    fingerprint: Option<String>,
    duplicate: Option<FastDuplicate>,
}

/// `findFingerprintDuplicate(pathToFile, resolvedPath, filesize, mediaType)`:
/// compute the oshash, then `findByOshash` gated by
/// `!pathsEquivalent(existing.path, pathToFile)`. A compute error is surfaced as
/// `Err` (the caller swallows it, like Node's `return null`).
fn find_fingerprint_duplicate(
    conn: &Connection,
    path_to_file: &str,
    resolved_path: &str,
    filesize: f64,
    type_id_i64: Option<i64>,
) -> Result<FingerprintMatch, String> {
    let fingerprint = match compute_fingerprint(resolved_path, filesize) {
        Some(v) => v,
        None => {
            // `size <= 8` -> no fingerprint, but also no error (duplicate none).
            return Ok(FingerprintMatch {
                fingerprint: None,
                duplicate: None,
            });
        }
    };

    let existing = media_repo::find_by_oshash(conn, &fingerprint, type_id_i64)
        .map_err(|e| e.to_string())?;

    match existing {
        Some(row) => {
            let path_str = string_or_empty(field(&row, "path"));
            if paths_equivalent(&path_str, path_to_file) {
                Ok(FingerprintMatch {
                    fingerprint: Some(fingerprint),
                    duplicate: None,
                })
            } else {
                Ok(FingerprintMatch {
                    fingerprint: Some(fingerprint),
                    duplicate: Some(FastDuplicate {
                        id_val: field(&row, "id").cloned().unwrap_or(Value::Null),
                        path_val: field(&row, "path").cloned().unwrap_or(Value::Null),
                        path_str,
                    }),
                })
            }
        }
        None => Ok(FingerprintMatch {
            fingerprint: Some(fingerprint),
            duplicate: None,
        }),
    }
}

/// `sendAddMediaResponse(res, result)`: 201 created row, or 202
/// `{message:"Media already added.", duplicate}`.
fn send_add_media_response(outcome: AddOutcome) -> Response {
    match outcome {
        AddOutcome::Created(media) => http::send_created(&media),
        AddOutcome::Duplicate(dup) => http::send_json(
            axum::http::StatusCode::ACCEPTED,
            &json!({
                "message": "Media already added.",
                "duplicate": dup.to_value(),
            }),
        ),
    }
}

/// POST `/api/Task/addMedia` and its `addMediaVideo/Image/Audio/Text` aliases
/// (the Node routes all bind the same handler). The `?path=` query is the
/// global auth gate and selects the active library DB to write to.
pub async fn add_media(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    // ffprobe/ffmpeg, file stats and SQLite writes all block: keep them off the
    // async workers so other requests stay responsive during an import.
    tokio::task::spawn_blocking(move || add_media_blocking(q, body))
        .await
        .unwrap_or_else(|e| http::send_server_error(e.to_string()))
}

fn add_media_blocking(q: WriteQuery, body: Bytes) -> Response {
    let input = match validate_add_media(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    let outcome = add_media_to_db(
        &conn,
        &input.path,
        &input.type_value,
        input.is_check_duplicates,
    );
    if let Ok(o) = &outcome {
        // `requestAutomaticCopyDiscovery(db, [{key: result.media?.path ||
        // normalizeMediaPath(pathToFile)}], 'import')` after any successful add.
        let created_path = match o {
            AddOutcome::Created(media) => field(media, "path").and_then(|v| v.as_str()).map(str::to_string),
            AddOutcome::Duplicate(_) => None,
        }
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| normalize_media_path(&input.path));
        crate::controllers::copy_discovery::request_automatic_copy_discovery(
            &conn,
            &[crate::controllers::copy_discovery::AutoRootInput::local(&created_path, None)],
            "import",
            false,
        );
    }
    match outcome {
        Ok(AddOutcome::Created(media)) => {
            // `if (result.isCreated && result.media) { await
            // mediaPostProcess.processNewMedia(result.media, mediaType); try {
            // await applyFolderTagsOnMediaAdd(db, result.media) } catch {...} }`.
            let db_path = library_folder(&q.path);
            process_new_media(&conn, &media, &input.type_value, &db_path);
            apply_folder_tags_on_media_add(&conn, &media);
            send_add_media_response(AddOutcome::Created(media))
        }
        Ok(outcome) => send_add_media_response(outcome),
        Err(message) => http::send_bad_request(client_error(
            message,
            "Some error occurred while adding media.",
        )),
    }
}

// ---------------------------------------------------------------------------
// mediaPostProcess.processNewMedia (capa 2: video + image)
// ---------------------------------------------------------------------------
// Port of `processNewMedia` → `processVideoMedia` / `processImageMedia` from
// `api/services/mediaPostProcess.ts`. The freshly-created `media` row object is
// the one captured by the handler BEFORE post-processing, so these side effects
// (videoMetadata/imageMetadata rows, media.mediaCreatedAt, thumbnail files) do
// NOT change the 201 response body. Audio/text post-processing is capa 3+.

/// `processNewMedia(media, mediaType)` dispatch (capa 2 handles video + image;
/// audio/text are deferred).
fn process_new_media(conn: &Connection, media: &Value, media_type: &Value, db_path: &str) {
    if is_video_media_type(media_type) {
        process_video_media(conn, media, db_path);
    } else if is_image_media_type(media_type) {
        process_image_media(conn, media, db_path);
    } else if is_audio_media_type(media_type) {
        process_audio_media(conn, media, db_path);
    } else if is_text_media_type(media_type) {
        process_text_media(conn, media);
    }
}

/// `processTextMedia(media)`: index a `.txt/.html/.htm/.md` file into
/// `textContent` (content/excerpt/truncated), then `applyMediaCreatedAt('other')`.
/// A non-indexable/binary/missing file yields no `textContent` row.
fn process_text_media(conn: &Connection, media: &Value) {
    let media_id = media_id_of(media);
    let text_path = string_or_empty(field(media, "path"));
    let indexed = match text_content_index::extract_text_index_from_path(&text_path) {
        Some(p) => p,
        None => return,
    };
    if media_id == 0 {
        return;
    }
    let _ = text_content_upsert(conn, media_id, &indexed);
    apply_media_created_at_kind(conn, media_id, &text_path, "other");
}

/// `textContentRepo.upsert({mediaId, content, excerpt, truncated})`:
/// INSERT … ON CONFLICT(mediaId) DO UPDATE SET content/excerpt/truncated.
fn text_content_upsert(
    conn: &Connection,
    media_id: i64,
    payload: &text_content_index::TextIndexPayload,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO textContent (\"mediaId\", \"content\", \"excerpt\", \"truncated\") \
         VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT(\"mediaId\") DO UPDATE SET \
           \"content\" = excluded.\"content\", \
           \"excerpt\" = excluded.\"excerpt\", \
           \"truncated\" = excluded.\"truncated\"",
        rusqlite::params![
            media_id,
            payload.content,
            payload.excerpt,
            if payload.truncated { 1_i64 } else { 0_i64 },
        ],
    )?;
    Ok(())
}

/// `applyFolderTagsOnMediaAdd(db, media)`: copy folder-inherited tags into
/// `tagsInMedia` for a newly added file (so Edit/DB queries see them without
/// waiting for list hydrate). Best-effort — errors are swallowed by the caller.
fn apply_folder_tags_on_media_add(conn: &Connection, media: &Value) {
    let media_id = media_id_of(media);
    let media_path = string_or_empty(field(media, "path"));
    if media_id <= 0 || media_path.is_empty() {
        return;
    }
    let row = json!({ "id": media_id, "path": media_path });
    let inherited = match media_items_loader::load_inherited_folder_tags_for_media_rows(
        conn,
        std::slice::from_ref(&row),
    ) {
        Ok(v) => v,
        Err(_) => return,
    };
    if inherited.is_empty() {
        return;
    }
    let _ = tags_in_media::bulk_create(conn, &inherited);
}

/// `media.id` as an integer (`Number(media.id)` truncated); 0 when absent.
fn media_id_of(media: &Value) -> i64 {
    js_to_number(field(media, "id").unwrap_or(&Value::Null)).trunc() as i64
}

/// `processVideoMedia(media)`: probe → `videoMetadataRepo.create` (upsert here,
/// equivalent on a fresh row), `applyMediaCreatedAt('video')`, then the folder
/// cover (if any) else `createThumbMiddle` (ffmpeg middle-frame thumb).
fn process_video_media(conn: &Connection, media: &Value, db_path: &str) {
    let media_id = media_id_of(media);
    let video_path = string_or_empty(field(media, "path"));

    if let Some(vm) = ffprobe::probe_video_metadata(&video_path) {
        let mut d = Map::new();
        d.insert("mediaId".into(), Value::from(media_id));
        d.insert("duration".into(), Value::from(vm.duration));
        d.insert("bitrate".into(), Value::from(vm.bitrate));
        if let Some(w) = vm.width {
            d.insert("width".into(), Value::from(w));
        }
        if let Some(h) = vm.height {
            d.insert("height".into(), Value::from(h));
        }
        if let Some(c) = &vm.codec {
            d.insert("codec".into(), Value::from(c.clone()));
        }
        if let Some(f) = vm.fps {
            d.insert("fps".into(), Value::from(f));
        }
        let _ = video_metadata::upsert(conn, &d);
    }

    apply_media_created_at_kind(conn, media_id, &video_path, "video");

    // folder cover first; on success, skip the ffmpeg thumbnail.
    if let Some(cover) = folder_thumb::find_folder_thumb_path(&video_path) {
        if media_id != 0 && !db_path.is_empty() {
            let out = win32_join(&[db_path, "media/videos/thumbs", &format!("{media_id}.jpg")]);
            if folder_thumb::write_folder_thumb_to(&cover, &out) {
                return;
            }
        }
    }
    // createThumbMiddle: `<dbPath>/media/videos/thumbs/<id>.jpg`, height 320,
    // JPEG quality 4, seekRatio 0.5.
    let id_str = js_number_to_string(media_id as f64);
    let out = win32_join(&[db_path, "media/videos/thumbs", &format!("{id_str}.jpg")]);
    let _ = ffmpeg::extract_video_thumbnail(&video_path, &out, 320.0, 0.5, Some(4.0));
}

/// `processImageMedia(media)`: `getImageMetadata` → `imageMetadataRepo.create`
/// (upsert on a fresh row), `applyMediaCreatedAt('image')`, then
/// `createImageThumb` (`<dbPath>/media/images/thumbs/<id>.jpg`).
fn process_image_media(conn: &Connection, media: &Value, db_path: &str) {
    let media_id = media_id_of(media);
    let image_path = string_or_empty(field(media, "path"));

    if let Some(meta) = image_dims::get_image_metadata(&image_path) {
        let mut d = Map::new();
        d.insert("mediaId".into(), Value::from(media_id));
        d.insert("width".into(), Value::from(meta.width));
        d.insert("height".into(), Value::from(meta.height));
        d.insert("orientation".into(), Value::from(meta.orientation));
        let _ = image_metadata::upsert(conn, &d);
    }

    apply_media_created_at_kind(conn, media_id, &image_path, "image");

    let _ = image_thumbs_generation::create_image_thumb(&image_path, media_id, db_path);
}

/// `basename.replace(/\.[^.]+$/, '')` — strip a single trailing `.<ext>` where
/// the extension has no dots. A trailing-dot or extensionless name is unchanged.
fn strip_last_ext(s: &str) -> String {
    if let Some(dot) = s.rfind('.') {
        if dot + 1 < s.len() {
            return s[..dot].to_string();
        }
    }
    s.to_string()
}

/// `processAudioMedia(media)`: probe id3 → `videoMetadataRepo.create`
/// (upsert here) with title/artist/album; replace a filename-like `name` with
/// the id3 title; `applyMediaCreatedAt('audio')`; then the folder cover (if any)
/// else `createAudioThumb` (ffmpeg cover-art extraction) at
/// `<dbPath>/media/audios/thumbs/<id>.jpg`.
fn process_audio_media(conn: &Connection, media: &Value, db_path: &str) {
    let media_id = media_id_of(media);
    let audio_path = string_or_empty(field(media, "path"));

    if let Some(am) = ffprobe::probe_audio_metadata(&audio_path) {
        let mut d = Map::new();
        d.insert("mediaId".into(), Value::from(media_id));
        d.insert("duration".into(), Value::from(am.duration));
        if let Some(b) = am.bitrate {
            d.insert("bitrate".into(), Value::from(b));
        }
        if let Some(c) = &am.codec {
            d.insert("codec".into(), Value::from(c.clone()));
        }
        d.insert("title".into(), opt_str_value(&am.title));
        d.insert("artist".into(), opt_str_value(&am.artist));
        d.insert("album".into(), opt_str_value(&am.album));
        let _ = video_metadata::upsert(conn, &d);

        // Replace a filename-like name with the id3 title (user renames stay).
        let title = am.title.as_deref().unwrap_or("").trim().to_string();
        if !title.is_empty() && media_id != 0 {
            let current_name = string_or_empty(field(media, "name")).trim().to_string();
            let basename = string_or_empty(field(media, "basename"));
            let stem = strip_last_ext(&basename).trim().to_string();
            if current_name.is_empty() || current_name == stem {
                let mut nd = Map::new();
                nd.insert("name".into(), Value::from(title));
                let _ = media_repo::update_by_id(conn, media_id, &nd, false);
            }
        }
    }

    apply_media_created_at_kind(conn, media_id, &audio_path, "audio");

    // folder cover first; on success, skip the ffmpeg cover-art extraction.
    if let Some(cover) = folder_thumb::find_folder_thumb_path(&audio_path) {
        if media_id != 0 && !db_path.is_empty() {
            let out = win32_join(&[db_path, "media/audios/thumbs", &format!("{media_id}.jpg")]);
            if folder_thumb::write_folder_thumb_to(&cover, &out) {
                return;
            }
        }
    }
    // createAudioThumb: `<dbPath>/media/audios/thumbs/<id>.jpg`, height 320, q4.
    let out = win32_join(&[db_path, "media/audios/thumbs", &format!("{media_id}.jpg")]);
    let _ = ffmpeg::extract_audio_cover_art(&audio_path, &out, 320.0, 4.0);
}

/// `applyMediaCreatedAt(mediaId, mediaPath, kind)` with the kind-aware resolver
/// (`resolve_media_created_at`), the exact equivalent of Node's
/// `resolveMediaCreatedAt(path, kind)` (EXIF for image, container probe for
/// video/audio, filesystem birthtime/mtime fallback). A write error is swallowed.
fn apply_media_created_at_kind(conn: &Connection, media_id: i64, media_path: &str, kind: &str) {
    if media_id == 0 || media_path.is_empty() {
        return;
    }
    if let Some(iso) = ffprobe::resolve_media_created_at(media_path, kind) {
        if !iso.is_empty() {
            let mut d = Map::new();
            d.insert("mediaCreatedAt".into(), Value::from(iso));
            let _ = media_repo::update_by_id(conn, media_id, &d, false);
        }
    }
}

// ---------------------------------------------------------------------------
// addMediaBulk (capa 5): runMediaBulkLiteImport (thin-row fast import)
// ---------------------------------------------------------------------------
// Port of `api/services/mediaBulkLiteImport.ts` + the `addMediaBulk` handler.
// The "lite" path inserts thin media rows (path + stat only) with NO probe,
// thumbnail, metadata or folder-tag post-processing — hence it bypasses the
// `addMediaToDb`/`processNewMedia` pipeline entirely and uses `bulkCreateLite`
// (INSERT … ON CONFLICT DO NOTHING).

/// Rows per SQLite transaction (`MEDIA_BULK_LITE_TX_CHUNK`).
const MEDIA_BULK_LITE_TX_CHUNK: usize = 2000;
/// Cap on `added[]` and `errors[]` in the response (`MEDIA_BULK_LITE_ADDED_CAP`).
const MEDIA_BULK_LITE_ADDED_CAP: usize = 5000;

/// The `runMediaBulkLiteImport` input (after the handler shapes the body).
struct BulkInput {
    media_type: Value,
    files: Option<Vec<String>>,
    roots: Option<Vec<String>>,
    excluded: Vec<String>,
    expand_zips: bool,
}

/// A resolved media type (`resolveMediaTypeId` output): numeric id plus the
/// `type`/`extensions` hints used for the roots walk. `Null` means null/undefined.
struct ResolvedType {
    id: f64,
    type_value: Value,
    extensions: Value,
}

/// `[...new Set(items)]` — dedupe preserving first-occurrence order.
fn dedupe_preserve(items: Vec<String>) -> Vec<String> {
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut out: Vec<String> = Vec::with_capacity(items.len());
    for it in items {
        if seen.insert(it.clone()) {
            out.push(it);
        }
    }
    out
}

/// `parseMediaExtensions(value)` for an arbitrary JSON value (array of items via
/// `String(item)`, or a comma-separated string), mirroring
/// `api/utils/mediaExtensions.ts`.
fn parse_media_extensions_value(value: &Value) -> Vec<String> {
    let norm = |raw: String| -> String {
        let t = raw.trim().to_lowercase();
        t.strip_prefix('.').map(|x| x.to_string()).unwrap_or(t)
    };
    match value {
        Value::Array(arr) => arr
            .iter()
            .map(|item| norm(js_string_non_null(item)))
            .filter(|x| !x.is_empty())
            .collect(),
        Value::String(s) if !s.trim().is_empty() => {
            s.split(',').map(|item| norm(item.to_string())).filter(|x| !x.is_empty()).collect()
        }
        _ => Vec::new(),
    }
}

/// `resolveMediaTypeId(drizzle, mediaType)`: the numeric id and type/extensions
/// hints, or `None` (→ "Media type not found").
fn resolve_media_type_id(conn: &Connection, media_type: &Value) -> Option<ResolvedType> {
    // `mediaType && typeof mediaType === 'object' && mediaType.id != null`.
    if let Value::Object(m) = media_type {
        let id_field = m.get("id");
        let id_present = matches!(id_field, Some(v) if !v.is_null());
        if id_present {
            let id = js_to_number(id_field.unwrap());
            if !id.is_finite() {
                return None;
            }
            let type_field = m.get("type").cloned().unwrap_or(Value::Null);
            let ext_field = m.get("extensions").cloned().unwrap_or(Value::Null);
            // `mediaType.extensions != null || mediaType.type != null`.
            if !ext_field.is_null() || !type_field.is_null() {
                return Some(ResolvedType {
                    id,
                    type_value: type_field,
                    extensions: ext_field,
                });
            }
            let row = media_types_repo::find_by_id(conn, id as i64).unwrap_or(Value::Null);
            if row.is_null() {
                return Some(ResolvedType {
                    id,
                    type_value: type_field,
                    extensions: ext_field,
                });
            }
            let row_type = field(&row, "type").cloned().unwrap_or(Value::Null);
            let row_ext = field(&row, "extensions").cloned().unwrap_or(Value::Null);
            // `row.type ?? mediaType.type`, `row.extensions ?? mediaType.extensions`.
            let t = if row_type.is_null() { type_field } else { row_type };
            let e = if row_ext.is_null() { ext_field } else { row_ext };
            return Some(ResolvedType {
                id,
                type_value: t,
                extensions: e,
            });
        }
    }

    // else: `Number(mediaType)`.
    let id = js_to_number(media_type);
    if !id.is_finite() {
        return None;
    }
    let row = media_types_repo::find_by_id(conn, id as i64).unwrap_or(Value::Null);
    if row.is_null() {
        return Some(ResolvedType {
            id,
            type_value: Value::Null,
            extensions: Value::Null,
        });
    }
    Some(ResolvedType {
        id,
        type_value: field(&row, "type").cloned().unwrap_or(Value::Null),
        extensions: field(&row, "extensions").cloned().unwrap_or(Value::Null),
    })
}

/// `resolveFileList` for the explicit `files` branch: dedupe normalized non-empty.
fn resolve_explicit_files(files: &[String]) -> Vec<String> {
    dedupe_preserve(
        files
            .iter()
            .map(|f| normalize_media_path(f))
            .filter(|s| !s.is_empty())
            .collect(),
    )
}

/// `resolveFileList` for the `roots` branch: walk each root (with optional zip
/// expansion for image types), dedupe, then drop AppleDouble `._` files. A
/// `collectFilesWithZipGalleries` throw propagates (→ 400).
fn resolve_root_files(
    roots: &[String],
    excluded: &[String],
    mt: &ResolvedType,
    expand_zips: bool,
) -> Result<Vec<String>, String> {
    let norm_roots: Vec<String> = roots
        .iter()
        .map(|r| normalize_media_path(r))
        .filter(|s| !s.is_empty())
        .collect();
    if norm_roots.is_empty() {
        return Ok(Vec::new());
    }

    let ext_parts = parse_media_extensions_value(&mt.extensions);
    // `isImageMediaType({type: mediaType.type == null ? null : String(mediaType.type)})`.
    let type_for_image = if mt.type_value.is_null() {
        Value::Null
    } else {
        Value::String(js_string_non_null(&mt.type_value))
    };
    let is_image = is_image_media_type(&json!({ "type": type_for_image }));
    let expand_eff = expand_zips && is_image && !ext_parts.is_empty();
    let regex = missing_media::build_extension_regex_from_parts(&ext_parts);

    let mut files: Vec<String> = Vec::new();
    for root in &norm_roots {
        let listed =
            zip_gallery::collect_files_with_zip_galleries(root, &regex, excluded, &ext_parts, expand_eff)
                .map_err(|e| match e {
                    zip_gallery::CollectError::NotDirectory => "not directory".to_string(),
                    zip_gallery::CollectError::Lstat(m) => m,
                })?;
        for f in listed.files {
            files.push(f);
        }
    }

    let deduped = dedupe_preserve(files);
    Ok(deduped
        .into_iter()
        .filter(|fp| {
            // `filePath.split('\\').pop()?.split('/').pop() ?? ''`.
            let after_bs = fp.rsplit('\\').next().unwrap_or(fp);
            let filename = after_bs.rsplit('/').next().unwrap_or(after_bs);
            !filename.starts_with("._")
        })
        .collect())
}

/// `buildLiteRow(rawPath, mediaTypeId)`: a thin `{path, basename, name, ext,
/// filesize, mediaTypeId}` row, or `Err(errorPath)` on a missing/invalid file.
fn build_lite_row(raw_path: &str, media_type_id: f64) -> Result<media_repo::LiteRow, String> {
    let path_to_file = normalize_media_path(raw_path);
    if path_to_file.is_empty() {
        // `rawPath || '(empty path)'`.
        return Err(if raw_path.is_empty() {
            "(empty path)".to_string()
        } else {
            raw_path.to_string()
        });
    }

    if zip_gallery::is_virtual_zip_path(&path_to_file) {
        match zip_gallery::get_zip_entry_info(&path_to_file) {
            Some(info) => {
                let name = win32_parse_name(&info.basename);
                Ok(media_repo::LiteRow {
                    path: path_to_file,
                    basename: Some(info.basename),
                    name: Some(name),
                    ext: Some(info.ext),
                    filesize: info.filesize as f64,
                    media_type_id: Some(media_type_id),
                })
            }
            None => Err(path_to_file),
        }
    } else {
        // `stat(pathToFile)` follows symlinks (unlike lstat); not-a-file or a
        // thrown error both map to `{error: pathToFile}`.
        match std::fs::metadata(&path_to_file) {
            Ok(meta) if meta.is_file() => {
                let basename = win32_basename(&path_to_file);
                let name = win32_parse_name(&basename);
                // `path.extname(pathToFile)` == basename minus `path.parse().name`.
                let ext = basename.strip_prefix(&name).unwrap_or("").to_string();
                Ok(media_repo::LiteRow {
                    path: path_to_file,
                    basename: Some(basename),
                    name: Some(name),
                    ext: Some(ext),
                    filesize: meta.len() as f64,
                    media_type_id: Some(media_type_id),
                })
            }
            _ => Err(path_to_file),
        }
    }
}

/// Threads that stat files for a lite import. Node runs the stats through
/// `mapPool(files, MEDIA_BULK_LITE_STAT_CONCURRENCY)` on libuv's pool; a
/// serial loop is several times slower on Windows, where each stat is a
/// syscall round trip.
const MEDIA_BULK_LITE_STAT_THREADS: usize = 8;

/// `build_lite_row` over every file, in input order, spread over a few threads.
fn build_lite_rows(files: &[String], media_type_id: f64) -> Vec<Result<media_repo::LiteRow, String>> {
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(MEDIA_BULK_LITE_STAT_THREADS);
    if threads <= 1 || files.len() < 256 {
        return files.iter().map(|fp| build_lite_row(fp, media_type_id)).collect();
    }
    let per = files.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let handles: Vec<_> = files
            .chunks(per)
            .map(|chunk| {
                scope.spawn(move || chunk.iter().map(|fp| build_lite_row(fp, media_type_id)).collect::<Vec<_>>())
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    })
}

/// `runMediaBulkLiteImport(drizzle, input)` → `{scanned, inserted, skipped,
/// errors, added}`, or `Err(message)` (thrown → 400).
fn run_media_bulk_lite_import(conn: &Connection, input: &BulkInput) -> Result<Value, String> {
    let mt = resolve_media_type_id(conn, &input.media_type)
        .ok_or_else(|| "Media type not found".to_string())?;

    // Prefer roots when both are sent: walk folders, then append explicit files.
    let root_files = match &input.roots {
        Some(r) if !r.is_empty() => resolve_root_files(r, &input.excluded, &mt, input.expand_zips)?,
        _ => Vec::new(),
    };
    let explicit_files = match &input.files {
        Some(f) if !f.is_empty() => resolve_explicit_files(f),
        _ => Vec::new(),
    };
    let mut union = root_files;
    union.extend(explicit_files);
    let files = dedupe_preserve(union);

    let mut errors: Vec<String> = Vec::new();
    let mut rows: Vec<media_repo::LiteRow> = Vec::new();
    for built in build_lite_rows(&files, mt.id) {
        match built {
            Ok(row) => rows.push(row),
            Err(e) => errors.push(e),
        }
    }

    let mut added: std::collections::VecDeque<(String, i64)> = std::collections::VecDeque::new();
    let mut inserted_count: usize = 0;
    for chunk in rows.chunks(MEDIA_BULK_LITE_TX_CHUNK) {
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        let inserted = media_repo::bulk_create_lite(&tx, chunk).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        inserted_count += inserted.len();
        for (id, path) in inserted {
            if added.len() >= MEDIA_BULK_LITE_ADDED_CAP {
                added.pop_front();
            }
            added.push_back((path, id));
        }
    }
    // `invalidateMediaDerivedCaches()` has no persistent-cache equivalent here.

    let skipped = rows.len().saturating_sub(inserted_count);

    let errors_capped: Vec<Value> = errors
        .into_iter()
        .take(MEDIA_BULK_LITE_ADDED_CAP)
        .map(Value::from)
        .collect();
    let added_vals: Vec<Value> = added
        .into_iter()
        .map(|(path, id)| json!({ "path": path, "mediaId": id }))
        .collect();

    let mut out = Map::new();
    out.insert("scanned".into(), Value::from(files.len() as i64));
    out.insert("inserted".into(), Value::from(inserted_count as i64));
    out.insert("skipped".into(), Value::from(skipped as i64));
    out.insert("errors".into(), Value::Array(errors_capped));
    out.insert("added".into(), Value::Array(added_vals));
    Ok(Value::Object(out))
}

/// POST `/api/Task/addMediaBulk`. Validates `AddMediaBulkRequestSchema`, shapes
/// the media type (object → as-is, scalar → `{id: scalar}`), then runs the lite
/// import. 200 `{scanned, inserted, skipped, errors, added}` on success.
pub async fn add_media_bulk(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    // ffprobe/ffmpeg, file stats and SQLite writes all block: keep them off the
    // async workers so other requests stay responsive during an import.
    tokio::task::spawn_blocking(move || add_media_bulk_blocking(q, body))
        .await
        .unwrap_or_else(|e| http::send_server_error(e.to_string()))
}

fn add_media_bulk_blocking(q: WriteQuery, body: Bytes) -> Response {
    let input = match validate_add_media_bulk(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };

    // `(!files?.length) && (!roots?.length)` → 400 (redundant after the schema
    // refine, but kept to mirror the handler).
    let files_empty = input.files.as_ref().map(|f| f.is_empty()).unwrap_or(true);
    let roots_empty = input.roots.as_ref().map(|r| r.is_empty()).unwrap_or(true);
    if files_empty && roots_empty {
        return http::send_bad_request(client_error(
            "Provide files and/or roots".to_string(),
            "Some error occurred while bulk adding media.",
        ));
    }

    // `mediaType && typeof mediaType === 'object' ? mediaType : {id: mediaType}`.
    let media_type = match &input.type_value {
        Value::Object(_) => input.type_value.clone(),
        other => json!({ "id": other.clone() }),
    };

    let auto_files = input.files.clone().unwrap_or_default();
    let auto_roots = input.roots.clone().unwrap_or_default();
    let auto_excluded = input.excluded.clone();
    let bulk_input = BulkInput {
        media_type,
        files: input.files,
        roots: input.roots,
        excluded: input.excluded.unwrap_or_default(),
        expand_zips: input.expand_zips,
    };

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    match run_media_bulk_lite_import(&conn, &bulk_input) {
        Ok(result) => {
            use crate::controllers::copy_discovery::{request_automatic_copy_discovery, AutoRootInput};
            let roots: Vec<AutoRootInput> = auto_roots
                .iter()
                .map(|k| AutoRootInput::local(k, auto_excluded.clone()))
                .collect();
            request_automatic_copy_discovery(&conn, &roots, "import", true);
            let files: Vec<AutoRootInput> = auto_files.iter().map(|k| AutoRootInput::local(k, None)).collect();
            request_automatic_copy_discovery(&conn, &files, "import", false);
            http::send_ok(&result)
        }
        Err(message) => http::send_bad_request(client_error(
            message,
            "Some error occurred while bulk adding media.",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_media_kinds() {
        assert_eq!(remote_media_kind("nas://123e4567-e89b-12d3-a456-426614174000/dir/a.mp4"), Some(RemoteMedia::Nas));
        assert_eq!(remote_media_kind("gdrive://abc_DEF-1"), Some(RemoteMedia::Cloud));
        assert_eq!(remote_media_kind("C:/v/a.mp4"), None);
        assert_eq!(remote_media_kind(""), None);
    }

    #[test]
    fn lite_rows_keep_input_order_across_threads() {
        let dir = std::env::temp_dir().join(format!("mc-lite-rows-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut files = Vec::new();
        for i in 0..600 {
            if i % 7 == 3 {
                files.push(dir.join(format!("missing{i}.mp4")).to_string_lossy().to_string());
            } else {
                let p = dir.join(format!("f{i}.mp4"));
                std::fs::write(&p, vec![0u8; i]).unwrap();
                files.push(p.to_string_lossy().to_string());
            }
        }
        let built = build_lite_rows(&files, 1.0);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(built.len(), files.len());
        for (i, b) in built.iter().enumerate() {
            match b {
                Ok(row) => {
                    assert_ne!(i % 7, 3);
                    assert_eq!(row.name.as_deref(), Some(format!("f{i}").as_str()));
                    assert_eq!(row.filesize, i as f64);
                }
                Err(e) => {
                    assert_eq!(i % 7, 3);
                    assert!(e.ends_with(&format!("missing{i}.mp4")));
                }
            }
        }
    }
}
