//! Native filesystem browse endpoints (port of `app/server/builtinRoutes.js`):
//!
//!   POST /api/browse/listDirectory
//!   GET  /api/browse/places
//!   GET  /api/media-roots
//!   POST /api/browse/deleteEntries
//!   POST /api/browse/copyEntries
//!   POST /api/browse/moveEntries
//!   POST /api/browse/createFolder
//!   POST /api/browse/createFile
//!   POST /api/browse/renameEntry
//!
//! These are a *native* reimplementation over `std::fs` (functional parity, not
//! byte-for-byte). They are not database-scoped except `listDirectory`, which
//! opens the active library read-only to flag entries already imported. The Node
//! `moveEntries`/`renameEntry` also rewrite `media.path` rows for moved files
//! (`syncMovedMediaPaths`); that follow-up sync is intentionally omitted here —
//! the filesystem move/rename is the primary effect and the library's existing
//! relink flow reconciles paths.

use axum::body::Bytes;
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::db;
use crate::http;
use crate::services::fs_browse::{self, BrowseError};

/// Query with an optional `path` (the active library db). The live app injects
/// it; side-by-side callers may omit it.
#[derive(Deserialize)]
pub struct OptPathQuery {
    pub path: Option<String>,
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

fn body_bool(body: &Value, key: &str) -> bool {
    matches!(body.get(key), Some(Value::Bool(true)))
        || matches!(body.get(key), Some(Value::Number(n)) if n.as_f64().unwrap_or(0.0) != 0.0)
}

fn browse_err(err: BrowseError) -> Response {
    let status = StatusCode::from_u16(err.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    http::send_json(status, &json!({ "message": err.message }))
}

/// `String(req.body?.x || '').trim()`.
fn body_trimmed(body: &Value, key: &str) -> String {
    match body.get(key) {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

/// `POST /api/browse/listDirectory`.
pub async fn list_directory(Query(q): Query<OptPathQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    let conn = q
        .path
        .as_deref()
        .filter(|p| !p.trim().is_empty())
        .and_then(|p| db::open_readonly(p).ok());
    match fs_browse::list_browse_directory(
        body.get("path"),
        body.get("extensions"),
        body_bool(&body, "showHidden"),
        conn.as_ref(),
    ) {
        Ok(result) => http::send_ok(&result),
        Err(e) => {
            // listDirectory maps a missing `status` to 500 and keeps the message.
            let status =
                StatusCode::from_u16(e.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
            http::send_json(status, &json!({ "message": e.message }))
        }
    }
}

/// `GET /api/browse/places`.
pub async fn places() -> Response {
    http::send_ok(&fs_browse::browse_places())
}

/// `GET /api/media-roots`.
pub async fn media_roots() -> Response {
    http::send_ok(&fs_browse::media_roots())
}

/// `POST /api/browse/deleteEntries`.
pub async fn delete_entries(body: Bytes) -> Response {
    let body = parse_body(&body);
    let entries = match fs_browse::validate_entries(body.get("entries")) {
        Ok(e) => e,
        Err(e) => return browse_err(e),
    };
    http::send_ok(&fs_browse::delete_entries(&entries))
}

/// `POST /api/browse/copyEntries`.
pub async fn copy_entries(body: Bytes) -> Response {
    let body = parse_body(&body);
    let entries = match fs_browse::validate_entries(body.get("entries")) {
        Ok(e) => e,
        Err(e) => return browse_err(e),
    };
    let destination = body_trimmed(&body, "destination");
    if destination.is_empty() {
        return browse_err(BrowseError {
            status: 400,
            message: "Destination path is required".into(),
        });
    }
    let result = match fs_browse::copy_entries(&entries, &destination) {
        Ok(r) => r,
        Err(e) => return browse_err(e),
    };
    if let Some(reason) = fs_browse::single_entry_conflict(&result, entries.len()) {
        return browse_err(BrowseError {
            status: 409,
            message: reason,
        });
    }
    http::send_ok(&result)
}

/// `POST /api/browse/moveEntries`.
pub async fn move_entries(body: Bytes) -> Response {
    let body = parse_body(&body);
    let entries = match fs_browse::validate_entries(body.get("entries")) {
        Ok(e) => e,
        Err(e) => return browse_err(e),
    };
    let destination = body_trimmed(&body, "destination");
    if destination.is_empty() {
        return browse_err(BrowseError {
            status: 400,
            message: "Destination path is required".into(),
        });
    }
    let result = match fs_browse::move_entries(&entries, &destination) {
        Ok(r) => r,
        Err(e) => return browse_err(e),
    };
    if let Some(reason) = fs_browse::single_entry_conflict(&result, entries.len()) {
        return browse_err(BrowseError {
            status: 409,
            message: reason,
        });
    }
    http::send_ok(&result)
}

/// `POST /api/browse/createFolder`.
pub async fn create_folder(body: Bytes) -> Response {
    let body = parse_body(&body);
    let target = body_trimmed(&body, "path");
    if target.is_empty() {
        return browse_err(BrowseError {
            status: 400,
            message: "Path is required".into(),
        });
    }
    match fs_browse::create_folder(&target) {
        Ok(r) => http::send_ok(&r),
        Err(e) => browse_err(e),
    }
}

/// `POST /api/browse/createFile`.
pub async fn create_file(body: Bytes) -> Response {
    let body = parse_body(&body);
    let target = body_trimmed(&body, "path");
    if target.is_empty() {
        return browse_err(BrowseError {
            status: 400,
            message: "Path is required".into(),
        });
    }
    match fs_browse::create_file(&target) {
        Ok(r) => http::send_ok(&r),
        Err(e) => browse_err(e),
    }
}

/// `POST /api/browse/renameEntry`.
pub async fn rename_entry(body: Bytes) -> Response {
    let body = parse_body(&body);
    let old_path = body_trimmed(&body, "path");
    let new_name = body_trimmed(&body, "name");
    if old_path.is_empty() || new_name.is_empty() {
        return browse_err(BrowseError {
            status: 400,
            message: "Path and name are required".into(),
        });
    }
    match fs_browse::rename_entry(&old_path, &new_name) {
        Ok(r) => http::send_ok(&r),
        Err(e) => browse_err(e),
    }
}
