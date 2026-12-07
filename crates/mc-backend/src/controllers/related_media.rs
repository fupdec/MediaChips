//! RelatedMedia controller — a faithful port of
//! `api/controllers/RelatedMedia.controller.ts` and its routes:
//!
//!   POST   /api/RelatedMedia       create   -> "OK"   (relate a group)
//!   GET    /api/RelatedMedia/:id   findAll  -> { ids }
//!   DELETE /api/RelatedMedia       deleteOne -> "OK"
//!
//! Validation reproduces RelatedMediaCreateRequestSchema (mediaIds: array of
//! coerced ids, min 2) and RelatedMediaDeleteRequestSchema. Handlers take
//! `?path=`; the mutating ones keep the `confirm=1` safety gate.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::controllers::join_common::{num_to_i64, required_coerced, Issues};
use crate::db;
use crate::http;
use crate::repositories::related_media as repo;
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

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// GET /api/RelatedMedia/:id
pub async fn find_all(AxPath(id): AxPath<String>, Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `findRelatedMediaIds(Number(req.params.id))`; a NaN id matches nothing.
    let ids = match number_id(&id) {
        Some(n) => match repo::find_related_media_ids(&conn, n) {
            Ok(v) => v,
            Err(e) => return http::send_server_error(e.to_string()),
        },
        None => Vec::new(),
    };
    http::send_ok(&json!({ "ids": ids }))
}

/// POST /api/RelatedMedia (RelatedMediaCreateRequestSchema)
pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("relate media");
    }
    let media_ids = match validate_create(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::relate_group(&conn, &media_ids) {
            Ok(()) => http::send_status_ok(),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// `{ mediaIds: z.array(z.coerce.number()).min(2) }.passthrough()`.
fn validate_create(body: Value) -> Result<Vec<i64>, Issues> {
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
    let arr = match obj.get("mediaIds") {
        None => {
            return Err(vec![("mediaIds".into(), "Required".into())]);
        }
        Some(Value::Array(a)) => a,
        Some(other) => {
            return Err(vec![(
                "mediaIds".into(),
                format!("Expected array, received {}", type_name(other)),
            )])
        }
    };
    // zod checks array length before parsing elements.
    if arr.len() < 2 {
        issues.push((
            "mediaIds".into(),
            "Array must contain at least 2 element(s)".into(),
        ));
    }
    let mut ids: Vec<i64> = Vec::new();
    for (i, el) in arr.iter().enumerate() {
        match coerce_number(el) {
            Some(n) => ids.push(num_to_i64(&n)),
            None => issues.push((
                format!("mediaIds.{i}"),
                "Expected number, received nan".into(),
            )),
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(ids)
}

/// DELETE /api/RelatedMedia (RelatedMediaDeleteRequestSchema)
pub async fn delete_one(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("unrelate media");
    }
    let mut obj = match parse_body(&body) {
        Value::Object(m) => m,
        other => {
            return http::send_validation_error(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let a = required_coerced(&mut obj, "mediaIdA", &mut issues);
    let b = required_coerced(&mut obj, "mediaIdB", &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::unrelate(&conn, num_to_i64(&a.unwrap()), num_to_i64(&b.unwrap())) {
            Ok(()) => http::send_status_ok(),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}
