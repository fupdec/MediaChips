//! Tag image slots, Openverse import and sorted ids: the rest of
//! `api/controllers/Tag.controller.ts` (v3.2).
//!
//!   GET    /api/Tag/{id}/images                 -> { slots } (old slot files become photos first)
//!   PUT    /api/Tag/{id}/images/{slot}          -> { slot, photoId, created }
//!   DELETE /api/Tag/{id}/images/{slot}          -> { slot }
//!   GET    /api/Tag/openverse/search            -> { results, hasNext }
//!   POST   /api/Tag/{id}/photos/openverse       -> 201 { photo }
//!   POST   /api/Tag/sortedIds                   -> { ids }

use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::{json, Map, Value};

use crate::controllers::gallery::{db_path, parse_body, Issues, Params};
use crate::db;
use crate::http;
use crate::services::openverse;
use crate::services::tag_covers as covers;
use crate::services::tag_items_loader;
use crate::services::tag_photos as photos;
use crate::validation::{coerce_number, js_string_to_number, type_name};

fn positive_id(raw: &str) -> Option<i64> {
    let n = js_string_to_number(raw)?;
    (n.is_finite() && n.fract() == 0.0 && n > 0.0).then_some(n as i64)
}

fn library_dir(db_file: &str) -> String {
    std::path::Path::new(db_file).parent().and_then(|p| p.to_str()).unwrap_or("").to_string()
}

fn fail(fallback: &str, e: photos::PhotoError) -> Response {
    if e.status >= 500 && e.status != 502 {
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

fn slot_target(id: &str, slot: &str) -> Option<(i64, String)> {
    let tag_id = positive_id(id)?;
    covers::is_tag_image_slot(slot).then(|| (tag_id, slot.to_string()))
}

/// GET /api/Tag/{id}/images
pub async fn list_slots(Path(id): Path<String>, Query(p): Query<Params>) -> Response {
    const MSG: &str = "Some error occurred while retrieving tag images.";
    let Some(tag_id) = positive_id(&id) else { return http::send_bad_request("Invalid tag id") };
    let db_file = db_path(&p);
    let conn = match db::open_rw(&db_file) {
        Ok(c) => c,
        Err(e) => return db_fail(MSG, e),
    };
    covers::migrate_tag_slots_to_photos(&conn, &library_dir(&db_file), tag_id);
    match covers::list_slots(&conn, tag_id) {
        Ok(slots) => http::send_ok(&json!({ "slots": slots.iter().map(|s| s.to_json()).collect::<Vec<_>>() })),
        Err(e) => db_fail(MSG, e),
    }
}

fn nullable_string(body: &Map<String, Value>, key: &str, issues: &mut Issues) {
    match body.get(key) {
        None | Some(Value::Null) | Some(Value::String(_)) => {}
        Some(other) => issues.push((key.into(), format!("Expected string, received {}", type_name(other)))),
    }
}

const SOURCES: [&str; 4] = ["upload", "url", "scraper", "import"];

/// `TagImageSlotSetRequestSchema` -> (photoId, source).
fn validate_slot_body(body: &Map<String, Value>) -> Result<(Option<i64>, Option<String>), Issues> {
    let mut issues = Issues::new();
    // photoId: z.coerce.number().int().positive().optional()
    let mut photo_id = None;
    if let Some(v) = body.get("photoId") {
        match coerce_number(v).and_then(|n| n.as_f64()) {
            None => issues.push(("photoId".into(), "Expected number, received nan".into())),
            Some(n) => {
                let before = issues.len();
                if n.fract() != 0.0 {
                    issues.push(("photoId".into(), "Expected integer, received float".into()));
                }
                if n <= 0.0 {
                    issues.push(("photoId".into(), "Number must be greater than 0".into()));
                }
                if issues.len() == before {
                    photo_id = Some(n as i64);
                }
            }
        }
    }
    nullable_string(body, "url", &mut issues);
    nullable_string(body, "image", &mut issues);
    let expected = SOURCES.iter().map(|a| format!("'{a}'")).collect::<Vec<_>>().join(" | ");
    let source = match body.get("source") {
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
    };
    match body.get("crop") {
        None | Some(Value::Null) => {}
        Some(Value::Object(c)) => {
            for k in ["x", "y", "w", "h"] {
                match c.get(k) {
                    Some(Value::Number(_)) => {}
                    None => issues.push((format!("crop.{k}"), "Required".into())),
                    Some(other) => issues.push((format!("crop.{k}"), format!("Expected number, received {}", type_name(other)))),
                }
            }
        }
        Some(other) => issues.push(("crop".into(), format!("Expected object, received {}", type_name(other)))),
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    // .refine(photoId != null || Boolean(url) || Boolean(image))
    let truthy = |k: &str| body.get(k).and_then(Value::as_str).is_some_and(|s| !s.is_empty());
    if photo_id.is_none() && !truthy("url") && !truthy("image") {
        return Err(vec![(String::new(), "Provide photoId, url or image".into())]);
    }
    Ok((photo_id, source))
}

/// PUT /api/Tag/{id}/images/{slot}
pub async fn set_slot(Path((id, slot)): Path<(String, String)>, Query(p): Query<Params>, body: Bytes) -> Response {
    const MSG: &str = "Some error occurred while saving the tag image.";
    let body = parse_body(&body);
    let (photo_id, source) = match validate_slot_body(&body) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let Some((tag_id, slot)) = slot_target(&id, &slot) else {
        return http::send_bad_request("Invalid tag id or image slot");
    };
    let crop = covers::normalize_tag_crop(body.get("crop"));
    let db_file = db_path(&p);
    let lib = library_dir(&db_file);
    if let Some(photo_id) = photo_id {
        let result = db::open_rw(&db_file)
            .map_err(|e| photos::PhotoError::new(e.to_string(), 500))
            .and_then(|conn| covers::set_from_photo(&conn, &lib, tag_id, &slot, photo_id, crop.as_ref()));
        return match result {
            Ok(info) => http::send_ok(&json!({ "slot": info, "photoId": photo_id, "created": false })),
            Err(e) => fail(MSG, e),
        };
    }
    // setTagImageFromSource: add the picture to the photos (or reuse its duplicate), then render.
    let check = db::open_rw(&db_file)
        .map_err(|e| photos::PhotoError::new(e.to_string(), 500))
        .and_then(|conn| photos::check_can_add(&conn, tag_id));
    if let Err(e) = check {
        return fail(MSG, e);
    }
    let src = photos::source_of(&body);
    let is_url = matches!(src, photos::PhotoSource::Url(_));
    let buffer = match photos::read_source(src).await {
        Ok(b) => b,
        Err(e) => return fail(MSG, e),
    };
    let input = photos::AddInput {
        source,
        is_url,
        caption: Value::Null,
        year: Value::Null,
        favorite: false,
        source_media_id: None,
        attribution: None,
    };
    let conn = match db::open_rw(&db_file) {
        Ok(c) => c,
        Err(e) => return db_fail(MSG, e),
    };
    let (photo_id, created) = match photos::add_tag_photo(&conn, &lib, tag_id, &buffer, &input) {
        Ok(photo) => (photo.get("id").and_then(Value::as_i64).unwrap_or(0), true),
        Err(e) if e.code == Some("duplicate") && e.duplicate_of.is_some() => (e.duplicate_of.unwrap_or(0), false),
        Err(e) => return fail(MSG, e),
    };
    match covers::set_from_photo(&conn, &lib, tag_id, &slot, photo_id, crop.as_ref()) {
        Ok(info) => http::send_ok(&json!({ "slot": info, "photoId": photo_id, "created": created })),
        Err(e) => fail(MSG, e),
    }
}

/// DELETE /api/Tag/{id}/images/{slot}
pub async fn clear_slot(Path((id, slot)): Path<(String, String)>, Query(p): Query<Params>) -> Response {
    const MSG: &str = "Some error occurred while removing the tag image.";
    let Some((tag_id, slot)) = slot_target(&id, &slot) else {
        return http::send_bad_request("Invalid tag id or image slot");
    };
    let db_file = db_path(&p);
    let result = db::open_rw(&db_file)
        .map_err(|e| photos::PhotoError::new(e.to_string(), 500))
        .and_then(|conn| covers::clear_slot(&conn, &library_dir(&db_file), tag_id, &slot));
    match result {
        Ok(()) => http::send_ok(&json!({ "slot": slot })),
        Err(e) => fail(MSG, e),
    }
}

/// GET /api/Tag/openverse/search (OpenverseSearchQuerySchema)
pub async fn openverse_search(Query(p): Query<Params>) -> Response {
    let mut issues = Issues::new();
    let query = match p.get("query") {
        None => {
            issues.push(("query".into(), "Required".into()));
            None
        }
        Some(raw) => {
            let t = raw.trim().to_string();
            let len = t.encode_utf16().count();
            if len < 1 {
                issues.push(("query".into(), "String must contain at least 1 character(s)".into()));
            } else if len > 200 {
                issues.push(("query".into(), "String must contain at most 200 character(s)".into()));
            }
            Some(t)
        }
    };
    let page = match p.get("page") {
        None => Some(1),
        Some(raw) => match js_string_to_number(raw).filter(|n| !n.is_nan()) {
            None => {
                issues.push(("page".into(), "Expected number, received nan".into()));
                None
            }
            Some(n) => {
                let before = issues.len();
                if n.fract() != 0.0 && n.is_finite() {
                    issues.push(("page".into(), "Expected integer, received float".into()));
                }
                if n < 1.0 {
                    issues.push(("page".into(), "Number must be greater than or equal to 1".into()));
                }
                if n > 20.0 {
                    issues.push(("page".into(), "Number must be less than or equal to 20".into()));
                }
                (issues.len() == before).then_some(n as i64)
            }
        },
    };
    if !issues.is_empty() {
        return http::send_query_validation_error(issues);
    }
    match openverse::search(&query.unwrap_or_default(), page.unwrap_or(1)).await {
        Ok(result) => http::send_ok(&result),
        Err(e) => db_fail("Openverse search failed.", e),
    }
}

/// POST /api/Tag/{id}/photos/openverse (OpenverseImportRequestSchema)
pub async fn openverse_import(Path(id): Path<String>, Query(p): Query<Params>, body: Bytes) -> Response {
    const MSG: &str = "Openverse import failed.";
    let body = parse_body(&body);
    let image_id = match body.get("imageId") {
        None => return http::send_validation_error(vec![("imageId".into(), "Required".into())]),
        Some(Value::String(s)) if openverse::is_uuid(s) => s.clone(),
        Some(Value::String(_)) => return http::send_validation_error(vec![("imageId".into(), "Invalid uuid".into())]),
        Some(other) => {
            return http::send_validation_error(vec![(
                "imageId".into(),
                format!("Expected string, received {}", type_name(other)),
            )])
        }
    };
    let Some(tag_id) = positive_id(&id) else { return http::send_bad_request("Invalid tag id") };
    let (buffer, attribution) = match openverse::fetch_for_import(&image_id).await {
        Ok(v) => v,
        Err(e) => return fail(MSG, e),
    };
    let db_file = db_path(&p);
    let conn = match db::open_rw(&db_file) {
        Ok(c) => c,
        Err(e) => return db_fail(MSG, e),
    };
    if let Err(e) = photos::check_can_add(&conn, tag_id) {
        return fail(MSG, e);
    }
    let input = photos::AddInput {
        source: Some("url".into()),
        is_url: false,
        caption: Value::Null,
        year: Value::Null,
        favorite: false,
        source_media_id: None,
        attribution: Some(attribution.to_string()),
    };
    match photos::add_tag_photo(&conn, &library_dir(&db_file), tag_id, &buffer, &input) {
        Ok(photo) => http::send_created(&json!({ "photo": photo })),
        Err(e) => fail(MSG, e),
    }
}

/// POST /api/Tag/sortedIds (TagSortedIdsRequestSchema)
pub async fn sorted_ids(Query(p): Query<Params>, body: Bytes) -> Response {
    let body = parse_body(&body);
    let mut issues = Issues::new();
    // metaId: coercedId = z.coerce.number()
    let meta_id = match body.get("metaId").map(|v| coerce_number(v).and_then(|n| n.as_f64())) {
        Some(Some(n)) => Some(n),
        _ => {
            issues.push(("metaId".into(), "Expected number, received nan".into()));
            None
        }
    };
    let sort_by = match body.get("sortBy") {
        None => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => {
            issues.push(("sortBy".into(), format!("Expected string, received {}", type_name(other))));
            None
        }
    };
    let direction = match body.get("direction") {
        None => None,
        Some(Value::String(s)) if s == "asc" || s == "desc" => Some(s.clone()),
        Some(Value::String(s)) => {
            issues.push(("direction".into(), format!("Invalid enum value. Expected 'asc' | 'desc', received '{s}'")));
            None
        }
        Some(other) => {
            issues.push(("direction".into(), format!("Expected 'asc' | 'desc', received {}", type_name(other))));
            None
        }
    };
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let meta_id = meta_id.unwrap_or(f64::NAN);
    if !meta_id.is_finite() {
        return http::send_bad_request("metaId is required");
    }
    const MSG: &str = "Some error occurred while sorting tags.";
    let sort_by = sort_by.filter(|s| !s.is_empty()).unwrap_or_else(|| "name".into());
    let direction = if direction.as_deref() == Some("desc") { "desc" } else { "asc" };
    let result = db::open_rw(&db_path(&p))
        .map_err(|e| e.to_string())
        .and_then(|conn| tag_items_loader::load_tag_sorted_ids(&conn, meta_id, &sort_by, direction));
    match result {
        Ok(ids) => http::send_ok(&json!({ "ids": ids })),
        Err(e) => db_fail(MSG, e),
    }
}
