//! ThePornDB scraper controller — faithful port (paso 61) of
//! `packages/plugin-adult/src/server/Scraper.controller.js` for the routes in
//! `api/routes/Scraper.routes.js`:
//!
//!   GET  /api/scraper/performers       -> searchPerformers  (query params)
//!   GET  /api/scraper/scenes/status    -> status
//!   POST /api/scraper/scenes/search    (validated) -> searchScenes
//!   POST /api/scraper/scenes/match     (validated) -> matchScenes
//!   POST /api/scraper/scenes/markers   (validated) -> getSceneMarkers
//!   POST /api/scraper/scenes/markers/apply (validated) -> applySceneMarkers
//!   POST /api/scraper/camgirlfinder/search (validated) -> searchCamGirlFinder
//!
//! Every handler first runs the plugin gate (503 when the adult plugin is
//! disabled). The ThePornDB handlers additionally run the API-key gate (503 when
//! no key), while `status` and `searchCamGirlFinder` do not. Error envelopes use
//! `{ message }` (not `{ error }`). The ThePornDB calls live in
//! `services::scraper`, made deterministic in the parity harness via the
//! `TPDB_GRAPHQL_URL` / `TPDB_REST_URL` seams; the CamGirlFinder client lives in
//! `services::camgirlfinder` (seam `CAMGIRLFINDER_API_BASE`) with the result
//! mappers in `services::camgirlfinder_map`. The marker-import write pipeline of
//! `applySceneMarkers` lives in `services::scene_scraper_markers`.
//!
//! `matchScenes` resolves the media oshash like Node: existing value, else hash
//! the file on disk (`computeOshashForPath`) and persist it (see below).

use axum::body::Bytes;
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::db;
use crate::http;
use crate::repositories::media as media_repo;
use crate::repositories::meta as meta_repo;
use crate::repositories::scene_identifications as identifications_repo;
use crate::repositories::video_metadata as video_metadata_repo;
use crate::services::scene_match;
use crate::services::camgirlfinder;
use crate::services::camgirlfinder_map;
use crate::services::scene_scraper_markers;
use crate::services::oshash_backfill;
use crate::services::scraper;
use crate::validation::{self, js_string_to_number, type_name};
use std::collections::HashMap;

type Issues = Vec<(String, String)>;

#[derive(Deserialize)]
pub struct ReadQuery {
    pub path: String,
}

#[derive(Deserialize)]
pub struct PerformersQuery {
    pub path: String,
    pub q: Option<String>,
    pub gender: Option<String>,
    pub page: Option<String>,
    pub per_page: Option<String>,
    #[serde(rename = "perPage")]
    pub per_page_camel: Option<String>,
}

fn msg(status: StatusCode, message: &str) -> Response {
    http::send_json(status, &json!({ "message": message }))
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

// ---------------------------------------------------------------------------
// parseLimit / parsePage
// ---------------------------------------------------------------------------

/// `Number(value)` for an optional query-string param: None when absent.
fn num_of_query(v: &Option<String>) -> Option<f64> {
    v.as_deref().map(|s| js_string_to_number(s).unwrap_or(f64::NAN))
}

/// `Number(value)` for an optional validated body value: None when absent.
fn num_of_body(v: Option<&Value>) -> Option<f64> {
    v.map(scraper_js_number)
}

/// `parseLimit(value, fallback)`: `value == null ? fallback : Number(value)`,
/// then `Number.isFinite` guard and clamp to [1, 50]. `coerced` is
/// `None` for `value == null`, else `Some(Number(value))`.
fn parse_limit(coerced: Option<f64>, fallback: f64) -> f64 {
    let limit = coerced.unwrap_or(fallback);
    if !limit.is_finite() {
        return fallback;
    }
    limit.max(1.0).min(50.0)
}

/// `parsePage(value, fallback)`: clamp to `Math.max(1, Math.floor(page))`.
fn parse_page(coerced: Option<f64>, fallback: f64) -> f64 {
    let page = coerced.unwrap_or(fallback);
    if !page.is_finite() {
        return fallback;
    }
    page.floor().max(1.0)
}

/// `Number(value)` for the JSON types a validated body field can hold.
fn scraper_js_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => js_string_to_number(s).unwrap_or(f64::NAN),
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::Null => 0.0,
        Value::Array(a) => match a.len() {
            0 => 0.0,
            1 => scraper_js_number(&a[0]),
            _ => f64::NAN,
        },
        Value::Object(_) => f64::NAN,
    }
}

/// `String(value || '').trim()` for a query-string param.
fn trimmed_query(v: &Option<String>) -> String {
    match v {
        Some(s) if !s.is_empty() => s.trim().to_string(),
        _ => String::new(),
    }
}

/// `String(value || '').trim()` for a validated body value.
fn trimmed_body(v: Option<&Value>) -> String {
    match v {
        Some(x) if scraper::value_truthy(x) => js_string(x).trim().to_string(),
        _ => String::new(),
    }
}

/// `String(value)` for a scalar (used after a truthiness check).
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".to_string(),
        Value::Number(n) => validation::js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------------
// Gates
// ---------------------------------------------------------------------------

/// Open the library named by `?path=`.
fn open_db(path: &str) -> Result<db::DbConn, Response> {
    db::open_rw(path).map_err(|e| http::send_server_error(e.to_string()))
}

/// 503 when the adult plugin is disabled.
fn reject_if_plugin_disabled(conn: &rusqlite::Connection) -> Option<Response> {
    if scraper::is_adult_plugin_enabled(conn) {
        None
    } else {
        Some(msg(
            StatusCode::SERVICE_UNAVAILABLE,
            scraper::adult_plugin_disabled_message(),
        ))
    }
}

/// 503 when no ThePornDB API key is configured.
fn reject_if_key_missing(conn: &rusqlite::Connection) -> Option<Response> {
    if scraper::is_tpdb_configured(conn) {
        None
    } else {
        Some(msg(
            StatusCode::SERVICE_UNAVAILABLE,
            scraper::tpdb_key_missing_message(),
        ))
    }
}

// ---------------------------------------------------------------------------
// validateBody ports
// ---------------------------------------------------------------------------

fn root_object(body: &Value) -> Result<&Map<String, Value>, Issues> {
    match body {
        Value::Object(m) => Ok(m),
        other => Err(vec![(
            "(root)".into(),
            format!("Expected object, received {}", type_name(other)),
        )]),
    }
}

/// `z.string().trim().min(1)` for a REQUIRED key: missing -> "Required";
/// non-string -> type issue; whitespace/empty (after trim) -> min(1) message.
fn validate_required_trimmed_min1(obj: &Map<String, Value>, key: &str, issues: &mut Issues) {
    match obj.get(key) {
        None => issues.push((key.into(), "Required".into())),
        Some(Value::String(s)) => {
            if s.trim().is_empty() {
                issues.push((
                    key.into(),
                    "String must contain at least 1 character(s)".into(),
                ));
            }
        }
        Some(other) => issues.push((
            key.into(),
            format!("Expected string, received {}", type_name(other)),
        )),
    }
}

/// `optionalCoercedNumberSchema` = `z.coerce.number().optional()`: absence ok;
/// a present value that coerces to NaN (objects/arrays, non-numeric strings) ->
/// "Expected number, received nan".
fn validate_optional_coerced_number(obj: &Map<String, Value>, key: &str, issues: &mut Issues) {
    if let Some(v) = obj.get(key) {
        if validation::coerce_number(v).is_none() {
            issues.push((key.into(), "Expected number, received nan".into()));
        }
    }
}

/// `SceneSearchRequestSchema` = `{ query: string.trim.min(1), limit:
/// optionalCoercedNumber }.passthrough()`.
fn validate_scene_search(body: &Value) -> Result<(), Issues> {
    let obj = root_object(body)?;
    let mut issues: Issues = Vec::new();
    validate_required_trimmed_min1(obj, "query", &mut issues);
    validate_optional_coerced_number(obj, "limit", &mut issues);
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

/// `SceneMatchRequestSchema` = `{ mediaId: union(number, string), query:
/// string.trim.optional, limit: optionalCoercedNumber }.passthrough()`.
fn validate_scene_match(body: &Value) -> Result<(), Issues> {
    let obj = root_object(body)?;
    let mut issues: Issues = Vec::new();
    // Required union; a missing or non-(number|string) value fails the union
    // with a single "Invalid input".
    match obj.get("mediaId") {
        Some(v) if v.is_number() || v.is_string() => {}
        _ => issues.push(("mediaId".into(), "Invalid input".into())),
    }
    // query: optional trimmed string (no min).
    if let Some(v) = obj.get("query") {
        if !v.is_string() {
            issues.push((
                "query".into(),
                format!("Expected string, received {}", type_name(v)),
            ));
        }
    }
    validate_optional_coerced_number(obj, "limit", &mut issues);
    // skipFingerprint: z.boolean().optional()
    if let Some(v) = obj.get("skipFingerprint") {
        if !v.is_boolean() {
            issues.push((
                "skipFingerprint".into(),
                format!("Expected boolean, received {}", type_name(v)),
            ));
        }
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

/// `z.array(...).min(min).max(max)`: length issues come before element issues.
/// Returns the array when the value is one.
fn validate_array_len<'a>(
    obj: &'a Map<String, Value>,
    key: &str,
    min: usize,
    max: usize,
    issues: &mut Issues,
) -> Option<&'a Vec<Value>> {
    match obj.get(key) {
        None => {
            issues.push((key.into(), "Required".into()));
            None
        }
        Some(Value::Array(a)) => {
            if a.len() < min {
                issues.push((key.into(), format!("Array must contain at least {min} element(s)")));
            }
            if a.len() > max {
                issues.push((key.into(), format!("Array must contain at most {max} element(s)")));
            }
            Some(a)
        }
        Some(other) => {
            issues.push((key.into(), format!("Expected array, received {}", type_name(other))));
            None
        }
    }
}

/// `SceneMatchBatchRequestSchema` = `{ mediaIds: z.array(union(number, string))
/// .min(1).max(50) }.passthrough()`.
fn validate_scene_match_batch(body: &Value) -> Result<(), Issues> {
    let obj = root_object(body)?;
    let mut issues: Issues = Vec::new();
    if let Some(ids) = validate_array_len(obj, "mediaIds", 1, 50, &mut issues) {
        for (i, v) in ids.iter().enumerate() {
            if !(v.is_number() || v.is_string()) {
                issues.push((format!("mediaIds.{i}"), "Invalid input".into()));
            }
        }
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

/// `z.enum([...])` (required) or `z.enum([...]).nullable().optional()`.
fn validate_item_enum(
    item: &Map<String, Value>,
    key: &str,
    prefix: &str,
    allowed: &[&str],
    required: bool,
    issues: &mut Issues,
) {
    let expected = allowed.iter().map(|a| format!("'{a}'")).collect::<Vec<_>>().join(" | ");
    let path = format!("{prefix}.{key}");
    match item.get(key) {
        None if required => issues.push((path, "Required".into())),
        None => {}
        Some(Value::Null) if !required => {}
        Some(Value::String(s)) if allowed.contains(&s.as_str()) => {}
        Some(Value::String(s)) => issues.push((
            path,
            format!("Invalid enum value. Expected {expected}, received '{s}'"),
        )),
        Some(other) => issues.push((path, format!("Expected {expected}, received {}", type_name(other)))),
    }
}

/// `SceneIdentificationsRequestSchema` = `{ items: z.array(z.object({ mediaId:
/// union(number, string), status: enum('matched','not_found'), sceneId:
/// string.trim.min(1).nullable.optional, method: enum(oshash|search|review|manual)
/// .nullable.optional, confidence: number.min(0).max(1).nullable.optional
/// }).passthrough()).min(1).max(500) }.passthrough()`.
fn validate_scene_identifications(body: &Value) -> Result<(), Issues> {
    let obj = root_object(body)?;
    let mut issues: Issues = Vec::new();
    if let Some(items) = validate_array_len(obj, "items", 1, 500, &mut issues) {
        for (i, v) in items.iter().enumerate() {
            let prefix = format!("items.{i}");
            let item = match v {
                Value::Object(m) => m,
                other => {
                    issues.push((prefix, format!("Expected object, received {}", type_name(other))));
                    continue;
                }
            };
            match item.get("mediaId") {
                Some(v) if v.is_number() || v.is_string() => {}
                _ => issues.push((format!("{prefix}.mediaId"), "Invalid input".into())),
            }
            validate_item_enum(item, "status", &prefix, &["matched", "not_found"], true, &mut issues);
            match item.get("sceneId") {
                None | Some(Value::Null) => {}
                Some(Value::String(s)) => {
                    if s.trim().is_empty() {
                        issues.push((
                            format!("{prefix}.sceneId"),
                            "String must contain at least 1 character(s)".into(),
                        ));
                    }
                }
                Some(other) => issues.push((
                    format!("{prefix}.sceneId"),
                    format!("Expected string, received {}", type_name(other)),
                )),
            }
            validate_item_enum(
                item,
                "method",
                &prefix,
                &["oshash", "search", "review", "manual"],
                false,
                &mut issues,
            );
            match item.get("confidence") {
                None | Some(Value::Null) => {}
                Some(Value::Number(n)) => {
                    let f = n.as_f64().unwrap_or(f64::NAN);
                    if f < 0.0 {
                        issues.push((
                            format!("{prefix}.confidence"),
                            "Number must be greater than or equal to 0".into(),
                        ));
                    }
                    if f > 1.0 {
                        issues.push((
                            format!("{prefix}.confidence"),
                            "Number must be less than or equal to 1".into(),
                        ));
                    }
                }
                Some(other) => issues.push((
                    format!("{prefix}.confidence"),
                    format!("Expected number, received {}", type_name(other)),
                )),
            }
        }
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

/// `SceneMarkersRequestSchema` = `{ sceneId: string.trim.min(1) }.passthrough()`.
fn validate_scene_markers(body: &Value) -> Result<(), Issues> {
    let obj = root_object(body)?;
    let mut issues: Issues = Vec::new();
    validate_required_trimmed_min1(obj, "sceneId", &mut issues);
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

/// `SceneMarkersApplyRequestSchema` = `{ sceneId: string.trim.min(1), mediaId:
/// union(number, string), merge: enum('merge','replace').optional(),
/// markerMetaId: union(number, string).nullable().optional() }.passthrough()`.
/// Issues follow schema key order: sceneId, mediaId, merge, markerMetaId.
fn validate_scene_markers_apply(body: &Value) -> Result<(), Issues> {
    let obj = root_object(body)?;
    let mut issues: Issues = Vec::new();
    validate_required_trimmed_min1(obj, "sceneId", &mut issues);
    // mediaId: required union; missing or non-(number|string) -> "Invalid input".
    match obj.get("mediaId") {
        Some(v) if v.is_number() || v.is_string() => {}
        _ => issues.push(("mediaId".into(), "Invalid input".into())),
    }
    // merge: optional enum; `undefined`/absent ok, any other value validated.
    if let Some(v) = obj.get("merge") {
        match v {
            Value::String(s) if s == "merge" || s == "replace" => {}
            Value::String(s) => issues.push((
                "merge".into(),
                format!("Invalid enum value. Expected 'merge' | 'replace', received '{s}'"),
            )),
            other => issues.push((
                "merge".into(),
                format!("Expected 'merge' | 'replace', received {}", type_name(other)),
            )),
        }
    }
    // markerMetaId: nullable optional union; absent/null ok, non-(number|string)
    // (and non-null) -> "Invalid input".
    match obj.get("markerMetaId") {
        None | Some(Value::Null) => {}
        Some(v) if v.is_number() || v.is_string() => {}
        Some(_) => issues.push(("markerMetaId".into(), "Invalid input".into())),
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

/// `CamGirlFinderSearchRequestSchema` = `{ mode: enum('face','name').optional,
/// query/cropPath/imageUrl/platform/gender: string.trim.optional, includeSimilar:
/// boolean.optional, limit: optionalCoercedNumber }.passthrough()`. Issues follow
/// schema key order.
fn validate_cam_girl_finder_search(body: &Value) -> Result<(), Issues> {
    let obj = root_object(body)?;
    let mut issues: Issues = Vec::new();
    // mode: optional enum('face','name').
    if let Some(v) = obj.get("mode") {
        match v {
            Value::String(s) if s == "face" || s == "name" => {}
            Value::String(s) => issues.push((
                "mode".into(),
                format!("Invalid enum value. Expected 'face' | 'name', received '{s}'"),
            )),
            other => issues.push((
                "mode".into(),
                format!("Expected 'face' | 'name', received {}", type_name(other)),
            )),
        }
    }
    // five optional trimmed strings.
    for key in ["query", "cropPath", "imageUrl", "platform", "gender"] {
        if let Some(v) = obj.get(key) {
            if !v.is_string() {
                issues.push((
                    key.into(),
                    format!("Expected string, received {}", type_name(v)),
                ));
            }
        }
    }
    // includeSimilar: optional boolean.
    if let Some(v) = obj.get("includeSimilar") {
        if !v.is_boolean() {
            issues.push((
                "includeSimilar".into(),
                format!("Expected boolean, received {}", type_name(v)),
            ));
        }
    }
    validate_optional_coerced_number(obj, "limit", &mut issues);
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

/// Controller-level `markerMetaId` parse: `raw != null && raw !== ''` then
/// `Number(raw)`, kept only when finite and `> 0` (otherwise null). The service's
/// `parseMarkerMetaId` applies the same guard again, so this is idempotent.
fn parse_marker_meta_id(raw: Option<&Value>) -> Option<f64> {
    match raw {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.is_empty() => None,
        Some(v) => {
            let n = scraper_js_number(v);
            if n.is_finite() && n > 0.0 {
                Some(n)
            } else {
                None
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// GET /api/scraper/performers
pub async fn search_performers(Query(q): Query<PerformersQuery>) -> Response {
    let conn = match open_db(&q.path) {
        Ok(c) => c,
        Err(r) => return r,
    };
    if let Some(r) = reject_if_plugin_disabled(&conn) {
        return r;
    }
    if let Some(r) = reject_if_key_missing(&conn) {
        return r;
    }
    let (key, _src) = scraper::resolve_tpdb_api_key(&conn);
    let qv = trimmed_query(&q.q);
    let gender = trimmed_query(&q.gender);
    let page = parse_page(num_of_query(&q.page), 1.0);
    // perPage = parseLimit(query.per_page ?? query.perPage, 24): `??` is nullish,
    // so an empty string "" uses per_page (coerces to 0 -> clamped to 1).
    let per_src = if q.per_page.is_some() {
        &q.per_page
    } else {
        &q.per_page_camel
    };
    let per_page = parse_limit(num_of_query(per_src), 24.0);
    match scraper::search_tpdb_performers(&key, &qv, &gender, Some(page), Some(per_page)).await {
        Ok(payload) => http::send_ok_raw(scraper::v8_stringify(&payload)),
        Err(e) => msg(
            StatusCode::INTERNAL_SERVER_ERROR,
            &error_or_default(&e, "Failed to search performers on ThePornDB."),
        ),
    }
}

/// GET /api/scraper/scenes/status
pub async fn status(Query(q): Query<ReadQuery>) -> Response {
    let conn = match open_db(&q.path) {
        Ok(c) => c,
        Err(r) => return r,
    };
    if let Some(r) = reject_if_plugin_disabled(&conn) {
        return r;
    }
    let (_key, source) = scraper::resolve_tpdb_api_key(&conn);
    let source_val = match source {
        Some(s) => Value::String(s.to_string()),
        None => Value::Null,
    };
    http::send_json(
        StatusCode::OK,
        &json!({ "configured": source.is_some(), "source": source_val }),
    )
}

/// POST /api/scraper/scenes/search
pub async fn search_scenes(Query(q): Query<ReadQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    if let Err(issues) = validate_scene_search(&body) {
        return http::send_validation_error(issues);
    }
    let conn = match open_db(&q.path) {
        Ok(c) => c,
        Err(r) => return r,
    };
    if let Some(r) = reject_if_plugin_disabled(&conn) {
        return r;
    }
    if let Some(r) = reject_if_key_missing(&conn) {
        return r;
    }
    let (key, _src) = scraper::resolve_tpdb_api_key(&conn);
    let query = trimmed_body(body.get("query"));
    if query.is_empty() {
        return msg(StatusCode::BAD_REQUEST, "query is required");
    }
    let limit = parse_limit(num_of_body(body.get("limit")), 24.0);
    match scraper::search_tpdb_scenes(&key, &query, limit).await {
        Ok(scenes) => http::send_ok_raw(scraper::v8_stringify(
            &json!({ "matchMethod": "search", "data": scenes }),
        )),
        Err(e) => msg(
            StatusCode::INTERNAL_SERVER_ERROR,
            &error_or_default(&e, "Failed to search scenes on ThePornDB."),
        ),
    }
}

/// POST /api/scraper/scenes/match
pub async fn match_scenes(Query(q): Query<ReadQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    if let Err(issues) = validate_scene_match(&body) {
        return http::send_validation_error(issues);
    }
    let conn = match open_db(&q.path) {
        Ok(c) => c,
        Err(r) => return r,
    };
    if let Some(r) = reject_if_plugin_disabled(&conn) {
        return r;
    }
    if let Some(r) = reject_if_key_missing(&conn) {
        return r;
    }
    let (key, _src) = scraper::resolve_tpdb_api_key(&conn);
    let media_num = scraper_js_number(body.get("mediaId").unwrap_or(&Value::Null));
    let query = trimmed_body(body.get("query"));
    let limit = parse_limit(num_of_body(body.get("limit")), 24.0);
    if !media_num.is_finite() || media_num <= 0.0 {
        return msg(StatusCode::BAD_REQUEST, "mediaId is required");
    }
    // Node binds Number(mediaId) to `WHERE id = ?`; a non-integer never matches an
    // INTEGER id, so only an integral value can resolve a row.
    let media = if media_num.fract() == 0.0 {
        match media_repo::find_by_id(&conn, media_num as i64) {
            Ok(m) => m,
            Err(e) => return http::send_server_error(e.to_string()),
        }
    } else {
        None
    };
    let media = match media {
        Some(m) => m,
        None => return msg(StatusCode::NOT_FOUND, "Media not found"),
    };
    let fail = |e: String| {
        msg(
            StatusCode::INTERNAL_SERVER_ERROR,
            &error_or_default(&e, "Failed to match scenes on ThePornDB."),
        )
    };
    let oshash = resolve_media_oshash(&conn, &media);
    let skip_fingerprint = matches!(body.get("skipFingerprint"), Some(Value::Bool(true)));
    let hash_scenes: Vec<Value> = match &oshash {
        Some(h) if !skip_fingerprint => match scraper::find_tpdb_scenes_by_oshash(&key, h).await {
            Ok(s) => s,
            Err(e) => return fail(e),
        },
        _ => Vec::new(),
    };
    // scenes.slice(0, limit): Array.slice truncates a fractional end toward zero.
    let take = if limit.is_finite() && limit > 0.0 {
        limit as usize
    } else {
        0
    };
    let oshash_val = match oshash {
        Some(h) => Value::String(h),
        None => Value::Null,
    };
    if !hash_scenes.is_empty() {
        let data: Vec<Value> = hash_scenes.into_iter().take(take).collect();
        return http::send_ok_raw(scraper::v8_stringify(&json!({
            "matchMethod": "oshash",
            "oshash": oshash_val,
            "data": data,
        })));
    }
    // No fingerprint hit: search by the parsed file name and rank by confidence.
    let parsed = scene_match::parse_media_filename(&media);
    let mut found: Vec<Value> = Vec::new();
    for term in scene_match::build_scene_search_terms(&parsed, &query) {
        found = match scraper::search_tpdb_scenes(&key, &term, limit).await {
            Ok(s) => s,
            Err(e) => return fail(e),
        };
        if !found.is_empty() {
            break;
        }
    }
    // videoMetaRepo.findByMediaId(mediaId)?.duration, then Number(...) in the scorer.
    let duration_sec = match video_metadata_repo::find_by_media_id(&conn, media_num as i64) {
        Ok(Value::Object(row)) => match row.get("duration") {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
            Some(Value::Null) => 0.0,
            _ => f64::NAN,
        },
        Ok(_) => f64::NAN,
        Err(e) => return fail(e.to_string()),
    };
    let (data, matches, auto) = scene_match::rank_text_matches(found, &parsed, duration_sec, take);
    http::send_ok_raw(scraper::v8_stringify(&json!({
        "matchMethod": "search",
        "oshash": oshash_val,
        "data": data,
        "matches": matches,
        "autoApplySceneId": auto,
    })))
}

/// POST /api/scraper/scenes/match-batch
pub async fn match_scenes_batch(Query(q): Query<ReadQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    if let Err(issues) = validate_scene_match_batch(&body) {
        return http::send_validation_error(issues);
    }
    let conn = match open_db(&q.path) {
        Ok(c) => c,
        Err(r) => return r,
    };
    if let Some(r) = reject_if_plugin_disabled(&conn) {
        return r;
    }
    if let Some(r) = reject_if_key_missing(&conn) {
        return r;
    }
    let fail = |e: String| {
        msg(
            StatusCode::INTERNAL_SERVER_ERROR,
            &error_or_default(&e, "Failed to match scenes on ThePornDB."),
        )
    };
    let (key, _src) = scraper::resolve_tpdb_api_key(&conn);
    // [...new Set(mediaIds.map(Number))].filter(finite && > 0).slice(0, 50)
    let mut ids: Vec<f64> = Vec::new();
    for v in body.get("mediaIds").and_then(Value::as_array).into_iter().flatten() {
        let n = scraper_js_number(v);
        if !ids.iter().any(|x| *x == n || (x.is_nan() && n.is_nan())) {
            ids.push(n);
        }
    }
    let ids: Vec<f64> = ids.into_iter().filter(|n| n.is_finite() && *n > 0.0).take(50).collect();
    if ids.is_empty() {
        return msg(StatusCode::BAD_REQUEST, "mediaIds is required");
    }
    let mut hashes: Vec<(f64, String)> = Vec::new();
    let mut unknown: Vec<f64> = Vec::new();
    for id in ids {
        let media = if id.fract() == 0.0 {
            match media_repo::find_by_id(&conn, id as i64) {
                Ok(m) => m,
                Err(e) => return fail(e.to_string()),
            }
        } else {
            None
        };
        match media.and_then(|m| resolve_media_oshash(&conn, &m)) {
            Some(h) => hashes.push((id, h)),
            None => unknown.push(id),
        }
    }
    // `groups = hashes.length ? findTpdbScenesByOshashBatch(...) : []`
    let groups: Option<Vec<Value>> = if hashes.is_empty() {
        Some(Vec::new())
    } else {
        let list: Vec<String> = hashes.iter().map(|(_, h)| h.clone()).collect();
        match scraper::find_tpdb_scenes_by_oshash_batch(&key, &list).await {
            Ok(g) => g,
            Err(e) => return fail(e),
        }
    };
    let num = |n: f64| -> Value {
        if n.fract() == 0.0 && n.abs() < 9.0e15 {
            json!(n as i64)
        } else {
            json!(n)
        }
    };
    let mut results: Vec<Value> = Vec::new();
    for (i, (id, h)) in hashes.into_iter().enumerate() {
        let data = match &groups {
            Some(g) => g.get(i).cloned().unwrap_or(Value::Null),
            None => Value::Null,
        };
        results.push(json!({ "mediaId": num(id), "oshash": h, "data": data }));
    }
    for id in unknown {
        results.push(json!({ "mediaId": num(id), "oshash": Value::Null, "data": Value::Null }));
    }
    http::send_ok_raw(scraper::v8_stringify(&json!({ "results": results })))
}

/// POST /api/scraper/scenes/identifications
pub async fn record_identifications(Query(q): Query<ReadQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    if let Err(issues) = validate_scene_identifications(&body) {
        return http::send_validation_error(issues);
    }
    let conn = match open_db(&q.path) {
        Ok(c) => c,
        Err(r) => return r,
    };
    if let Some(r) = reject_if_plugin_disabled(&conn) {
        return r;
    }
    let fail = |e: String| {
        msg(
            StatusCode::INTERNAL_SERVER_ERROR,
            &error_or_default(&e, "Failed to record scene lookups."),
        )
    };
    let mut items: Vec<identifications_repo::IdentificationItem> = Vec::new();
    for item in body.get("items").and_then(Value::as_array).into_iter().flatten() {
        let media_id = scraper_js_number(item.get("mediaId").unwrap_or(&Value::Null));
        // A non-integer id never matches an INTEGER row (findById filters it out).
        if !media_id.is_finite() || media_id <= 0.0 || media_id.fract() != 0.0 {
            continue;
        }
        match media_repo::find_by_id(&conn, media_id as i64) {
            Ok(Some(_)) => {}
            Ok(None) => continue,
            Err(e) => return fail(e.to_string()),
        }
        let matched = item.get("status").and_then(Value::as_str) == Some("matched");
        let scene_id = match item.get("sceneId") {
            // z.string().trim() hands the trimmed value to the controller.
            Some(Value::String(s)) if matched => Some(s.trim().to_string()),
            _ => None,
        };
        items.push(identifications_repo::IdentificationItem {
            media_id: media_id as i64,
            status: if matched { "matched" } else { "not_found" },
            scene_id,
            method: item.get("method").and_then(Value::as_str).map(str::to_string),
            confidence: item.get("confidence").and_then(Value::as_f64),
        });
    }
    let checked_at = match crate::timestamps::now_iso(&conn) {
        Ok(t) => t,
        Err(e) => return fail(e.to_string()),
    };
    if let Err(e) = identifications_repo::upsert_many(&conn, TPDB_PROVIDER, &items, &checked_at) {
        return fail(e.to_string());
    }
    http::send_ok(&json!({ "recorded": items.len() }))
}

#[derive(Deserialize)]
pub struct IdentificationQuery {
    pub path: String,
    #[serde(rename = "mediaTypeId")]
    pub media_type_id: Option<String>,
    #[serde(rename = "includeNotFound")]
    pub include_not_found: Option<String>,
}

/// `Number(query.mediaTypeId)` (absent -> NaN).
fn query_media_type_id(v: &Option<String>) -> f64 {
    match v {
        Some(s) => js_string_to_number(s).unwrap_or(f64::NAN),
        None => f64::NAN,
    }
}

/// GET /api/scraper/scenes/unidentified
pub async fn get_unidentified(Query(q): Query<IdentificationQuery>) -> Response {
    let conn = match open_db(&q.path) {
        Ok(c) => c,
        Err(r) => return r,
    };
    if let Some(r) = reject_if_plugin_disabled(&conn) {
        return r;
    }
    let media_type_id = query_media_type_id(&q.media_type_id);
    if !media_type_id.is_finite() || media_type_id <= 0.0 {
        return msg(StatusCode::BAD_REQUEST, "mediaTypeId is required");
    }
    let include_not_found = q.include_not_found.as_deref() == Some("1");
    match identifications_repo::find_unidentified_media_ids(&conn, TPDB_PROVIDER, media_type_id, include_not_found) {
        Ok(ids) => http::send_ok(&json!({ "ids": ids })),
        Err(e) => msg(
            StatusCode::INTERNAL_SERVER_ERROR,
            &error_or_default(&e.to_string(), "Failed to list unidentified media."),
        ),
    }
}

/// GET /api/scraper/scenes/identification-stats
pub async fn get_identification_stats(Query(q): Query<IdentificationQuery>) -> Response {
    let conn = match open_db(&q.path) {
        Ok(c) => c,
        Err(r) => return r,
    };
    if let Some(r) = reject_if_plugin_disabled(&conn) {
        return r;
    }
    let media_type_id = query_media_type_id(&q.media_type_id);
    let scoped = (media_type_id.is_finite() && media_type_id > 0.0).then_some(media_type_id);
    match identifications_repo::get_stats(&conn, TPDB_PROVIDER, scoped) {
        Ok(v) => http::send_ok(&v),
        Err(e) => msg(
            StatusCode::INTERNAL_SERVER_ERROR,
            &error_or_default(&e.to_string(), "Failed to read identification statistics."),
        ),
    }
}

/// `SCENE_PROVIDER_TPDB`.
const TPDB_PROVIDER: &str = "tpdb";

/// POST /api/scraper/scenes/markers
pub async fn get_scene_markers(Query(q): Query<ReadQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    if let Err(issues) = validate_scene_markers(&body) {
        return http::send_validation_error(issues);
    }
    let conn = match open_db(&q.path) {
        Ok(c) => c,
        Err(r) => return r,
    };
    if let Some(r) = reject_if_plugin_disabled(&conn) {
        return r;
    }
    if let Some(r) = reject_if_key_missing(&conn) {
        return r;
    }
    let (key, _src) = scraper::resolve_tpdb_api_key(&conn);
    let scene_id = trimmed_body(body.get("sceneId"));
    if scene_id.is_empty() {
        return msg(StatusCode::BAD_REQUEST, "sceneId is required");
    }
    match scraper::fetch_tpdb_scene_markers(&key, &scene_id).await {
        Ok(markers) => {
            http::send_ok_raw(scraper::v8_stringify(&json!({ "data": markers })))
        }
        Err(e) => msg(
            StatusCode::INTERNAL_SERVER_ERROR,
            &error_or_default(&e, "Failed to fetch scene markers from ThePornDB."),
        ),
    }
}

/// POST /api/scraper/scenes/markers/apply
pub async fn apply_scene_markers(Query(q): Query<ReadQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    if let Err(issues) = validate_scene_markers_apply(&body) {
        return http::send_validation_error(issues);
    }
    let conn = match open_db(&q.path) {
        Ok(c) => c,
        Err(r) => return r,
    };
    if let Some(r) = reject_if_plugin_disabled(&conn) {
        return r;
    }
    if let Some(r) = reject_if_key_missing(&conn) {
        return r;
    }
    // Handler-body parsing (mirrors applySceneMarkers before the service call).
    let scene_id = trimmed_body(body.get("sceneId"));
    let media_num = scraper_js_number(body.get("mediaId").unwrap_or(&Value::Null));
    let merge = if body.get("merge") == Some(&Value::String("replace".to_string())) {
        "replace"
    } else {
        "merge"
    };
    if scene_id.is_empty() {
        return msg(StatusCode::BAD_REQUEST, "sceneId is required");
    }
    if !media_num.is_finite() || media_num <= 0.0 {
        return msg(StatusCode::BAD_REQUEST, "mediaId is required");
    }
    let marker_meta_id = parse_marker_meta_id(body.get("markerMetaId"));

    // --- applyTpdbSceneMarkersToMedia, pre-fetch (sync) checks ---------------
    // media: Number(mediaId) binds to an INTEGER id, so a non-integer never
    // matches a row. A missing media throws 'Media not found' (caught -> 500).
    let media = if media_num.fract() == 0.0 {
        match media_repo::find_by_id(&conn, media_num as i64) {
            Ok(m) => m,
            Err(e) => return http::send_server_error(e.to_string()),
        }
    } else {
        None
    };
    if media.is_none() {
        return msg(StatusCode::INTERNAL_SERVER_ERROR, "Media not found");
    }
    // markerMeta must exist and be a tag category (`type` === 'array').
    if let Some(meta_id) = marker_meta_id {
        let meta = if meta_id.fract() == 0.0 {
            match meta_repo::find_by_id(&conn, meta_id as i64) {
                Ok(m) => m,
                Err(e) => return http::send_server_error(e.to_string()),
            }
        } else {
            None
        };
        let is_array = match &meta {
            Some(m) => {
                let t = match m.get("type") {
                    Some(v) if scraper::value_truthy(v) => js_string(v),
                    _ => String::new(),
                };
                t.to_lowercase() == "array"
            }
            None => false,
        };
        if !is_array {
            return msg(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Selected marker meta must be a tag category",
            );
        }
    }

    let (key, _src) = scraper::resolve_tpdb_api_key(&conn);
    // `db.path` is the library directory (holds the sqlite file + media/); the
    // connection is opened by its sqlite path, so the library dir is its parent.
    let lib_dir = std::path::Path::new(&q.path)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    // Drop the connection before the network await (a rusqlite Connection is not
    // held across `.await`), then reopen for the database mutations.
    drop(conn);

    let markers = match scraper::fetch_tpdb_scene_markers(&key, &scene_id).await {
        Ok(m) => m,
        Err(e) => {
            return msg(
                StatusCode::INTERNAL_SERVER_ERROR,
                &error_or_default(&e, "Failed to import scene markers."),
            )
        }
    };
    if markers.is_empty() {
        return http::send_ok_raw(scraper::v8_stringify(
            &json!({ "imported": 0, "skipped": 0, "total": 0 }),
        ));
    }

    let conn = match open_db(&q.path) {
        Ok(c) => c,
        Err(r) => return r,
    };
    let media_id = media_num as i64;
    match scene_scraper_markers::apply_markers_sync(
        &conn,
        &lib_dir,
        media_id,
        merge,
        marker_meta_id,
        &markers,
    ) {
        Ok(result) => http::send_ok_raw(scraper::v8_stringify(&result)),
        Err(e) => msg(
            StatusCode::INTERNAL_SERVER_ERROR,
            &error_or_default(&e.to_string(), "Failed to import scene markers."),
        ),
    }
}

// ---------------------------------------------------------------------------
// camgirlfinder/search helpers
// ---------------------------------------------------------------------------

/// Insert `key` only when the value is present (JS `undefined` is omitted by
/// `JSON.stringify`; an explicit `null` is kept).
fn put_opt(m: &mut Map<String, Value>, key: &str, v: Option<Value>) {
    if let Some(val) = v {
        m.insert(key.to_string(), val);
    }
}

/// `String(value || '')` (no trim).
fn js_string_or_empty(v: Option<&Value>) -> String {
    match v {
        Some(x) if scraper::value_truthy(x) => js_string(x),
        _ => String::new(),
    }
}

/// `String(value)` template/`String()` coercion: `undefined` -> "undefined",
/// `null` -> "null".
fn js_string_coerce(v: Option<&Value>) -> String {
    match v {
        None => "undefined".to_string(),
        Some(Value::Null) => "null".to_string(),
        Some(x) => js_string(x),
    }
}

/// POST /api/scraper/camgirlfinder/search
pub async fn search_cam_girl_finder(Query(q): Query<ReadQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    if let Err(issues) = validate_cam_girl_finder_search(&body) {
        return http::send_validation_error(issues);
    }
    // Plugin gate (503) — no API-key gate for this route.
    let conn = match open_db(&q.path) {
        Ok(c) => c,
        Err(r) => return r,
    };
    if let Some(r) = reject_if_plugin_disabled(&conn) {
        return r;
    }
    // `db.path` is the library directory (the parent of the sqlite file); the
    // connection is not needed past the gate, so drop it before any await.
    let db_path = std::path::Path::new(&q.path)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    drop(conn);

    let query = trimmed_body(body.get("query"));
    let crop_path = trimmed_body(body.get("cropPath"));
    let image_url = trimmed_body(body.get("imageUrl"));
    let platform = trimmed_body(body.get("platform"));
    let gender = trimmed_body(body.get("gender"));
    let include_similar = body.get("includeSimilar") != Some(&Value::Bool(false));
    let limit = parse_limit(num_of_body(body.get("limit")), 24.0);
    let mode = match body.get("mode") {
        Some(Value::String(s)) if s == "name" || s == "face" => s.clone(),
        _ => {
            if !crop_path.is_empty() || !image_url.is_empty() {
                "face".to_string()
            } else {
                "name".to_string()
            }
        }
    };

    if mode == "face" {
        if crop_path.is_empty() && image_url.is_empty() {
            return msg(
                StatusCode::BAD_REQUEST,
                "cropPath or imageUrl is required for face search",
            );
        }
        let job = if !crop_path.is_empty() {
            if db_path.trim().is_empty() {
                return msg(StatusCode::INTERNAL_SERVER_ERROR, "Database path is unavailable");
            }
            let absolute_crop = match crate::paths::resolve_safe_db_file_path(db_path.trim(), &crop_path)
            {
                Some(p) => p,
                None => return msg(StatusCode::BAD_REQUEST, "Invalid cropPath"),
            };
            if !std::path::Path::new(&absolute_crop).exists() {
                return msg(StatusCode::NOT_FOUND, "Face crop not found");
            }
            let image = match std::fs::read(&absolute_crop) {
                Ok(b) => b,
                Err(e) => {
                    return msg(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        &error_or_default(&e.to_string(), "Failed to search CamGirlFinder."),
                    )
                }
            };
            match camgirlfinder::search_by_image(&image).await {
                Ok(j) => j,
                Err(e) => {
                    return msg(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        &error_or_default(&e, "Failed to search CamGirlFinder."),
                    )
                }
            }
        } else {
            match camgirlfinder::search_by_url(&image_url).await {
                Ok(j) => j,
                Err(e) => {
                    return msg(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        &error_or_default(&e, "Failed to search CamGirlFinder."),
                    )
                }
            }
        };

        if matches!(job.get("status"), Some(Value::String(s)) if s == "noface") {
            let mut m = Map::new();
            m.insert("mode".into(), Value::String("face".into()));
            put_opt(&mut m, "jobId", job.get("id").cloned());
            put_opt(&mut m, "status", job.get("status").cloned());
            m.insert("data".into(), Value::Array(Vec::new()));
            m.insert(
                "message".into(),
                Value::String("No face detected in the image".into()),
            );
            return http::send_ok_raw(scraper::v8_stringify(&Value::Object(m)));
        }
        if matches!(job.get("status"), Some(Value::String(s)) if s == "failed") {
            // `job.error || 'CamGirlFinder face search failed'`.
            let err_val = match job.get("error") {
                Some(v) if scraper::value_truthy(v) => v.clone(),
                _ => Value::String("CamGirlFinder face search failed".into()),
            };
            return http::send_json(StatusCode::BAD_GATEWAY, &json!({ "message": err_val }));
        }
        let mut m = Map::new();
        m.insert("mode".into(), Value::String("face".into()));
        put_opt(&mut m, "jobId", job.get("id").cloned());
        put_opt(&mut m, "status", job.get("status").cloned());
        put_opt(&mut m, "duration", job.get("duration").cloned());
        put_opt(&mut m, "urls", job.get("urls").cloned());
        m.insert(
            "data".into(),
            camgirlfinder_map::map_face_search_job_to_performers(&job, limit),
        );
        return http::send_ok_raw(scraper::v8_stringify(&Value::Object(m)));
    }

    // name mode — `query.length` is a UTF-16 code-unit count.
    if query.encode_utf16().count() < 3 {
        return msg(StatusCode::BAD_REQUEST, "query must be at least 3 characters");
    }
    let accounts = match camgirlfinder::search_models(&query, &platform, &gender).await {
        Ok(a) => a,
        Err(e) => {
            return msg(
                StatusCode::INTERNAL_SERVER_ERROR,
                &error_or_default(&e, "Failed to search CamGirlFinder."),
            )
        }
    };

    let mut similar_by_account: HashMap<String, Vec<Value>> = HashMap::new();
    if include_similar {
        let top_n = accounts.len().min(5);
        for account in accounts.iter().take(top_n) {
            // Args coerced like Node `String(x || '')`; the client trims again.
            let plat = js_string_or_empty(account.get("platform"));
            let nm = js_string_or_empty(account.get("name"));
            if let Ok(similar) = camgirlfinder::get_similar(&plat, &nm).await {
                // Key mirrors Node exactly: `String(x).toLowerCase()` (no `||''`
                // / trim). The mapper's `accountKey` trims; harness data is clean
                // so the two agree.
                let key = format!(
                    "{}::{}",
                    js_string_coerce(account.get("platform")).to_lowercase(),
                    js_string_coerce(account.get("name")).to_lowercase()
                );
                similar_by_account
                    .insert(key, camgirlfinder_map::flatten_similar_predictions(&similar));
            }
        }
    }

    let data =
        camgirlfinder_map::map_name_search_accounts_to_performers(&accounts, &similar_by_account, limit);
    let mut m = Map::new();
    m.insert("mode".into(), Value::String("name".into()));
    m.insert("data".into(), data);
    http::send_ok_raw(scraper::v8_stringify(&Value::Object(m)))
}

/// `resolveMediaOshash(db, media)`: an existing trimmed `media.oshash` is
/// returned; when `media.path` is empty there is nothing to hash (null);
/// otherwise `computeOshashForPath(path)` (resolve the real path variant, then
/// OpenSubtitles hash of the file) and persist it with
/// `updateById(Number(media.id), { oshash })` (non-silent: stamps updatedAt).
/// Any throw (file not found, read error, update failure) is swallowed -> null.
fn resolve_media_oshash(conn: &rusqlite::Connection, media: &Value) -> Option<String> {
    let existing = match media.get("oshash") {
        Some(v) if scraper::value_truthy(v) => js_string(v),
        _ => String::new(),
    };
    let existing = existing.trim();
    if !existing.is_empty() {
        return Some(existing.to_string());
    }
    let media_path = match media.get("path") {
        Some(v) if scraper::value_truthy(v) => js_string(v),
        _ => String::new(),
    };
    if media_path.is_empty() {
        return None;
    }
    let resolved = oshash_backfill::resolve_existing_path(&media_path)?;
    let oshash = oshash_backfill::compute_oshash(&resolved).ok()?;
    let id = media.get("id").and_then(Value::as_f64).unwrap_or(f64::NAN);
    if id.fract() == 0.0 {
        let mut data = Map::new();
        data.insert("oshash".into(), Value::String(oshash.clone()));
        media_repo::update_by_id(conn, id as i64, &data, false).ok()?;
    }
    Some(oshash)
}

/// `apiErrorMessage(err) || <default>`: our client errors already carry the
/// message string; an empty one falls back to the default.
fn error_or_default(err: &str, default: &str) -> String {
    if err.is_empty() {
        default.to_string()
    } else {
        err.to_string()
    }
}
