//! Built-in server file endpoints — a port of the `/api/check-file` and
//! `/api/check-files` routes from `app/server/getFileRoutes.ts` and the
//! `/api/resolve-path` route from `app/server/builtinRoutes.ts`.
//!
//! All three resolve a stored media path against the *active* library on disk
//! (see [`crate::services::file_resolver`]); none opens a database connection,
//! so they are registered outside the global auth gate, like the video routes.
//! Unlike the zod-validated `/api/Task/checkFile(s)Exists` controllers, these
//! builtin routes do no schema validation — they mirror the Node handlers'
//! plain `req.body` reads and always answer `200` (even the "no path" cases
//! return `200` with an `error` field, exactly like `res.json({ error })`).
//!
//! The sibling `GET/HEAD/POST /api/get-file` route (image/thumb serving with
//! ETag + optional viewer resize + virtual-zip entries) lives in
//! [`crate::controllers::get_file`]. Direct video playback is covered by
//! `/api/video/:id`.

use axum::body::Bytes;
use axum::response::Response;
use serde_json::{json, Map, Value};

use crate::http;
use crate::services::check_files_exist;
use crate::services::file_resolver;

/// Express `req.body ?? {}`: an empty or unparseable body is an empty object.
fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// A truthy string field: `typeof v === 'string' && v` (non-empty).
fn string_field<'a>(body: &'a Value, key: &str) -> Option<&'a str> {
    body.get(key).and_then(|v| v.as_str()).filter(|s| !s.is_empty())
}

/// `POST /api/check-file`:
/// ```js
/// const filePath = req.body.url;
/// if (!filePath) return res.json({ exists: false, error: 'No path provided' });
/// const resolvedPath = resolveFilePath(filePath);
/// res.json({ exists: !!resolvedPath });
/// ```
pub async fn check_file(body: Bytes) -> Response {
    let body = parse_body(&body);
    let url = match string_field(&body, "url") {
        Some(u) => u,
        None => return http::send_ok(&json!({ "exists": false, "error": "No path provided" })),
    };
    let exists = file_resolver::resolve_file_path(url).is_some();
    http::send_ok(&json!({ "exists": exists }))
}

/// `POST /api/check-files`:
/// ```js
/// const paths = Array.isArray(req.body.paths) ? req.body.paths : [];
/// if (!paths.length) return res.json({ results: {} });
/// const results = await checkFilesExist(paths);
/// res.json({ results });
/// ```
/// `checkFilesExist` itself drops non-string / empty entries and slices to 100,
/// so filtering the array to strings up front is observably equivalent.
pub async fn check_files(body: Bytes) -> Response {
    let body = parse_body(&body);
    let paths: Vec<String> = match body.get("paths") {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str())
            .map(|s| s.to_string())
            .collect(),
        _ => Vec::new(),
    };
    if paths.is_empty() {
        return http::send_ok(&json!({ "results": Value::Object(Map::new()) }));
    }
    let results = check_files_exist::check_files_exist(&paths);
    http::send_ok(&json!({ "results": Value::Object(results) }))
}

/// `POST /api/resolve-path`:
/// ```js
/// const { filePath } = req.body;
/// if (!filePath) return res.json({ error: 'No file path provided' });
/// const resolvedPath = resolveFilePath(filePath);
/// // ... per-database existence results ...
/// res.json({ exists: !!resolvedPath, results });
/// ```
pub async fn resolve_path(body: Bytes) -> Response {
    let body = parse_body(&body);
    let file_path = match string_field(&body, "filePath") {
        Some(p) => p,
        None => return http::send_ok(&json!({ "error": "No file path provided" })),
    };
    let exists = file_resolver::resolve_file_path(file_path).is_some();
    let results = file_resolver::resolve_path_results(file_path);
    http::send_ok(&json!({ "exists": exists, "results": results }))
}
