//! PinnedMeta controller — a faithful port of
//! `api/controllers/PinnedMeta.controller.ts` and its routes:
//!
//!   POST   /api/PinnedMeta       create   -> row
//!   GET    /api/PinnedMeta       findAll  (metaId/pinnedMetaId query) -> rows+meta
//!   PUT    /api/PinnedMeta       update   -> [1]
//!   DELETE /api/PinnedMeta/:id   deleteOne (metaId query)             -> "OK"
//!
//! Validation reproduces PinChildMetaRequestSchema, PinnedMetaFindQuerySchema,
//! PinnedMetaOrderRequestSchema and PinnedMetaDeleteQuerySchema (shared helpers
//! in `join_common`). Handlers take `?path=`; the mutating ones keep the
//! `confirm=1` safety gate.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::controllers::join_common::{
    coerce_opt_id, num_to_i64, required_coerced, validate_order_data, Issues,
};
use crate::db;
use crate::http;
use crate::repositories::pinned_metas as repo;
use crate::validation::{coerce_number, parse_int_id, type_name};

#[derive(Deserialize)]
pub struct WriteQuery {
    pub path: String,
    pub confirm: Option<String>,
}

#[derive(Deserialize)]
pub struct FindQuery {
    pub path: String,
    #[serde(rename = "metaId")]
    pub meta_id: Option<String>,
    #[serde(rename = "pinnedMetaId")]
    pub pinned_meta_id: Option<String>,
}

#[derive(Deserialize)]
pub struct DeleteQuery {
    pub path: String,
    #[serde(rename = "metaId")]
    pub meta_id: Option<String>,
    pub confirm: Option<String>,
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// POST /api/PinnedMeta (PinChildMetaRequestSchema)
pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a pinned meta");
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
    let meta_id = required_coerced(&mut obj, "metaId", &mut issues);
    let pinned_meta_id = required_coerced(&mut obj, "pinnedMetaId", &mut issues);
    let mut order_val: Option<Value> = None;
    if let Some(v) = obj.remove("order") {
        if !v.is_null() {
            match coerce_number(&v) {
                Some(n) => order_val = Some(Value::Number(n)),
                None => issues.push(("order".into(), "Expected number, received nan".into())),
            }
        }
    }
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let (meta_id, pinned_meta_id) = (meta_id.unwrap(), pinned_meta_id.unwrap());

    match db::open_rw(&q.path) {
        Ok(conn) => match repo::create(
            &conn,
            num_to_i64(&meta_id),
            num_to_i64(&pinned_meta_id),
            None,
            None,
            order_val.as_ref(),
        ) {
            Ok(row) => http::send_created(&row),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/PinnedMeta (PinnedMetaFindQuerySchema)
pub async fn find_all(Query(q): Query<FindQuery>) -> Response {
    let meta_id = match coerce_opt_id(q.meta_id.as_deref(), "metaId") {
        Ok(v) => v,
        Err(issues) => return http::send_query_validation_error(issues),
    };
    let pinned_meta_id = match coerce_opt_id(q.pinned_meta_id.as_deref(), "pinnedMetaId") {
        Ok(v) => v,
        Err(issues) => return http::send_query_validation_error(issues),
    };
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::find_all(&conn, meta_id, pinned_meta_id) {
            Ok(rows) => http::send_ok(&rows),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// PUT /api/PinnedMeta (PinnedMetaOrderRequestSchema)
pub async fn update(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update a pinned meta");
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
    let meta_id = required_coerced(&mut obj, "metaId", &mut issues);
    let pinned_meta_id = required_coerced(&mut obj, "pinnedMetaId", &mut issues);
    let data = match obj.remove("data") {
        None => {
            issues.push(("data".into(), "Required".into()));
            None
        }
        Some(Value::Object(d)) => Some(validate_order_data(d, &mut issues)),
        Some(other) => {
            issues.push((
                "data".into(),
                format!("Expected object, received {}", type_name(&other)),
            ));
            None
        }
    };
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let (meta_id, pinned_meta_id, data) = (meta_id.unwrap(), pinned_meta_id.unwrap(), data.unwrap());

    match db::open_rw(&q.path) {
        Ok(conn) => match repo::update(&conn, num_to_i64(&meta_id), num_to_i64(&pinned_meta_id), &data)
        {
            Ok(()) => http::send_ok(&json!([1])),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// DELETE /api/PinnedMeta/:id (PinnedMetaDeleteQuerySchema)
pub async fn delete_one(AxPath(id): AxPath<String>, Query(q): Query<DeleteQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete a pinned meta");
    }
    // metaId is a required coerced id: absent (undefined -> NaN) or non-coercible
    // reject; a present empty string coerces to 0 (JS Number("")), which is valid.
    if q.meta_id.as_deref().and_then(|s| coerce_number(&Value::String(s.to_string()))).is_none() {
        return http::send_query_validation_error(vec![(
            "metaId".into(),
            "Expected number, received nan".into(),
        )]);
    }
    let meta_raw = q.meta_id.as_deref().unwrap_or("");
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // delete(parseInt(params.id), parseInt(query.metaId)); NaN matches no row.
    if let (Some(pinned_meta_id), Some(meta_id)) = (parse_int_id(&id), parse_int_id(meta_raw)) {
        if let Err(e) = repo::delete(&conn, pinned_meta_id, meta_id) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_status_ok()
}
