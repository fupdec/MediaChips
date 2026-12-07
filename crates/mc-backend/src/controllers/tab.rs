//! Tab controller — a faithful port of `api/controllers/Tab.controller.ts` and
//! its routes:
//!
//!   POST   /api/Tab       create   (validated body) -> row
//!   GET    /api/Tab       findAll
//!   PUT    /api/Tab/:id   update   (validated body) -> "OK"
//!   DELETE /api/Tab/:id   deleteOne              -> "OK"
//!
//! There is no normalization step: the controller passes the validated body
//! straight to the repository. Body validation reproduces
//! `TabWriteRequestSchema`. As elsewhere during the migration, handlers take
//! `?path=<db.sqlite>` and the mutating ones keep the `confirm=1` safety gate.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::db;
use crate::http;
use crate::repositories::tabs as repo;
use crate::validation::{coerce_number, number_id, type_name};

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

/// Validate against `TabWriteRequestSchema`:
///   name/icon/url: nullable string (string | null) optional
///   order:         coerced number
///   tagId/metaId/mediaTypeId: nullable coerced number (null dropped)
/// Issues are reported in schema-declaration order.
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

    for key in ["name", "icon", "url"] {
        if let Some(value) = obj.remove(key) {
            match value {
                // z.string().nullable(): string or null are both accepted.
                Value::String(_) | Value::Null => {
                    out.insert(key.into(), value);
                }
                other => issues.push((
                    key.into(),
                    format!("Expected string, received {}", type_name(&other)),
                )),
            }
        }
    }
    if let Some(value) = obj.remove("order") {
        match coerce_number(&value) {
            Some(n) => {
                out.insert("order".into(), Value::Number(n));
            }
            None => issues.push(("order".into(), "Expected number, received nan".into())),
        }
    }
    for key in ["tagId", "metaId", "mediaTypeId"] {
        if let Some(value) = obj.remove(key) {
            if value.is_null() {
                continue; // optionalNullableCoercedNumber: null -> dropped
            }
            match coerce_number(&value) {
                Some(n) => {
                    out.insert(key.into(), Value::Number(n));
                }
                None => issues.push((key.into(), "Expected number, received nan".into())),
            }
        }
    }

    if !issues.is_empty() {
        return Err(issues);
    }

    // .passthrough(): keep remaining unknown keys.
    for (key, value) in obj.into_iter() {
        out.insert(key, value);
    }
    Ok(out)
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// POST /api/Tab
pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a tab");
    }
    let data = match validate(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::create(&conn, &data) {
            Ok(row) => http::send_created(&row),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/Tab
pub async fn find_all(Query(q): Query<PathQuery>) -> Response {
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::find_all(&conn) {
            Ok(rows) => http::send_ok(&rows),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// PUT /api/Tab/:id
pub async fn update(
    AxPath(id): AxPath<String>,
    Query(q): Query<WriteQuery>,
    body: Bytes,
) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update a tab");
    }
    let data = match validate(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `updateById(Number(req.params.id), ...)`. A NaN id matches no row.
    if let Some(n) = number_id(&id) {
        if let Err(e) = repo::update_by_id(&conn, n, &data) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_status_ok()
}

/// DELETE /api/Tab/:id
pub async fn delete_one(AxPath(id): AxPath<String>, Query(q): Query<WriteQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete a tab");
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `deleteById(Number(req.params.id))`. A NaN id matches no row.
    if let Some(n) = number_id(&id) {
        if let Err(e) = repo::delete_by_id(&conn, n) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_status_ok()
}
