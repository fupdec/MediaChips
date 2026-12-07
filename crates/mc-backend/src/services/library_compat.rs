//! Port of `api/services/libraryCompatibility.ts` + the block half of
//! `app/server/libraryMaintenance.ts`.
//!
//! A library whose schema was written by a newer build must be rejected, not
//! used: old filter, delete and repair code running against an unknown schema
//! can select and change the wrong rows. While a block is set, `/api/*`
//! answers 503 except what the user needs to get out (switch library, restore
//! a backup, read logs).

use std::sync::RwLock;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

pub const LIBRARY_SCHEMA_NEWER_CODE: &str = "library_schema_newer";

pub const LIBRARY_SCHEMA_NEWER_MESSAGE: &str =
    "Library schema is newer than this application. Open it with a newer version or restore a compatible backup.";

#[derive(Clone, Debug, PartialEq)]
struct LibraryBlock {
    code: String,
    message: String,
    library_id: Option<String>,
}

static BLOCK: RwLock<Option<LibraryBlock>> = RwLock::new(None);

/// `getLibraryBlock()` as the JSON `/api/config` exposes (`null` when unset).
pub fn library_block_json() -> Value {
    match BLOCK.read().ok().and_then(|g| g.clone()) {
        Some(b) => json!({ "code": b.code, "message": b.message, "libraryId": b.library_id }),
        None => Value::Null,
    }
}

/// `isLibraryBlocked()`: background workers stand by while this is true.
pub fn is_library_blocked() -> bool {
    BLOCK.read().map(|g| g.is_some()).unwrap_or(false)
}

pub fn clear_library_block() {
    if let Ok(mut g) = BLOCK.write() {
        *g = None;
    }
}

/// `isLibraryIncompatibleError`: the migrator reports a newer schema with
/// exactly this message.
pub fn is_library_incompatible_error(error: &str) -> bool {
    error == LIBRARY_SCHEMA_NEWER_MESSAGE
}

/// `recordLibraryBootstrapFailure`: only incompatible libraries are blocked;
/// any other failure keeps the library served.
pub fn record_library_bootstrap_failure(error: &str, library_id: Option<String>) -> bool {
    if !is_library_incompatible_error(error) {
        return false;
    }
    if let Ok(mut g) = BLOCK.write() {
        *g = Some(LibraryBlock {
            code: LIBRARY_SCHEMA_NEWER_CODE.to_string(),
            message: error.to_string(),
            library_id,
        });
    }
    true
}

const ALLOWED_EXACT: &[&str] = &[
    "/api/ping",
    "/api/config",
    "/api/health",
    "/api/getmachineid",
    "/api/switch-database",
    "/api/update-config",
    "/api/task/getdatabasesizes",
    "/api/task/deletedb",
    "/api/task/duplicatedb",
];

const ALLOWED_PREFIXES: &[&str] = &["/api/auth/", "/api/logs", "/api/tasksbackups/"];

/// `isAllowedWhileLibraryBlocked(normalizedPath)` (lower-case, no trailing slash).
pub fn is_allowed_while_library_blocked(normalized_path: &str) -> bool {
    ALLOWED_EXACT.contains(&normalized_path)
        || ALLOWED_PREFIXES.iter().any(|p| normalized_path.starts_with(p))
}

fn normalize_path(path: &str) -> String {
    path.trim_end_matches('/').to_lowercase()
}

/// Block half of `libraryMaintenanceMiddleware`.
pub async fn block_gate(req: Request, next: Next) -> Response {
    let path = normalize_path(req.uri().path());
    if path.starts_with("/api/") {
        let block = BLOCK.read().ok().and_then(|g| g.clone());
        if let Some(b) = block {
            if !is_allowed_while_library_blocked(&path) {
                return (
                    StatusCode::SERVICE_UNAVAILABLE,
                    Json(json!({ "code": b.code, "message": b.message })),
                )
                    .into_response();
            }
        }
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allow_list_matches_node() {
        assert!(is_allowed_while_library_blocked("/api/ping"));
        assert!(is_allowed_while_library_blocked("/api/tasksbackups/restorebackup"));
        assert!(is_allowed_while_library_blocked("/api/logs"));
        assert!(is_allowed_while_library_blocked("/api/auth/login"));
        assert!(!is_allowed_while_library_blocked("/api/media/items"));
        assert!(!is_allowed_while_library_blocked("/api/task/deletemedia"));
        assert_eq!(normalize_path("/api/Switch-Database/"), "/api/switch-database");
    }

    #[test]
    fn records_only_incompatible_errors() {
        clear_library_block();
        assert!(!record_library_bootstrap_failure("disk I/O error", Some("a".into())));
        assert!(!is_library_blocked());
        assert!(record_library_bootstrap_failure(LIBRARY_SCHEMA_NEWER_MESSAGE, Some("a".into())));
        assert_eq!(
            library_block_json(),
            json!({ "code": LIBRARY_SCHEMA_NEWER_CODE, "message": LIBRARY_SCHEMA_NEWER_MESSAGE, "libraryId": "a" })
        );
        clear_library_block();
        assert_eq!(library_block_json(), Value::Null);
    }
}
