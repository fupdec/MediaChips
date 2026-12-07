//! MediaType controller — a faithful port of
//! `api/controllers/MediaType.controller.ts` and its route table
//! (`api/routes/MediaType.routes.ts`):
//!
//!   POST   /api/MediaType       create     (validated body)
//!   GET    /api/MediaType       findAll
//!   GET    /api/MediaType/:id   findOne
//!   PUT    /api/MediaType/:id   update     (validated body)
//!   DELETE /api/MediaType/:id   deleteOne
//!
//! The Node server knows its active database implicitly. During the migration
//! this crate runs side by side, so every handler takes `?path=<db.sqlite>` to
//! name the library, and the write handlers keep the existing `confirm=1`
//! safety gate. Body validation reproduces `MediaTypeWriteRequestSchema`
//! (`shared/schemas/requests.ts`) and the controller's `normalizeMediaTypePayload`.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::db;
use crate::http;
use crate::repositories::media_types as repo;
use crate::validation::{coerce_number, js_boolean, number_id, parse_int_id, type_name};

#[derive(Deserialize)]
pub struct PathQuery {
    pub path: String,
}

#[derive(Deserialize)]
pub struct WriteQuery {
    pub path: String,
    pub confirm: Option<String>,
}

// --- validation (MediaTypeWriteRequestSchema) + normalization -------------

/// Validate the request body against `MediaTypeWriteRequestSchema` and apply
/// `normalizeMediaTypePayload`. Returns the normalized object ready for the
/// repository, or the list of `(path, message)` validation issues.
///
/// Schema (all optional, `.passthrough()` keeps unknown keys):
///   name/extensions/icon: string
///   hidden: boolean | number
///   order:  coerced number (`z.coerce.number()` = JS `Number(value)`)
///   custom: boolean
/// normalize: drop `hidden`; if it was present, re-add `Boolean(hidden)`.
fn validate_and_normalize(body: Value) -> Result<Map<String, Value>, Vec<(String, String)>> {
    let mut obj = match body {
        Value::Object(m) => m,
        // z.object() on a non-object -> a single root issue (path "(root)").
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };

    let mut issues: Vec<(String, String)> = Vec::new();
    let mut out: Map<String, Value> = Map::new();
    let mut hidden_present = false;
    let mut hidden_value = Value::Null;

    // Validate declared fields in schema-declaration order, because zod reports
    // issues in that order (name, extensions, icon, hidden, order, custom).
    // Fields are removed as they are handled so the leftovers are the
    // `.passthrough()` keys.
    for key in ["name", "extensions", "icon"] {
        if let Some(value) = obj.remove(key) {
            match value {
                Value::String(_) => {
                    out.insert(key.into(), value);
                }
                other => issues.push((
                    key.into(),
                    format!("Expected string, received {}", type_name(&other)),
                )),
            }
        }
    }
    if let Some(value) = obj.remove("hidden") {
        match value {
            Value::Bool(_) | Value::Number(_) => {
                hidden_present = true;
                hidden_value = value;
            }
            other => issues.push((
                "hidden".into(),
                format!("Expected boolean, received {}", type_name(&other)),
            )),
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
    if let Some(value) = obj.remove("custom") {
        match value {
            Value::Bool(_) => {
                out.insert("custom".into(), value);
            }
            other => issues.push((
                "custom".into(),
                format!("Expected boolean, received {}", type_name(&other)),
            )),
        }
    }

    if !issues.is_empty() {
        return Err(issues);
    }

    // `.passthrough()`: keep any remaining (unknown) keys unchanged.
    for (key, value) in obj.into_iter() {
        out.insert(key, value);
    }

    // normalizeMediaTypePayload: re-add Boolean(hidden) when hidden was present.
    if hidden_present {
        out.insert("hidden".into(), Value::Bool(js_boolean(&hidden_value)));
    }

    Ok(out)
}

// --- handlers -------------------------------------------------------------

fn parse_body(bytes: &Bytes) -> Value {
    // Express `req.body ?? {}`: an empty body is an empty object.
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// POST /api/MediaType
pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a media type");
    }
    let data = match validate_and_normalize(parse_body(&body)) {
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

/// GET /api/MediaType
pub async fn find_all(Query(q): Query<PathQuery>) -> Response {
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::find_all(&conn) {
            Ok(rows) => http::send_ok(&rows),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/MediaType/:id
pub async fn find_one(AxPath(id): AxPath<String>, Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `findById(Number(req.params.id)) ?? null`.
    let row = match number_id(&id) {
        Some(n) => match repo::find_by_id(&conn, n) {
            Ok(v) => v,
            Err(e) => return http::send_server_error(e.to_string()),
        },
        None => Value::Null,
    };
    http::send_ok(&row)
}

/// PUT /api/MediaType/:id
pub async fn update(
    AxPath(id): AxPath<String>,
    Query(q): Query<WriteQuery>,
    body: Bytes,
) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update a media type");
    }
    let data = match validate_and_normalize(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `updateById(parseInt(req.params.id, 10), ...)`. A NaN id matches no row.
    if let Some(n) = parse_int_id(&id) {
        if let Err(e) = repo::update_by_id(&conn, n, &data) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_status_ok()
}

/// DELETE /api/MediaType/:id
pub async fn delete_one(AxPath(id): AxPath<String>, Query(q): Query<WriteQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete a media type");
    }
    let mut conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `deleteById(Number(req.params.id))`. A NaN id matches no row.
    if let Some(n) = number_id(&id) {
        if let Err(e) = repo::delete_by_id(&mut conn, n) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_status_ok()
}
