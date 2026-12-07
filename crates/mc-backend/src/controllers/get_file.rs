//! `GET/HEAD/POST /api/get-file` — a port of `handleGetFile` from
//! `app/server/getFileRoutes.ts`. It serves an image/thumb (or a single entry
//! of a virtual `.zip` gallery) with the Node handler's exact ETag,
//! `Cache-Control`, and conditional-request (304) semantics.
//!
//! Three behaviours are functional (not byte-identical) stand-ins, as allowed:
//!   * **Viewer resize** (`?maxEdge=N`) uses the pure-Rust `image` crate instead
//!     of `sharp`. It decodes jpeg/png/webp/gif/tiff/bmp, downscales to fit the
//!     max edge (preserving aspect, never enlarging), and re-encodes JPEG q82.
//!     Formats it cannot decode (avif/heic) — or any decode/encode failure —
//!     fall back to serving the original, exactly like the Node resize `catch`.
//!   * **CORS**: the whole backend already wraps every route in
//!     `CorsLayer::permissive()`, which sets `Access-Control-Allow-Origin` and
//!     `Access-Control-Expose-Headers: *`. The `*` is a superset of the Node
//!     handler's `Content-Disposition` expose header, so this handler does not
//!     re-implement `applyCorsHeaders` or set an expose header of its own (that
//!     would only be overridden by the layer anyway).
//!
//! **Video-thumb generation** (`resolveVideoThumbFilePath` /
//! `ensureVideoPreviewThumb`) is ported: a `/media/videos/thumbs/<id>.jpg`
//! request whose file is missing or an unusable stub (<512 B or no JPEG SOI)
//! deletes the stub and generates the thumb with ffmpeg (height 320, q 4,
//! seekRatio 0.5) from the media row's video in the active library, with a
//! per-id in-flight lock and the 120 s timeout. An ffmpeg failure is a 500
//! `Server error`, like Node's outer catch.
//!
//! **Serve policy** (`evaluateFileServe` + `createLibraryPathCheck`): before any
//! bytes are read, the zip archive / resolved file goes through
//! [`file_serve_policy::evaluate_file_serve`] with `app_storage` as the trusted
//! root; a refusal is a 403 `{error:"File type is not served",reason}`.
//! Non-media files are served only when the active library knows them (media
//! row, pre-trash path, verified copy, watched folder). Every response carries
//! `X-Content-Type-Options: nosniff` and a sandboxing CSP, so user files
//! (SVG/HTML-ish content) never run script on the app origin.
//!
//! Like the other builtin file routes it reads only runtime state (the active
//! library via [`crate::runtime`]) and is registered outside the auth gate; the
//! thumb generator and the library check open the active `db.sqlite` read-only.

use std::sync::OnceLock;

use axum::body::{Body, Bytes};
use axum::extract::RawQuery;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::Response;
use serde_json::{json, Value};
use tokio::fs::File;
use tokio_util::io::ReaderStream;

use crate::http;
use crate::paths::win32_join;
use crate::repositories::media as media_repo;
use crate::runtime;
use crate::services::ffmpeg;
use crate::services::file_resolver;
use crate::services::file_serve_policy::{self, FileServeOptions};
use crate::services::library_path_check::LibraryPathCheck;
use crate::services::zip_gallery;
use crate::validation::{js_extname, js_string_to_number};

const CACHE_CONTROL: &str = "public, max-age=0, must-revalidate";
/// Library thumbs/grids: a short freshness window, then stale-while-revalidate.
const THUMB_CACHE_CONTROL: &str = "public, max-age=300, stale-while-revalidate=604800";
/// Served bytes are user files: never let them run script as a top-level page.
const FILE_CSP: &str = "sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:";
/// `MIN_USABLE_VIDEO_THUMB_BYTES` from `videoPreviewThumb.ts`.
const MIN_USABLE_VIDEO_THUMB_BYTES: u64 = 512;

/// `FILE_MIME_TYPES[ext] || 'application/octet-stream'`.
fn file_mime_type(ext: &str) -> &'static str {
    match ext {
        ".jpg" | ".jpeg" => "image/jpeg",
        ".png" => "image/png",
        ".gif" => "image/gif",
        ".webp" => "image/webp",
        ".bmp" => "image/bmp",
        ".svg" => "image/svg+xml",
        ".tif" | ".tiff" => "image/tiff",
        ".heic" => "image/heic",
        ".avif" => "image/avif",
        ".mp4" => "video/mp4",
        ".webm" => "video/webm",
        ".ogg" => "video/ogg",
        ".mp3" => "audio/mpeg",
        ".wav" => "audio/wav",
        _ => "application/octet-stream",
    }
}

/// `VIEWER_RESIZE_EXTS.has(ext)`.
fn is_viewer_resize_ext(ext: &str) -> bool {
    matches!(
        ext,
        ".jpg" | ".jpeg" | ".png" | ".webp" | ".tif" | ".tiff" | ".avif" | ".heic" | ".heif"
            | ".gif"
    )
}

/// Decode one query value by key: the first `key=value` pair (repeated keys take
/// the first, matching `qs`' array `[0]`). Returns the decoded value, which may
/// be empty (`?key=` or `?key`), or `None` when the key is absent.
fn query_first(raw_query: Option<&str>, key: &str) -> Option<String> {
    let q = raw_query?;
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        if urldecode(k) == key {
            return Some(urldecode(v));
        }
    }
    None
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// `decodeURIComponent`-style decode of a query component (`+` → space, `%XX` →
/// byte), decoding the resulting bytes as UTF-8 (lossy on malformed input).
pub(crate) fn urldecode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => match (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                (Some(h), Some(l)) => {
                    out.push((h << 4) | l);
                    i += 3;
                }
                _ => {
                    out.push(b'%');
                    i += 1;
                }
            },
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `getFileRequestPath(req)`: `body.url` (truthy string) first, then `query.url`
/// (truthy string, or the first element of a repeated key).
fn get_file_request_path(body: &Bytes, raw_query: Option<&str>) -> Option<String> {
    if !body.is_empty() {
        if let Ok(v) = serde_json::from_slice::<Value>(body) {
            if let Some(s) = v.get("url").and_then(|u| u.as_str()) {
                if !s.is_empty() {
                    return Some(s.to_string());
                }
            }
        }
    }
    if let Some(u) = query_first(raw_query, "url") {
        if !u.is_empty() {
            return Some(u);
        }
    }
    None
}

/// `parseMaxEdge(req)`: `Number(query.maxEdge)` (absent → `NaN`), `Math.round`,
/// then the 64–8192 range gate. `None` means "serve full size".
fn parse_max_edge(raw_query: Option<&str>) -> Option<u32> {
    let value = match query_first(raw_query, "maxEdge") {
        Some(s) => js_string_to_number(&s).unwrap_or(f64::NAN),
        None => f64::NAN, // Number(undefined) === NaN
    };
    if !value.is_finite() {
        return None;
    }
    let edge = (value + 0.5).floor(); // Math.round over the positive domain
    if edge < 64.0 || edge > 8192.0 {
        return None;
    }
    Some(edge as u32)
}

/// `isVideoThumbRequest`: the path matches `/media/videos/thumbs/<id>.jpg` and
/// `Number(<id>)` is finite.
fn is_video_thumb_request(file_path: &str) -> bool {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r"(?i)/media/videos/thumbs/(\d+)\.jpg$").expect("valid thumb regex")
    });
    let normalized = file_path.replace('\\', "/");
    match re.captures(&normalized).and_then(|c| c.get(1)) {
        // `Number(digits)` is Infinity only for an absurd digit count.
        Some(m) => m.as_str().parse::<f64>().map(|n| n.is_finite()).unwrap_or(false),
        None => false,
    }
}

/// `isUsableVideoThumbFile`: a regular file ≥512 bytes whose first two bytes are
/// the JPEG SOI marker (`FF D8`).
pub(crate) fn is_usable_video_thumb_file(path: &str) -> bool {
    use std::io::Read;
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return false,
    };
    if !meta.is_file() || meta.len() < MIN_USABLE_VIDEO_THUMB_BYTES {
        return false;
    }
    let mut f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut hdr = [0u8; 2];
    match f.read(&mut hdr) {
        Ok(n) if n >= 2 => hdr[0] == 0xFF && hdr[1] == 0xD8,
        _ => false,
    }
}

/// `parseVideoThumbMediaId(filePath)` narrowed to an `i64` row id. A digit run
/// that overflows `i64` cannot match any `media.id`, so Node's `findById` would
/// return nothing (→ 404); `None` here reaches the same outcome.
fn parse_video_thumb_media_id(file_path: &str) -> Option<i64> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r"(?i)/media/videos/thumbs/(\d+)\.jpg$").expect("valid thumb regex")
    });
    let normalized = file_path.replace('\\', "/");
    re.captures(&normalized)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<i64>().ok())
}

/// `removeUnusableVideoThumbFile(filePath)`: best-effort unlink.
fn remove_unusable_video_thumb_file(path: &str) {
    if std::path::Path::new(path).exists() {
        if let Err(e) = std::fs::remove_file(path) {
            tracing::warn!("Failed to remove unusable video thumb: {path} {e}");
        }
    }
}

/// `db.path`: the active library folder (parent of the bound `db.sqlite`).
fn active_library_dir() -> Option<String> {
    let db_file = runtime::active_db()?;
    let parent = std::path::Path::new(&db_file).parent()?;
    Some(parent.to_string_lossy().into_owned())
}

/// `getVideoThumbPath(dbPath, mediaId)`.
fn video_thumb_path(lib: &str, media_id: i64) -> String {
    win32_join(&[lib, "media/videos/thumbs", &format!("{media_id}.jpg")])
}

type InFlightMap =
    std::sync::Mutex<std::collections::HashMap<i64, std::sync::Arc<tokio::sync::Mutex<()>>>>;

/// `inFlight`: one generation per media id. A request arriving while another
/// is generating the same thumb waits on the same per-id lock and then finds the
/// fresh file (or regenerates after a failure, like a new Node request would).
fn in_flight_lock(media_id: i64) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    static MAP: OnceLock<InFlightMap> = OnceLock::new();
    let map = MAP.get_or_init(Default::default);
    let mut guard = map.lock().unwrap_or_else(|p| p.into_inner());
    guard.entry(media_id).or_default().clone()
}

/// `THUMB_GENERATION_TIMEOUT_MS`.
const THUMB_GENERATION_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(120_000);

/// `generateVideoPreviewThumb(mediaId, db, resolveFilePath)` (blocking part).
/// `Ok(None)` when there is nothing to generate from; `Err` mirrors the thrown
/// ffmpeg error that Node's handler turns into a 500.
fn generate_video_preview_thumb(
    lib: &str,
    db_file: &str,
    media_id: i64,
) -> Result<Option<String>, String> {
    let output = video_thumb_path(lib, media_id);
    if is_usable_video_thumb_file(&output) {
        return Ok(Some(output));
    }
    remove_unusable_video_thumb_file(&output);

    let conn = crate::db::open_readonly(db_file).map_err(|e| e.to_string())?;
    let media = media_repo::find_by_id(&conn, media_id).map_err(|e| e.to_string())?;
    drop(conn);
    let media_path = match media
        .as_ref()
        .and_then(|m| m.get("path"))
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
    {
        Some(p) => p.to_string(),
        None => return Ok(None),
    };

    let video_path = match file_resolver::resolve_active_db_file_path(&media_path, Some(lib))
        .or_else(|| file_resolver::resolve_file_path(&media_path))
    {
        Some(p) if std::path::Path::new(&p).exists() => p,
        _ => return Ok(None),
    };

    if let Some(dir) = std::path::Path::new(&output).parent() {
        if !dir.exists() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
    }

    // VIDEO_THUMB_HEIGHT = 320, VIDEO_THUMB_JPEG_QUALITY = 4, default seekRatio 0.5.
    ffmpeg::extract_video_thumbnail(&video_path, &output, 320.0, 0.5, Some(4.0))?;

    if !is_usable_video_thumb_file(&output) {
        return Ok(None);
    }
    // Backfill can retry hashing.
    if let Ok(conn) = crate::db::open_rw(db_file) {
        let _ = crate::services::visual_hash_backfill::upsert_thumbnail_visual_hash(&conn, lib, media_id);
    }
    Ok(Some(output))
}

/// `ensureVideoPreviewThumb(mediaId, db, resolveFilePath)`.
async fn ensure_video_preview_thumb(media_id: i64) -> Result<Option<String>, String> {
    let (lib, db_file) = match (active_library_dir(), runtime::active_db()) {
        (Some(l), Some(f)) => (l, f),
        _ => return Ok(None),
    };
    let output = video_thumb_path(&lib, media_id);
    if is_usable_video_thumb_file(&output) {
        return Ok(Some(output));
    }
    remove_unusable_video_thumb_file(&output);

    // Remote media never runs ffmpeg: provider covers only.
    let remote = crate::db::open_readonly(&db_file)
        .ok()
        .and_then(|conn| media_repo::find_by_id(&conn, media_id).ok().flatten())
        .and_then(|m| m.get("path").and_then(Value::as_str).map(str::to_string))
        .is_some_and(|p| crate::controllers::media_ops::is_remote_media_path(&p));
    if remote {
        return Ok(crate::services::remote_video_thumbnail::ensure_remote_video_thumbnail(&lib, &db_file, media_id).await);
    }

    let lock = in_flight_lock(media_id);
    let _guard = lock.lock().await;
    let task =
        tokio::task::spawn_blocking(move || generate_video_preview_thumb(&lib, &db_file, media_id));
    match tokio::time::timeout(THUMB_GENERATION_TIMEOUT, task).await {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err(format!(
            "ffmpeg thumbnail timed out after {}ms",
            THUMB_GENERATION_TIMEOUT.as_millis()
        )),
    }
}

/// `resolveVideoThumbFilePath(original, db, resolveFilePath)`: resolve against
/// the active library; a non-thumb asset is returned as-is, a usable video thumb
/// is returned, an unusable stub is deleted and the thumb is (re)generated with
/// ffmpeg from the media row's video.
async fn resolve_video_thumb_file_path(original: &str) -> Result<Option<String>, String> {
    let existing = file_resolver::resolve_file_path(original);
    let is_thumb = is_video_thumb_request(original);
    if let Some(ref ep) = existing {
        if !is_thumb || is_usable_video_thumb_file(ep) {
            return Ok(existing);
        }
        remove_unusable_video_thumb_file(ep);
    }
    if !is_thumb {
        return Ok(None);
    }
    match parse_video_thumb_media_id(original) {
        Some(id) => ensure_video_preview_thumb(id).await,
        None => Ok(None),
    }
}

/// Like Node's `MAX_EDGE_SLACK`: card thumbs that are only slightly wider than
/// the limit are served as-is (avoids a decode/re-encode on every grid paint).
const MAX_EDGE_SLACK: f64 = 1.25;

/// Best-effort `resizeImageToMaxEdge` via the pure-Rust `image` crate. `None`
/// when the image is already within `max_edge * MAX_EDGE_SLACK` (Node serves
/// the original) or cannot be decoded/encoded (served as original instead).
fn resize_image_to_max_edge(bytes: &[u8], max_edge: u32) -> Option<Vec<u8>> {
    use std::io::Cursor;
    let limit = ((max_edge as f64) * MAX_EDGE_SLACK).floor() as u32;
    // Fast path: JPEG frame header without a full decode (video thumbs vs card size).
    if let Some((w, h)) = crate::services::jpeg_dimensions::parse_jpeg_dimensions_from_buffer(bytes) {
        if w.max(h) <= limit {
            return None;
        }
    }
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let img = reader.decode().ok()?;
    if img.width().max(img.height()) <= limit {
        return None;
    }
    let resized = img.resize(max_edge, max_edge, image::imageops::FilterType::Lanczos3);
    let rgb = resized.to_rgb8();
    let (w, h) = (rgb.width(), rgb.height());
    let mut out = Vec::new();
    {
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 82);
        enc.encode(rgb.as_raw(), w, h, image::ExtendedColorType::Rgb8)
            .ok()?;
    }
    Some(out)
}

/// Cached `resizeImageToMaxEdge` for a library file (path + size + mtime + maxEdge).
fn cached_resize_file(
    path: &str,
    size: u64,
    mtime_ms: i64,
    max_edge: u32,
) -> Option<Vec<u8>> {
    use crate::services::resized_image_cache::{
        resized_image_cache_key, ResizedImage, ResizedImageCache,
    };
    let cache = ResizedImageCache::global();
    let key = resized_image_cache_key(path, size, mtime_ms, max_edge);
    if let Some(hit) = cache.lookup(&key) {
        return hit.map(|img| img.bytes);
    }
    // Prefer a header-only JPEG check before reading the whole file into memory.
    if path.rsplit('.').next().is_some_and(|ext| {
        matches!(ext.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "jfif")
    }) {
        let limit = ((max_edge as f64) * MAX_EDGE_SLACK).floor() as u32;
        if let Some((w, h)) = crate::services::jpeg_dimensions::read_jpeg_dimensions(path) {
            if w.max(h) <= limit {
                cache.store(key, None);
                return None;
            }
        }
    }
    let bytes = std::fs::read(path).ok()?;
    let resized = resize_image_to_max_edge(&bytes, max_edge);
    cache.store(
        key,
        resized
            .as_ref()
            .map(|b| ResizedImage { bytes: b.clone() }),
    );
    resized
}

fn build_failed() -> Response {
    http::send_server_error("response build failed")
}

/// `W/"…"` match test over a comma-separated `If-None-Match` value.
fn if_none_match_hits(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .map(|inm| {
            inm.split(',')
                .map(|t| t.trim())
                .any(|t| t == etag || t == "*")
        })
        .unwrap_or(false)
}

/// Format a `SystemTime` as an RFC 1123 / `Date.toUTCString()` GMT timestamp.
fn http_date(t: std::time::SystemTime) -> String {
    let dt = time::OffsetDateTime::from(t);
    let wd = match dt.weekday() {
        time::Weekday::Monday => "Mon",
        time::Weekday::Tuesday => "Tue",
        time::Weekday::Wednesday => "Wed",
        time::Weekday::Thursday => "Thu",
        time::Weekday::Friday => "Fri",
        time::Weekday::Saturday => "Sat",
        time::Weekday::Sunday => "Sun",
    };
    let mo = month_short(dt.month());
    format!(
        "{}, {:02} {} {:04} {:02}:{:02}:{:02} GMT",
        wd,
        dt.day(),
        mo,
        dt.year(),
        dt.hour(),
        dt.minute(),
        dt.second(),
    )
}

fn month_short(m: time::Month) -> &'static str {
    use time::Month::*;
    match m {
        January => "Jan",
        February => "Feb",
        March => "Mar",
        April => "Apr",
        May => "May",
        June => "Jun",
        July => "Jul",
        August => "Aug",
        September => "Sep",
        October => "Oct",
        November => "Nov",
        December => "Dec",
    }
}

fn month_from_short(s: &str) -> Option<time::Month> {
    use time::Month::*;
    Some(match s {
        "Jan" => January,
        "Feb" => February,
        "Mar" => March,
        "Apr" => April,
        "May" => May,
        "Jun" => June,
        "Jul" => July,
        "Aug" => August,
        "Sep" => September,
        "Oct" => October,
        "Nov" => November,
        "Dec" => December,
        _ => return None,
    })
}

/// `Date.parse(ifModifiedSince)` for the RFC 1123 GMT shape browsers send (and
/// that this handler emits). Returns epoch milliseconds, or `None` (`NaN`) when
/// it does not parse — in which case no `304` is issued.
fn parse_http_date_ms(s: &str) -> Option<i128> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() < 5 {
        return None;
    }
    let day: u8 = parts[1].parse().ok()?;
    let month = month_from_short(parts[2])?;
    let year: i32 = parts[3].parse().ok()?;
    let hms: Vec<&str> = parts[4].split(':').collect();
    if hms.len() != 3 {
        return None;
    }
    let h: u8 = hms[0].parse().ok()?;
    let mi: u8 = hms[1].parse().ok()?;
    let se: u8 = hms[2].parse().ok()?;
    let date = time::Date::from_calendar_date(year, month, day).ok()?;
    let tm = time::Time::from_hms(h, mi, se).ok()?;
    let odt = time::PrimitiveDateTime::new(date, tm).assume_utc();
    Some((odt.unix_timestamp() as i128) * 1000)
}

/// `trustedRoots: [databasesPath]` — the `app_storage` folder holding every
/// managed library (thumbs, meta images).
fn trusted_roots() -> Vec<String> {
    vec![crate::services::config_file::app_folder_base()
        .join("app_storage")
        .to_string_lossy()
        .into_owned()]
}

/// `rejectBlockedFile(res, filePath, trustedRoots, isLibraryPath)`: `Some(403)`
/// when the policy refuses `file_path`. `also_known_as` is the requested path,
/// which the library knows a moved/remapped file by. The read-only connection
/// to the active library is opened only if the library has to be asked.
fn reject_blocked_file(file_path: &str, also_known_as: Option<&str>) -> Option<Response> {
    let roots = trusted_roots();
    let db_file = runtime::active_db();
    let conn: std::cell::OnceCell<Option<rusqlite::Connection>> = std::cell::OnceCell::new();
    let ask = |candidate: &str| -> bool {
        let Some(db_file) = db_file.as_deref() else {
            return false;
        };
        let Some(conn) = conn
            .get_or_init(|| match crate::db::open_readonly(db_file) {
                Ok(c) => Some(c),
                Err(e) => {
                    tracing::warn!("[get-file] library path lookup failed: {e}");
                    None
                }
            })
            .as_ref()
        else {
            return false;
        };
        let check = LibraryPathCheck::shared();
        check.is_library_path(conn, db_file, candidate)
            || also_known_as.is_some_and(|alias| check.is_library_path(conn, db_file, alias))
    };
    let options = FileServeOptions {
        trusted_roots: &roots,
        platform: None,
        is_library_path: Some(&ask),
    };
    let reason = file_serve_policy::evaluate_file_serve(file_path, &options).err()?;
    tracing::warn!("[get-file] refused {reason}: {file_path}");
    Some(http::send_json(
        StatusCode::FORBIDDEN,
        &json!({ "error": "File type is not served", "reason": reason }),
    ))
}

/// The Node handler sets these before anything else, so every outcome
/// (400/403/404/304/200/500) carries them.
fn with_file_security_headers(mut res: Response) -> Response {
    let headers = res.headers_mut();
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, header::HeaderValue::from_static("nosniff"));
    headers.insert(header::CONTENT_SECURITY_POLICY, header::HeaderValue::from_static(FILE_CSP));
    res
}

fn not_found() -> Response {
    http::send_json(
        StatusCode::NOT_FOUND,
        &json!({ "error": "File not found", "resolved": false }),
    )
}

/// The virtual-zip branch: serve one entry's decompressed bytes with the
/// `zip-…` ETag, optional viewer resize, and `If-None-Match` 304.
fn handle_zip(original: &str, raw_query: Option<&str>, headers: &HeaderMap, head_only: bool) -> Response {
    if let Some(parsed) = zip_gallery::parse_virtual_zip_path(original) {
        if let Some(refused) = reject_blocked_file(&parsed.zip_path, None) {
            return refused;
        }
    }
    let entry = match zip_gallery::read_zip_entry_buffer(original) {
        Some(e) => e,
        None => return not_found(),
    };
    let orig_filesize = entry.buffer.len();
    let mtime = entry.zip_mtime_ms; // whole ms — Math.trunc(zipMtimeMs)
    let entry_name = entry.entry_name;
    let ext = js_extname(&entry_name).to_lowercase();
    let content_type = file_mime_type(&ext);
    let base_etag = format!("W/\"zip-{orig_filesize}-{mtime}-{entry_name}\"");

    let mut payload = entry.buffer;
    let mut payload_type = content_type;
    let mut payload_etag = base_etag;

    if let Some(me) = parse_max_edge(raw_query) {
        if is_viewer_resize_ext(&ext) && !head_only {
            if let Some(resized) = resize_image_to_max_edge(&payload, me) {
                payload = resized;
                payload_type = "image/jpeg";
                payload_etag = format!("W/\"zip-v{me}-{orig_filesize}-{mtime}-{entry_name}\"");
            }
        }
    }

    let payload_len = payload.len();
    let (status, body) = if if_none_match_hits(headers, &payload_etag) {
        (StatusCode::NOT_MODIFIED, Body::empty())
    } else if head_only {
        (StatusCode::OK, Body::empty())
    } else {
        (StatusCode::OK, Body::from(payload))
    };

    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, payload_type)
        .header(header::CACHE_CONTROL, CACHE_CONTROL)
        .header(header::ETAG, &payload_etag)
        .header(header::CONTENT_LENGTH, payload_len)
        .body(body)
        .unwrap_or_else(|_| build_failed())
}

/// `/[\\/](thumbs|grids)[\\/]/` on the resolved path.
fn is_library_thumb_path(path: &str) -> bool {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"[\\/](thumbs|grids)[\\/]").expect("valid thumbs regex"))
        .is_match(path)
}

/// The regular (on-disk file) branch.
async fn handle_regular(
    original: &str,
    raw_query: Option<&str>,
    headers: &HeaderMap,
    head_only: bool,
) -> Response {
    let resolved = match resolve_video_thumb_file_path(original).await {
        Ok(Some(p)) => p,
        Ok(None) => return not_found(),
        Err(e) => {
            return http::send_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "error": "Server error", "details": e }),
            )
        }
    };

    // A moved/remapped file resolves elsewhere; the library knows it by the requested path.
    if let Some(refused) = reject_blocked_file(&resolved, Some(original)) {
        return refused;
    }

    let ext = js_extname(&resolved).to_lowercase();
    let content_type = file_mime_type(&ext);
    let cache_control = if is_library_thumb_path(&resolved) { THUMB_CACHE_CONTROL } else { CACHE_CONTROL };

    let meta = match std::fs::metadata(&resolved) {
        Ok(m) => m,
        Err(e) => {
            return http::send_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "error": "Server error", "details": e.to_string() }),
            )
        }
    };
    let size = meta.len();
    let mtime_sys = meta.modified().ok();
    let mtime_ms: i128 = mtime_sys
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i128)
        .unwrap_or(0);
    let last_modified = mtime_sys.map(http_date).unwrap_or_default();

    let max_edge = parse_max_edge(raw_query);
    let resize_applies = max_edge.is_some() && is_viewer_resize_ext(&ext);
    let etag = if resize_applies {
        format!("W/\"v{}-{}-{}\"", max_edge.unwrap(), size, mtime_ms)
    } else {
        format!("W/\"{}-{}\"", size, mtime_ms)
    };

    // Conditional requests.
    if headers.contains_key(header::IF_NONE_MATCH) {
        if if_none_match_hits(headers, &etag) {
            return Response::builder()
                .status(StatusCode::NOT_MODIFIED)
                .header(header::ETAG, &etag)
                .header(header::CACHE_CONTROL, cache_control)
                .body(Body::empty())
                .unwrap_or_else(|_| build_failed());
        }
    } else if !resize_applies {
        if let Some(since) = headers
            .get(header::IF_MODIFIED_SINCE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_http_date_ms)
        {
            if mtime_ms <= since {
                return Response::builder()
                    .status(StatusCode::NOT_MODIFIED)
                    .header(header::ETAG, &etag)
                    .header(header::CACHE_CONTROL, cache_control)
                    .header(header::LAST_MODIFIED, &last_modified)
                    .body(Body::empty())
                    .unwrap_or_else(|_| build_failed());
            }
        }
    }

    if head_only {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, content_type)
            .header(header::CACHE_CONTROL, cache_control)
            .header(header::LAST_MODIFIED, &last_modified)
            .header(header::ETAG, &etag)
            .body(Body::empty())
            .unwrap_or_else(|_| build_failed());
    }

    if resize_applies {
        if let Some(resized) =
            cached_resize_file(&resolved, size, mtime_ms as i64, max_edge.unwrap())
        {
            let len = resized.len();
            return Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "image/jpeg")
                .header(header::CACHE_CONTROL, cache_control)
                .header(header::LAST_MODIFIED, &last_modified)
                .header(header::ETAG, &etag)
                .header(header::CONTENT_LENGTH, len)
                .body(Body::from(resized))
                .unwrap_or_else(|_| build_failed());
        }
        // Decode/encode failure or "already fits" → fall through to the original.
    }

    let file = match File::open(&resolved).await {
        Ok(f) => f,
        Err(e) => {
            return http::send_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "error": "File stream error", "details": e.to_string() }),
            )
        }
    };
    let stream = ReaderStream::new(file);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, cache_control)
        .header(header::LAST_MODIFIED, &last_modified)
        .header(header::ETAG, &etag)
        .header(header::CONTENT_LENGTH, size)
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| build_failed())
}

async fn handle_get_file(
    headers: HeaderMap,
    raw_query: Option<String>,
    body: Bytes,
    head_only: bool,
) -> Response {
    with_file_security_headers(handle_get_file_inner(headers, raw_query, body, head_only).await)
}

async fn handle_get_file_inner(
    headers: HeaderMap,
    raw_query: Option<String>,
    body: Bytes,
    head_only: bool,
) -> Response {
    let original = match get_file_request_path(&body, raw_query.as_deref()) {
        Some(p) => p,
        None => {
            return http::send_json(
                StatusCode::BAD_REQUEST,
                &json!({ "error": "No file path provided" }),
            )
        }
    };

    if zip_gallery::is_virtual_zip_path(&original) {
        return handle_zip(&original, raw_query.as_deref(), &headers, head_only);
    }
    handle_regular(&original, raw_query.as_deref(), &headers, head_only).await
}

/// `app.get('/api/get-file', …)`.
pub async fn get(headers: HeaderMap, RawQuery(q): RawQuery, body: Bytes) -> Response {
    handle_get_file(headers, q, body, false).await
}

/// `app.head('/api/get-file', …, { headOnly: true })`.
pub async fn head(headers: HeaderMap, RawQuery(q): RawQuery, body: Bytes) -> Response {
    handle_get_file(headers, q, body, true).await
}

/// `app.post('/api/get-file', …)`.
pub async fn post(headers: HeaderMap, RawQuery(q): RawQuery, body: Bytes) -> Response {
    handle_get_file(headers, q, body, false).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_thumbs_and_grids_get_the_short_freshness_window() {
        assert!(is_library_thumb_path(r"C:\lib\media\videos\thumbs\1.jpg"));
        assert!(is_library_thumb_path("/lib/media/grids/1.jpg"));
        assert!(!is_library_thumb_path("/lib/media/thumbsx/1.jpg"));
        assert!(!is_library_thumb_path("/photos/thumbs.jpg"));
    }

    #[tokio::test]
    async fn refuses_sensitive_files_with_reason_and_security_headers() {
        let dir = std::env::temp_dir().join(format!("mc-get-file-policy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let key = dir.join("server.pem");
        std::fs::write(&key, b"secret").unwrap();
        let url = key.to_string_lossy().into_owned();
        let body = Bytes::from(serde_json::to_vec(&json!({ "url": url })).unwrap());
        let res = handle_get_file(HeaderMap::new(), None, body, false).await;
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(res.status(), StatusCode::FORBIDDEN);
        assert_eq!(res.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(res.headers()[header::CONTENT_SECURITY_POLICY], FILE_CSP);
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap();
        let v: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v, json!({ "error": "File type is not served", "reason": "sensitive-file" }));
    }

    #[tokio::test]
    async fn refuses_a_zip_archive_in_a_hidden_folder_before_reading_it() {
        let res = reject_blocked_file("/home/me/.secret/archive.zip", None);
        let res = res.expect("refused");
        assert_eq!(res.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn missing_path_still_carries_security_headers() {
        let res = handle_get_file(HeaderMap::new(), None, Bytes::new(), false).await;
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        assert_eq!(res.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    }
}
