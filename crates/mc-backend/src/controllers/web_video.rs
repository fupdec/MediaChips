//! Web video routes — port of `api/routes/WebVideo.routes.ts`:
//!
//!   POST /api/web-video/import        (validated) -> importWebVideo
//!   POST /api/web-video/:id/frame     (validated) -> saveWebVideoFrame
//!   GET  /api/web-video/:id/playable  (validated query) -> prepareWebVideo
//!   GET  /api/web-video/:id/stream    -> streamWebVideo (proxy)

use std::collections::HashMap;

use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use serde_json::{json, Map, Value};

use crate::http;
use crate::services::web_video::{self, WvError};
use crate::validation::{js_string_to_number, type_name};

type Issues = Vec<(String, String)>;

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

fn db_path(q: &HashMap<String, String>) -> String {
    q.get("path").cloned().unwrap_or_default()
}

/// `Number(req.params.id)`.
fn param_number(id: &str) -> f64 {
    js_string_to_number(id).unwrap_or(f64::NAN)
}

/// Route `failure(err, res)`.
fn failure(err: &WvError) -> Response {
    let code = err.code.unwrap_or("extraction_failed");
    let status = match code {
        "rate_limited" => StatusCode::TOO_MANY_REQUESTS,
        "network_error" => StatusCode::BAD_GATEWAY,
        "permission_denied" => StatusCode::FORBIDDEN,
        _ => StatusCode::UNPROCESSABLE_ENTITY,
    };
    let code = if matches!(code, "rate_limited" | "network_error" | "permission_denied") {
        code
    } else {
        "extraction_failed"
    };
    http::send_json(status, &json!({ "code": code, "message": "Unable to extract this video page." }))
}

fn root_type_issue(body: &Value) -> Option<Issues> {
    (!body.is_object()).then(|| {
        vec![("(root)".to_string(), format!("Expected object, received {}", type_name(body)))]
    })
}

/// `WebVideoImportSchema`.
fn validate_import(body: &Value) -> Result<String, Issues> {
    if let Some(i) = root_type_issue(body) {
        return Err(i);
    }
    match body.get("url") {
        None => Err(vec![("url".into(), "Required".into())]),
        Some(Value::String(s)) => {
            if web_video::normalize_web_video_url(s).is_some() {
                Ok(s.clone())
            } else {
                Err(vec![("url".into(), "Invalid public HTTPS video page URL".into())])
            }
        }
        Some(v) => Err(vec![("url".into(), format!("Expected string, received {}", type_name(v)))]),
    }
}

/// `WebVideoFrameSchema` → (image, target, markId).
pub(crate) fn validate_frame(body: &Value) -> Result<(String, String, Option<f64>), Issues> {
    static IMAGE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    if let Some(i) = root_type_issue(body) {
        return Err(i);
    }
    let mut issues: Issues = Vec::new();
    let mut aborted = false;
    match body.get("image") {
        None => {
            issues.push(("image".into(), "Required".into()));
            aborted = true;
        }
        Some(Value::String(s)) => {
            if s.encode_utf16().count() > 3_000_000 {
                issues.push(("image".into(), "String must contain at most 3000000 character(s)".into()));
            }
            let re = IMAGE.get_or_init(|| regex::Regex::new(r"^data:image/jpeg;base64,[A-Za-z0-9+/=]+$").expect("regex"));
            if !re.is_match(s) {
                issues.push(("image".into(), "Invalid".into()));
            }
        }
        Some(v) => {
            issues.push(("image".into(), format!("Expected string, received {}", type_name(v))));
            aborted = true;
        }
    }
    match body.get("target") {
        None => {
            issues.push(("target".into(), "Required".into()));
            aborted = true;
        }
        Some(Value::String(s)) if s == "poster" || s == "mark" => {}
        Some(Value::String(s)) => {
            issues.push(("target".into(), format!("Invalid enum value. Expected 'poster' | 'mark', received '{s}'")));
            aborted = true;
        }
        Some(v) => {
            issues.push(("target".into(), format!("Expected 'poster' | 'mark', received {}", type_name(v))));
            aborted = true;
        }
    }
    match body.get("markId") {
        None => {}
        Some(Value::Number(n)) => {
            let f = n.as_f64().unwrap_or(f64::NAN);
            if f.fract() != 0.0 {
                issues.push(("markId".into(), "Expected integer, received float".into()));
            }
            if f <= 0.0 {
                issues.push(("markId".into(), "Number must be greater than 0".into()));
            }
        }
        Some(v) => {
            issues.push(("markId".into(), format!("Expected number, received {}", type_name(v))));
            aborted = true;
        }
    }
    let target = body.get("target").and_then(Value::as_str).unwrap_or("").to_string();
    let mark_id = body.get("markId").and_then(Value::as_f64);
    if !aborted && target == "mark" && mark_id.is_none() {
        issues.push(("(root)".into(), "markId is required".into()));
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok((body["image"].as_str().unwrap_or("").to_string(), target, mark_id))
}

/// `WebVideoPlaybackQuerySchema` → (quality, fresh).
fn validate_playback_query(q: &HashMap<String, String>) -> Result<(Option<f64>, bool), Issues> {
    let mut issues: Issues = Vec::new();
    let mut quality = None;
    if let Some(raw) = q.get("quality") {
        let n = js_string_to_number(raw).unwrap_or(f64::NAN);
        if n.is_nan() {
            issues.push(("quality".into(), "Expected number, received nan".into()));
        } else {
            if !(n.is_finite() && n.fract() == 0.0) {
                issues.push(("quality".into(), "Expected integer, received float".into()));
            }
            if n <= 0.0 {
                issues.push(("quality".into(), "Number must be greater than 0".into()));
            }
            if n > 16384.0 {
                issues.push(("quality".into(), "Number must be less than or equal to 16384".into()));
            }
            quality = Some(n);
        }
    }
    let fresh = match q.get("fresh") {
        None => false,
        Some(v) if v == "1" => true,
        Some(v) => {
            issues.push(("fresh".into(), format!("Invalid enum value. Expected '1', received '{v}'")));
            false
        }
    };
    if issues.is_empty() {
        Ok((quality, fresh))
    } else {
        Err(issues)
    }
}

/// POST /api/web-video/import
pub async fn import(Query(q): Query<HashMap<String, String>>, body: Bytes) -> Response {
    let url = match validate_import(&parse_body(&body)) {
        Ok(u) => u,
        Err(issues) => return http::send_validation_error(issues),
    };
    match web_video::import_web_video(&db_path(&q), &url).await {
        Ok(v) => http::send_json(StatusCode::OK, &v),
        Err(e) => failure(&e),
    }
}

/// POST /api/web-video/:id/frame
pub async fn frame(Path(id): Path<String>, Query(q): Query<HashMap<String, String>>, body: Bytes) -> Response {
    let (image, target, mark_id) = match validate_frame(&parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    match web_video::save_web_video_frame(&db_path(&q), param_number(&id), &target, mark_id, &image, web_video::is_web_video_path).await {
        Ok(()) => http::send_json(StatusCode::OK, &json!({ "ok": true })),
        Err(_) => http::send_json(
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!({ "message": "Unable to save this video frame." }),
        ),
    }
}

/// GET /api/web-video/:id/playable
pub async fn playable(Path(id): Path<String>, Query(q): Query<HashMap<String, String>>) -> Response {
    let (quality, fresh) = match validate_playback_query(&q) {
        Ok(v) => v,
        Err(issues) => return http::send_query_validation_error(issues),
    };
    match web_video::prepare_web_video(&db_path(&q), param_number(&id), quality, fresh).await {
        Ok(v) => http::send_json(StatusCode::OK, &v),
        Err(e) => failure(&e),
    }
}

/// GET /api/web-video/:id/stream
pub async fn stream(Path(id): Path<String>, Query(q): Query<HashMap<String, String>>, headers: HeaderMap) -> Response {
    let req = web_video::StreamRequest {
        db_path: db_path(&q),
        media_id: param_number(&id),
        session_id: q.get("session").cloned().unwrap_or_default(),
        resource_id: q.get("resource").cloned().filter(|r| !r.is_empty()).unwrap_or_else(|| "root".into()),
        token: q.get("token").cloned().unwrap_or_default(),
        range: headers.get("range").and_then(|v| v.to_str().ok()).map(str::to_string),
    };
    match web_video::stream_web_video(req).await {
        Ok(r) => r,
        Err(_) => http::send_json(
            StatusCode::BAD_GATEWAY,
            &json!({ "message": "Unable to play the remote video stream." }),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_validation() {
        let e = validate_frame(&json!({"image": "data:image/jpeg;base64,/9j/", "target": "mark"})).unwrap_err();
        assert_eq!(e, vec![("(root)".to_string(), "markId is required".to_string())]);
        let e = validate_frame(&json!({"image": "x", "target": "mark"})).unwrap_err();
        assert_eq!(e, vec![("image".to_string(), "Invalid".to_string()), ("(root)".to_string(), "markId is required".to_string())]);
        let e = validate_frame(&json!({"image": 1, "target": 2, "markId": 1.5})).unwrap_err();
        assert_eq!(e.len(), 3);
        assert!(validate_frame(&json!({"image": "data:image/jpeg;base64,AA==", "target": "poster"})).is_ok());
    }

    #[test]
    fn query_validation() {
        let mut q = HashMap::new();
        q.insert("quality".to_string(), "-1.5".to_string());
        q.insert("fresh".to_string(), "x".to_string());
        assert_eq!(validate_playback_query(&q).unwrap_err().len(), 3);
        q.insert("quality".to_string(), "720".to_string());
        q.insert("fresh".to_string(), "1".to_string());
        assert_eq!(validate_playback_query(&q).unwrap(), (Some(720.0), true));
    }
}
