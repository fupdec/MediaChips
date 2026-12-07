//! TagsInTag controller — a faithful port of the owner-tags controller
//! (`createOwnerTagsController` with ownerQueryKey 'tagId', deleteOwnerBodyKey
//! 'parentTagId') used by `api/controllers/TagsInTag.controller.ts`, and its
//! routes:
//!
//!   POST   /api/TagsInTag                    bulkCreate -> inserted rows
//!   POST   /api/TagsInTag/createOne          create (findOrCreate) -> [row, created]
//!   GET    /api/TagsInTag                    findAll (?tagId = parentTagId) -> rows + tag
//!   DELETE /api/TagsInTag/:id                deleteOne (by parentTagId) -> "OK"
//!   POST   /api/TagsInTag/deleteAllTagsByMetaId  (itemId, metaId) -> "OK"
//!   POST   /api/TagsInTag/deleteFromTag          (parentTagId, tagId) -> "OK"
//!
//! Validation reproduces TagsInTagLink (and its bulk array), the tagId query,
//! and the two delete bodies. Handlers take `?path=`; mutating ones keep the
//! `confirm=1` safety gate.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::controllers::join_common::{num_to_i64, required_coerced, Issues};
use crate::db;
use crate::http;
use crate::repositories::tags_in_tags as repo;
use crate::validation::{coerce_number, number_id, type_name};

#[derive(Deserialize)]
pub struct WriteQuery {
    pub path: String,
    pub confirm: Option<String>,
}

#[derive(Deserialize)]
pub struct FindQuery {
    pub path: String,
    #[serde(rename = "tagId")]
    pub tag_id: Option<String>,
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// Validate a TagsInTagLink object `{ parentTagId, tagId, metaId }` (coerced),
/// returning (parentTagId, tagId, metaId). `path_prefix` prefixes issue paths.
fn validate_link(
    mut obj: Map<String, Value>,
    prefix: &str,
    issues: &mut Issues,
) -> Option<(i64, i64, i64)> {
    let p = coerced_field(&mut obj, "parentTagId", prefix, issues);
    let t = coerced_field(&mut obj, "tagId", prefix, issues);
    let m = coerced_field(&mut obj, "metaId", prefix, issues);
    match (p, t, m) {
        (Some(p), Some(t), Some(m)) => Some((num_to_i64(&p), num_to_i64(&t), num_to_i64(&m))),
        _ => None,
    }
}

fn coerced_field(
    obj: &mut Map<String, Value>,
    key: &str,
    prefix: &str,
    issues: &mut Issues,
) -> Option<serde_json::Number> {
    let path = if prefix.is_empty() {
        key.to_string()
    } else {
        format!("{prefix}{key}")
    };
    match obj.remove(key) {
        None => {
            issues.push((path, "Expected number, received nan".into()));
            None
        }
        Some(v) => match coerce_number(&v) {
            Some(n) => Some(n),
            None => {
                issues.push((path, "Expected number, received nan".into()));
                None
            }
        },
    }
}

/// POST /api/TagsInTag (TagsInTagBulkCreateRequestSchema: array of links)
pub async fn bulk_create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("link tags");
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
    let mut items: Vec<(i64, i64, i64)> = Vec::new();
    for (i, el) in arr.into_iter().enumerate() {
        match el {
            Value::Object(m) => {
                if let Some(t) = validate_link(m, &format!("{i}."), &mut issues) {
                    items.push(t);
                }
            }
            other => issues.push((
                format!("{i}"),
                format!("Expected object, received {}", type_name(&other)),
            )),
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

/// POST /api/TagsInTag/createOne (TagsInTagLinkSchema)
pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("link a tag");
    }
    let obj = match parse_body(&body) {
        Value::Object(m) => m,
        other => {
            return http::send_validation_error(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let link = validate_link(obj, "", &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let (p, t, m) = link.unwrap();
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::find_or_create(&conn, p, t, m) {
            Ok((row, created)) => http::send_created(&json!([row, created])),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/TagsInTag (TagsInTagQuerySchema: tagId = parentTagId)
pub async fn find_all(Query(q): Query<FindQuery>) -> Response {
    // Required coerced id: absent (undefined -> NaN) or non-coercible reject; a
    // present empty string coerces to 0 (JS Number("")), which is valid.
    let parent_tag_id = match q
        .tag_id
        .as_deref()
        .and_then(|s| coerce_number(&Value::String(s.to_string())))
    {
        Some(n) => num_to_i64(&n),
        None => {
            return http::send_query_validation_error(vec![(
                "tagId".into(),
                "Expected number, received nan".into(),
            )])
        }
    };
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::find_by_parent_tag_id(&conn, parent_tag_id) {
            Ok(rows) => http::send_ok(&rows),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// DELETE /api/TagsInTag/:id (deleteByParentTagId)
pub async fn delete_one(AxPath(id): AxPath<String>, Query(q): Query<WriteQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete tag links");
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    if let Some(n) = number_id(&id) {
        if let Err(e) = repo::delete_by_parent_tag_id(&conn, n) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_status_ok()
}

/// POST /api/TagsInTag/deleteAllTagsByMetaId ({ itemId, metaId })
pub async fn delete_all_tags_by_meta_id(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete tag links by meta");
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
    let item_id = required_coerced(&mut obj, "itemId", &mut issues);
    let meta_id = required_coerced(&mut obj, "metaId", &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::delete_by_parent_and_meta(&conn, num_to_i64(&item_id.unwrap()), num_to_i64(&meta_id.unwrap())) {
            Ok(()) => http::send_status_ok(),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/TagsInTag/deleteFromTag ({ parentTagId, tagId })
pub async fn delete_from_tag(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("unlink a tag");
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
    let parent_tag_id = required_coerced(&mut obj, "parentTagId", &mut issues);
    let tag_id = required_coerced(&mut obj, "tagId", &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::delete_one(&conn, num_to_i64(&parent_tag_id.unwrap()), num_to_i64(&tag_id.unwrap())) {
            Ok(()) => http::send_status_ok(),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}
