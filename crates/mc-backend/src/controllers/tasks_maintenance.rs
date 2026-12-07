//! Port of the BD-pure status GET routes registered by `Task.routes.js` and
//! handled in `api/controllers/tasks/TasksMaintenance.controller.js`:
//!
//!   GET /api/Task/contentHashBackfillStatus  -> { total, pending, hashed }
//!   GET /api/Task/oshashBackfillStatus       -> { total, pending, hashed }
//!   GET /api/Task/fingerprintBackfillStatus  -> { total, pending, hashed, byKind }
//!   GET /api/Task/videoCodecBackfillStatus   -> { total, pending, filled }
//!   GET /api/Task/mediaCreatedBackfillStatus -> { total, pending, filled }
//!
//! Each handler is a thin `sendOk(res, status)` wrapper over a pure COUNT reader
//! in `services::backfill_status`. The DB comes from `?path=` (migration
//! convention). `visualHashBackfillStatus` / `streamVisualHashBackfill` read the
//! grids folder of the library (`services::visual_hash_backfill`);
//! `clipEmbeddingBackfillStatus` / `streamClipEmbeddingBackfill` run the CLIP
//! image model (`services::clip_embeddings`, onnxruntime).
//!
//! On an unexpected DB error the Node handler calls `sendControllerError`, which
//! with a plain (status-less) error returns 500 `{ message: err.message ||
//! fallback }`. A COUNT over a valid DB never throws, so only the specific
//! fallback message is reproduced here.

use axum::body::Bytes;
use axum::extract::Query;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::controllers::media::PathQuery;
use crate::db;
use crate::http;
use crate::services::backfill_status;
use crate::services::mark_clips_export;
use crate::services::missing_media;
use crate::services::oshash_backfill;
use crate::services::visual_hash_backfill;
use crate::services::clip_embeddings;
use crate::services::scan_folder_duplicates;
use crate::services::media_created_backfill;
use crate::services::video_codec_backfill;
use crate::services::video_images_generation;
use crate::services::image_thumbs_generation;
use crate::controllers::tasks_video_preview::library_folder;

/// `?path=` (migration convention) plus `?force=` for the stream endpoints.
/// Node reads `String(req.query.force || '').toLowerCase() === 'true'`.
#[derive(Deserialize)]
pub struct BackfillStreamQuery {
    pub path: String,
    #[serde(default)]
    pub force: Option<String>,
}

impl BackfillStreamQuery {
    fn force(&self) -> bool {
        self.force
            .as_deref()
            .unwrap_or("")
            .eq_ignore_ascii_case("true")
    }
}

/// `POST /api/Task/streamContentHashBackfill` — `kind='contentHash'` selects
/// nothing (`AND 0 = 1`), so the stream is just an initial + complete event.
pub async fn stream_content_hash_backfill(Query(q): Query<BackfillStreamQuery>) -> Response {
    backfill_stream(q, true, "Some error occurred while backfilling content hashes.").await
}

/// Runs the backfill off the async workers (remote cards block on range reads).
async fn backfill_stream(q: BackfillStreamQuery, content_hash: bool, message: &'static str) -> Response {
    let force = q.force();
    let events = tokio::task::spawn_blocking(move || {
        db::open_rw(&q.path).ok().map(|conn| oshash_backfill::run_backfill(&conn, force, content_hash))
    })
    .await
    .ok()
    .flatten();
    match events {
        Some(events) => http::send_ndjson(&events),
        None => http::send_ndjson(&[serde_json::json!({ "type": "error", "message": message })]),
    }
}

/// `POST /api/Task/streamOshashBackfill` — `kind='oshash'`.
pub async fn stream_oshash_backfill(Query(q): Query<BackfillStreamQuery>) -> Response {
    backfill_stream(q, false, "Some error occurred while backfilling oshash values.").await
}

/// `POST /api/Task/streamFingerprintBackfill` — `kind='all'`, identical to
/// oshash now that fingerprinting is oshash-only.
pub async fn stream_fingerprint_backfill(Query(q): Query<BackfillStreamQuery>) -> Response {
    backfill_stream(q, false, "Some error occurred while backfilling fingerprints.").await
}

/// `POST /api/Task/streamVideoCodecBackfill` — re-probe each video's metadata
/// (ffprobe, no decoding) and upsert the codec/metadata columns.
pub async fn stream_video_codec_backfill(Query(q): Query<BackfillStreamQuery>) -> Response {
    match db::open_rw(&q.path) {
        Ok(conn) => http::send_ndjson(&video_codec_backfill::run_backfill(&conn, q.force())),
        Err(_) => http::send_ndjson(&[serde_json::json!({
            "type": "error",
            "message": "Some error occurred while backfilling video codecs.",
        })]),
    }
}

/// `POST /api/Task/streamMediaCreatedBackfill` — resolve each media's "created"
/// date (embedded EXIF for images, container tags for video/audio, else the
/// filesystem birthtime/mtime fallback) and write `media.mediaCreatedAt`.
pub async fn stream_media_created_backfill(Query(q): Query<BackfillStreamQuery>) -> Response {
    match db::open_rw(&q.path) {
        Ok(conn) => http::send_ndjson(&media_created_backfill::run_backfill(&conn, q.force())),
        Err(_) => http::send_ndjson(&[serde_json::json!({
            "type": "error",
            "message": "Some error occurred while backfilling media created dates.",
        })]),
    }
}

/// `GET /api/Task/contentHashBackfillStatus`. Constant zeros (content hashing is
/// retired); still opens the DB so a bad `?path=` behaves like the others.
pub async fn content_hash_backfill_status(Query(q): Query<PathQuery>) -> Response {
    match db::open_rw(&q.path) {
        Ok(_) => http::send_ok(&backfill_status::get_content_hash_backfill_status()),
        Err(_) => {
            http::send_server_error("Some error occurred while checking content hash status.")
        }
    }
}

/// `GET /api/Task/oshashBackfillStatus`.
pub async fn oshash_backfill_status(Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(_) => return http::send_server_error("Some error occurred while checking oshash status."),
    };
    match backfill_status::get_oshash_backfill_status(&conn) {
        Ok(status) => http::send_ok(&status),
        Err(_) => http::send_server_error("Some error occurred while checking oshash status."),
    }
}

/// `GET /api/Task/fingerprintBackfillStatus`.
pub async fn fingerprint_backfill_status(Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(_) => {
            return http::send_server_error("Some error occurred while checking fingerprint status.")
        }
    };
    match backfill_status::get_fingerprint_backfill_status(&conn) {
        Ok(status) => http::send_ok(&status),
        Err(_) => http::send_server_error("Some error occurred while checking fingerprint status."),
    }
}

/// `GET /api/Task/videoCodecBackfillStatus`.
pub async fn video_codec_backfill_status(Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(_) => {
            return http::send_server_error("Some error occurred while checking video codec status.")
        }
    };
    match backfill_status::get_video_codec_backfill_status(&conn) {
        Ok(status) => http::send_ok(&status),
        Err(_) => http::send_server_error("Some error occurred while checking video codec status."),
    }
}

/// `?path=` (migration convention) plus `?full=` for `missingMediaStatus`.
/// Node reads `String(req.query.full || '').toLowerCase() === 'true'`.
#[derive(Deserialize)]
pub struct MissingStatusQuery {
    pub path: String,
    #[serde(default)]
    pub full: Option<String>,
}

/// `GET /api/Task/missingMediaStatus` → `{ total, missing, withHash, withoutHash }`
/// (the last three `null` unless `?full=true`).
pub async fn missing_media_status(Query(q): Query<MissingStatusQuery>) -> Response {
    let full = q.full.as_deref().unwrap_or("").eq_ignore_ascii_case("true");
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(_) => {
            return http::send_server_error(
                "Some error occurred while checking missing media status.",
            )
        }
    };
    match missing_media::get_missing_media_status(&conn, full) {
        Ok(v) => http::send_ok(&v),
        Err(_) => {
            http::send_server_error("Some error occurred while checking missing media status.")
        }
    }
}

/// `POST /api/Task/streamFindMissingMedia` (NDJSON). `folders` comes from the
/// body (`Array.isArray(body.folders) ? body.folders : []`); the DB from `?path=`.
pub async fn stream_find_missing_media(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let folders = parse_folders(&body);
    match db::open_rw(&q.path) {
        Ok(conn) => http::send_ndjson(&missing_media::iterate_missing_media_search(&conn, &folders)),
        Err(_) => http::send_ndjson(&[json!({
            "type": "error",
            "message": "Some error occurred while searching for missing media.",
        })]),
    }
}

/// `POST /api/Task/relinkMissingMedia` → `{ updated }`.
pub async fn relink_missing_media(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(_) => {
            return http::send_server_error("Some error occurred while relinking missing media.")
        }
    };
    match missing_media::relink_missing_media(&conn, &body) {
        Ok(updated) => http::send_ok(&json!({ "updated": updated })),
        Err(_) => http::send_server_error("Some error occurred while relinking missing media."),
    }
}

/// `?path=` plus `?type=`/`?force=` for `streamVideoImagesGeneration`.
#[derive(Deserialize)]
pub struct VideoImagesStreamQuery {
    pub path: String,
    #[serde(default, rename = "type")]
    pub type_: Option<String>,
    #[serde(default)]
    pub force: Option<String>,
}

/// `Boolean(v)` for a JSON value: false for false/0/NaN/""/null/absent; arrays and
/// objects are truthy (like JS).
fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `GET /api/Task/videoImagesGenerationStatus` → `{ preview, grid, marks }`, each
/// `{ total, generated, pending }`. The DB from `?path=`; the media root is its
/// parent directory (`getDbPath()`).
pub async fn video_images_generation_status(Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(_) => {
            return http::send_server_error(
                "Some error occurred while checking video images generation status.",
            )
        }
    };
    let db_path = library_folder(&q.path);
    match video_images_generation::get_video_images_generation_status(&conn, &db_path) {
        Ok(v) => http::send_ok(&v),
        Err(_) => http::send_server_error(
            "Some error occurred while checking video images generation status.",
        ),
    }
}

/// `POST /api/Task/streamVideoImagesGeneration` (NDJSON). `type` + `force` come
/// from the query, `mediaIds` + `force` from the body; the DB from `?path=`.
pub async fn stream_video_images_generation(
    Query(q): Query<VideoImagesStreamQuery>,
    body: Bytes,
) -> Response {
    let image_type = q.type_.as_deref().unwrap_or("").to_lowercase();
    let body_val: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    // mediaIds = Array.isArray(body.mediaIds) ? body.mediaIds : undefined
    let media_ids: Option<Vec<Value>> = body_val
        .get("mediaIds")
        .and_then(|v| v.as_array())
        .cloned();
    // force = query.force==='true' (lowercased) || Boolean(body.force)
    let force = q.force.as_deref().unwrap_or("").eq_ignore_ascii_case("true")
        || body_val.get("force").map(js_truthy).unwrap_or(false);

    match db::open_rw(&q.path) {
        Ok(conn) => {
            let db_path = library_folder(&q.path);
            http::send_ndjson(&video_images_generation::iterate_video_images_generation(
                &conn,
                &db_path,
                &image_type,
                force,
                media_ids.as_deref(),
            ))
        }
        Err(_) => http::send_ndjson(&[json!({
            "type": "error",
            "message": "Some error occurred while generating video images.",
        })]),
    }
}

/// `GET /api/Task/imageThumbsGenerationStatus` → `{ total, generated, pending }`.
/// The DB from `?path=`; the media root is its parent directory (`getDbPath()`).
pub async fn image_thumbs_generation_status(Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(_) => {
            return http::send_server_error(
                "Some error occurred while checking image thumbnails generation status.",
            )
        }
    };
    let db_path = library_folder(&q.path);
    match image_thumbs_generation::get_image_thumbs_generation_status(&conn, &db_path) {
        Ok(v) => http::send_ok(&v),
        Err(_) => http::send_server_error(
            "Some error occurred while checking image thumbnails generation status.",
        ),
    }
}

/// `POST /api/Task/streamImageThumbsGeneration` (NDJSON). `force` comes from the
/// query (`String(req.query.force || '').toLowerCase() === 'true'`); no body is
/// consumed. The DB from `?path=`, media root its parent.
pub async fn stream_image_thumbs_generation(Query(q): Query<VideoImagesStreamQuery>) -> Response {
    let force = q.force.as_deref().unwrap_or("").eq_ignore_ascii_case("true");
    match db::open_rw(&q.path) {
        Ok(conn) => {
            let db_path = library_folder(&q.path);
            http::send_ndjson(&image_thumbs_generation::iterate_image_thumbs_generation(
                &conn, &db_path, force,
            ))
        }
        Err(_) => http::send_ndjson(&[json!({
            "type": "error",
            "message": "Some error occurred while generating image thumbnails.",
        })]),
    }
}

/// `Array.isArray(req.body?.folders) ? req.body.folders : []`.
fn parse_folders(body: &Bytes) -> Vec<Value> {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    v.get("folders")
        .and_then(|f| f.as_array())
        .cloned()
        .unwrap_or_default()
}

/// `Array.isArray(req.body?.<key>) ? req.body.<key> : []`.
fn parse_array_field(body: &Value, key: &str) -> Vec<Value> {
    body.get(key)
        .and_then(|f| f.as_array())
        .cloned()
        .unwrap_or_default()
}

/// `req.body?.mediaTypeId ?? req.body?.type?.id ?? null`.
fn resolve_media_type_id(body: &Value) -> Value {
    if let Some(v) = body.get("mediaTypeId") {
        if !v.is_null() {
            return v.clone();
        }
    }
    if let Some(id) = body.get("type").and_then(|t| t.get("id")) {
        if !id.is_null() {
            return id.clone();
        }
    }
    Value::Null
}

/// `POST /api/Task/streamScanFolderDuplicates` (NDJSON). `folders`/`paths`/
/// `excluded` come from the body arrays; the DB from `?path=`.
pub async fn stream_scan_folder_duplicates(
    Query(q): Query<PathQuery>,
    body: Bytes,
) -> Response {
    let parsed: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let folders = parse_array_field(&parsed, "folders");
    let paths = parse_array_field(&parsed, "paths");
    let excluded = parse_array_field(&parsed, "excluded");
    let media_type_id = resolve_media_type_id(&parsed);
    match db::open_rw(&q.path) {
        Ok(conn) => http::send_ndjson(&scan_folder_duplicates::iterate_scan_folder_duplicates(
            &conn,
            &folders,
            &paths,
            &excluded,
            &media_type_id,
        )),
        Err(_) => http::send_ndjson(&[json!({
            "type": "error",
            "message": "Some error occurred while scanning folder duplicates.",
        })]),
    }
}

/// `GET /api/Task/mediaCreatedBackfillStatus`.
pub async fn media_created_backfill_status(Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(_) => {
            return http::send_server_error(
                "Some error occurred while checking media created date status.",
            )
        }
    };
    match backfill_status::get_media_created_backfill_status(&conn) {
        Ok(status) => http::send_ok(&status),
        Err(_) => http::send_server_error(
            "Some error occurred while checking media created date status.",
        ),
    }
}

type Issues = Vec<(String, String)>;

/// `validateBody(ExportMarkClipsRequestSchema)`:
/// `z.object({ markIds: z.array(z.coerce.number()).min(1),
///             outputPath: z.string().min(1).optional(),
///             sort: z.enum(['time','shuffle','selection']).optional(),
///             mode: z.enum(['concat','folder']).optional() }).passthrough()`.
/// Field validation order: markIds, outputPath, sort, mode. On success returns the
/// (unfiltered) coerced markIds plus the raw optional fields.
fn validate_export_mark_clips(
    body: Value,
) -> Result<(Vec<f64>, Option<String>, Option<String>, Option<String>), Issues> {
    use crate::validation::{coerce_number, type_name};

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

    // markIds: z.array(z.coerce.number()).min(1) (required).
    let mut mark_ids: Vec<f64> = Vec::new();
    match obj.get("markIds") {
        None => issues.push(("markIds".into(), "Required".into())),
        Some(Value::Array(a)) => {
            if a.is_empty() {
                issues.push((
                    "markIds".into(),
                    "Array must contain at least 1 element(s)".into(),
                ));
            } else {
                for (i, el) in a.iter().enumerate() {
                    match coerce_number(el).and_then(|n| n.as_f64()) {
                        Some(n) => mark_ids.push(n),
                        None => issues.push((
                            format!("markIds.{i}"),
                            "Expected number, received nan".into(),
                        )),
                    }
                }
            }
        }
        Some(other) => issues.push((
            "markIds".into(),
            format!("Expected array, received {}", type_name(other)),
        )),
    }

    // outputPath: z.string().min(1).optional().
    let mut output_path: Option<String> = None;
    match obj.get("outputPath") {
        None | Some(Value::Null) => {}
        Some(Value::String(s)) => {
            if s.is_empty() {
                issues.push((
                    "outputPath".into(),
                    "String must contain at least 1 character(s)".into(),
                ));
            } else {
                output_path = Some(s.clone());
            }
        }
        Some(other) => issues.push((
            "outputPath".into(),
            format!("Expected string, received {}", type_name(other)),
        )),
    }

    // sort: z.enum(['time','shuffle','selection']).optional().
    let sort = validate_opt_enum(&obj, "sort", &["time", "shuffle", "selection"], &mut issues);
    // mode: z.enum(['concat','folder']).optional().
    let mode = validate_opt_enum(&obj, "mode", &["concat", "folder"], &mut issues);

    if !issues.is_empty() {
        return Err(issues);
    }
    Ok((mark_ids, output_path, sort, mode))
}

/// `z.enum(variants).optional()`: absent/null -> None; a matching string -> Some;
/// anything else is an issue (zod's `Invalid enum value` / type message).
fn validate_opt_enum(
    obj: &serde_json::Map<String, Value>,
    key: &str,
    variants: &[&str],
    issues: &mut Issues,
) -> Option<String> {
    use crate::validation::type_name;
    match obj.get(key) {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => {
            if variants.iter().any(|v| v == s) {
                Some(s.clone())
            } else {
                let expected = variants
                    .iter()
                    .map(|v| format!("'{v}'"))
                    .collect::<Vec<_>>()
                    .join(" | ");
                issues.push((
                    key.into(),
                    format!("Invalid enum value. Expected {expected}, received '{s}'"),
                ));
                None
            }
        }
        Some(other) => {
            let expected = variants
                .iter()
                .map(|v| format!("'{v}'"))
                .collect::<Vec<_>>()
                .join(" | ");
            issues.push((
                key.into(),
                format!("Expected {expected}, received {}", type_name(other)),
            ));
            None
        }
    }
}

/// `POST /api/Task/exportMarkClips` (NDJSON). Body: markIds (required),
/// outputPath/sort/mode (optional). The controller filters markIds to finite
/// positives and defaults sort='time', mode='concat'.
pub async fn export_mark_clips(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let body_val: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let (mark_ids_raw, output_path, sort, mode) = match validate_export_mark_clips(body_val) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };

    // markIds.map(Number).filter(Number.isFinite(id) && id > 0)
    let mark_ids: Vec<f64> = mark_ids_raw
        .into_iter()
        .filter(|&id| id.is_finite() && id > 0.0)
        .collect();
    let sort = match sort.as_deref() {
        Some("shuffle") => "shuffle",
        Some("selection") => "selection",
        _ => "time",
    };
    let mode = if mode.as_deref() == Some("folder") {
        "folder"
    } else {
        "concat"
    };

    match db::open_rw(&q.path) {
        Ok(conn) => http::send_ndjson(&mark_clips_export::iterate_mark_clips_export(
            &conn,
            &mark_ids,
            output_path.as_deref(),
            sort,
            mode,
        )),
        Err(_) => http::send_ndjson(&[json!({
            "type": "error",
            "message": "Some error occurred while exporting mark clips.",
        })]),
    }
}

/// `GET /api/Task/visualHashBackfillStatus` → `{ total, pending, hashed, videosWithoutGrid }`.
pub async fn visual_hash_backfill_status(Query(q): Query<PathQuery>) -> Response {
    const MSG: &str = "Some error occurred while checking visual hash status.";
    let Ok(conn) = db::open_rw(&q.path) else {
        return http::send_server_error(MSG);
    };
    match visual_hash_backfill::get_status(&conn, &library_folder(&q.path)) {
        Ok(status) => http::send_ok(&status),
        Err(_) => http::send_server_error(MSG),
    }
}

/// `POST /api/Task/streamVisualHashBackfill?force=true` (NDJSON;
/// `String(query.force).toLowerCase() === 'true'`).
pub async fn stream_visual_hash_backfill(Query(q): Query<BackfillStreamQuery>) -> Response {
    let force = q.force();
    match db::open_rw(&q.path) {
        Ok(conn) => http::send_ndjson(&visual_hash_backfill::run_backfill(
            &conn,
            &library_folder(&q.path),
            force,
        )),
        Err(_) => http::send_ndjson(&[json!({
            "type": "error",
            "message": "Some error occurred while backfilling visual hashes.",
        })]),
    }
}

/// `GET /api/Task/clipEmbeddingBackfillStatus` →
/// `{ total, hashed, pending, modelStatus, model }`.
pub async fn clip_embedding_backfill_status(Query(q): Query<PathQuery>) -> Response {
    const MSG: &str = "Some error occurred while checking CLIP embedding status.";
    let path = q.path.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<Value, ()> {
        let conn = db::open_rw(&path).map_err(|_| ())?;
        let db_path = library_folder(&path);
        let root = std::path::Path::new(&db_path).parent().map(|p| p.to_path_buf()).unwrap_or_default();
        clip_embeddings::get_backfill_status(&conn, &db_path, &root).map_err(|_| ())
    })
    .await;
    match res {
        Ok(Ok(status)) => http::send_ok(&status),
        _ => http::send_server_error(MSG),
    }
}

/// `Number(v)` for a `mediaIds` element.
fn js_number_value(v: &Value) -> f64 {
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => if *b { 1.0 } else { 0.0 },
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => crate::validation::js_string_to_number(s).unwrap_or(f64::NAN),
        // `Number([x])` = `Number(String(x))`; `Number([])` = 0.
        Value::Array(a) => match a.as_slice() {
            [] => 0.0,
            [Value::Null] => 0.0,
            [Value::String(s)] => crate::validation::js_string_to_number(s).unwrap_or(f64::NAN),
            [Value::Number(n)] => n.as_f64().unwrap_or(f64::NAN),
            [Value::Array(_)] => js_number_value(&a[0]),
            _ => f64::NAN,
        },
        Value::Object(_) => f64::NAN,
    }
}

/// `POST /api/Task/streamClipEmbeddingBackfill` (NDJSON). `force =
/// Boolean(body.force) || String(query.force).toLowerCase() === 'true'`;
/// `mediaIds` only when the body field is an array.
pub async fn stream_clip_embedding_backfill(Query(q): Query<BackfillStreamQuery>, body: Bytes) -> Response {
    let body_val: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let media_ids: Option<Vec<f64>> = body_val
        .get("mediaIds")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().map(js_number_value).collect());
    let force = body_val.get("force").map(js_truthy).unwrap_or(false) || q.force();
    let path = q.path.clone();
    let events = tokio::task::spawn_blocking(move || match db::open_rw(&path) {
        Ok(conn) => {
            let db_path = library_folder(&path);
            let root = std::path::Path::new(&db_path).parent().map(|p| p.to_path_buf()).unwrap_or_default();
            clip_embeddings::run_backfill(&conn, &db_path, &root, force, media_ids)
        }
        Err(_) => vec![json!({
            "type": "error",
            "message": "Some error occurred while backfilling CLIP embeddings.",
        })],
    })
    .await
    .unwrap_or_else(|_| vec![json!({
        "type": "error",
        "message": "Some error occurred while backfilling CLIP embeddings.",
    })]);
    http::send_ndjson(&events)
}

/// GET /api/Task/visualSearchQuickSample — up to N recent video ids that have
/// a CLIP embedding (`listVisualSearchQuickSampleIds`).
/// `limit = clamp(req.query.limit != null ? Number(req.query.limit) : undefined)`;
/// a repeated `limit` key is a `qs` array, and `Number([a, b])` is NaN.
pub async fn visual_search_quick_sample(
    Query(q): Query<PathQuery>,
    axum::extract::RawQuery(raw): axum::extract::RawQuery,
) -> Response {
    use crate::services::semantic_search;
    const MSG: &str = "Some error occurred while building visual search sample.";
    let values: Vec<String> = raw
        .as_deref()
        .unwrap_or("")
        .split('&')
        .filter(|p| !p.is_empty())
        .filter_map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (crate::controllers::get_file::urldecode(k) == "limit")
                .then(|| crate::controllers::get_file::urldecode(v))
        })
        .collect();
    let num = match values.as_slice() {
        [] => None,
        [v] => Some(crate::validation::js_string_to_number(v).unwrap_or(f64::NAN)),
        _ => Some(f64::NAN),
    };
    let limit = semantic_search::clamp_visual_search_quick_sample_size(num);
    let path = q.path.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<Vec<i64>, ()> {
        let conn = db::open_rw(&path).map_err(|_| ())?;
        let db_path = library_folder(&path);
        semantic_search::list_visual_search_quick_sample_ids(&conn, &db_path, limit).map_err(|_| ())
    })
    .await;
    match res {
        Ok(Ok(ids)) => {
            let count = ids.len();
            http::send_ok(&json!({ "ids": ids, "limit": limit, "count": count }))
        }
        _ => http::send_server_error(MSG),
    }
}
