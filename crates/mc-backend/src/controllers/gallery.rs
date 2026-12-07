//! Gallery controller: port of `api/controllers/Gallery.controller.ts` and
//! `api/routes/Gallery.routes.ts` (v3.2).
//!
//!   POST   /api/Gallery/sync                 scan folders/zips into galleries
//!   GET    /api/Gallery                      list -> { items, total }
//!   POST   /api/Gallery                      create a manual gallery -> 201 { gallery }
//!   POST   /api/Gallery/from-tag             manual gallery from a tag's images
//!   GET    /api/Gallery/candidates           image picker -> { items, total }
//!   GET    /api/Gallery/{id}                 -> { gallery }
//!   PUT    /api/Gallery/{id}                 -> { gallery }
//!   DELETE /api/Gallery/{id}                 manual: delete, scanned: hide
//!   GET    /api/Gallery/{id}/images          -> { images, total }
//!   POST   /api/Gallery/{id}/images          -> { added, tagged, gallery }
//!   POST   /api/Gallery/{id}/images/remove   -> { removed, gallery }
//!   POST   /api/Gallery/{id}/images/reorder  -> { gallery }
//!   POST   /api/Gallery/{id}/apply-tags      -> { tagged }
//!   PUT    /api/Gallery/{id}/tags            -> { tagged, gallery }
//!
//! Request validation mirrors the zod schemas in `shared/schemas/requests.ts`.

use std::collections::HashMap;

use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::Response;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::db;
use crate::http;
use crate::repositories::tags;
use crate::services::galleries as svc;
use crate::validation::{coerce_number, js_string_to_number, type_name};

pub(crate) type Issues = Vec<(String, String)>;
pub(crate) type Params = HashMap<String, String>;

const FOLLOWS_FOLDER: &str = "Images of a folder or zip gallery follow the folder.";

// ------------------------------------------------------- zod-like helpers

/// `z.coerce.number().int()` plus optional min/max (`positive` = min 1 exclusive 0).
pub(crate) fn coerce_int(v: &Value, path: &str, positive: bool, min0: bool, max: Option<i64>, issues: &mut Issues) -> Option<i64> {
    let Some(n) = coerce_number(v).and_then(|n| n.as_f64()) else {
        issues.push((path.into(), "Expected number, received nan".into()));
        return None;
    };
    let before = issues.len();
    if n.fract() != 0.0 {
        issues.push((path.into(), "Expected integer, received float".into()));
    }
    if positive && n <= 0.0 {
        issues.push((path.into(), "Number must be greater than 0".into()));
    }
    if min0 && n < 0.0 {
        issues.push((path.into(), "Number must be greater than or equal to 0".into()));
    }
    if let Some(max) = max {
        if n > max as f64 {
            issues.push((path.into(), format!("Number must be less than or equal to {max}")));
        }
    }
    if issues.len() == before { Some(n as i64) } else { None }
}

fn query_int(p: &Params, key: &str, positive: bool, min0: bool, max: Option<i64>, issues: &mut Issues) -> Option<i64> {
    p.get(key).and_then(|s| coerce_int(&Value::String(s.clone()), key, positive, min0, max, issues))
}

fn query_enum(p: &Params, key: &str, allowed: &[&str], issues: &mut Issues) -> Option<String> {
    let v = p.get(key)?;
    if allowed.contains(&v.as_str()) {
        return Some(v.clone());
    }
    let expected = allowed.iter().map(|a| format!("'{a}'")).collect::<Vec<_>>().join(" | ");
    issues.push((key.into(), format!("Invalid enum value. Expected {expected}, received '{v}'")));
    None
}

/// `z.string().trim().min(min).max(500)`; `None` input -> "Required" unless optional.
fn body_string(body: &Map<String, Value>, key: &str, min: usize, optional: bool, issues: &mut Issues) -> Option<String> {
    match body.get(key) {
        None => {
            if !optional {
                issues.push((key.into(), "Required".into()));
            }
            None
        }
        Some(Value::String(s)) => {
            let t = s.trim().to_string();
            let len = t.encode_utf16().count();
            if len < min {
                issues.push((key.into(), format!("String must contain at least {min} character(s)")));
                return None;
            }
            if len > 500 {
                issues.push((key.into(), "String must contain at most 500 character(s)".into()));
                return None;
            }
            Some(t)
        }
        Some(other) => {
            issues.push((key.into(), format!("Expected string, received {}", type_name(other))));
            None
        }
    }
}

pub(crate) fn body_bool(body: &Map<String, Value>, key: &str, issues: &mut Issues) -> Option<bool> {
    match body.get(key) {
        None => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(other) => {
            issues.push((key.into(), format!("Expected boolean, received {}", type_name(other))));
            None
        }
    }
}

/// `z.array(z.coerce.number().int().positive())` with optional bounds.
pub(crate) fn body_id_array(
    body: &Map<String, Value>,
    key: &str,
    optional: bool,
    min: Option<usize>,
    max: Option<usize>,
    issues: &mut Issues,
) -> Option<Vec<i64>> {
    match body.get(key) {
        None => {
            if !optional {
                issues.push((key.into(), "Required".into()));
            }
            None
        }
        Some(Value::Array(items)) => {
            let before = issues.len();
            if let Some(min) = min {
                if items.len() < min {
                    issues.push((key.into(), format!("Array must contain at least {min} element(s)")));
                }
            }
            if let Some(max) = max {
                if items.len() > max {
                    issues.push((key.into(), format!("Array must contain at most {max} element(s)")));
                }
            }
            let ids: Vec<i64> = items
                .iter()
                .enumerate()
                .filter_map(|(i, v)| coerce_int(v, &format!("{key}.{i}"), true, false, None, issues))
                .collect();
            if issues.len() == before { Some(ids) } else { None }
        }
        Some(other) => {
            issues.push((key.into(), format!("Expected array, received {}", type_name(other))));
            None
        }
    }
}

pub(crate) fn parse_body(body: &Bytes) -> Map<String, Value> {
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

pub(crate) fn db_path(p: &Params) -> String {
    p.get("path").cloned().unwrap_or_default()
}

/// `idOf(req)`: a positive integer, else 400.
fn id_of(raw: &str) -> Option<i64> {
    let n = js_string_to_number(raw)?;
    (n.is_finite() && n.fract() == 0.0 && n > 0.0).then_some(n as i64)
}

enum Fail {
    Resp(Response),
    Db(String),
}

impl From<rusqlite::Error> for Fail {
    fn from(e: rusqlite::Error) -> Self {
        Fail::Db(e.to_string())
    }
}

fn finish(msg: &str, result: Result<Response, Fail>) -> Response {
    match result {
        Ok(r) | Err(Fail::Resp(r)) => r,
        Err(Fail::Db(e)) => {
            eprintln!("{msg} {e}");
            http::send_server_error(msg.to_string())
        }
    }
}

fn open(p: &Params) -> Result<db::DbConn, Fail> {
    db::open_rw(&db_path(p)).map_err(|e| Fail::Db(e.to_string()))
}

/// Resolve `{id}` and load the gallery, or the 400/404 response.
fn load(conn: &Connection, raw_id: &str) -> Result<svc::GalleryRow, Fail> {
    let Some(id) = id_of(raw_id) else {
        return Err(Fail::Resp(http::send_bad_request("Invalid gallery id")));
    };
    svc::find_by_id(conn, id)?.ok_or_else(|| Fail::Resp(http::send_not_found("Gallery not found")))
}

fn follows_folder() -> Fail {
    Fail::Resp(http::send_json(StatusCode::CONFLICT, &json!({ "message": FOLLOWS_FOLDER })))
}

// -------------------------------------------------------------- handlers

/// POST /api/Gallery/sync
pub async fn sync(Query(p): Query<Params>, body: Bytes) -> Response {
    let body = parse_body(&body);
    let untagged = body.get("detect").and_then(Value::as_str) == Some("untagged");
    finish("Some error occurred while scanning galleries.", (|| {
        let conn = open(&p)?;
        Ok(http::send_ok(&svc::sync_galleries(&conn, untagged)?))
    })())
}

/// GET /api/Gallery
pub async fn list(Query(p): Query<Params>) -> Response {
    let mut issues = Issues::new();
    let tag_id = query_int(&p, "tagId", true, false, None, &mut issues);
    let sort = query_enum(&p, "sort", &["newest", "title", "rating", "images", "date"], &mut issues);
    let kind = query_enum(&p, "kind", &["folder", "zip", "manual"], &mut issues);
    let favorite = query_enum(&p, "favorite", &["0", "1", "true", "false"], &mut issues);
    let limit = query_int(&p, "limit", true, false, Some(500), &mut issues);
    let offset = query_int(&p, "offset", false, true, None, &mut issues);
    if !issues.is_empty() {
        return http::send_query_validation_error(issues);
    }
    let query = svc::ListQuery {
        tag_id,
        q: p.get("q").cloned(),
        favorite: matches!(favorite.as_deref(), Some("1") | Some("true")),
        kind,
        sort,
        limit: limit.map(|n| n as f64),
        offset: offset.map(|n| n as f64),
        ..Default::default()
    };
    finish("Some error occurred while retrieving galleries.", (|| {
        let conn = open(&p)?;
        let items = svc::list(&conn, &query)?;
        let total = svc::count(&conn, &query)?;
        Ok(http::send_ok(&json!({ "items": items, "total": total })))
    })())
}

/// POST /api/Gallery
pub async fn create(Query(p): Query<Params>, body: Bytes) -> Response {
    let body = parse_body(&body);
    let mut issues = Issues::new();
    let title = body_string(&body, "title", 1, false, &mut issues);
    let media_ids = body_id_array(&body, "mediaIds", true, None, None, &mut issues);
    let tag_ids = body_id_array(&body, "tagIds", true, None, None, &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let title = title.unwrap_or_default();
    finish("Some error occurred while creating the gallery.", (|| {
        let conn = open(&p)?;
        let id = svc::create(&conn, &title, "manual", None, None)?;
        if let Some(ids) = media_ids.as_ref().filter(|ids| !ids.is_empty()) {
            svc::add_images(&conn, id, ids)?;
            if let Some(first) = svc::list_images(&conn, id, Some(1.0), None)?.first() {
                let mut patch = Map::new();
                patch.insert("coverMediaId".into(), first.get("mediaId").cloned().unwrap_or(Value::Null));
                svc::update(&conn, id, &patch)?;
            }
        }
        if let Some(ids) = tag_ids.as_ref().filter(|ids| !ids.is_empty()) {
            svc::set_tags(&conn, id, ids)?;
        }
        Ok(http::send_created(&json!({ "gallery": svc::get_item(&conn, id)? })))
    })())
}

/// POST /api/Gallery/from-tag
pub async fn from_tag(Query(p): Query<Params>, body: Bytes) -> Response {
    let body = parse_body(&body);
    let mut issues = Issues::new();
    let tag_id = match body.get("tagId") {
        None => {
            issues.push(("tagId".into(), "Required".into()));
            None
        }
        Some(v) => coerce_int(v, "tagId", true, false, None, &mut issues),
    };
    let title = body_string(&body, "title", 0, true, &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let tag_id = tag_id.unwrap_or_default();
    finish("Some error occurred while creating the gallery.", (|| {
        let conn = open(&p)?;
        let Some(tag) = tags::find_by_id(&conn, tag_id)? else {
            return Err(Fail::Resp(http::send_not_found("Tag not found")));
        };
        let media_ids = svc::list_image_media_ids_by_tag(&conn, tag_id)?;
        if media_ids.is_empty() {
            return Err(Fail::Resp(http::send_bad_request("No images carry this tag.")));
        }
        let tag_name = tag.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let title = title
            .filter(|t| !t.is_empty())
            .or_else(|| (!tag_name.is_empty()).then_some(tag_name))
            .unwrap_or_else(|| format!("#{tag_id}"));
        let id = svc::create(&conn, &title, "manual", None, Some(media_ids[0]))?;
        svc::add_images(&conn, id, &media_ids)?;
        svc::set_tags(&conn, id, &[tag_id])?;
        Ok(http::send_created(&json!({ "gallery": svc::get_item(&conn, id)? })))
    })())
}

/// GET /api/Gallery/candidates
pub async fn candidates(Query(p): Query<Params>) -> Response {
    let mut issues = Issues::new();
    let tag_id = query_int(&p, "tagId", true, false, None, &mut issues);
    let limit = query_int(&p, "limit", true, false, Some(200), &mut issues);
    let offset = query_int(&p, "offset", false, true, None, &mut issues);
    if !issues.is_empty() {
        return http::send_query_validation_error(issues);
    }
    finish("Some error occurred while retrieving images.", (|| {
        let conn = open(&p)?;
        let v = svc::list_image_media(
            &conn,
            p.get("q").map(String::as_str),
            tag_id,
            limit.map(|n| n as f64),
            offset.map(|n| n as f64),
        )?;
        Ok(http::send_ok(&v))
    })())
}

/// GET /api/Gallery/{id}
pub async fn get_one(Path(id): Path<String>, Query(p): Query<Params>) -> Response {
    finish("Some error occurred while retrieving the gallery.", (|| {
        let conn = open(&p)?;
        let g = load(&conn, &id)?;
        Ok(http::send_ok(&json!({ "gallery": svc::get_item(&conn, g.id)? })))
    })())
}

/// PUT /api/Gallery/{id}
pub async fn update(Path(id): Path<String>, Query(p): Query<Params>, body: Bytes) -> Response {
    let body = parse_body(&body);
    let mut issues = Issues::new();
    let mut patch = Map::new();
    if let Some(t) = body_string(&body, "title", 1, true, &mut issues) {
        patch.insert("title".into(), Value::String(t));
    }
    for key in ["date", "details"] {
        match body.get(key) {
            None => {}
            Some(v @ (Value::Null | Value::String(_))) => {
                patch.insert(key.into(), v.clone());
            }
            Some(other) => issues.push((key.into(), format!("Expected string, received {}", type_name(other)))),
        }
    }
    if let Some(v) = body.get("rating") {
        let before = issues.len();
        if let Some(n) = coerce_int(v, "rating", false, true, Some(5), &mut issues) {
            if issues.len() == before {
                patch.insert("rating".into(), Value::from(n));
            }
        }
    }
    if let Some(b) = body_bool(&body, "favorite", &mut issues) {
        patch.insert("favorite".into(), Value::Bool(b));
    }
    match body.get("coverMediaId") {
        None => {}
        Some(Value::Null) => {
            patch.insert("coverMediaId".into(), Value::Null);
        }
        Some(v) => {
            if let Some(n) = coerce_int(v, "coverMediaId", true, false, None, &mut issues) {
                patch.insert("coverMediaId".into(), Value::from(n));
            }
        }
    }
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    finish("Some error occurred while updating the gallery.", (|| {
        let conn = open(&p)?;
        let g = load(&conn, &id)?;
        svc::update(&conn, g.id, &patch)?;
        Ok(http::send_ok(&json!({ "gallery": svc::get_item(&conn, g.id)? })))
    })())
}

/// DELETE /api/Gallery/{id}: manual galleries go away; scanned ones are
/// hidden so the next scan does not bring them back.
pub async fn delete(Path(id): Path<String>, Query(p): Query<Params>) -> Response {
    finish("Some error occurred while deleting the gallery.", (|| {
        let conn = open(&p)?;
        let g = load(&conn, &id)?;
        if g.kind == "manual" {
            svc::delete(&conn, g.id)?;
        } else {
            let mut patch = Map::new();
            patch.insert("hidden".into(), Value::Bool(true));
            svc::update(&conn, g.id, &patch)?;
        }
        Ok(http::send_ok(&json!({ "deletedId": g.id })))
    })())
}

/// GET /api/Gallery/{id}/images
pub async fn images(Path(id): Path<String>, Query(p): Query<Params>) -> Response {
    let mut issues = Issues::new();
    let limit = query_int(&p, "limit", true, false, Some(1000), &mut issues);
    let offset = query_int(&p, "offset", false, true, None, &mut issues);
    if !issues.is_empty() {
        return http::send_query_validation_error(issues);
    }
    finish("Some error occurred while retrieving gallery images.", (|| {
        let conn = open(&p)?;
        let g = load(&conn, &id)?;
        let images = svc::list_images(&conn, g.id, limit.map(|n| n as f64), offset.map(|n| n as f64))?;
        let total = svc::count_images(&conn, g.id)?;
        Ok(http::send_ok(&json!({ "images": images, "total": total })))
    })())
}

fn media_ids_body(body: &Bytes, flag: &str) -> Result<(Vec<i64>, bool), Response> {
    let body = parse_body(body);
    let mut issues = Issues::new();
    let ids = body_id_array(&body, "mediaIds", false, Some(1), Some(5000), &mut issues);
    let flag = body_bool(&body, flag, &mut issues);
    if !issues.is_empty() {
        return Err(http::send_validation_error(issues));
    }
    Ok((ids.unwrap_or_default(), flag.unwrap_or(false)))
}

/// POST /api/Gallery/{id}/images
pub async fn add_images(Path(id): Path<String>, Query(p): Query<Params>, body: Bytes) -> Response {
    let (ids, apply_tags) = match media_ids_body(&body, "applyTags") {
        Ok(v) => v,
        Err(r) => return r,
    };
    finish("Some error occurred while adding images.", (|| {
        let conn = open(&p)?;
        let g = load(&conn, &id)?;
        if g.kind != "manual" {
            return Err(follows_folder());
        }
        let added = svc::add_images(&conn, g.id, &ids)?;
        let tagged = if apply_tags {
            svc::apply_gallery_tags_to_images(&conn, g.id, Some(&ids))?.get("tagged").cloned().unwrap_or(json!(0))
        } else {
            json!(0)
        };
        Ok(http::send_ok(&json!({ "added": added, "tagged": tagged, "gallery": svc::get_item(&conn, g.id)? })))
    })())
}

/// POST /api/Gallery/{id}/images/remove
pub async fn remove_images(Path(id): Path<String>, Query(p): Query<Params>, body: Bytes) -> Response {
    let (ids, _) = match media_ids_body(&body, "applyTags") {
        Ok(v) => v,
        Err(r) => return r,
    };
    finish("Some error occurred while removing images.", (|| {
        let conn = open(&p)?;
        let g = load(&conn, &id)?;
        if g.kind != "manual" {
            return Err(follows_folder());
        }
        let removed = svc::remove_images(&conn, g.id, &ids)?;
        Ok(http::send_ok(&json!({ "removed": removed, "gallery": svc::get_item(&conn, g.id)? })))
    })())
}

/// POST /api/Gallery/{id}/images/reorder
pub async fn reorder_images(Path(id): Path<String>, Query(p): Query<Params>, body: Bytes) -> Response {
    let (ids, _) = match media_ids_body(&body, "applyTags") {
        Ok(v) => v,
        Err(r) => return r,
    };
    finish("Some error occurred while reordering images.", (|| {
        let conn = open(&p)?;
        let g = load(&conn, &id)?;
        if g.kind != "manual" {
            return Err(follows_folder());
        }
        svc::reorder_images(&conn, g.id, &ids)?;
        Ok(http::send_ok(&json!({ "gallery": svc::get_item(&conn, g.id)? })))
    })())
}

/// POST /api/Gallery/{id}/apply-tags
pub async fn apply_tags(Path(id): Path<String>, Query(p): Query<Params>) -> Response {
    finish("Some error occurred while tagging images.", (|| {
        let conn = open(&p)?;
        let g = load(&conn, &id)?;
        Ok(http::send_ok(&svc::apply_gallery_tags_to_images(&conn, g.id, None)?))
    })())
}

/// PUT /api/Gallery/{id}/tags
pub async fn set_tags(Path(id): Path<String>, Query(p): Query<Params>, body: Bytes) -> Response {
    let body = parse_body(&body);
    let mut issues = Issues::new();
    let tag_ids = body_id_array(&body, "tagIds", false, None, Some(500), &mut issues);
    let apply = body_bool(&body, "applyToImages", &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let tag_ids = tag_ids.unwrap_or_default();
    finish("Some error occurred while updating gallery tags.", (|| {
        let conn = open(&p)?;
        let g = load(&conn, &id)?;
        svc::set_tags(&conn, g.id, &tag_ids)?;
        let tagged = if apply.unwrap_or(false) {
            svc::apply_gallery_tags_to_images(&conn, g.id, None)?.get("tagged").cloned().unwrap_or(json!(0))
        } else {
            json!(0)
        };
        Ok(http::send_ok(&json!({ "tagged": tagged, "gallery": svc::get_item(&conn, g.id)? })))
    })())
}
