//! MetaInMediaType controller — a faithful port of
//! `api/controllers/MetaInMediaType.controller.ts` and its routes:
//!
//!   POST   /api/MetaInMediaType   create   -> row
//!   GET    /api/MetaInMediaType   findAll  (mediaTypeId|metaId query)
//!   PUT    /api/MetaInMediaType   update   -> [1]
//!   DELETE /api/MetaInMediaType   deleteOne (metaId+mediaTypeId query) -> "OK"
//!
//! `create` reproduces the controller's side effects: when the target meta is a
//! tag category (type "array") with child categories it is rejected (400
//! `category_is_group`), and the first media assignment of an array meta turns
//! on its path parser. Validation reproduces PinMetaAssignmentRequestSchema,
//! MetaInMediaTypeFindQuerySchema, MetaInMediaTypeOrderRequestSchema and
//! MetaInMediaTypeDeleteQuerySchema.

use axum::body::Bytes;
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::controllers::join_common::{
    coerce_opt_id, num_to_i64, required_coerced, validate_order_data, Issues,
};
use crate::db;
use crate::http;
use crate::repositories::meta;
use crate::repositories::meta_in_media_types as repo;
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
    #[serde(rename = "mediaTypeId")]
    pub media_type_id: Option<String>,
}

#[derive(Deserialize)]
pub struct DeleteQuery {
    pub path: String,
    #[serde(rename = "metaId")]
    pub meta_id: Option<String>,
    #[serde(rename = "mediaTypeId")]
    pub media_type_id: Option<String>,
    pub confirm: Option<String>,
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

fn is_array_type(meta_row: &Value) -> bool {
    meta_row.get("type").and_then(Value::as_str) == Some("array")
}

/// isParserEnabled: value === true || 1 || '1'. The embedded meta's `parser` is
/// a JSON boolean, so this reduces to the boolean's value.
fn is_parser_enabled(meta_row: &Value) -> bool {
    match meta_row.get("parser") {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() == Some(1.0),
        Some(Value::String(s)) => s == "1",
        _ => false,
    }
}

/// POST /api/MetaInMediaType (PinMetaAssignmentRequestSchema)
pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a meta assignment");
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
    let media_type_id = required_coerced(&mut obj, "mediaTypeId", &mut issues);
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
    let meta_id = num_to_i64(&meta_id.unwrap());
    let media_type_id = num_to_i64(&media_type_id.unwrap());

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    // metaRow = metaRepo.findById(metaId)
    let meta_row = match meta::find_by_id(&conn, meta_id) {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    // if metaRow?.type === 'array': assertMetaIsTagLeaf -> reject parents.
    if let Some(ref m) = meta_row {
        if is_array_type(m) {
            match meta::has_child_categories(&conn, meta_id) {
                Ok(true) => {
                    return http::send_json(
                        StatusCode::BAD_REQUEST,
                        &json!({
                            "message": "Parent tag categories cannot be assigned to media",
                            "code": "category_is_group",
                        }),
                    )
                }
                Ok(false) => {}
                Err(e) => return http::send_server_error(e.to_string()),
            }
        }
    }

    let had_assignments = match repo::count_by_meta_id(&conn, meta_id) {
        Ok(c) => c > 0,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    let data = match repo::create(&conn, meta_id, media_type_id, order_val.as_ref()) {
        Ok(row) => row,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    // First assignment of an array meta: enable the path parser unless already on.
    if !had_assignments {
        if let Ok(Some(m)) = meta::find_by_id(&conn, meta_id) {
            if is_array_type(&m) && !is_parser_enabled(&m) {
                if let Err(e) = meta::set_parser_true(&conn, meta_id) {
                    return http::send_server_error(e.to_string());
                }
            }
        }
    }

    http::send_created(&data)
}

/// GET /api/MetaInMediaType (MetaInMediaTypeFindQuerySchema)
pub async fn find_all(Query(q): Query<FindQuery>) -> Response {
    let media_type_id = match coerce_opt_id(q.media_type_id.as_deref(), "mediaTypeId") {
        Ok(v) => v,
        Err(issues) => return http::send_query_validation_error(issues),
    };
    let meta_id = match coerce_opt_id(q.meta_id.as_deref(), "metaId") {
        Ok(v) => v,
        Err(issues) => return http::send_query_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // Precedence: mediaTypeId wins, then metaId, else all.
    let result = if let Some(mt) = media_type_id {
        repo::find_by_media_type_id(&conn, mt)
    } else if let Some(m) = meta_id {
        repo::find_by_meta_id(&conn, m)
    } else {
        repo::find_all(&conn)
    };
    match result {
        Ok(rows) => http::send_ok(&rows),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// PUT /api/MetaInMediaType (MetaInMediaTypeOrderRequestSchema)
pub async fn update(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update a meta assignment");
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
    let media_type_id = required_coerced(&mut obj, "mediaTypeId", &mut issues);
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
    let (meta_id, media_type_id, data) =
        (num_to_i64(&meta_id.unwrap()), num_to_i64(&media_type_id.unwrap()), data.unwrap());

    match db::open_rw(&q.path) {
        Ok(conn) => match repo::update(&conn, meta_id, media_type_id, &data) {
            Ok(()) => http::send_ok(&json!([1])),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// DELETE /api/MetaInMediaType (MetaInMediaTypeDeleteQuerySchema)
pub async fn delete_one(Query(q): Query<DeleteQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete a meta assignment");
    }
    // Both ids are required coerced ids. zod collects every issue in declaration
    // order (metaId then mediaTypeId); absent (undefined -> NaN) or non-coercible
    // reject, while a present empty string coerces to 0 (JS Number("")).
    let mut issues: Issues = Vec::new();
    if q.meta_id.as_deref().and_then(|s| coerce_number(&Value::String(s.to_string()))).is_none() {
        issues.push(("metaId".into(), "Expected number, received nan".into()));
    }
    if q.media_type_id.as_deref().and_then(|s| coerce_number(&Value::String(s.to_string()))).is_none() {
        issues.push(("mediaTypeId".into(), "Expected number, received nan".into()));
    }
    if !issues.is_empty() {
        return http::send_query_validation_error(issues);
    }
    let meta_raw = q.meta_id.as_deref().unwrap_or("");
    let mt_raw = q.media_type_id.as_deref().unwrap_or("");
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // delete(parseInt(query.metaId), parseInt(query.mediaTypeId)); NaN -> no row.
    if let (Some(meta_id), Some(media_type_id)) = (parse_int_id(meta_raw), parse_int_id(mt_raw)) {
        if let Err(e) = repo::delete(&conn, meta_id, media_type_id) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_status_ok()
}
