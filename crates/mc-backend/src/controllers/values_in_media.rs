//! ValuesInMedia controller — a faithful port of the owner-values controller
//! (`createOwnerValuesController` with ownerQueryKey 'mediaId') used by
//! `api/controllers/ValuesInMedia.controller.ts`, and its routes:
//!
//!   POST   /api/ValuesInMedia         create (bulk) -> inserted rows
//!   GET    /api/ValuesInMedia          findAll (?mediaId) -> rows + meta
//!   POST   /api/ValuesInMedia/delete   deleteOne -> "OK"
//!   DELETE /api/ValuesInMedia/:id      deleteAllValuesByMediaId -> "OK"
//!
//! Validation reproduces ValuesInMediaBulkCreate (array of items), Query and
//! Delete. Handlers take `?path=`; mutating ones keep the `confirm=1` gate.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::controllers::join_common::{num_to_i64, required_coerced, Issues};
use crate::db;
use crate::http;
use crate::repositories::values_in_media as repo;
use crate::validation::{coerce_number, number_id, type_name};

#[derive(Deserialize)]
pub struct WriteQuery {
    pub path: String,
    pub confirm: Option<String>,
}

#[derive(Deserialize)]
pub struct FindQuery {
    pub path: String,
    #[serde(rename = "mediaId")]
    pub media_id: Option<String>,
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// POST /api/ValuesInMedia (ValuesInMediaBulkCreateRequestSchema: array)
pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("add values to media");
    }
    let arr = match parse_body(&body) {
        Value::Array(a) => a,
        other => {
            return http::send_validation_error(vec![(
                "(root)".into(),
                format!("Expected array, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let mut items: Vec<(i64, i64, Option<Value>)> = Vec::new();
    for (i, el) in arr.into_iter().enumerate() {
        let mut obj = match el {
            Value::Object(m) => m,
            other => {
                issues.push((
                    format!("{i}"),
                    format!("Expected object, received {}", type_name(&other)),
                ));
                continue;
            }
        };
        let media_id = coerced_at(&mut obj, "mediaId", i, &mut issues);
        let meta_id = coerced_at(&mut obj, "metaId", i, &mut issues);
        // value: z.unknown().optional() — kept as-is (absent -> None).
        let value = obj.remove("value");
        if let (Some(m), Some(mt)) = (media_id, meta_id) {
            items.push((num_to_i64(&m), num_to_i64(&mt), value));
        }
    }
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::bulk_create(&conn, &items) {
            Ok(rows) => http::send_created(&rows),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/ValuesInMedia (ValuesInMediaQuerySchema)
pub async fn find_all(Query(q): Query<FindQuery>) -> Response {
    // mediaId is a required coerced id: absent (undefined -> NaN) or non-coercible
    // reject; a present empty string coerces to 0 (JS Number("")), which is valid.
    let media_id = match q
        .media_id
        .as_deref()
        .and_then(|s| coerce_number(&Value::String(s.to_string())))
    {
        Some(n) => num_to_i64(&n),
        None => {
            return http::send_query_validation_error(vec![(
                "mediaId".into(),
                "Expected number, received nan".into(),
            )])
        }
    };
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::find_by_media_id(&conn, media_id) {
            Ok(rows) => http::send_ok(&rows),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/ValuesInMedia/delete (ValuesInMediaDeleteRequestSchema)
pub async fn delete_one(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete a media value");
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
    // Body keys are itemId + metaId; deleteOne(Number(itemId), Number(metaId)).
    let item_id = required_coerced(&mut obj, "itemId", &mut issues);
    let meta_id = required_coerced(&mut obj, "metaId", &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::delete_one(&conn, num_to_i64(&item_id.unwrap()), num_to_i64(&meta_id.unwrap())) {
            Ok(()) => http::send_status_ok(),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// DELETE /api/ValuesInMedia/:id (deleteAllValuesByMediaId)
pub async fn delete_all_by_media_id(
    AxPath(id): AxPath<String>,
    Query(q): Query<WriteQuery>,
) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete media values");
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    if let Some(n) = number_id(&id) {
        if let Err(e) = repo::delete_by_media_id(&conn, n) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_status_ok()
}

/// z.coerce.number() for an array element field (path "<i>.<key>").
fn coerced_at(
    obj: &mut Map<String, Value>,
    key: &str,
    i: usize,
    issues: &mut Issues,
) -> Option<serde_json::Number> {
    match obj.remove(key) {
        None => {
            issues.push((format!("{i}.{key}"), "Expected number, received nan".into()));
            None
        }
        Some(v) => match coerce_number(&v) {
            Some(n) => Some(n),
            None => {
                issues.push((format!("{i}.{key}"), "Expected number, received nan".into()));
                None
            }
        },
    }
}
