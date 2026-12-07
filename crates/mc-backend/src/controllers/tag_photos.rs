//! Tag photos: the `/api/Tag/{id}/photos*` part of `api/controllers/Tag.controller.ts` (v3.2).
//!
//!   GET    /api/Tag/{id}/photos                 -> { photos }
//!   POST   /api/Tag/{id}/photos                 upload (base64) or URL -> 201 { photo }
//!   POST   /api/Tag/{id}/photos/from-library    -> { added, duplicates, skipped, limitReached }
//!   POST   /api/Tag/{id}/photos/reorder         -> { photos }
//!   PUT    /api/Tag/{id}/photos/{photoId}       -> { photo }
//!   DELETE /api/Tag/{id}/photos/{photoId}       -> { deletedId }
//!
//! Listing first turns the old slot files (alt, extras, unlinked cover) into photos.

use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::{json, Map, Value};

use crate::controllers::gallery::{body_bool, body_id_array, db_path, parse_body, Issues, Params};
use crate::db;
use crate::http;
use crate::services::tag_photos as svc;
use crate::validation::{js_string_to_number, type_name};

/// `parsePositiveId`: `Number(value)`, integer > 0.
fn positive_id(raw: &str) -> Option<i64> {
    let n = js_string_to_number(raw)?;
    (n.is_finite() && n.fract() == 0.0 && n > 0.0).then_some(n as i64)
}

/// `db.path`: the library folder, the parent of the `?path=` sqlite file.
fn library_dir(db_file: &str) -> String {
    std::path::Path::new(db_file).parent().and_then(|p| p.to_str()).unwrap_or("").to_string()
}

fn fail(fallback: &str, e: svc::PhotoError) -> Response {
    if e.status >= 500 {
        eprintln!("{fallback} {}", e.message);
        return http::send_server_error(fallback.to_string());
    }
    let status = StatusCode::from_u16(e.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    http::send_json(status, &e.body())
}

fn db_fail(fallback: &str, e: impl std::fmt::Display) -> Response {
    eprintln!("{fallback} {e}");
    http::send_server_error(fallback.to_string())
}

/// `z.string().nullable().optional()`.
fn nullable_string(body: &Map<String, Value>, key: &str, issues: &mut Issues) {
    match body.get(key) {
        None | Some(Value::Null) | Some(Value::String(_)) => {}
        Some(other) => issues.push((key.into(), format!("Expected string, received {}", type_name(other)))),
    }
}

/// `z.number().int().nullable().optional()`.
fn nullable_int(body: &Map<String, Value>, key: &str, issues: &mut Issues) {
    match body.get(key) {
        None | Some(Value::Null) => {}
        Some(Value::Number(n)) => {
            if n.as_f64().is_some_and(|f| f.fract() != 0.0) {
                issues.push((key.into(), "Expected integer, received float".into()));
            }
        }
        Some(other) => issues.push((key.into(), format!("Expected number, received {}", type_name(other)))),
    }
}

const SOURCES: [&str; 4] = ["upload", "url", "scraper", "import"];

fn source_enum(body: &Map<String, Value>, issues: &mut Issues) -> Option<String> {
    let expected = SOURCES.iter().map(|a| format!("'{a}'")).collect::<Vec<_>>().join(" | ");
    match body.get("source") {
        None => None,
        Some(Value::String(s)) if SOURCES.contains(&s.as_str()) => Some(s.clone()),
        Some(Value::String(s)) => {
            issues.push(("source".into(), format!("Invalid enum value. Expected {expected}, received '{s}'")));
            None
        }
        Some(other) => {
            issues.push(("source".into(), format!("Expected {expected}, received {}", type_name(other))));
            None
        }
    }
}

/// GET /api/Tag/{id}/photos
pub async fn list(Path(id): Path<String>, Query(p): Query<Params>) -> Response {
    const MSG: &str = "Some error occurred while retrieving tag photos.";
    let Some(tag_id) = positive_id(&id) else { return http::send_bad_request("Invalid tag id") };
    let db_file = db_path(&p);
    let conn = match db::open_rw(&db_file) {
        Ok(c) => c,
        Err(e) => return db_fail(MSG, e),
    };
    crate::services::tag_covers::migrate_tag_slots_to_photos(&conn, &library_dir(&db_file), tag_id);
    match svc::list_by_tag_id(&conn, tag_id) {
        Ok(photos) => http::send_ok(&json!({ "photos": photos })),
        Err(e) => db_fail(MSG, e),
    }
}

/// POST /api/Tag/{id}/photos
pub async fn add(Path(id): Path<String>, Query(p): Query<Params>, body: Bytes) -> Response {
    const MSG: &str = "Some error occurred while adding the photo.";
    let body = parse_body(&body);
    let mut issues = Issues::new();
    if let Some(v) = body.get("attribution") {
        issues.push(("attribution".into(), format!("Expected never, received {}", type_name(v))));
    }
    nullable_string(&body, "url", &mut issues);
    nullable_string(&body, "image", &mut issues);
    let source = source_enum(&body, &mut issues);
    nullable_string(&body, "caption", &mut issues);
    nullable_int(&body, "year", &mut issues);
    let favorite = body_bool(&body, "favorite", &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let Some(tag_id) = positive_id(&id) else { return http::send_bad_request("Invalid tag id") };
    let db_path = db_path(&p);
    let check = db::open_rw(&db_path).map_err(|e| e.to_string()).map(|conn| svc::check_can_add(&conn, tag_id));
    match check {
        Err(e) => return db_fail(MSG, e),
        Ok(Err(e)) => return fail(MSG, e),
        Ok(Ok(())) => {}
    }
    let src = svc::source_of(&body);
    let is_url = matches!(src, svc::PhotoSource::Url(_));
    let buffer = match svc::read_source(src).await {
        Ok(b) => b,
        Err(e) => return fail(MSG, e),
    };
    let input = svc::AddInput {
        source,
        is_url,
        caption: svc::normalize_caption(body.get("caption")),
        year: svc::normalize_year(body.get("year")),
        favorite: favorite == Some(true),
        source_media_id: None,
        attribution: None,
    };
    let conn = match db::open_rw(&db_path) {
        Ok(c) => c,
        Err(e) => return db_fail(MSG, e),
    };
    match svc::add_tag_photo(&conn, &library_dir(&db_path), tag_id, &buffer, &input) {
        Ok(photo) => http::send_created(&json!({ "photo": photo })),
        Err(e) => fail(MSG, e),
    }
}

/// POST /api/Tag/{id}/photos/from-library
pub async fn from_library(Path(id): Path<String>, Query(p): Query<Params>, body: Bytes) -> Response {
    const MSG: &str = "Some error occurred while adding photos from the library.";
    let body = parse_body(&body);
    let mut issues = Issues::new();
    let ids = body_id_array(&body, "mediaIds", false, Some(1), Some(500), &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let Some(tag_id) = positive_id(&id) else { return http::send_bad_request("Invalid tag id") };
    let db_path = db_path(&p);
    let conn = match db::open_rw(&db_path) {
        Ok(c) => c,
        Err(e) => return db_fail(MSG, e),
    };
    match svc::add_from_library(&conn, &library_dir(&db_path), tag_id, &ids.unwrap_or_default()) {
        Ok(result) => http::send_ok(&result),
        Err(e) => fail(MSG, e),
    }
}

/// POST /api/Tag/{id}/photos/reorder
pub async fn reorder(Path(id): Path<String>, Query(p): Query<Params>, body: Bytes) -> Response {
    const MSG: &str = "Some error occurred while reordering photos.";
    let body = parse_body(&body);
    let mut issues = Issues::new();
    let ids = body_id_array(&body, "ids", false, None, None, &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let Some(tag_id) = positive_id(&id) else { return http::send_bad_request("Invalid tag id") };
    let result = db::open_rw(&db_path(&p)).map_err(|e| e.to_string()).and_then(|conn| {
        svc::reorder(&conn, tag_id, &ids.unwrap_or_default()).map_err(|e| e.to_string())?;
        svc::list_by_tag_id(&conn, tag_id).map_err(|e| e.to_string())
    });
    match result {
        Ok(photos) => http::send_ok(&json!({ "photos": photos })),
        Err(e) => db_fail(MSG, e),
    }
}

/// PUT /api/Tag/{id}/photos/{photoId}
pub async fn update(Path((id, photo_id)): Path<(String, String)>, Query(p): Query<Params>, body: Bytes) -> Response {
    const MSG: &str = "Some error occurred while updating the photo.";
    let body = parse_body(&body);
    let mut issues = Issues::new();
    body_bool(&body, "favorite", &mut issues);
    nullable_string(&body, "caption", &mut issues);
    nullable_int(&body, "year", &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    // zod strips unknown keys.
    let patch: Map<String, Value> =
        body.into_iter().filter(|(k, _)| matches!(k.as_str(), "favorite" | "caption" | "year")).collect();
    let (Some(tag_id), Some(photo_id)) = (positive_id(&id), positive_id(&photo_id)) else {
        return http::send_bad_request("Invalid id");
    };
    let result = db::open_rw(&db_path(&p))
        .map_err(|e| e.to_string())
        .and_then(|conn| svc::update_tag_photo(&conn, tag_id, photo_id, &patch).map_err(|e| e.to_string()));
    match result {
        Ok(Some(photo)) => http::send_ok(&json!({ "photo": photo })),
        Ok(None) => http::send_not_found("Photo not found"),
        Err(e) => db_fail(MSG, e),
    }
}

/// DELETE /api/Tag/{id}/photos/{photoId}
pub async fn delete(Path((id, photo_id)): Path<(String, String)>, Query(p): Query<Params>) -> Response {
    const MSG: &str = "Some error occurred while deleting the photo.";
    let (Some(tag_id), Some(photo_id)) = (positive_id(&id), positive_id(&photo_id)) else {
        return http::send_bad_request("Invalid id");
    };
    let db_path = db_path(&p);
    let result = db::open_rw(&db_path)
        .map_err(|e| e.to_string())
        .and_then(|conn| svc::delete_tag_photo(&conn, &library_dir(&db_path), tag_id, photo_id).map_err(|e| e.to_string()));
    match result {
        Ok(true) => http::send_ok(&json!({ "deletedId": photo_id })),
        Ok(false) => http::send_not_found("Photo not found"),
        Err(e) => db_fail(MSG, e),
    }
}
