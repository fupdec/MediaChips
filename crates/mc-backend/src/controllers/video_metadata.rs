//! VideoMetadata controller — a faithful port of
//! `api/controllers/VideoMetadata.controller.ts` and its routes:
//!
//!   GET /api/VideoMetadata/:id   findOne -> row | null
//!   PUT /api/VideoMetadata/:id   update  (validated body) -> "OK"
//!
//! Body validation reproduces VideoMetadataUpdateRequestSchema. The controller
//! passes the validated body straight to the repository, whose updateByMediaId
//! upserts. Handlers take `?path=`; update keeps the `confirm=1` gate.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::db;
use crate::http;
use crate::repositories::video_metadata as repo;
use crate::validation::{coerce_number, number_id, parse_int_id, type_name};

#[derive(Deserialize)]
pub struct PathQuery {
    pub path: String,
}

#[derive(Deserialize)]
pub struct WriteQuery {
    pub path: String,
    pub confirm: Option<String>,
}

type Issues = Vec<(String, String)>;

/// Validate against VideoMetadataUpdateRequestSchema:
///   duration/width/height/bitrate/fps: optionalNullableCoercedNumber (null dropped)
///   codec: nullable string
/// Fields validated in schema order (duration, width, height, bitrate, codec, fps).
fn validate(body: Value) -> Result<Map<String, Value>, Issues> {
    let mut obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let mut out: Map<String, Value> = Map::new();

    for key in ["duration", "width", "height", "bitrate"] {
        take_nullable_number(&mut obj, key, &mut out, &mut issues);
    }
    if let Some(v) = obj.remove("codec") {
        match v {
            Value::String(_) | Value::Null => {
                out.insert("codec".into(), v);
            }
            other => issues.push((
                "codec".into(),
                format!("Expected string, received {}", type_name(&other)),
            )),
        }
    }
    take_nullable_number(&mut obj, "fps", &mut out, &mut issues);

    if !issues.is_empty() {
        return Err(issues);
    }
    for (k, v) in obj.into_iter() {
        out.insert(k, v);
    }
    Ok(out)
}

/// optionalNullableCoercedNumber: a null value is dropped; any other present
/// value is coerced and NaN rejected.
fn take_nullable_number(
    obj: &mut Map<String, Value>,
    key: &str,
    out: &mut Map<String, Value>,
    issues: &mut Issues,
) {
    if let Some(v) = obj.remove(key) {
        if v.is_null() {
            return;
        }
        match coerce_number(&v) {
            Some(n) => {
                out.insert(key.into(), Value::Number(n));
            }
            None => issues.push((key.into(), "Expected number, received nan".into())),
        }
    }
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// GET /api/VideoMetadata/:id
pub async fn find_one(AxPath(id): AxPath<String>, Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `findByMediaId(Number(req.params.id)) ?? null`.
    let row = match number_id(&id) {
        Some(n) => match repo::find_by_media_id(&conn, n) {
            Ok(v) => v,
            Err(e) => return http::send_server_error(e.to_string()),
        },
        None => Value::Null,
    };
    http::send_ok(&row)
}

/// PUT /api/VideoMetadata/:id
pub async fn update(
    AxPath(id): AxPath<String>,
    Query(q): Query<WriteQuery>,
    body: Bytes,
) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update video metadata");
    }
    let data = match validate(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `updateByMediaId(parseInt(req.params.id, 10), ...)`.
    if let Some(n) = parse_int_id(&id) {
        if let Err(e) = repo::update_by_media_id(&conn, n, &data) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_status_ok()
}
