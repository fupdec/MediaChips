//! `TasksTagging.controller.ts` (path tags): suggestTagsFromPaths (GET+POST),
//! parsePathTags, parseLibraryTagsStatus, streamParseLibraryTagsPreview and
//! applyParseLibraryTags. The model routes (parserStatus/downloadParserModel,
//! clipModelStatus/downloadClipModel) live with their ML services.

use axum::body::Bytes;
use axum::extract::{Query, RawQuery};
use axum::response::Response;
use serde_json::{json, Map, Value};

use crate::controllers::media::WriteQuery;
use crate::controllers::tasks_faces::{
    databases_root, parse_body, parse_query, query_path, root_object, send_ndjson_v8, validate_backup_name_optional, Issues,
};
use crate::controllers::tasks_local_ai::ndjson_stream;
use crate::db;
use crate::http;
use crate::services::embedding_model;
use crate::services::video_clip_tagger;
use crate::services::path_tag_parser as ptp;
use crate::services::scraper::v8_stringify;
use crate::validation::{coerce_boolean, coerce_number, js_boolean, js_to_number, type_name};

fn ok(v: &Value) -> Response {
    http::send_ok_raw(v8_stringify(v))
}

fn server_error(message: &str, fallback: &str) -> Response {
    http::send_server_error(if message.is_empty() { fallback } else { message })
}

async fn run_blocking<F>(path: String, f: F) -> Result<Value, String>
where
    F: FnOnce(&rusqlite::Connection) -> Result<Value, String> + Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let conn = db::open_rw(&path).map_err(|e| e.to_string())?;
        f(&conn)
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

// ---------------------------------------------------------------------------
// zod-faithful validation
// ---------------------------------------------------------------------------

fn expected(key: &str, what: &str, v: &Value) -> (String, String) {
    (key.to_string(), format!("Expected {what}, received {}", type_name(v)))
}

fn opt_coerce_number(obj: &mut Map<String, Value>, key: &str, prefix: &str, issues: &mut Issues) {
    if let Some(v) = obj.get(key) {
        match coerce_number(v) {
            Some(n) => {
                obj.insert(key.into(), Value::Number(n));
            }
            None => issues.push((format!("{prefix}{key}"), "Expected number, received nan".into())),
        }
    }
}

fn opt_coerce_bool(obj: &mut Map<String, Value>, key: &str, issues: &mut Issues) {
    if let Some(v) = obj.get(key) {
        match coerce_boolean(v) {
            Some(b) => {
                obj.insert(key.into(), Value::Bool(b));
            }
            None => issues.push((key.into(), "Invalid input".into())),
        }
    }
}

fn opt_record(obj: &Map<String, Value>, key: &str, issues: &mut Issues) {
    match obj.get(key) {
        None | Some(Value::Object(_)) => {}
        Some(v) => issues.push(expected(key, "object", v)),
    }
}

fn opt_string(obj: &Map<String, Value>, key: &str, prefix: &str, issues: &mut Issues) {
    match obj.get(key) {
        None | Some(Value::String(_)) => {}
        Some(v) => issues.push(expected(&format!("{prefix}{key}"), "string", v)),
    }
}

fn req_number(obj: &Map<String, Value>, key: &str, prefix: &str, issues: &mut Issues) {
    match obj.get(key) {
        Some(Value::Number(_)) => {}
        None => issues.push((format!("{prefix}{key}"), "Required".into())),
        Some(v) => issues.push(expected(&format!("{prefix}{key}"), "number", v)),
    }
}

fn opt_number(obj: &Map<String, Value>, key: &str, prefix: &str, issues: &mut Issues) {
    match obj.get(key) {
        None | Some(Value::Number(_)) => {}
        Some(v) => issues.push(expected(&format!("{prefix}{key}"), "number", v)),
    }
}

/// `SuggestTagsRequestSchema` (passthrough).
fn validate_suggest(v: Value) -> Result<Map<String, Value>, Issues> {
    let mut issues = Issues::new();
    let Some(mut obj) = root_object(v, &mut issues) else { return Err(issues) };
    match obj.get_mut("paths") {
        None => {}
        Some(Value::Array(list)) => {
            for (i, item) in list.iter_mut().enumerate() {
                match item {
                    Value::String(_) => {}
                    Value::Object(o) => {
                        let path_ok = matches!(o.get("path"), None | Some(Value::String(_)));
                        let media_ok = match o.get("mediaId") {
                            None => true,
                            Some(m) => match coerce_number(m) {
                                Some(n) => {
                                    o.insert("mediaId".into(), Value::Number(n));
                                    true
                                }
                                None => false,
                            },
                        };
                        if !path_ok || !media_ok {
                            issues.push((format!("paths.{i}"), "Invalid input".into()));
                        }
                    }
                    _ => issues.push((format!("paths.{i}"), "Invalid input".into())),
                }
            }
        }
        Some(other) => {
            let other = other.clone();
            issues.push(expected("paths", "array", &other));
        }
    }
    opt_coerce_number(&mut obj, "limit", "", &mut issues);
    opt_coerce_number(&mut obj, "maxWords", "", &mut issues);
    opt_coerce_bool(&mut obj, "excludeExisting", &mut issues);
    opt_record(&obj, "settings", &mut issues);
    opt_coerce_number(&mut obj, "mediaTypeId", "", &mut issues);
    opt_coerce_number(&mut obj, "mediaLimit", "", &mut issues);
    opt_string(&obj, "locale", "", &mut issues);
    for key in ["framesPerVideo", "frameWidth", "topK", "minScore"] {
        opt_coerce_number(&mut obj, key, "", &mut issues);
    }
    opt_coerce_bool(&mut obj, "useLibraryTags", &mut issues);
    opt_coerce_bool(&mut obj, "adultEnrichment", &mut issues);
    for key in ["minOccurrences", "maxLibraryTags", "libraryTagMetaId", "metaId"] {
        opt_coerce_number(&mut obj, key, "", &mut issues);
    }
    if issues.is_empty() {
        Ok(obj)
    } else {
        Err(issues)
    }
}

/// `ParsePathTagsRequestSchema` (passthrough; `paths` defaults to `[]`).
fn validate_parse_path_tags(v: Value) -> Result<Map<String, Value>, Issues> {
    let mut issues = Issues::new();
    let Some(mut obj) = root_object(v, &mut issues) else { return Err(issues) };
    match obj.get("paths") {
        None => {
            obj.insert("paths".into(), Value::Array(Vec::new()));
        }
        Some(Value::Array(list)) => {
            for (i, item) in list.iter().enumerate() {
                let prefix = format!("paths.{i}.");
                match item {
                    Value::Object(o) => {
                        opt_string(o, "path", &prefix, &mut issues);
                        req_number(o, "mediaId", &prefix, &mut issues);
                    }
                    other => issues.push(expected(&format!("paths.{i}"), "object", other)),
                }
            }
        }
        Some(other) => issues.push(expected("paths", "array", other)),
    }
    opt_record(&obj, "settings", &mut issues);
    if issues.is_empty() {
        Ok(obj)
    } else {
        Err(issues)
    }
}

/// `ApplyParseLibraryTagsRequestSchema` (assignment objects strip unknown keys).
fn validate_apply(v: Value) -> Result<Vec<Value>, Issues> {
    let mut issues = Issues::new();
    let Some(obj) = root_object(v, &mut issues) else { return Err(issues) };
    let mut out = Vec::new();
    match obj.get("assignments") {
        None => {}
        Some(Value::Array(list)) => {
            for (i, item) in list.iter().enumerate() {
                let prefix = format!("assignments.{i}.");
                match item {
                    Value::Object(o) => {
                        req_number(o, "mediaId", &prefix, &mut issues);
                        req_number(o, "metaId", &prefix, &mut issues);
                        opt_number(o, "tagId", &prefix, &mut issues);
                        opt_string(o, "tagName", &prefix, &mut issues);
                        match o.get("willCreate") {
                            None | Some(Value::Bool(_)) => {}
                            Some(v) => issues.push(expected(&format!("{prefix}willCreate"), "boolean", v)),
                        }
                        match o.get("synonyms") {
                            None | Some(Value::Null) | Some(Value::String(_)) => {}
                            Some(v) => issues.push(expected(&format!("{prefix}synonyms"), "string", v)),
                        }
                        let mut clean = Map::new();
                        for key in ["mediaId", "metaId", "tagId", "tagName", "willCreate", "synonyms"] {
                            if let Some(v) = o.get(key) {
                                clean.insert(key.into(), v.clone());
                            }
                        }
                        out.push(Value::Object(clean));
                    }
                    other => issues.push(expected(&format!("assignments.{i}"), "object", other)),
                }
            }
        }
        Some(other) => issues.push(expected("assignments", "array", other)),
    }
    if issues.is_empty() {
        Ok(out)
    } else {
        Err(issues)
    }
}

// ---------------------------------------------------------------------------
// suggestTagsFromPaths
// ---------------------------------------------------------------------------


/// Shared body of the GET/POST handler. `query` is `req.query` (validated for
/// GET, raw for POST); `body` is `req.body` (`None` for GET).
async fn suggest(path: String, query: Map<String, Value>, body: Option<Map<String, Value>>) -> Response {
    let (_, root) = databases_root(&path);
    let res = run_blocking(path, move |conn| {
        let body_settings_ml = body
            .as_ref()
            .and_then(|b| b.get("settings"))
            .and_then(|s| s.get("useML"))
            .cloned();
        let use_ml = match query.get("useML") {
            None | Some(Value::Null) => body_settings_ml,
            Some(v) => Some(v.clone()),
        };
        let mut overrides = Map::new();
        if let Some(v) = use_ml {
            overrides.insert("useML".into(), v);
        }
        let settings = ptp::get_parser_settings(conn, &overrides)?;

        let mut paths: Vec<String> = crate::repositories::media::find_paths(conn).map_err(|e| e.to_string())?;
        let mut seen: std::collections::HashSet<String> = paths.iter().map(|p| p.to_lowercase()).collect();
        if let Some(Value::Array(list)) = body.as_ref().and_then(|b| b.get("paths")) {
            for item in list {
                let p = match item {
                    Value::String(_) => Some(item),
                    Value::Object(o) => o.get("path"),
                    _ => None,
                };
                let Some(p) = p.filter(|v| js_boolean(v)) else { continue };
                let s = match p {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                if seen.insert(s.to_lowercase()) {
                    paths.push(s);
                }
            }
        }
        let limit = match query.get("limit") {
            None | Some(Value::Null) => body.as_ref().and_then(|b| b.get("limit")).cloned(),
            Some(v) => Some(v.clone()),
        };
        let max_words = match body.as_ref().and_then(|b| b.get("maxWords")) {
            Some(v) if js_boolean(v) => js_to_number(v),
            _ => 3.0,
        };
        let exclude_existing = match body.as_ref().and_then(|b| b.get("excludeExisting")) {
            Some(Value::Bool(b)) => Some(*b),
            _ => None,
        };
        let opts = ptp::SuggestOptions { limit, max_words, exclude_existing };
        let mut embed = |text: &str| embedding_model::embed_text(&root, text);
        let list = ptp::suggest_tags_from_media(conn, &paths, &settings, &opts, &mut embed)?;
        Ok(ptp::suggestions_response(&list))
    })
    .await;
    respond(res, "Some error occurred while suggesting tags.")
}

/// GET /api/Task/suggestTagsFromPaths (validateQuery)
pub async fn suggest_tags_from_paths_get(RawQuery(raw): RawQuery) -> Response {
    let q = parse_query(&raw);
    let path = query_path(&q);
    let query = match validate_suggest(Value::Object(q)) {
        Ok(v) => v,
        Err(issues) => return http::send_query_validation_error(issues),
    };
    suggest(path, query, None).await
}

/// POST /api/Task/suggestTagsFromPaths (validateBody)
pub async fn suggest_tags_from_paths_post(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    let body = match validate_suggest(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let q = parse_query(&raw);
    let path = query_path(&q);
    suggest(path, q, Some(body)).await
}

// ---------------------------------------------------------------------------
// parsePathTags / status / preview / apply
// ---------------------------------------------------------------------------

/// POST /api/Task/parsePathTags
pub async fn parse_path_tags(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    let body = match validate_parse_path_tags(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("parse path tags");
    }
    let res = run_blocking(q.path, move |conn| ptp::parse_path_tags(conn, &body)).await;
    respond(res, "Some error occurred while parsing tags.")
}

/// GET /api/Task/parseLibraryTagsStatus
pub async fn parse_library_tags_status(RawQuery(raw): RawQuery) -> Response {
    let path = query_path(&parse_query(&raw));
    let res = run_blocking(path, |conn| ptp::parse_library_tags_status(conn)).await;
    respond(res, "Some error occurred while checking parse library tags status.")
}

/// POST /api/Task/streamParseLibraryTagsPreview (NDJSON, no schema)
pub async fn stream_parse_library_tags_preview(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    let path = query_path(&parse_query(&raw));
    let body = parse_body(&body);
    ndjson_stream(move |emit| {
        const MSG: &str = "Some error occurred while parsing library tags.";
        let run = |emit: &mut dyn FnMut(Value) -> bool| -> Result<(), String> {
            let conn = db::open_rw(&path).map_err(|e| e.to_string())?;
            // `req.body?.settings || {}`: objects are truthy; anything else
            // carries no override keys.
            let overrides = match body.get("settings") {
                Some(Value::Object(m)) => m.clone(),
                _ => Map::new(),
            };
            let settings = ptp::get_parser_settings(&conn, &overrides)?;
            let media_ids = match body.get("mediaIds") {
                Some(Value::Array(a)) => {
                    let ids: Vec<f64> =
                        a.iter().map(js_to_number).filter(|id| id.is_finite() && *id > 0.0).collect();
                    if ids.is_empty() {
                        None
                    } else {
                        Some(ids)
                    }
                }
                _ => None,
            };
            ptp::iterate_parse_library_tags_preview(&conn, &settings, media_ids, emit)
        };
        if run(emit).is_err() {
            emit(json!({"type": "error", "message": MSG}));
        }
    })
}

/// POST /api/Task/applyParseLibraryTags (controller `applyParseLibraryTagsPreview`)
pub async fn apply_parse_library_tags(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    let assignments = match validate_apply(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("apply parsed library tags");
    }
    let res = run_blocking(q.path, move |conn| ptp::apply_parse_library_tags(conn, &assignments)).await;
    respond(res, "Some error occurred while applying parsed library tags.")
}

// ---------------------------------------------------------------------------
// parserStatus / downloadParserModel (embeddingModel)
// ---------------------------------------------------------------------------

/// GET /api/Task/parserStatus
pub async fn parser_status(RawQuery(raw): RawQuery) -> Response {
    let path = query_path(&parse_query(&raw));
    let (_, root) = databases_root(&path);
    let res = run_blocking(path, move |conn| {
        let settings = ptp::get_parser_settings(conn, &Map::new()).map_err(|e| e.to_string())?;
        Ok(embedding_model::get_status(&root, settings.use_ml))
    })
    .await;
    respond(res, "Some error occurred while checking parser status.")
}

/// POST /api/Task/downloadParserModel (validateBody BackupNameRequestSchema)
pub async fn download_parser_model(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    if let Err(issues) = validate_backup_name_optional(parse_body(&body)) {
        return http::send_validation_error(issues);
    }
    let path = query_path(&parse_query(&raw));
    let (_, root) = databases_root(&path);
    let res = tokio::task::spawn_blocking(move || {
        embedding_model::load_model(&root)?;
        Ok(embedding_model::get_status(&root, true))
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    respond(res, "Some error occurred while downloading parser model.")
}

/// GET /api/Task/clipModelStatus — `sendOk(getVideoClipTagger().getStatus(db))`.
pub async fn clip_model_status(RawQuery(raw): RawQuery) -> Response {
    let path = query_path(&parse_query(&raw));
    let (_, root) = databases_root(&path);
    let res = tokio::task::spawn_blocking(move || Ok(video_clip_tagger::get_status(&root)))
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
    respond(res, "Some error occurred while checking CLIP model status.")
}

/// POST /api/Task/downloadClipModel (NDJSON) — `validateBody(BackupNameRequestSchema)`
/// then `iteratePreparedModelDownload(prepareClipModel, getStatus, db)`.
pub async fn download_clip_model(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    if let Err(issues) = validate_backup_name_optional(parse_body(&body)) {
        return http::send_validation_error(issues);
    }
    let path = query_path(&parse_query(&raw));
    let (_, root) = databases_root(&path);
    let msg = "Some error occurred while downloading CLIP model.";
    let events = tokio::task::spawn_blocking(move || video_clip_tagger::iterate_prepared_model_download(&root))
        .await
        .unwrap_or_else(|_| vec![json!({"type": "error", "message": msg})]);
    send_ndjson_v8(&events)
}
