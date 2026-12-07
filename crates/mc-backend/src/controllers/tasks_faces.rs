//! `TasksFaces.controller.ts` (F1): model status/download, detection + match
//! status, face list / match / assign / clear for one media, and the batch
//! matching stream. Detection inference routes are F2.

use axum::body::Bytes;
use axum::extract::RawQuery;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{json, Map, Value};

use crate::controllers::get_file::urldecode;
use crate::controllers::tasks_video_preview::library_folder;
use crate::db;
use crate::http;
use crate::services::face_models::{self, FaceModelKind};
use crate::services::face_recognition as fr;
use crate::services::scraper::v8_stringify;
use crate::validation::{coerce_boolean, coerce_number, js_to_number, type_name};

pub(crate) type Issues = Vec<(String, String)>;

// ---------------------------------------------------------------------------
// Request parsing
// ---------------------------------------------------------------------------

/// `qs`-style query object: a repeated key becomes an array of strings.
pub(crate) fn parse_query(raw: &Option<String>) -> Map<String, Value> {
    let mut out = Map::new();
    for part in raw.as_deref().unwrap_or("").split('&').filter(|p| !p.is_empty()) {
        let (k, v) = part.split_once('=').unwrap_or((part, ""));
        let key = urldecode(k);
        let val = Value::String(urldecode(v));
        match out.get_mut(&key) {
            Some(Value::Array(list)) => list.push(val),
            Some(existing) => {
                let prev = existing.take();
                *existing = Value::Array(vec![prev, val]);
            }
            None => {
                out.insert(key, val);
            }
        }
    }
    out
}

pub(crate) fn query_path(q: &Map<String, Value>) -> String {
    match q.get("path") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a.first().and_then(|v| v.as_str()).unwrap_or("").to_string(),
        _ => String::new(),
    }
}

pub(crate) fn parse_body(body: &Bytes) -> Value {
    if body.iter().all(|b| b.is_ascii_whitespace()) {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(body).unwrap_or_else(|_| Value::Object(Map::new()))
}

pub(crate) fn root_object(v: Value, issues: &mut Issues) -> Option<Map<String, Value>> {
    match v {
        Value::Object(m) => Some(m),
        other => {
            issues.push(("(root)".into(), format!("Expected object, received {}", type_name(&other))));
            None
        }
    }
}

/// `coercedId` / `z.coerce.number()` (optional when `required` is false).
pub(crate) fn v_coerce_number(obj: &mut Map<String, Value>, key: &str, required: bool, issues: &mut Issues) {
    match obj.get(key) {
        None => {
            if required {
                issues.push((key.into(), "Expected number, received nan".into()));
            }
        }
        Some(v) => match coerce_number(v) {
            Some(n) => {
                obj.insert(key.into(), Value::Number(n));
            }
            None => issues.push((key.into(), "Expected number, received nan".into())),
        },
    }
}

/// `optionalCoercedBoolean`.
pub(crate) fn v_opt_bool(obj: &mut Map<String, Value>, key: &str, issues: &mut Issues) {
    if let Some(v) = obj.get(key) {
        match coerce_boolean(v) {
            Some(b) => {
                obj.insert(key.into(), Value::Bool(b));
            }
            None => issues.push((key.into(), "Invalid input".into())),
        }
    }
}

/// `z.union([z.boolean(), z.string()]).optional()`.
fn v_bool_or_string(obj: &Map<String, Value>, key: &str, issues: &mut Issues) {
    match obj.get(key) {
        None | Some(Value::Bool(_)) | Some(Value::String(_)) => {}
        Some(_) => issues.push((key.into(), "Invalid input".into())),
    }
}

/// `FaceMediaIdRequestSchema`.
fn validate_face_media_id(v: Value) -> Result<Map<String, Value>, Issues> {
    let mut issues = Issues::new();
    let Some(mut obj) = root_object(v, &mut issues) else { return Err(issues) };
    v_coerce_number(&mut obj, "mediaId", false, &mut issues);
    v_coerce_number(&mut obj, "id", false, &mut issues);
    v_opt_bool(&mut obj, "force", &mut issues);
    v_coerce_number(&mut obj, "framesPerVideo", false, &mut issues);
    v_coerce_number(&mut obj, "minScore", false, &mut issues);
    v_opt_bool(&mut obj, "match", &mut issues);
    v_bool_or_string(&obj, "applyTags", &mut issues);
    v_bool_or_string(&obj, "ensureCrops", &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    let present = |k: &str| !matches!(obj.get(k), None | Some(Value::Null));
    if !present("mediaId") && !present("id") {
        return Err(vec![("(root)".into(), "mediaId is required".into())]);
    }
    Ok(obj)
}

/// `FaceAssignRequestSchema`.
fn validate_face_assign(v: Value) -> Result<Map<String, Value>, Issues> {
    let mut issues = Issues::new();
    let Some(mut obj) = root_object(v, &mut issues) else { return Err(issues) };
    v_coerce_number(&mut obj, "faceId", true, &mut issues);
    v_coerce_number(&mut obj, "tagId", true, &mut issues);
    v_opt_bool(&mut obj, "enroll", &mut issues);
    v_opt_bool(&mut obj, "applyTag", &mut issues);
    v_coerce_number(&mut obj, "matchScore", false, &mut issues);
    if issues.is_empty() { Ok(obj) } else { Err(issues) }
}

/// `FaceClearRequestSchema`.
fn validate_face_clear(v: Value) -> Result<Map<String, Value>, Issues> {
    let mut issues = Issues::new();
    let Some(mut obj) = root_object(v, &mut issues) else { return Err(issues) };
    v_coerce_number(&mut obj, "faceId", true, &mut issues);
    if issues.is_empty() { Ok(obj) } else { Err(issues) }
}

/// `FaceStreamMatchingRequestSchema`.
fn validate_face_stream_matching(v: Value) -> Result<Map<String, Value>, Issues> {
    let mut issues = Issues::new();
    let Some(mut obj) = root_object(v, &mut issues) else { return Err(issues) };
    v_opt_bool(&mut obj, "force", &mut issues);
    match obj.get("mediaIds") {
        None => {}
        Some(Value::Array(items)) => {
            for (i, item) in items.iter().enumerate() {
                if !matches!(item, Value::Number(_) | Value::String(_)) {
                    issues.push((format!("mediaIds.{i}"), "Invalid input".into()));
                }
            }
        }
        Some(other) => issues.push(("mediaIds".into(), format!("Expected array, received {}", type_name(other)))),
    }
    if issues.is_empty() { Ok(obj) } else { Err(issues) }
}

/// `BackupNameRequestSchema` = `{name?: string, path?: string}`.
pub(crate) fn validate_backup_name_optional(v: Value) -> Result<(), Issues> {
    let mut issues = Issues::new();
    let Some(obj) = root_object(v, &mut issues) else { return Err(issues) };
    for key in ["name", "path"] {
        match obj.get(key) {
            None | Some(Value::String(_)) => {}
            Some(other) => issues.push((key.into(), format!("Expected string, received {}", type_name(other)))),
        }
    }
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

// ---------------------------------------------------------------------------
// Responses
// ---------------------------------------------------------------------------

fn ok(v: &Value) -> Response {
    http::send_ok_raw(v8_stringify(v))
}

fn server_error(message: &str, fallback: &str) -> Response {
    let msg = if message.is_empty() { fallback } else { message };
    http::send_server_error(msg)
}

pub(crate) fn send_ndjson_v8(events: &[Value]) -> Response {
    let mut body = String::new();
    for e in events {
        body.push_str(&v8_stringify(e));
        body.push('\n');
    }
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/x-ndjson; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
            (header::HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        body,
    )
        .into_response()
}

pub(crate) fn databases_root(sqlite_path: &str) -> (String, std::path::PathBuf) {
    let db_path = library_folder(sqlite_path);
    let root = std::path::Path::new(&db_path).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    (db_path, root)
}

/// Run a blocking face job against the library DB; `Err` carries the message
/// for a 500 (`sendControllerError` on a thrown Error).
async fn run_blocking<F>(path: String, f: F) -> Result<Value, String>
where
    F: FnOnce(&rusqlite::Connection, &str, &std::path::Path) -> Result<Value, String> + Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let conn = db::open_rw(&path).map_err(|e| e.to_string())?;
        let (db_path, root) = databases_root(&path);
        f(&conn, &db_path, &root)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()))
}

fn respond(res: Result<Value, String>, fallback: &str) -> Response {
    match res {
        Ok(v) => ok(&v),
        Err(e) => server_error(&e, fallback),
    }
}

fn js_falsy_flag(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(false)) => true,
        Some(Value::String(s)) => s == "false" || s == "0",
        Some(Value::Number(n)) => n.as_f64() == Some(0.0),
        _ => false,
    }
}

/// `Number(a || b || c)` over JS truthiness.
fn number_of_first_truthy(values: &[Option<&Value>]) -> f64 {
    for v in values.iter().flatten() {
        if crate::validation::js_boolean(v) {
            return js_to_number(v);
        }
    }
    // The last operand of `||` is returned as-is: Number(undefined) = NaN,
    // Number(0) = 0, Number('') = 0, Number(false) = 0, Number(null) = 0.
    match values.last().copied().flatten() {
        None => f64::NAN,
        Some(v) => js_to_number(v),
    }
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// GET /api/Task/faceModelStatus
pub async fn face_model_status(RawQuery(raw): RawQuery) -> Response {
    let path = query_path(&parse_query(&raw));
    let res = run_blocking(path, |_, _, root| Ok(face_models::get_detect_status(root))).await;
    respond(res, "Some error occurred while checking face model status.")
}

/// GET /api/Task/faceEmbedModelStatus
pub async fn face_embed_model_status(RawQuery(raw): RawQuery) -> Response {
    let path = query_path(&parse_query(&raw));
    let res = run_blocking(path, |conn, _, root| face_models::get_embed_status(conn, root)).await;
    respond(res, "Some error occurred while checking face embed model status.")
}

async fn download_model(raw: Option<String>, body: Bytes, kind: FaceModelKind, msg: &'static str) -> Response {
    if let Err(issues) = validate_backup_name_optional(parse_body(&body)) {
        return http::send_validation_error(issues);
    }
    let path = query_path(&parse_query(&raw));
    let events = tokio::task::spawn_blocking(move || match db::open_rw(&path) {
        Ok(conn) => {
            let (_, root) = databases_root(&path);
            face_models::iterate_prepared_model_download(&conn, &root, kind)
        }
        Err(_) => vec![json!({"type": "error", "message": msg})],
    })
    .await
    .unwrap_or_else(|_| vec![json!({"type": "error", "message": msg})]);
    send_ndjson_v8(&events)
}

/// POST /api/Task/downloadFaceModel (NDJSON)
pub async fn download_face_model(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    download_model(raw, body, FaceModelKind::Detect, "Some error occurred while downloading face model.").await
}

/// POST /api/Task/downloadFaceEmbedModel (NDJSON)
pub async fn download_face_embed_model(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    download_model(raw, body, FaceModelKind::Embed, "Some error occurred while downloading face embed model.").await
}

/// GET /api/Task/faceDetectionStatus
pub async fn face_detection_status(RawQuery(raw): RawQuery) -> Response {
    let path = query_path(&parse_query(&raw));
    let res = run_blocking(path, |conn, _, _| fr::get_face_detection_status(conn)).await;
    respond(res, "Some error occurred while checking face detection status.")
}

/// GET /api/Task/faceMatchStatus
pub async fn face_match_status(RawQuery(raw): RawQuery) -> Response {
    let path = query_path(&parse_query(&raw));
    let res = run_blocking(path, |conn, _, root| fr::get_face_match_status(conn, root)).await;
    respond(res, "Some error occurred while checking face match status.")
}

/// GET /api/Task/facesForMedia — `validateQuery(FaceMediaIdRequestSchema)`.
pub async fn faces_for_media(RawQuery(raw): RawQuery) -> Response {
    let q = parse_query(&raw);
    let path = query_path(&q);
    let q = match validate_face_media_id(Value::Object(q)) {
        Ok(q) => q,
        Err(issues) => return http::send_query_validation_error(issues),
    };
    // Number(req.query.mediaId || req.body.mediaId || req.body.id): GET body is {}.
    let media_id = number_of_first_truthy(&[q.get("mediaId"), None, None]);
    if !media_id.is_finite() || media_id <= 0.0 {
        return http::send_bad_request("mediaId is required");
    }
    let ensure_crops = !js_falsy_flag(q.get("ensureCrops"));
    let res = run_blocking(path, move |conn, db_path, _| {
        if media_id.fract() != 0.0 {
            return Ok(json!({"mediaId": media_id, "faces": []}));
        }
        fr::list_faces_for_media(conn, db_path, media_id as i64, ensure_crops)
    })
    .await;
    respond(res, "Some error occurred while loading faces.")
}

/// POST /api/Task/matchFacesForMedia — `validateBody(FaceMediaIdRequestSchema)`.
pub async fn match_faces_for_media(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    let path = query_path(&parse_query(&raw));
    let b = match validate_face_media_id(parse_body(&body)) {
        Ok(b) => b,
        Err(issues) => return http::send_validation_error(issues),
    };
    let media_id = number_of_first_truthy(&[b.get("mediaId"), b.get("id")]);
    if !media_id.is_finite() || media_id <= 0.0 {
        return http::send_bad_request("mediaId is required");
    }
    let apply_tags = !js_falsy_flag(b.get("applyTags"));
    let force = b.get("force").map(crate::validation::js_boolean).unwrap_or(false);
    let res = run_blocking(path, move |conn, db_path, root| {
        let settings = if apply_tags {
            None
        } else {
            let mut s = fr::get_face_match_settings(conn)?;
            s.mode_auto = false;
            Some(s)
        };
        if media_id.fract() != 0.0 {
            // findByMediaId(1.5) matches nothing.
            return Ok(json!({"matched": 0, "applied": 0, "skipped": 0, "faces": 0}));
        }
        fr::match_media_faces(conn, db_path, root, media_id as i64, force, settings.as_ref(), None)
    })
    .await;
    respond(res, "Some error occurred while matching faces.")
}

/// POST /api/Task/assignFacePerformer — `validateBody(FaceAssignRequestSchema)`.
pub async fn assign_face_performer(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    let path = query_path(&parse_query(&raw));
    let b = match validate_face_assign(parse_body(&body)) {
        Ok(b) => b,
        Err(issues) => return http::send_validation_error(issues),
    };
    let face_id = js_to_number(b.get("faceId").unwrap_or(&Value::Null));
    let tag_id = js_to_number(b.get("tagId").unwrap_or(&Value::Null));
    if !face_id.is_finite() || !tag_id.is_finite() {
        return http::send_bad_request("faceId and tagId are required");
    }
    let enroll = b.get("enroll") == Some(&Value::Bool(true));
    let apply_tag = b.get("applyTag") == Some(&Value::Bool(true));
    let match_score = match b.get("matchScore") {
        None | Some(Value::Null) => None,
        Some(v) => Some(js_to_number(v)),
    };
    let res = run_blocking(path, move |conn, db_path, root| {
        fr::assign_face_to_performer(conn, db_path, root, face_id, tag_id, enroll, apply_tag, match_score)
    })
    .await;
    respond(res, "Some error occurred while assigning face to performer.")
}

/// POST /api/Task/clearFacePerformer — `validateBody(FaceClearRequestSchema)`.
pub async fn clear_face_performer(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    let path = query_path(&parse_query(&raw));
    let b = match validate_face_clear(parse_body(&body)) {
        Ok(b) => b,
        Err(issues) => return http::send_validation_error(issues),
    };
    let face_id = js_to_number(b.get("faceId").unwrap_or(&Value::Null));
    if !face_id.is_finite() || face_id <= 0.0 {
        return http::send_bad_request("faceId is required");
    }
    let res = run_blocking(path, move |conn, _, _| fr::clear_face_match(conn, face_id)).await;
    respond(res, "Some error occurred while clearing face match.")
}

/// POST /api/Task/streamFaceMatching (NDJSON) —
/// `validateBody(FaceStreamMatchingRequestSchema)`.
pub async fn stream_face_matching(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    const MSG: &str = "Some error occurred while matching faces.";
    let q = parse_query(&raw);
    let path = query_path(&q);
    let b = match validate_face_stream_matching(parse_body(&body)) {
        Ok(b) => b,
        Err(issues) => return http::send_validation_error(issues),
    };
    let query_force = match q.get("force") {
        Some(Value::String(s)) => s.to_lowercase() == "true",
        // String(['a','b']) = 'a,b' → never 'true' unless a single element.
        Some(Value::Array(a)) => {
            let joined: Vec<String> = a.iter().map(|v| v.as_str().unwrap_or("").to_string()).collect();
            joined.join(",").to_lowercase() == "true"
        }
        _ => false,
    };
    let force = b.get("force").map(crate::validation::js_boolean).unwrap_or(false) || query_force;
    let media_ids: Option<Vec<f64>> = b
        .get("mediaIds")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().map(js_to_number).collect());
    let events = tokio::task::spawn_blocking(move || match db::open_rw(&path) {
        Ok(conn) => {
            let (db_path, root) = databases_root(&path);
            fr::iterate_face_matching(&conn, &db_path, &root, force, media_ids)
        }
        Err(_) => vec![json!({"type": "error", "message": MSG})],
    })
    .await
    .unwrap_or_else(|_| vec![json!({"type": "error", "message": MSG})]);
    send_ndjson_v8(&events)
}

// ---------------------------------------------------------------------------
// F2: detection inference + performer enrollment / quality
// ---------------------------------------------------------------------------

use crate::services::face_detect as fd;
use crate::services::face_enroll as fe;

/// `FaceTagIdRequestSchema` / `FaceTagIdQuerySchema` (`force` only in the body one).
fn validate_face_tag_id(v: Value, with_force: bool) -> Result<Map<String, Value>, Issues> {
    let mut issues = Issues::new();
    let Some(mut obj) = root_object(v, &mut issues) else { return Err(issues) };
    v_coerce_number(&mut obj, "tagId", true, &mut issues);
    if with_force {
        v_opt_bool(&mut obj, "force", &mut issues);
    }
    if issues.is_empty() { Ok(obj) } else { Err(issues) }
}

/// `FaceStreamDetectionRequestSchema`.
fn validate_face_stream_detection(v: Value) -> Result<Map<String, Value>, Issues> {
    let mut issues = Issues::new();
    let Some(mut obj) = root_object(v, &mut issues) else { return Err(issues) };
    v_opt_bool(&mut obj, "force", &mut issues);
    match obj.get("mediaIds") {
        None => {}
        Some(Value::Array(items)) => {
            for (i, item) in items.iter().enumerate() {
                if !matches!(item, Value::Number(_) | Value::String(_)) {
                    issues.push((format!("mediaIds.{i}"), "Invalid input".into()));
                }
            }
        }
        Some(other) => issues.push(("mediaIds".into(), format!("Expected array, received {}", type_name(other)))),
    }
    match obj.get("paths") {
        None => {}
        Some(Value::Array(items)) => {
            for (i, item) in items.iter().enumerate() {
                let okay = match item {
                    Value::String(_) => true,
                    Value::Object(m) => matches!(m.get("path"), Some(Value::String(_))),
                    _ => false,
                };
                if !okay {
                    issues.push((format!("paths.{i}"), "Invalid input".into()));
                }
            }
        }
        Some(other) => issues.push(("paths".into(), format!("Expected array, received {}", type_name(other)))),
    }
    v_bool_or_string(&obj, "applyTags", &mut issues);
    v_bool_or_string(&obj, "autoBlindTags", &mut issues);
    v_coerce_number(&mut obj, "framesPerVideo", false, &mut issues);
    v_coerce_number(&mut obj, "minScore", false, &mut issues);
    if issues.is_empty() { Ok(obj) } else { Err(issues) }
}

/// `FaceStreamEnrollmentRequestSchema` (`with_force`) /
/// `FaceEnrollmentQualityReportRequestSchema`.
fn validate_meta_id_body(v: Value, with_force: bool) -> Result<Map<String, Value>, Issues> {
    let mut issues = Issues::new();
    let Some(mut obj) = root_object(v, &mut issues) else { return Err(issues) };
    if with_force {
        v_opt_bool(&mut obj, "force", &mut issues);
    }
    v_coerce_number(&mut obj, "metaId", false, &mut issues);
    if issues.is_empty() { Ok(obj) } else { Err(issues) }
}

fn query_force(q: &Map<String, Value>) -> bool {
    match q.get("force") {
        Some(Value::String(s)) => s.to_lowercase() == "true",
        Some(Value::Array(a)) => {
            let joined: Vec<String> = a.iter().map(|v| v.as_str().unwrap_or("").to_string()).collect();
            joined.join(",").to_lowercase() == "true"
        }
        _ => false,
    }
}

fn body_flag(b: &Map<String, Value>, key: &str) -> bool {
    b.get(key).map(crate::validation::js_boolean).unwrap_or(false)
}

async fn ndjson_job<F>(path: String, msg: &'static str, f: F) -> Response
where
    F: FnOnce(&rusqlite::Connection, &str, &std::path::Path) -> Vec<Value> + Send + 'static,
{
    let events = tokio::task::spawn_blocking(move || match db::open_rw(&path) {
        Ok(conn) => {
            let (db_path, root) = databases_root(&path);
            f(&conn, &db_path, &root)
        }
        Err(_) => vec![json!({"type": "error", "message": msg})],
    })
    .await
    .unwrap_or_else(|_| vec![json!({"type": "error", "message": msg})]);
    send_ndjson_v8(&events)
}

/// POST /api/Task/detectFacesForMedia — `validateBody(FaceMediaIdRequestSchema)`.
pub async fn detect_faces_for_media(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    const MSG: &str = "Some error occurred while detecting faces.";
    let path = query_path(&parse_query(&raw));
    let b = match validate_face_media_id(parse_body(&body)) {
        Ok(b) => b,
        Err(issues) => return http::send_validation_error(issues),
    };
    let media_id = number_of_first_truthy(&[b.get("mediaId"), b.get("id")]);
    if !media_id.is_finite() || media_id <= 0.0 {
        return http::send_bad_request("mediaId is required");
    }
    let force = body_flag(&b, "force");
    let run_match = b.get("match") != Some(&Value::Bool(false));
    let opts = fd::DetectOptions {
        force,
        frames_per_video: b.get("framesPerVideo").cloned(),
        min_score: b.get("minScore").cloned(),
        persist: true,
        persist_crops: true,
    };
    let res = tokio::task::spawn_blocking(move || -> Result<Option<Value>, String> {
        let conn = db::open_rw(&path).map_err(|e| e.to_string())?;
        let (db_path, root) = databases_root(&path);
        if media_id.fract() != 0.0 {
            return Ok(None);
        }
        let id = media_id as i64;
        let Some(media) = crate::repositories::media::find_by_id(&conn, id).map_err(|e| e.to_string())? else {
            return Ok(None);
        };
        let media_path = match media.get("path") {
            Some(Value::String(s)) => s.clone(),
            _ => String::new(),
        };
        let resolved = crate::services::oshash_backfill::resolve_existing_path(&media_path)
            .filter(|s| !s.is_empty())
            .unwrap_or(media_path);
        let result = fd::detect_media(&conn, &db_path, &root, Some(id), Some(resolved), &opts);
        let matched = if run_match { fd::match_after_detect(&conn, &db_path, &root, id, force) } else { Value::Null };
        let mut m = match result {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        m.insert("match".into(), matched);
        Ok(Some(Value::Object(m)))
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    match res {
        Ok(Some(v)) => ok(&v),
        Ok(None) => http::send_not_found("Media not found"),
        Err(e) => server_error(&e, MSG),
    }
}

/// GET /api/Task/enrollmentQualityForTag — `validateQuery(FaceTagIdQuerySchema)`.
pub async fn enrollment_quality_for_tag(RawQuery(raw): RawQuery) -> Response {
    let q = parse_query(&raw);
    let path = query_path(&q);
    let q = match validate_face_tag_id(Value::Object(q), false) {
        Ok(q) => q,
        Err(issues) => return http::send_query_validation_error(issues),
    };
    // Number(req.query.tagId || req.body.tagId): GET body is {}.
    let tag_id = number_of_first_truthy(&[q.get("tagId"), None]);
    if !tag_id.is_finite() || tag_id <= 0.0 {
        return http::send_bad_request("tagId is required");
    }
    let res = run_blocking(path, move |conn, db_path, root| fe::get_enrollment_quality_for_tag(conn, db_path, root, tag_id))
        .await;
    respond(res, "Some error occurred while checking enrollment quality.")
}

/// POST /api/Task/enrollTagFaces — `validateBody(FaceTagIdRequestSchema)`.
pub async fn enroll_tag_faces_for_tag(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    let q = parse_query(&raw);
    let path = query_path(&q);
    let b = match validate_face_tag_id(parse_body(&body), true) {
        Ok(b) => b,
        Err(issues) => return http::send_validation_error(issues),
    };
    let tag_id = number_of_first_truthy(&[b.get("tagId"), q.get("tagId")]);
    if !tag_id.is_finite() || tag_id <= 0.0 {
        return http::send_bad_request("tagId is required");
    }
    let force = b.get("force") != Some(&Value::Bool(false));
    let res = run_blocking(path, move |conn, db_path, root| {
        let enroll = fe::enroll_tag_faces(conn, db_path, root, tag_id, Some(force))?;
        let not_people = enroll.get("skipped") == Some(&Value::Bool(true))
            && enroll.get("reason") == Some(&json!("not_people_category"));
        let quality = if not_people {
            Value::Null
        } else {
            fe::get_enrollment_quality_for_tag(conn, db_path, root, tag_id).unwrap_or(Value::Null)
        };
        let mut m = match enroll {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        m.insert("quality".into(), quality);
        Ok(Value::Object(m))
    })
    .await;
    respond(res, "Some error occurred while enrolling tag faces.")
}

/// POST /api/Task/streamEnrollmentQualityReport (NDJSON).
pub async fn stream_enrollment_quality_report(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    const MSG: &str = "Some error occurred while checking enrollment quality.";
    let q = parse_query(&raw);
    let path = query_path(&q);
    let b = match validate_meta_id_body(parse_body(&body), false) {
        Ok(b) => b,
        Err(issues) => return http::send_validation_error(issues),
    };
    let raw_meta = match b.get("metaId") {
        None | Some(Value::Null) => q.get("metaId").cloned(),
        Some(v) => Some(v.clone()),
    };
    let meta_id = match raw_meta {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.is_empty() => None,
        Some(v) => Some(js_to_number(&v)).filter(|n| n.is_finite()),
    };
    ndjson_job(path, MSG, move |conn, db_path, root| fe::iterate_enrollment_quality_report(conn, db_path, root, meta_id))
        .await
}

/// POST /api/Task/streamFaceDetection (NDJSON).
pub async fn stream_face_detection(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    const MSG: &str = "Some error occurred while detecting faces.";
    let q = parse_query(&raw);
    let path = query_path(&q);
    let b = match validate_face_stream_detection(parse_body(&body)) {
        Ok(b) => b,
        Err(issues) => return http::send_validation_error(issues),
    };
    let paths = b.get("paths").and_then(|v| v.as_array()).map(|a| {
        a.iter()
            .filter_map(|item| match item {
                Value::String(s) => Some(s.clone()),
                Value::Object(m) => m.get("path").and_then(|p| p.as_str()).map(|s| s.to_string()),
                _ => None,
            })
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
    });
    let auto_blind = matches!(b.get("autoBlindTags"), Some(Value::Bool(true)))
        || matches!(b.get("autoBlindTags"), Some(Value::String(s)) if s == "true" || s == "1");
    let opts = fd::DetectIterateOptions {
        force: body_flag(&b, "force") || query_force(&q),
        media_ids: b.get("mediaIds").and_then(|v| v.as_array()).cloned(),
        paths,
        frames_per_video: b.get("framesPerVideo").cloned(),
        min_score: b.get("minScore").cloned(),
        apply_tags_false: js_falsy_flag(b.get("applyTags")),
        auto_blind_tags_true: auto_blind,
    };
    ndjson_job(path, MSG, move |conn, db_path, root| fd::iterate_face_detection(conn, db_path, root, &opts)).await
}

/// POST /api/Task/streamFaceEnrollment (NDJSON).
pub async fn stream_face_enrollment(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    const MSG: &str = "Some error occurred while enrolling performer faces.";
    let q = parse_query(&raw);
    let path = query_path(&q);
    let b = match validate_meta_id_body(parse_body(&body), true) {
        Ok(b) => b,
        Err(issues) => return http::send_validation_error(issues),
    };
    let force = body_flag(&b, "force") || query_force(&q);
    let meta_id = match b.get("metaId") {
        None | Some(Value::Null) => None,
        Some(v) => Some(js_to_number(v)),
    };
    ndjson_job(path, MSG, move |conn, db_path, root| {
        fe::iterate_enroll_from_performer_images(conn, db_path, root, force, meta_id)
    })
    .await
}
