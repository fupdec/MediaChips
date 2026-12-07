//! Port of the three ffmpeg-backed single-frame thumbnail routes in
//! `api/controllers/tasks/TasksVideoPreview.controller.ts`:
//!
//!   POST /api/Task/createThumbForVideo   (VideoPreviewTaskRequestSchema)
//!        -> createThumbMiddle: a 320px library thumb at
//!           `<lib>/media/videos/thumbs/<id>.jpg`, seeked by `seekRatio`.
//!   POST /api/Task/createThumb           (CreateThumbRequestSchema)
//!        -> createThumbCustom: a caller-placed frame at `outputPath`, scaled to
//!           `width` (used as the scale HEIGHT), seeked to `timestamp`.
//!   POST /api/Task/createMarkThumbForMark (CreateMarkThumbRequestSchema)
//!        -> a 180px mark thumb at `<lib>/media/videos/marks/<markId>.jpg`,
//!           seeked to the mark's `time`.
//!
//! These shell out to ffmpeg (see `services::ffmpeg`), so each takes the
//! migration `confirm=1` write-gate. The library folder (`dbPath` in Node, which
//! is `db.path` — the directory that holds the sqlite file) is derived here from
//! the `?path=` sqlite file's parent directory. Only `createMarkThumbForMark`
//! reads the DB (mark + media rows); the other two are filesystem/ffmpeg only.
//!
//! Response envelopes mirror Node: `sendOk(res, "<string>")` → raw `text/html`
//! (`"success"` or the output path); `sendBadRequest` → 400 `{message}`;
//! `sendNotFound` → 404 `{message}`; the `catch` → `sendAsClientError(err,
//! fallback)` which for a plain ffmpeg `Error` is 400 `{message: err || fallback}`.

use std::path::Path;

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::response::Response;
use serde_json::{Map, Value};

use crate::controllers::media::{PathQuery, WriteQuery};
use crate::db;
use crate::http;
use crate::paths::{win32_basename, win32_join, win32_normalize};
use crate::repositories::marks;
use crate::repositories::media as media_repo;
use crate::services::ffmpeg;
use crate::services::image_create;
use crate::services::ffprobe;
use crate::services::file_resolver;
use crate::services::oshash_backfill;
use crate::validation::{
    coerce_number, js_boolean, js_number_to_string, js_string_non_null, js_to_number, type_name,
};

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

/// `Number(x)` integral and inside i64 (the only ids that can match an INTEGER
/// column). Non-integral / NaN → None (matches no row, like a float `eq`).
fn integral_i64(f: f64) -> Option<i64> {
    if f.is_finite() && f.fract() == 0.0 && f >= i64::MIN as f64 && f <= i64::MAX as f64 {
        Some(f as i64)
    } else {
        None
    }
}

/// JS truthiness of a number: false only for `0`, `-0`, and `NaN`.
fn truthy_number(n: f64) -> bool {
    n != 0.0 && !n.is_nan()
}

/// Read a key from a possibly-`Null` JSON value (`value?.key`).
fn field<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.as_object().and_then(|m| m.get(key))
}

/// The library folder: Node's `dbPath` (= `db.path`, the directory holding the
/// sqlite file). The `?path=` query is the sqlite file, so its parent is the
/// folder. `dbPath ?? ''` → an empty string when there is no parent.
pub(crate) fn library_folder(sqlite_path: &str) -> String {
    Path::new(sqlite_path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Timestamp formatting (shared/markTimestamp.ts, taskControllerShared.ts)
// ---------------------------------------------------------------------------

/// `formatMarkTimestamp(time)` = `new Date(1000 * time).toISOString().substr(11,
/// 12)` → `"HH:MM:SS.mmm"`. `new Date(n)` applies `TimeClip` (truncate toward
/// zero; `|t| > 8.64e15` → `NaN`), and `toISOString` on an invalid date throws
/// `RangeError: Invalid time value` — surfaced here as `Err`.
pub(crate) fn format_mark_timestamp(time: f64) -> Result<String, String> {
    let ms_f = 1000.0 * time;
    if !ms_f.is_finite() {
        return Err("Invalid time value".to_string());
    }
    let ms = ms_f.trunc();
    if ms.abs() > 8.64e15 {
        return Err("Invalid time value".to_string());
    }
    let ms_i = ms as i64;
    const DAY: i64 = 86_400_000;
    // UTC time-of-day: `toISOString` is always UTC, so the `substr(11, 12)` slice
    // is the clock time within the day (floor-mod, as JS date math uses).
    let tod = ms_i.rem_euclid(DAY);
    let hours = tod / 3_600_000;
    let minutes = (tod % 3_600_000) / 60_000;
    let seconds = (tod % 60_000) / 1000;
    let millis = tod % 1000;
    Ok(format!(
        "{:02}:{:02}:{:02}.{:03}",
        hours, minutes, seconds, millis
    ))
}

/// `formatThumbSeekTimestamp(timestamp)`: `null`/`''` → `undefined`; a value whose
/// `Number(...)` is finite → `formatMarkTimestamp(Number)`; otherwise
/// `String(timestamp).trim() || undefined`.
fn format_thumb_seek_timestamp(v: &Value) -> Result<Option<String>, String> {
    match v {
        Value::Null => return Ok(None),
        Value::String(s) if s.is_empty() => return Ok(None),
        _ => {}
    }
    let as_number = js_to_number(v);
    if as_number.is_finite() {
        return format_mark_timestamp(as_number).map(Some);
    }
    let as_string = js_string_non_null(v);
    let trimmed = as_string.trim();
    if trimmed.is_empty() {
        Ok(None)
    } else {
        Ok(Some(trimmed.to_string()))
    }
}

/// `createThumbCustom(timestamp, inputPath, outputPath, height, jpegQuality)`:
/// `extractVideoFrame({ input, output, timestamp: formatThumbSeekTimestamp(ts),
/// vf: `scale=-1:${height}`, jpegQuality })`.
fn create_thumb_custom(
    timestamp: &Value,
    input_path: &str,
    output_path: &str,
    height: f64,
    jpeg_quality: Option<f64>,
) -> Result<String, String> {
    let ts = format_thumb_seek_timestamp(timestamp)?;
    let vf = format!("scale=-1:{}", js_number_to_string(height));
    ffmpeg::extract_video_frame(input_path, output_path, ts.as_deref(), Some(&vf), jpeg_quality)
}

/// `isUsableVideoThumbFile(filePath)` (api/services/videoPreviewThumb.ts): a real
/// file of at least `MIN_USABLE_VIDEO_THUMB_BYTES` (512) whose first two bytes are
/// the JPEG SOI marker `FF D8`.
fn is_usable_video_thumb_file(path: &str) -> bool {
    use std::io::Read;
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return false,
    };
    if !meta.is_file() || meta.len() < 512 {
        return false;
    }
    let mut file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut header = [0u8; 2];
    match file.read(&mut header) {
        Ok(n) if n >= 2 => header[0] == 0xff && header[1] == 0xd8,
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Validation helpers (zod shapes, issue order mirrors the schema definition)
// ---------------------------------------------------------------------------

/// `z.coerce.number()` for an optional key: absent → `None`, else `Number(value)`
/// (NaN/±Infinity rejected → "Expected number, received nan").
fn opt_coerce_number(obj: &Map<String, Value>, key: &str, issues: &mut Issues) -> Option<f64> {
    match obj.get(key) {
        None => None,
        Some(v) => match coerce_number(v) {
            Some(n) => n.as_f64(),
            None => {
                issues.push((key.into(), "Expected number, received nan".into()));
                None
            }
        },
    }
}

/// `z.coerce.number()` for a required key (absent → `Number(undefined)` is NaN →
/// "Expected number, received nan", like zod's coerced invalid_type).
fn req_coerce_number(obj: &Map<String, Value>, key: &str, issues: &mut Issues) -> f64 {
    match obj.get(key) {
        None => {
            issues.push((key.into(), "Expected number, received nan".into()));
            f64::NAN
        }
        Some(v) => match coerce_number(v) {
            Some(n) => n.as_f64().unwrap_or(f64::NAN),
            None => {
                issues.push((key.into(), "Expected number, received nan".into()));
                f64::NAN
            }
        },
    }
}

/// `z.string().optional()`: absent/string ok, anything else a type issue.
fn opt_string(obj: &Map<String, Value>, key: &str, issues: &mut Issues) -> Option<String> {
    match obj.get(key) {
        None => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(other)),
            ));
            None
        }
    }
}

/// `z.string().min(1)` (required): absent → "Required", wrong type → type issue,
/// empty → min-length issue.
fn req_string_min1(obj: &Map<String, Value>, key: &str, issues: &mut Issues) -> String {
    match obj.get(key) {
        None => {
            issues.push((key.into(), "Required".into()));
            String::new()
        }
        Some(Value::String(s)) if s.is_empty() => {
            issues.push((
                key.into(),
                "String must contain at least 1 character(s)".into(),
            ));
            String::new()
        }
        Some(Value::String(s)) => s.clone(),
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(other)),
            ));
            String::new()
        }
    }
}

/// `z.boolean().optional()`: absent/boolean ok, anything else a type issue.
fn opt_boolean(obj: &Map<String, Value>, key: &str, issues: &mut Issues) -> Option<bool> {
    match obj.get(key) {
        None => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected boolean, received {}", type_name(other)),
            ));
            None
        }
    }
}

/// `z.string().trim().min(1).max(max)` (required). `.trim()` is chained first, so
/// the length checks run on the trimmed value and the output is trimmed. Absent →
/// "Required"; wrong type → `Expected string, received X`; empty-after-trim →
/// min-length issue; longer than `max` UTF-16 code units → max-length issue (zod
/// measures `String.prototype.length`, i.e. UTF-16 units).
fn req_string_trim_min_max(
    obj: &Map<String, Value>,
    key: &str,
    max: usize,
    issues: &mut Issues,
) -> String {
    match obj.get(key) {
        None => {
            issues.push((key.into(), "Required".into()));
            String::new()
        }
        Some(Value::String(s)) => {
            let trimmed = s.trim().to_string();
            if trimmed.is_empty() {
                issues.push((
                    key.into(),
                    "String must contain at least 1 character(s)".into(),
                ));
            } else if trimmed.encode_utf16().count() > max {
                issues.push((
                    key.into(),
                    format!("String must contain at most {max} character(s)"),
                ));
            }
            trimmed
        }
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(other)),
            ));
            String::new()
        }
    }
}

/// One `z.coerce.number().int().positive()` field. A missing key, or a value that
/// coerces to NaN, aborts with the `invalid_type` message; otherwise the `.int()`
/// and `.positive()` checks run in chain order and every failing one accumulates
/// an issue (as zod does with `status.dirty()`).
fn req_coerced_int_positive(obj: &Map<String, Value>, key: &str, issues: &mut Issues) -> i64 {
    let n = match obj.get(key).and_then(coerce_number) {
        Some(n) => n,
        None => {
            issues.push((key.into(), "Expected number, received nan".into()));
            return 0;
        }
    };
    let f = n.as_f64().unwrap_or(f64::NAN);
    let mut ok = true;
    if f.fract() != 0.0 {
        issues.push((key.into(), "Expected integer, received float".into()));
        ok = false;
    }
    if !(f > 0.0) {
        issues.push((key.into(), "Number must be greater than 0".into()));
        ok = false;
    }
    if ok {
        f as i64
    } else {
        0
    }
}

/// One `z.coerce.number().min(min)` field. A missing key or a value that coerces
/// to NaN aborts with the `invalid_type` message (`Expected number, received
/// nan`); otherwise a value below `min` accumulates the inclusive `too_small`
/// message. Returns the coerced number (used only when no issue was recorded).
fn req_coerced_number_min(
    obj: &Map<String, Value>,
    key: &str,
    min: f64,
    issues: &mut Issues,
) -> f64 {
    let n = match obj.get(key).and_then(coerce_number) {
        Some(n) => n,
        None => {
            issues.push((key.into(), "Expected number, received nan".into()));
            return 0.0;
        }
    };
    let f = n.as_f64().unwrap_or(f64::NAN);
    if !(f >= min) {
        issues.push((
            key.into(),
            format!(
                "Number must be greater than or equal to {}",
                js_number_to_string(min)
            ),
        ));
    }
    f
}

/// Node `path.win32.parse(p).name`: the basename with its final extension
/// removed. The extension is the last `.` that is preceded by a non-dot character
/// within the basename, so a leading-dot name (`.bashrc`) and all-dot names
/// (`..`) keep their whole basename. Operates on UTF-16 code units like V8.
pub(crate) fn win32_parse_name(p: &str) -> String {
    let base: Vec<u16> = win32_basename(p).encode_utf16().collect();
    let len = base.len() as isize;
    if len == 0 {
        return String::new();
    }
    let dot = b'.' as u16;
    let mut start_dot: isize = -1;
    // 0 = no char yet after the dot, 1 = only dots after it, -1 = a non-dot seen.
    let mut pre_dot_state: i32 = 0;
    let mut i = len - 1;
    while i >= 0 {
        let code = base[i as usize];
        if code == dot {
            if start_dot == -1 {
                start_dot = i;
            } else if pre_dot_state != 1 {
                pre_dot_state = 1;
            }
        } else if start_dot != -1 {
            pre_dot_state = -1;
        }
        i -= 1;
    }
    let name_end = if start_dot == -1
        || pre_dot_state == 0
        || (pre_dot_state == 1 && start_dot == len - 1 && start_dot == 1)
    {
        len as usize
    } else {
        start_dot as usize
    };
    String::from_utf16_lossy(&base[..name_end])
}

// ---------------------------------------------------------------------------
// POST /api/Task/createThumbForVideo (VideoPreviewTaskRequestSchema)
// ---------------------------------------------------------------------------

struct VideoPreviewReq {
    id: Option<f64>,
    path: Option<String>,
    input: Option<String>,
    output: Option<String>,
    cols: Option<f64>,
    rows: Option<f64>,
    seek_ratio: Option<f64>,
}

/// `VideoPreviewTaskRequestSchema` (all keys optional, `.passthrough()`). The
/// controller uses only `id`, `path`, and `seekRatio`, but every declared key is
/// validated in schema order so bad inputs reject exactly as Node's does.
fn validate_video_preview(body: Value) -> Result<VideoPreviewReq, Issues> {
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

    // id, path, input, output, inputPath, outputPath, width, cols, rows,
    // timestamp, seekRatio, overwrite — in definition order.
    let id = opt_coerce_number(&obj, "id", &mut issues);
    let path = opt_string(&obj, "path", &mut issues);
    let input = opt_string(&obj, "input", &mut issues);
    let output = opt_string(&obj, "output", &mut issues);
    let _input_path = opt_string(&obj, "inputPath", &mut issues);
    let _output_path = opt_string(&obj, "outputPath", &mut issues);
    let _width = opt_coerce_number(&obj, "width", &mut issues);
    let cols = opt_coerce_number(&obj, "cols", &mut issues);
    let rows = opt_coerce_number(&obj, "rows", &mut issues);
    let _timestamp = opt_coerce_number(&obj, "timestamp", &mut issues);

    // seekRatio: z.coerce.number().min(0).max(1).optional()
    let seek_ratio = match obj.get("seekRatio") {
        None => None,
        Some(v) => match coerce_number(v) {
            None => {
                issues.push(("seekRatio".into(), "Expected number, received nan".into()));
                None
            }
            Some(n) => {
                let f = n.as_f64().unwrap_or(f64::NAN);
                if f < 0.0 {
                    issues.push((
                        "seekRatio".into(),
                        "Number must be greater than or equal to 0".into(),
                    ));
                } else if f > 1.0 {
                    issues.push((
                        "seekRatio".into(),
                        "Number must be less than or equal to 1".into(),
                    ));
                }
                Some(f)
            }
        },
    };

    let _overwrite = opt_boolean(&obj, "overwrite", &mut issues);

    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(VideoPreviewReq {
        id,
        path,
        input,
        output,
        cols,
        rows,
        seek_ratio,
    })
}

pub async fn create_thumb_for_video(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a video thumbnail");
    }
    let req = match validate_video_preview(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let folder = library_folder(&q.path);

    // `seekRatio = req.body.seekRatio != null ? Number(req.body.seekRatio) : 0.5`.
    let seek_ratio = req.seek_ratio.unwrap_or(0.5);

    // `resolveActiveDbFilePath(req.body.path, dbPath)`.
    let input = match req
        .path
        .as_deref()
        .and_then(|p| file_resolver::resolve_active_db_file_path(p, Some(&folder)))
    {
        Some(p) => p,
        None => return http::send_bad_request("The video does not exist."),
    };

    // createThumbMiddle: output at `<lib>/media/videos/thumbs/<id>.jpg`.
    let id_str = match req.id {
        Some(n) => js_number_to_string(n),
        None => "undefined".to_string(),
    };
    let output = win32_join(&[&folder, "media/videos/thumbs", &format!("{id_str}.jpg")]);

    // `normalizedSeekRatio = Number.isFinite(seekRatio) ? clamp(seekRatio,0,1) : 0.5`.
    let normalized_seek_ratio = if seek_ratio.is_finite() {
        seek_ratio.clamp(0.0, 1.0)
    } else {
        0.5
    };

    // VIDEO_THUMB_HEIGHT = 320, VIDEO_THUMB_JPEG_QUALITY = 4.
    match ffmpeg::extract_video_thumbnail(&input, &output, 320.0, normalized_seek_ratio, Some(4.0)) {
        Ok(_) => http::send_text_html("success"),
        Err(e) => http::send_bad_request(client_error(e, "Failed to create video thumbnail")),
    }
}

// ---------------------------------------------------------------------------
// POST /api/Task/createGrid, POST /api/Task/createTimeline
// (VideoPreviewTaskRequestSchema)
// ---------------------------------------------------------------------------

/// `createGrid`: compose a contact-sheet sprite at
/// `<lib>/media/videos/grids/<output>` from `req.body.input` (a raw,
/// already-resolved path — Node checks `existsSync(req.body.input)` directly),
/// using `req.body.cols`/`rows`.
///
/// After the response Node fires `ensureVisualHash(force)` (true on a new
/// grid, false on "Grid already exists") — ported as a detached thread with
/// its own connection, errors swallowed; `ensureClipEmbedding` (CLIP onnx
/// upsert, unconditional) likewise.
pub async fn create_grid(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a video grid");
    }
    let req = match validate_video_preview(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    create_grid_inner(&req, &q.path)
}

/// Shared body of `createGrid` (also the tail of `createTimeline` after it sets
/// `input`/`output`/`cols`/`rows`).
fn create_grid_inner(req: &VideoPreviewReq, sqlite_path: &str) -> Response {
    // `dbPath ?? ''` = the library folder.
    let folder = library_folder(sqlite_path);

    // `gridsPath = path.join(dbPath ?? '', 'media', 'videos', 'grids')`.
    let grids_path = win32_join(&[&folder, "media/videos/grids"]);

    // `if (!fs.existsSync(req.body.input))` — the RAW body value (not resolved).
    let input = req.input.as_deref().unwrap_or("");
    if !Path::new(input).exists() {
        return http::send_bad_request("The video does not exist.");
    }

    // `gridPath = path.join(gridsPath, req.body.output)`.
    let output = req.output.as_deref().unwrap_or("undefined");
    let grid_path = win32_join(&[&grids_path, output]);

    // `opts.cols` / `opts.rows` (coerced numbers; the realistic call is 3×3).
    let cols = req.cols.map(|c| c as i64).unwrap_or(0);
    let rows = req.rows.map(|r| r as i64).unwrap_or(0);

    // `if (!fs.existsSync(gridPath)) { try generateVideoGrid … } else …`.
    let media_id = resolve_media_id_from_grid_request(req);
    if !Path::new(&grid_path).exists() {
        match ffmpeg::generate_video_grid(input, output, cols, rows, &folder) {
            // `if (result) sendOk(res, result)` — result = `{ output }`, then
            // `void ensureVisualHash(true)`.
            Ok(Some(out)) => {
                spawn_ensure_visual_hash(sqlite_path, &folder, media_id, true);
                spawn_ensure_clip_embedding(sqlite_path, &folder, media_id);
                http::send_ok(&serde_json::json!({ "output": out }))
            }
            // `else sendBadRequest(res, 'Unable to probe video duration')`.
            Ok(None) => http::send_bad_request("Unable to probe video duration"),
            // `catch (err) sendAsClientError(res, err, 'Failed to create video grid')`.
            Err(err) => http::send_bad_request(client_error(err, "Failed to create video grid")),
        }
    } else {
        spawn_ensure_visual_hash(sqlite_path, &folder, media_id, false);
        spawn_ensure_clip_embedding(sqlite_path, &folder, media_id);
        http::send_bad_request("Grid already exists")
    }
}

/// `resolveMediaIdFromGridRequest(body)`: `body.id` when finite and `> 0`,
/// else the `/^(\d+)\.jpe?g$/i` stem of `basename(body.output)`. Only
/// integral ids can name an existing `<id>.jpg` grid, so others resolve to None.
fn resolve_media_id_from_grid_request(req: &VideoPreviewReq) -> Option<i64> {
    if let Some(n) = req.id {
        if n.is_finite() && n > 0.0 {
            return (n.fract() == 0.0 && n <= i64::MAX as f64).then_some(n as i64);
        }
    }
    let output = req.output.as_deref().unwrap_or("");
    let base = output.rsplit(['/', '\\']).next().unwrap_or("");
    let lower = base.to_ascii_lowercase();
    let stem = lower
        .strip_suffix(".jpg")
        .or_else(|| lower.strip_suffix(".jpeg"))?;
    if stem.is_empty() || !stem.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v: f64 = stem.parse().ok()?;
    (v > 0.0 && v <= i64::MAX as f64).then_some(v as i64)
}

/// Fire-and-forget `ensureVisualHash(force)` on a fresh connection.
fn spawn_ensure_visual_hash(sqlite_path: &str, folder: &str, media_id: Option<i64>, force: bool) {
    let Some(id) = media_id else { return };
    let (sqlite_path, folder) = (sqlite_path.to_string(), folder.to_string());
    std::thread::spawn(move || {
        if let Ok(conn) = crate::db::open_rw(&sqlite_path) {
            crate::services::visual_hash_backfill::ensure_visual_hash(&conn, &folder, id, force);
        }
    });
}

/// Fire-and-forget `ensureClipEmbedding()` = `upsertClipEmbeddingForMedia`.
fn spawn_ensure_clip_embedding(sqlite_path: &str, folder: &str, media_id: Option<i64>) {
    let Some(id) = media_id else { return };
    crate::services::clip_embeddings::spawn_upsert_clip_embedding(
        sqlite_path.to_string(),
        folder.to_string(),
        id,
    );
}

/// `createTimeline`: resolve `req.body.path` to an existing file, then delegate
/// to `createGrid` with `input = resolvedVideoPath`, `output = "<id>.jpg"`, and
/// the default sprite params (`buildVideoGridTaskParams` → width 480, 3×3).
pub async fn create_timeline(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a video timeline");
    }
    let req = match validate_video_preview(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };

    // `resolvedVideoPath = await resolveExistingPath(req.body.path)`.
    let resolved = match req
        .path
        .as_deref()
        .and_then(oshash_backfill::resolve_existing_path)
    {
        Some(p) => p,
        None => return http::send_bad_request("The video does not exist."),
    };

    // `req.body = { ...req.body, ...buildVideoGridTaskParams(resolvedVideoPath,
    // `${req.body.id}.jpg`) }` → input, output, cols:3, rows:3.
    let id_str = match req.id {
        Some(n) => js_number_to_string(n),
        None => "undefined".to_string(),
    };
    let merged = VideoPreviewReq {
        id: req.id,
        path: req.path.clone(),
        input: Some(resolved),
        output: Some(format!("{id_str}.jpg")),
        cols: Some(3.0),
        rows: Some(3.0),
        seek_ratio: req.seek_ratio,
    };
    create_grid_inner(&merged, &q.path)
}

// ---------------------------------------------------------------------------
// POST /api/Task/createThumb (CreateThumbRequestSchema)
// ---------------------------------------------------------------------------

struct CreateThumbReq {
    timestamp: Value,
    input_path: String,
    output_path: String,
    width: f64,
    overwrite: Option<bool>,
}

/// `CreateThumbRequestSchema` = `{ timestamp: union([coerce.number().finite(),
/// string.min(1)]), inputPath: string.min(1), outputPath: string.min(1), width:
/// coerce.number(), overwrite: boolean.optional() }.passthrough()`.
fn validate_create_thumb(body: Value) -> Result<CreateThumbReq, Issues> {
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

    // timestamp: z.union([z.coerce.number().finite(), z.string().min(1)]).
    let timestamp = match obj.get("timestamp") {
        Some(v) => {
            if let Some(n) = coerce_number(v) {
                // Branch 1 (coerce.number().finite()) succeeds — transform to number.
                Value::Number(n)
            } else if let Value::String(s) = v {
                if !s.is_empty() {
                    Value::String(s.clone())
                } else {
                    issues.push(("timestamp".into(), "Invalid input".into()));
                    Value::Null
                }
            } else {
                issues.push(("timestamp".into(), "Invalid input".into()));
                Value::Null
            }
        }
        None => {
            issues.push(("timestamp".into(), "Invalid input".into()));
            Value::Null
        }
    };

    let input_path = req_string_min1(&obj, "inputPath", &mut issues);
    let output_path = req_string_min1(&obj, "outputPath", &mut issues);
    let width = req_coerce_number(&obj, "width", &mut issues);
    let overwrite = opt_boolean(&obj, "overwrite", &mut issues);

    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(CreateThumbReq {
        timestamp,
        input_path,
        output_path,
        width,
        overwrite,
    })
}

pub async fn create_thumb(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a thumbnail");
    }
    let req = match validate_create_thumb(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let folder = library_folder(&q.path);

    // The whole body is one `try`; each guard returns on first failure, and a
    // thrown ffmpeg error lands in the shared `catch` → sendAsClientError(400).
    let input = match file_resolver::resolve_active_db_file_path(&req.input_path, Some(&folder)) {
        Some(p) => p,
        None => return http::send_bad_request("The video does not exist."),
    };

    // `outputPath = path.normalize(String(req.body.outputPath || ''))`.
    let output_path = win32_normalize(&req.output_path);
    if output_path.is_empty() {
        return http::send_bad_request("No output path provided.");
    }

    // `overwrite = req.body.overwrite !== false`.
    let overwrite = req.overwrite != Some(false);
    if !overwrite {
        if let Some(existing) = oshash_backfill::resolve_existing_path(&output_path) {
            if is_usable_video_thumb_file(&existing) {
                return http::send_bad_request("The image already exists.");
            }
        }
    }

    // createThumbCustom(timestamp, input, output, width) — width is the scale
    // HEIGHT; no jpegQuality (4-arg call) → no `-q:v`.
    match create_thumb_custom(&req.timestamp, &input, &output_path, req.width, None) {
        Ok(_) => http::send_text_html(output_path),
        Err(e) => http::send_bad_request(client_error(e, "Failed to create thumbnail")),
    }
}

// ---------------------------------------------------------------------------
// POST /api/Task/createMarkThumbForMark (CreateMarkThumbRequestSchema)
// ---------------------------------------------------------------------------

struct CreateMarkThumbReq {
    mark_id: f64,
    media_id: Option<f64>,
    overwrite: Option<bool>,
}

/// `CreateMarkThumbRequestSchema` = `{ markId: coerce.number(), inputPath:
/// string.optional(), outputPath: string.optional(), mediaId:
/// coerce.number().optional(), overwrite: boolean.optional() }.passthrough()`.
fn validate_create_mark_thumb(body: Value) -> Result<CreateMarkThumbReq, Issues> {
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

    let mark_id = req_coerce_number(&obj, "markId", &mut issues);
    let _input_path = opt_string(&obj, "inputPath", &mut issues);
    let _output_path = opt_string(&obj, "outputPath", &mut issues);
    let media_id = opt_coerce_number(&obj, "mediaId", &mut issues);
    let overwrite = opt_boolean(&obj, "overwrite", &mut issues);

    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(CreateMarkThumbReq {
        mark_id,
        media_id,
        overwrite,
    })
}

pub async fn create_mark_thumb_for_mark(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a mark thumbnail");
    }
    let req = match validate_create_mark_thumb(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let folder = library_folder(&q.path);

    // `markId = Number(req.body.markId); mediaId = Number(req.body.mediaId)`
    // (mediaId absent → NaN). `if (!markId || !mediaId) …`.
    let mark_id = req.mark_id;
    let media_id = req.media_id.unwrap_or(f64::NAN);
    if !truthy_number(mark_id) || !truthy_number(media_id) {
        return http::send_bad_request("markId and mediaId are required");
    }

    // Reads only (mark + media rows), then writes a JPEG — open read-only.
    let conn = match db::open_readonly(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    // marksRepo.findByIdAndMediaId(markId, mediaId).
    let mark = match marks::find_by_id_and_media_id(&conn, mark_id, media_id) {
        Ok(Some(m)) => m,
        Ok(None) => return http::send_not_found("Mark not found"),
        Err(e) => return http::send_server_error(e.to_string()),
    };

    // mediaRepo.findById(mediaId); `if (!media?.path) sendNotFound('Media not found')`.
    let media = match integral_i64(media_id) {
        Some(iid) => match media_repo::find_by_id(&conn, iid) {
            Ok(m) => m,
            Err(e) => return http::send_server_error(e.to_string()),
        },
        None => None,
    };
    let media = match media {
        Some(m) => m,
        None => return http::send_not_found("Media not found"),
    };
    let media_path = match field(&media, "path") {
        Some(v) if js_boolean(v) => js_string_non_null(v),
        _ => return http::send_not_found("Media not found"),
    };

    // resolveActiveDbFilePath(media.path, dbPath).
    let input = match file_resolver::resolve_active_db_file_path(&media_path, Some(&folder)) {
        Some(p) => p,
        None => return http::send_bad_request("The video does not exist."),
    };

    // marksDir = path.join(dbPath ?? '', 'media/videos/marks'); mkdir -p.
    let marks_dir = win32_join(&[&folder, "media/videos/marks"]);
    if !Path::new(&marks_dir).exists() {
        if let Err(e) = std::fs::create_dir_all(&marks_dir) {
            // A mkdir failure throws before ffmpeg → shared catch (400).
            return http::send_bad_request(client_error(
                e.to_string(),
                "Failed to create mark thumbnail",
            ));
        }
    }

    // outputPath = path.join(marksDir, `${markId}.jpg`).
    let output_path = win32_join(&[&marks_dir, &format!("{}.jpg", js_number_to_string(mark_id))]);

    // `if (!req.body.overwrite && existsSync(outputPath)) …`.
    if req.overwrite != Some(true) && Path::new(&output_path).exists() {
        return http::send_bad_request("The image already exists.");
    }

    // createThumbCustom(formatMarkTimestamp(Number(mark.time)), input, output,
    // VIDEO_MARK_HEIGHT=180, VIDEO_MARK_JPEG_QUALITY=4).
    let mark_time = js_to_number(field(&mark, "time").unwrap_or(&Value::Null));
    let timestamp = match format_mark_timestamp(mark_time) {
        Ok(ts) => Value::String(ts),
        Err(e) => return http::send_bad_request(client_error(e, "Failed to create mark thumbnail")),
    };

    match create_thumb_custom(&timestamp, &input, &output_path, 180.0, Some(4.0)) {
        Ok(_) => http::send_text_html("success"),
        Err(e) => http::send_bad_request(client_error(e, "Failed to create mark thumbnail")),
    }
}

// ---------------------------------------------------------------------------
// POST /api/Task/createTestVideoSegment (TestVideoSegmentRequestSchema)
// ---------------------------------------------------------------------------

struct TestVideoSegmentReq {
    id: i64,
    path: String,
    destination: String,
}

/// `TestVideoSegmentRequestSchema` = `{ id: z.coerce.number().int().positive(),
/// path: z.string().trim().min(1).max(4096), destination: z.string().trim()
/// .min(1).max(4096) }`. Keys validate in schema order (id, path, destination),
/// each accumulating its issues; extra keys are stripped (plain `z.object`).
fn validate_test_video_segment(body: Value) -> Result<TestVideoSegmentReq, Issues> {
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

    let id = req_coerced_int_positive(&obj, "id", &mut issues);
    let path = req_string_trim_min_max(&obj, "path", 4096, &mut issues);
    let destination = req_string_trim_min_max(&obj, "destination", 4096, &mut issues);

    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(TestVideoSegmentReq {
        id,
        path,
        destination,
    })
}

/// `createTestVideoSegment`: cut a centered ≤5s probe clip from a media file into
/// `destination`. No `confirm=1` gate (the Node route has only `validateBody`).
/// The whole body is one `try`; each guard returns on first failure and any
/// thrown error (ffprobe/mkdir/ffmpeg) lands in the shared `catch` →
/// `sendBadRequest(error.message)`.
pub async fn create_test_video_segment(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let req = match validate_test_video_segment(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };

    // mediaRepo.findById(body.id); `if (!media) …`. Pure read → open read-only.
    let conn = match db::open_readonly(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let media = match media_repo::find_by_id(&conn, req.id) {
        Ok(m) => m,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let media = match media {
        Some(m) => m,
        None => return http::send_bad_request(format!("Media {} not found", req.id)),
    };

    // `if (String(media.path) !== body.path) …`.
    let media_path = match media.get("path") {
        None => "undefined".to_string(),
        Some(Value::Null) => "null".to_string(),
        Some(v) => js_string_non_null(v),
    };
    if media_path != req.path {
        return http::send_bad_request(format!("Media path mismatch for {}", req.id));
    }

    // `if (!fs.existsSync(body.path)) …`.
    if !Path::new(&req.path).exists() {
        return http::send_bad_request("Source file not found");
    }

    // `fs.mkdirSync(body.destination, {recursive: true})` — a failure throws into
    // the shared catch (400 with the error message).
    if let Err(e) = std::fs::create_dir_all(&req.destination) {
        return http::send_bad_request(e.to_string());
    }

    // `parsed = path.parse(body.path); output = join(dest, `${parsed.name}_TEST_5S.mp4`)`
    // with a `_${++index}` suffix loop while the candidate already exists.
    let name = win32_parse_name(&req.path);
    let mut output = win32_join(&[&req.destination, &format!("{name}_TEST_5S.mp4")]);
    let mut index: i64 = 1;
    while Path::new(&output).exists() {
        index += 1;
        output = win32_join(&[&req.destination, &format!("{name}_TEST_5S_{index}.mp4")]);
    }

    // `probe = await ffprobe(body.path); duration = resolveFfprobeDuration(...)`.
    let duration = match ffprobe::resolve_media_duration(&req.path) {
        Ok(d) => d,
        Err(e) => return http::send_bad_request(e),
    };
    // `if (!duration || duration <= 0) …` → triggers for NaN, 0 and negatives.
    if duration.is_nan() || duration <= 0.0 {
        return http::send_bad_request("Source has no usable duration");
    }

    // `durationSeconds = Math.min(5, duration); startSeconds = Math.max(0,
    // (duration - durationSeconds) / 2)`.
    let duration_seconds = duration.min(5.0);
    let start_seconds = ((duration - duration_seconds) / 2.0).max(0.0);

    // `cutVideoSegment({ input, outputPath, startSeconds, durationSeconds })`.
    if let Err(e) = ffmpeg::cut_video_segment(&req.path, &output, start_seconds, duration_seconds) {
        return http::send_bad_request(e);
    }

    // `sendOk(res, {data: {outputPath, durationSeconds}})`. `durationSeconds` is a
    // finite positive number here; format it with V8's shortest repr (ryu-js) so
    // an integral value is `5`, not serde's `5.0`.
    let out_json = serde_json::to_string(&Value::String(output)).unwrap_or_else(|_| "\"\"".into());
    let dur_json = ryu_js::Buffer::new().format_finite(duration_seconds).to_string();
    http::send_ok_raw(format!(
        "{{\"data\":{{\"outputPath\":{out_json},\"durationSeconds\":{dur_json}}}}}"
    ))
}

// ---------------------------------------------------------------------------
// Video trim async-job family (videoTrimService.ts + Task.controller.ts)
// ---------------------------------------------------------------------------

/// `{data: <value>}` envelope for `sendOk(res, {data: …})`.
fn send_ok_data(value: Value) -> Response {
    let mut m = Map::new();
    m.insert("data".into(), value);
    http::send_ok(&Value::Object(m))
}

struct TrimVideoReq {
    id: i64,
    path: String,
    start_seconds: f64,
    end_seconds: f64,
}

/// `TrimVideoRequestSchema` = `{ id: z.coerce.number().int().positive(), path:
/// z.string().trim().min(1).max(4096), startSeconds: z.coerce.number().min(0),
/// endSeconds: z.coerce.number().min(0) }`. Keys validate in schema order.
fn validate_trim_video(body: Value) -> Result<TrimVideoReq, Issues> {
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

    let id = req_coerced_int_positive(&obj, "id", &mut issues);
    let path = req_string_trim_min_max(&obj, "path", 4096, &mut issues);
    let start_seconds = req_coerced_number_min(&obj, "startSeconds", 0.0, &mut issues);
    let end_seconds = req_coerced_number_min(&obj, "endSeconds", 0.0, &mut issues);

    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(TrimVideoReq {
        id,
        path,
        start_seconds,
        end_seconds,
    })
}

struct TrimDeleteOriginalReq {
    id: i64,
    original_path: String,
    trimmed_path: String,
}

/// `TrimVideoDeleteOriginalRequestSchema` = `{ id: z.coerce.number().int()
/// .positive(), originalPath: z.string().trim().min(1).max(4096), trimmedPath:
/// z.string().trim().min(1).max(4096) }`. Keys validate in schema order.
fn validate_trim_delete_original(body: Value) -> Result<TrimDeleteOriginalReq, Issues> {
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

    let id = req_coerced_int_positive(&obj, "id", &mut issues);
    let original_path = req_string_trim_min_max(&obj, "originalPath", 4096, &mut issues);
    let trimmed_path = req_string_trim_min_max(&obj, "trimmedPath", 4096, &mut issues);

    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(TrimDeleteOriginalReq {
        id,
        original_path,
        trimmed_path,
    })
}

/// `POST /api/Task/trimVideo` (`trimVideo`): validate the body, then
/// `sendOk(res, {data: startVideoTrim(db, body)})`. The media/path checks and the
/// ZIP guard live in `start_video_trim` and surface as `sendBadRequest`.
pub async fn trim_video(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let req = match validate_trim_video(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };

    // `startVideoTrim` reads the media row synchronously; the background task
    // touches no DB, so a read-only connection is enough here.
    let conn = match db::open_readonly(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match crate::services::video_trim::start_video_trim(
        &conn,
        req.id,
        &req.path,
        req.start_seconds,
        req.end_seconds,
    ) {
        Ok(job) => send_ok_data(job),
        Err(e) => http::send_bad_request(client_error(e, "Failed to trim video")),
    }
}

/// `GET /api/Task/trim/{jobId}` (`trimStatus`): `getVideoTrimJob(jobId)` → either
/// `sendOk(res, {data: job})` or `sendNotFound(res, 'Trim job not found')`. No DB.
pub async fn trim_status(AxPath(job_id): AxPath<String>) -> Response {
    match crate::services::video_trim::get_video_trim_job(&job_id) {
        Some(job) => send_ok_data(job),
        None => http::send_not_found("Trim job not found"),
    }
}

/// `POST /api/Task/trim/{jobId}/cancel` (`cancelTrim`): `sendOk(res, {data:
/// {cancelled: cancelVideoTrim(jobId)}})`. No DB.
pub async fn cancel_trim(AxPath(job_id): AxPath<String>) -> Response {
    let cancelled = crate::services::video_trim::cancel_video_trim(&job_id);
    let mut m = Map::new();
    m.insert("cancelled".into(), Value::from(cancelled));
    send_ok_data(Value::Object(m))
}

/// `POST /api/Task/trimDeleteOriginal` (`trimDeleteOriginal`): validate the body,
/// then `sendOk(res, {data: await deleteTrimOriginal(db, body)})`. Writes the
/// media row, so it opens a read-write connection.
pub async fn trim_delete_original(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let req = match validate_trim_delete_original(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match crate::services::video_trim::delete_trim_original(
        &conn,
        req.id,
        &req.original_path,
        &req.trimmed_path,
    ) {
        Ok(result) => send_ok_data(result),
        Err(e) => http::send_bad_request(client_error(e, "Failed to delete original")),
    }
}

// ---------------------------------------------------------------------------
// Video conversion async-job family (videoConversionService.ts +
// Task.controller.ts: convertVideos / conversionStatus / cancelConversion /
// cancelAllConversions)
// ---------------------------------------------------------------------------

use crate::services::video_conversion;

/// `z.coerce.number().int().positive()` at an explicit error `path`, reading an
/// already-extracted `value` (`None` = key absent). Mirrors
/// [`req_coerced_int_positive`] but lets the caller supply the nested issue path
/// (e.g. `items.0.id`).
fn conv_int_positive(value: Option<&Value>, path: &str, issues: &mut Issues) -> i64 {
    let n = match value.and_then(coerce_number) {
        Some(n) => n,
        None => {
            issues.push((path.into(), "Expected number, received nan".into()));
            return 0;
        }
    };
    let f = n.as_f64().unwrap_or(f64::NAN);
    let mut ok = true;
    if f.fract() != 0.0 {
        issues.push((path.into(), "Expected integer, received float".into()));
        ok = false;
    }
    if !(f > 0.0) {
        issues.push((path.into(), "Number must be greater than 0".into()));
        ok = false;
    }
    if ok {
        f as i64
    } else {
        0
    }
}

/// `z.string().trim().min(1).max(max)` at an explicit error `path`, reading an
/// already-extracted `value`. Mirrors [`req_string_trim_min_max`] for nested paths.
fn conv_string_trim_min_max(
    value: Option<&Value>,
    path: &str,
    max: usize,
    issues: &mut Issues,
) -> String {
    match value {
        None => {
            issues.push((path.into(), "Required".into()));
            String::new()
        }
        Some(Value::String(s)) => {
            let trimmed = s.trim().to_string();
            if trimmed.is_empty() {
                issues.push((
                    path.into(),
                    "String must contain at least 1 character(s)".into(),
                ));
            } else if trimmed.encode_utf16().count() > max {
                issues.push((
                    path.into(),
                    format!("String must contain at most {max} character(s)"),
                ));
            }
            trimmed
        }
        Some(other) => {
            issues.push((
                path.into(),
                format!("Expected string, received {}", type_name(other)),
            ));
            String::new()
        }
    }
}

/// A required `z.enum(variants)` at an explicit error `path`. Absent → "Required";
/// non-string → `Expected 'a' | 'b', received <type>`; unknown string →
/// `Invalid enum value. Expected 'a' | 'b', received 'x'`.
fn conv_required_enum(
    value: Option<&Value>,
    path: &str,
    variants: &[&str],
    issues: &mut Issues,
) -> String {
    let expected = || {
        variants
            .iter()
            .map(|v| format!("'{v}'"))
            .collect::<Vec<_>>()
            .join(" | ")
    };
    match value {
        None => {
            issues.push((path.into(), "Required".into()));
            String::new()
        }
        Some(Value::String(s)) => {
            if variants.iter().any(|v| v == s) {
                s.clone()
            } else {
                issues.push((
                    path.into(),
                    format!("Invalid enum value. Expected {}, received '{s}'", expected()),
                ));
                String::new()
            }
        }
        Some(other) => {
            issues.push((
                path.into(),
                format!("Expected {}, received {}", expected(), type_name(other)),
            ));
            String::new()
        }
    }
}

/// `z.boolean().optional()` at an explicit error `path`: absent → `None`, boolean
/// → `Some`, anything else (incl. `null`) a type issue.
fn conv_opt_boolean(value: Option<&Value>, path: &str, issues: &mut Issues) -> Option<bool> {
    match value {
        None => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(other) => {
            issues.push((
                path.into(),
                format!("Expected boolean, received {}", type_name(other)),
            ));
            None
        }
    }
}

/// The `resolution` union `z.union([z.literal('original'),
/// z.coerce.number().int().refine(v => [2160,1080,720,480].includes(v),
/// 'Unsupported conversion resolution')])`. Returns `None` for `'original'`,
/// `Some(height)` for a valid coerced integer resolution.
///
/// zod v3 union reporting (as surfaced by `validateBody`, which maps
/// `error.issues` verbatim): the first branch accepts only the literal
/// `'original'`. The second branch coerces with `Number(value)`. If that yields
/// `NaN` the number branch aborts with `invalid_type`, and since the literal
/// branch also failed zod emits a single `invalid_union` issue, message
/// `"Invalid input"`. But a real (non-NaN) coerced number makes the number
/// branch *dirty* rather than aborted, so zod bubbles THAT branch's own issues
/// up to `options.resolution` instead of `"Invalid input"`: a failed `.int()`
/// adds `"Expected integer, received float"`, then `.refine` still runs (dirty,
/// not aborted) and a value outside the set adds `"Unsupported conversion
/// resolution"` — both, in that order, for e.g. `1080.5`.
fn conv_resolution(value: Option<&Value>, issues: &mut Issues) -> Option<i64> {
    // Branch 1 (literal): value === 'original'.
    if let Some(Value::String(s)) = value {
        if s == "original" {
            return None;
        }
    }
    // Branch 2 (z.coerce.number().int().refine): Number(value). An absent value
    // or NaN coercion aborts the branch -> single invalid_union "Invalid input".
    let coerced = value.map(js_to_number).unwrap_or(f64::NAN);
    if coerced.is_nan() {
        issues.push(("options.resolution".into(), "Invalid input".into()));
        return None;
    }
    let is_int = coerced.is_finite() && coerced.fract() == 0.0;
    let in_list = [2160.0, 1080.0, 720.0, 480.0].contains(&coerced);
    if is_int && in_list {
        return Some(coerced as i64);
    }
    if !is_int {
        issues.push((
            "options.resolution".into(),
            "Expected integer, received float".into(),
        ));
    }
    if !in_list {
        issues.push((
            "options.resolution".into(),
            "Unsupported conversion resolution".into(),
        ));
    }
    None
}

/// `ConvertVideosRequestSchema` = `{ items:
/// z.array(ConversionItemRequestSchema).min(1).max(500), options:
/// ConversionOptionsRequestSchema }`. Validated in schema order: `items` (array
/// min/max issues precede element issues; each element's `id` then `path`), then
/// `options` (`codec`, `resolution`, `quality`, `destination`, `deleteOriginal`).
#[allow(clippy::type_complexity)]
fn validate_convert_videos(
    body: Value,
) -> Result<(Vec<(i64, String)>, video_conversion::ConvOptions), Issues> {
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

    // items: z.array(ConversionItemRequestSchema).min(1).max(500).
    let mut items: Vec<(i64, String)> = Vec::new();
    match obj.get("items") {
        None => issues.push(("items".into(), "Required".into())),
        Some(Value::Array(a)) => {
            if a.is_empty() {
                issues.push((
                    "items".into(),
                    "Array must contain at least 1 element(s)".into(),
                ));
            } else if a.len() > 500 {
                issues.push((
                    "items".into(),
                    "Array must contain at most 500 element(s)".into(),
                ));
            }
            for (i, el) in a.iter().enumerate() {
                match el {
                    Value::Object(em) => {
                        let id = conv_int_positive(em.get("id"), &format!("items.{i}.id"), &mut issues);
                        let path = conv_string_trim_min_max(
                            em.get("path"),
                            &format!("items.{i}.path"),
                            4096,
                            &mut issues,
                        );
                        items.push((id, path));
                    }
                    other => issues.push((
                        format!("items.{i}"),
                        format!("Expected object, received {}", type_name(other)),
                    )),
                }
            }
        }
        Some(other) => issues.push((
            "items".into(),
            format!("Expected array, received {}", type_name(other)),
        )),
    }

    // options: ConversionOptionsRequestSchema (required object).
    let mut codec = String::new();
    let mut resolution: Option<i64> = None;
    let mut quality = String::new();
    let mut destination = String::new();
    let mut delete_original = false;
    match obj.get("options") {
        None => issues.push(("options".into(), "Required".into())),
        Some(Value::Object(om)) => {
            codec = conv_required_enum(
                om.get("codec"),
                "options.codec",
                &["auto", "hevc", "h264"],
                &mut issues,
            );
            resolution = conv_resolution(om.get("resolution"), &mut issues);
            quality = conv_required_enum(
                om.get("quality"),
                "options.quality",
                &["economy", "balanced", "quality"],
                &mut issues,
            );
            destination =
                conv_string_trim_min_max(om.get("destination"), "options.destination", 4096, &mut issues);
            delete_original =
                conv_opt_boolean(om.get("deleteOriginal"), "options.deleteOriginal", &mut issues)
                    .unwrap_or(false);
        }
        Some(other) => issues.push((
            "options".into(),
            format!("Expected object, received {}", type_name(other)),
        )),
    }

    if !issues.is_empty() {
        return Err(issues);
    }
    Ok((
        items,
        video_conversion::ConvOptions {
            codec,
            resolution,
            quality,
            destination,
            delete_original,
        },
    ))
}

/// `POST /api/Task/convertVideos` (`convertVideos`): validate the body, run the
/// per-item `findById` / path-match pre-checks (synchronous, read-only), then
/// `sendOk(res, {data: startVideoConversion(db, items, options)})`. The service's
/// background task opens its own read-write connection (by `?path=`) only to write
/// a media row when `deleteOriginal` succeeds.
pub async fn convert_videos(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let (items, options) = match validate_convert_videos(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };

    let conn = match db::open_readonly(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    for (id, path) in &items {
        let media = match media_repo::find_by_id(&conn, *id) {
            Ok(m) => m,
            Err(e) => return http::send_server_error(e.to_string()),
        };
        match media {
            None => return http::send_bad_request(format!("Media {id} not found")),
            Some(m) => {
                let media_path = match m.get("path") {
                    Some(v) => js_string_non_null(v),
                    None => String::new(),
                };
                if media_path != *path {
                    return http::send_bad_request(format!("Media path mismatch for {id}"));
                }
            }
        }
    }
    drop(conn);

    match video_conversion::start_video_conversion(items, options, q.path.clone()) {
        Ok(job) => send_ok_data(job),
        Err(e) => http::send_bad_request(client_error(e, "Failed to convert videos")),
    }
}

/// `GET /api/Task/conversion/{jobId}` (`conversionStatus`):
/// `getVideoConversionJob(jobId)` → `sendOk(res, {data: job})` or
/// `sendNotFound(res, 'Conversion job not found')`. No DB.
pub async fn conversion_status(AxPath(job_id): AxPath<String>) -> Response {
    match video_conversion::get_video_conversion_job(&job_id) {
        Some(job) => send_ok_data(job),
        None => http::send_not_found("Conversion job not found"),
    }
}

/// `POST /api/Task/conversion/{jobId}/cancel` (`cancelConversion`): `sendOk(res,
/// {data: {cancelled: cancelVideoConversion(jobId)}})`. No DB.
pub async fn cancel_conversion(AxPath(job_id): AxPath<String>) -> Response {
    let cancelled = video_conversion::cancel_video_conversion(&job_id);
    let mut m = Map::new();
    m.insert("cancelled".into(), Value::Bool(cancelled));
    send_ok_data(Value::Object(m))
}

/// `POST /api/Task/conversion/cancel-all` (`cancelAllConversions`): `sendOk(res,
/// {data: {cancelled: cancelAllVideoConversions()}})`. No DB.
pub async fn cancel_all_conversions() -> Response {
    let cancelled = video_conversion::cancel_all_video_conversions();
    let mut m = Map::new();
    m.insert("cancelled".into(), Value::from(cancelled));
    send_ok_data(Value::Object(m))
}

// ---------------------------------------------------------------------------
// createImage
// ---------------------------------------------------------------------------

/// `z.string().min(1)` at `key`: required, non-empty (UTF-16 length). The value
/// is returned even when it fails `min(1)` (unused once an issue is pushed).
fn ci_string_min1(value: Option<&Value>, key: &str, issues: &mut Issues) -> Option<String> {
    match value {
        None => {
            issues.push((key.into(), "Required".into()));
            None
        }
        Some(Value::String(s)) => {
            if s.encode_utf16().count() < 1 {
                issues.push((key.into(), "String must contain at least 1 character(s)".into()));
            }
            Some(s.clone())
        }
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(other)),
            ));
            None
        }
    }
}

/// `z.string().nullable().optional()` at `key`: absent / `null` → `None`; a
/// string → `Some`; any other type → an `Expected string, received X` issue.
fn ci_opt_nullable_string(value: Option<&Value>, key: &str, issues: &mut Issues) -> Option<String> {
    match value {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(other)),
            ));
            None
        }
    }
}

struct CreateImageReq {
    image: String,
    output_path: String,
    url: Option<String>,
    sizes: Option<Value>,
}

/// `CreateImageRequestSchema` = `z.object({ image: z.string().min(1), outputPath:
/// z.string().min(1), url: z.string().nullable().optional(), sizes:
/// z.unknown().optional() }).passthrough()`. Validated in key order image →
/// outputPath → url (sizes accepts anything; passthrough keeps extras).
fn validate_create_image(body: Value) -> Result<CreateImageReq, Issues> {
    let mut issues: Issues = Vec::new();
    let obj = match &body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(other)),
            )]);
        }
    };

    let image = ci_string_min1(obj.get("image"), "image", &mut issues);
    let output_path = ci_string_min1(obj.get("outputPath"), "outputPath", &mut issues);
    let url = ci_opt_nullable_string(obj.get("url"), "url", &mut issues);
    let sizes = obj.get("sizes").cloned();

    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(CreateImageReq {
        image: image.unwrap_or_default(),
        output_path: output_path.unwrap_or_default(),
        url,
        sizes,
    })
}

/// `path.win32.isAbsolute(p)`: a leading separator, or `<letter>:<sep>`.
fn win32_is_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    if b.is_empty() {
        return false;
    }
    let is_sep = |c: u8| c == b'/' || c == b'\\';
    if is_sep(b[0]) {
        return true;
    }
    b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && is_sep(b[2])
}

/// `POST /api/Task/createImage` (`createImage`): save an image from a URL, an
/// absolute path, a bundled public asset, or base64 to `outputPath`, optionally
/// cropping + resizing to `sizes`. Success → `201 { outputPath }`. Any failure is
/// a soft `202 { message }` (`HttpError(202, …)`), matching the Node handler.
pub async fn create_image(Query(_q): Query<PathQuery>, body: Bytes) -> Response {
    let req = match validate_create_image(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };

    let soft_202 = |message: String| -> Response {
        http::send_json(
            axum::http::StatusCode::ACCEPTED,
            &serde_json::json!({ "message": message }),
        )
    };

    // downloadUrl = url || (image is http ? image.trim() : null)
    let download_url: Option<String> = match req.url {
        Some(ref u) if !u.is_empty() => Some(u.clone()),
        _ => {
            let t = req.image.trim();
            if t.to_ascii_lowercase().starts_with("http://")
                || t.to_ascii_lowercase().starts_with("https://")
            {
                Some(t.to_string())
            } else {
                None
            }
        }
    };

    let buf: Vec<u8> = if let Some(u) = download_url {
        match image_create::download_remote_image(&u).await {
            Ok(b) => b,
            Err(e) => return soft_202(e),
        }
    } else if win32_is_absolute(&req.image) && std::path::Path::new(&req.image).exists() {
        match std::fs::read(&req.image) {
            Ok(b) => b,
            Err(e) => return soft_202(e.to_string()),
        }
    } else if let Some(bundled) = image_create::resolve_bundled_public_file(&req.image) {
        match std::fs::read(&bundled) {
            Ok(b) => b,
            Err(e) => return soft_202(e.to_string()),
        }
    } else {
        image_create::decode_base64_forgiving(&req.image)
    };

    match image_create::process_and_save_image(&buf, &req.output_path, req.sizes.as_ref()) {
        Ok(result) => http::send_created(&serde_json::json!({ "outputPath": result })),
        Err(e) => soft_202(e),
    }
}
