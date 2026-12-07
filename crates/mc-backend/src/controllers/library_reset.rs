//! LibraryReset controller — port of `api/controllers/LibraryReset.controller.ts`
//! and its routes:
//!
//!   GET  /api/LibraryReset/counts  getCounts  -> { mediaByType, mediaTotal,
//!                                                   tagsByMeta, tagsTotal }
//!   POST /api/LibraryReset/media   resetMedia -> NDJSON progress/complete stream
//!   POST /api/LibraryReset/tags    resetTags  -> NDJSON progress/complete stream
//!
//! `getCounts` is a pure read (no write gate). `resetMedia` / `resetTags` are
//! destructive: they delete media/tag rows and on-disk assets, so they require
//! the migration `confirm=1` write gate. Both are `validateBody`-guarded in Node
//! (`LibraryResetMediaRequestSchema` / `LibraryResetTagsRequestSchema`); a
//! validation failure is a 400 JSON envelope, reproduced before the stream runs.
//! The stream itself always returns HTTP 200 — even a thrown generator ends 200
//! with a single `{type:'error',message}` NDJSON line.

use axum::body::Bytes;
use axum::extract::Query;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::controllers::join_common::Issues;
use crate::db;
use crate::http;
use crate::repositories::library_reset as repo;
use crate::services::library_reset as service;
use crate::services::library_reset::Scope;
use crate::validation::type_name;

#[derive(Deserialize)]
pub struct PathQuery {
    pub path: String,
}

#[derive(Deserialize)]
pub struct WriteQuery {
    pub path: String,
    pub confirm: Option<String>,
}

/// GET /api/LibraryReset/counts
pub async fn get_counts(Query(q): Query<PathQuery>) -> Response {
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::get_counts(&conn) {
            Ok(counts) => http::send_ok(&counts),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// `LibraryResetScopeIdSchema`: `z.union([z.literal('all'),
/// z.number().int().positive(), z.string().regex(/^\d+$/).transform(Number)])`.
///
/// zod's union error reporting is type-aware: when the input is a **number**, the
/// only union member whose base type matches is `z.number().int().positive()`, so
/// zod surfaces *that* member's refinement issues flattened onto the field (in
/// check order: `.int()` then `.positive()`) rather than the generic union error.
/// For every other failing input (non-digit string, boolean, null, missing, …)
/// no single member matches cleanly and the union collapses to `"Invalid input"`.
fn validate_scope(obj: &Map<String, Value>, key: &str, issues: &mut Issues) -> Option<Scope> {
    match obj.get(key) {
        Some(Value::String(s)) if s == "all" => Some(Scope::All),
        Some(Value::Number(n)) => {
            let f = n.as_f64().unwrap_or(f64::NAN);
            // JSON numbers are always finite; `5.0`/`4.0` count as integers.
            let is_int = f.fract() == 0.0;
            if is_int && f > 0.0 {
                return Some(Scope::Id(f));
            }
            // Flatten the number member's issues, in zod check order.
            if !is_int {
                issues.push((key.into(), "Expected integer, received float".into()));
            }
            if !(f > 0.0) {
                issues.push((key.into(), "Number must be greater than 0".into()));
            }
            None
        }
        Some(Value::String(s)) if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) => {
            // /^\d+$/ matched -> Number(s). All-digit strings always parse finite.
            Some(Scope::Id(s.parse::<f64>().unwrap_or(f64::NAN)))
        }
        _ => {
            issues.push((key.into(), "Invalid input".into()));
            None
        }
    }
}

/// `z.boolean().optional()`: absent -> default `false` (Node coerces the validated
/// value with `Boolean(options.<field>)`); present-and-not-boolean (null included,
/// since optional is not nullable) is a `"Expected boolean, received <t>"` issue.
fn validate_opt_bool(obj: &Map<String, Value>, key: &str, issues: &mut Issues) -> bool {
    match obj.get(key) {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected boolean, received {}", type_name(other)),
            ));
            false
        }
    }
}

/// `validateBody(LibraryResetMediaRequestSchema)` — field order mediaTypeId,
/// permanent, withFile drives issue order. Returns `(scope, permanent, withFile)`.
fn validate_reset_media(body: Value) -> Result<(Scope, bool, bool), Issues> {
    let obj = match body {
        Value::Object(m) => m,
        Value::Null => Map::new(),
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let scope = validate_scope(&obj, "mediaTypeId", &mut issues);
    let permanent = validate_opt_bool(&obj, "permanent", &mut issues);
    let with_file = validate_opt_bool(&obj, "withFile", &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok((scope.unwrap(), permanent, with_file))
}

/// `validateBody(LibraryResetTagsRequestSchema)` — field order metaId, permanent.
fn validate_reset_tags(body: Value) -> Result<(Scope, bool), Issues> {
    let obj = match body {
        Value::Object(m) => m,
        Value::Null => Map::new(),
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let scope = validate_scope(&obj, "metaId", &mut issues);
    let permanent = validate_opt_bool(&obj, "permanent", &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok((scope.unwrap(), permanent))
}

/// `getDbPath() = db.path` = the library directory (holds db.sqlite + media/).
fn lib_dir_of(path: &str) -> std::path::PathBuf {
    std::path::Path::new(path)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default()
}

/// POST /api/LibraryReset/media (validateBody(LibraryResetMediaRequestSchema)).
pub async fn reset_media(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("reset library media");
    }
    let (scope, permanent, with_file) = match validate_reset_media(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let lib_dir = lib_dir_of(&q.path);
    let events = match service::iterate_library_reset_media(
        &conn,
        lib_dir.as_path(),
        scope,
        permanent,
        with_file,
    ) {
        Ok(ev) => ev,
        // A pre-loop throw streams a single `{type:'error',message}` line at 200.
        Err(message) => vec![serde_json::json!({ "type": "error", "message": message })],
    };
    http::send_ndjson(&events)
}

/// POST /api/LibraryReset/tags (validateBody(LibraryResetTagsRequestSchema)).
pub async fn reset_tags(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("reset library tags");
    }
    let (scope, permanent) = match validate_reset_tags(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let lib_dir = lib_dir_of(&q.path);
    let events =
        match service::iterate_library_reset_tags(&conn, lib_dir.as_path(), scope, permanent) {
            Ok(ev) => ev,
            Err(message) => vec![serde_json::json!({ "type": "error", "message": message })],
        };
    http::send_ndjson(&events)
}
