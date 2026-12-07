//! WatchedFolder controller — a faithful port of the `create`, `update` and
//! `deleteOne` handlers of `api/controllers/WatchedFolder.controller.ts` and
//! their routes:
//!
//!   POST   /api/WatchedFolder      create -> 201 "Created"
//!   PUT    /api/WatchedFolder/:id  update -> 200 "OK"
//!   DELETE /api/WatchedFolder/:id  deleteOne -> 200 "OK"
//!
//!   POST   /api/WatchedFolder/assess  assess -> 200 risk-assessment body
//!
//! `assess` scans the filesystem to grade watch-folder risk. It is read-only (no
//! `confirm` gate) and does not touch the DB; the `?path=` DB locator is consumed
//! only by the global auth middleware. Its body carries a `ratio` float that must
//! match V8's `JSON.stringify`, so the service (`services::watch_folder_risk`)
//! serializes it with ryu-js and the handler emits the string via
//! `http::send_ok_raw`.
//!
//! Wire notes for the stateless sidecar:
//!  * Every handler takes `?path=<db.sqlite>` to locate the database (in Node the
//!    DB is implicit). All user folder/excluded paths travel in the request
//!    body, as in Node, so there is no collision with the DB locator.
//!  * The three mutating handlers keep the `confirm=1` safety gate.
//!
//! Faithful quirks reproduced (see also the repository):
//!  * `create` runs the request `folder.excludedPaths` through
//!    `normalizeExcludedPaths` against the normalized folder path BEFORE the
//!    repository normalizes it a second time against the stored/next path. The
//!    double pass is idempotent except when `folder.path` is whitespace-only:
//!    its normalized root is empty, so the pre-pass wipes the list.
//!  * The controller's upsert input object always carries the `icon` key, so an
//!    existing folder re-created without an icon has its icon NULLed.
//!  * `watch` is ignored when a folder is first created (the repo hard-codes
//!    `watch = true`); the request `watch` only applies on the existing-folder
//!    update branch.
//!
//! Divergence (documented, excluded from parity):
//!  * A non-integer `:id` (e.g. "abc" -> NaN, or "5.5") is a no-op that still
//!    returns 200/201, matching Node where the coerced id binds a value no row
//!    matches. `types` elements that are non-numeric strings coerce to NaN;
//!    better-sqlite3 and rusqlite bind NaN differently, so such media-type ids
//!    are out of scope.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::controllers::join_common::Issues;
use crate::db;
use crate::http;
use crate::paths::{js_trim, normalize_media_path};
use crate::repositories::watched_folders::{self as repo, normalize_excluded_paths};
use crate::services::watch_folder_risk;
use crate::validation::{js_string_to_number, number_id, type_name};

#[derive(Deserialize)]
pub struct WriteQuery {
    pub path: String,
    pub confirm: Option<String>,
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

fn issue_path(key: &str, prefix: &str) -> String {
    if prefix.is_empty() {
        key.to_string()
    } else {
        format!("{prefix}{key}")
    }
}

/// `z.string().min(1)` (required): absent -> "Required"; empty -> the min
/// message; non-string -> "Expected string, received X".
fn v_required_string_min1(obj: &Map<String, Value>, key: &str, prefix: &str, issues: &mut Issues) {
    let path = issue_path(key, prefix);
    match obj.get(key) {
        None => issues.push((path, "Required".into())),
        Some(Value::String(s)) => {
            if s.is_empty() {
                issues.push((path, "String must contain at least 1 character(s)".into()));
            }
        }
        Some(other) => {
            issues.push((path, format!("Expected string, received {}", type_name(other))))
        }
    }
}

/// `z.string().min(1).optional()`: absent -> OK; empty -> the min message;
/// non-string -> "Expected string, received X".
fn v_optional_string_min1(obj: &Map<String, Value>, key: &str, prefix: &str, issues: &mut Issues) {
    let path = issue_path(key, prefix);
    match obj.get(key) {
        None => {}
        Some(Value::String(s)) => {
            if s.is_empty() {
                issues.push((path, "String must contain at least 1 character(s)".into()));
            }
        }
        Some(other) => {
            issues.push((path, format!("Expected string, received {}", type_name(other))))
        }
    }
}

/// `z.string().nullable().optional()`: absent / null -> OK; non-string ->
/// "Expected string, received X".
fn v_nullable_optional_string(
    obj: &Map<String, Value>,
    key: &str,
    prefix: &str,
    issues: &mut Issues,
) {
    let path = issue_path(key, prefix);
    match obj.get(key) {
        None | Some(Value::Null) | Some(Value::String(_)) => {}
        Some(other) => {
            issues.push((path, format!("Expected string, received {}", type_name(other))))
        }
    }
}

/// `z.boolean().optional()`: absent -> OK; non-boolean -> "Expected boolean,
/// received X".
fn v_optional_boolean(obj: &Map<String, Value>, key: &str, prefix: &str, issues: &mut Issues) {
    let path = issue_path(key, prefix);
    match obj.get(key) {
        None | Some(Value::Bool(_)) => {}
        Some(other) => {
            issues.push((path, format!("Expected boolean, received {}", type_name(other))))
        }
    }
}

/// `z.array(z.string()).optional()`: absent -> OK; non-array -> "Expected array,
/// received X"; a non-string element -> "Expected string, received X" at
/// `{key}.{i}`.
fn v_optional_string_array(
    obj: &Map<String, Value>,
    key: &str,
    prefix: &str,
    issues: &mut Issues,
) {
    let path = issue_path(key, prefix);
    match obj.get(key) {
        None => {}
        Some(Value::Array(a)) => {
            for (i, el) in a.iter().enumerate() {
                if !el.is_string() {
                    issues.push((
                        format!("{path}.{i}"),
                        format!("Expected string, received {}", type_name(el)),
                    ));
                }
            }
        }
        Some(other) => {
            issues.push((path, format!("Expected array, received {}", type_name(other))))
        }
    }
}

/// `types: z.array(z.union([z.number(), z.string()])).optional().default([])`:
/// absent -> OK (default); non-array -> "Expected array, received X"; a
/// non-number/non-string element -> the union failure "Invalid input" at
/// `types.{i}`.
fn v_types(obj: &Map<String, Value>, issues: &mut Issues) {
    match obj.get("types") {
        None => {}
        Some(Value::Array(a)) => {
            for (i, el) in a.iter().enumerate() {
                if !matches!(el, Value::Number(_) | Value::String(_)) {
                    issues.push((format!("types.{i}"), "Invalid input".into()));
                }
            }
        }
        Some(other) => issues.push((
            "types".into(),
            format!("Expected array, received {}", type_name(other)),
        )),
    }
}

/// `types.map(Number)` as `f64`s (NaN for a non-numeric string), for the
/// repository's media-type binding.
fn types_to_numbers(obj: &Map<String, Value>) -> Vec<f64> {
    match obj.get("types") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|el| match el {
                Value::Number(n) => Some(n.as_f64().unwrap_or(f64::NAN)),
                Value::String(s) => Some(js_string_to_number(s).unwrap_or(f64::NAN)),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// POST /api/WatchedFolder/assess (WatchedFolderAssessRequestSchema).
///
/// Read-only filesystem scan; no `confirm` gate and no DB access. The handler
/// takes only the request body — the `?path=` DB locator (if present) is consumed
/// by the global auth middleware. On validation failure it returns the standard
/// 400 envelope; otherwise it normalizes the path, builds the excluded list
/// against it (only when the request field is an array — validation guarantees a
/// string array when present), and emits the pre-serialized service body (whose
/// `ratio` float is ryu-js-formatted) verbatim.
pub async fn assess(body: Bytes) -> Response {
    let obj = match parse_body(&body) {
        Value::Object(m) => m,
        other => {
            return http::send_validation_error(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };

    // Schema key order: path (required, min 1), then excludedPaths (optional
    // string array). `.passthrough()` keeps unknown keys without erroring.
    let mut issues: Issues = Vec::new();
    v_required_string_min1(&obj, "path", "", &mut issues);
    v_optional_string_array(&obj, "excludedPaths", "", &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }

    let path_raw = match obj.get("path") {
        Some(Value::String(s)) => s.as_str(),
        _ => "",
    };
    let folder_path = normalize_media_path(path_raw);
    let excluded: Vec<String> = match obj.get("excludedPaths") {
        Some(v) if v.is_array() => normalize_excluded_paths(&folder_path, v),
        _ => Vec::new(),
    };

    http::send_ok_raw(watch_folder_risk::assess(&folder_path, &excluded))
}

/// POST /api/WatchedFolder (WatchedFolderCreateRequestSchema).
pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a watched folder");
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

    // Validate `folder` (required object) then `types`, collecting all issues.
    let mut issues: Issues = Vec::new();
    match obj.get("folder") {
        None => issues.push(("folder".into(), "Required".into())),
        Some(Value::Object(f)) => {
            v_required_string_min1(f, "path", "folder.", &mut issues);
            v_nullable_optional_string(f, "name", "folder.", &mut issues);
            v_nullable_optional_string(f, "icon", "folder.", &mut issues);
            v_optional_string_array(f, "excludedPaths", "folder.", &mut issues);
            v_optional_boolean(f, "watch", "folder.", &mut issues);
        }
        Some(other) => issues.push((
            "folder".into(),
            format!("Expected object, received {}", type_name(other)),
        )),
    }
    v_types(&obj, &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }

    // Validation passed: read the raw request values, mirroring the controller.
    let folder = match obj.get("folder") {
        Some(Value::Object(f)) => f,
        _ => unreachable!("validated above"),
    };
    let folder_path = match folder.get("path") {
        Some(Value::String(s)) => normalize_media_path(s),
        _ => normalize_media_path(""),
    };
    let excluded_present = folder.contains_key("excludedPaths");
    let excluded_value: Value = if excluded_present {
        let normalized =
            normalize_excluded_paths(&folder_path, folder.get("excludedPaths").unwrap());
        Value::Array(normalized.into_iter().map(Value::String).collect())
    } else {
        Value::Null
    };
    let name_value = match folder.get("name") {
        Some(Value::String(s)) => Value::String(s.clone()),
        _ => Value::Null,
    };
    let icon_value = match folder.get("icon") {
        Some(Value::String(s)) => Value::String(s.clone()),
        _ => Value::Null,
    };
    let watch = match folder.get("watch") {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    };
    let types = types_to_numbers(&obj);

    let mut conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match repo::upsert_folder_with_types(
        &mut conn,
        &folder_path,
        &name_value,
        &icon_value,
        &excluded_value,
        excluded_present,
        watch,
        &types,
    ) {
        Ok(()) => http::send_status_created(),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// PUT /api/WatchedFolder/:id (WatchedFolderUpdateRequestSchema).
pub async fn update(
    AxPath(id): AxPath<String>,
    Query(q): Query<WriteQuery>,
    body: Bytes,
) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update a watched folder");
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

    // Validate in the schema's key order: path, name, watch, icon, excludedPaths.
    let mut issues: Issues = Vec::new();
    v_optional_string_min1(&obj, "path", "", &mut issues);
    v_nullable_optional_string(&obj, "name", "", &mut issues);
    v_optional_boolean(&obj, "watch", "", &mut issues);
    v_nullable_optional_string(&obj, "icon", "", &mut issues);
    v_optional_string_array(&obj, "excludedPaths", "", &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }

    // Build the patch the controller assembles before calling the repository.
    let mut patch: Map<String, Value> = Map::new();

    // patch.path: only a non-blank string path, pre-normalized by the controller.
    let ctrl_set_path: Option<String> = match obj.get("path") {
        Some(Value::String(s)) if !js_trim(s).is_empty() => Some(normalize_media_path(js_trim(s))),
        _ => None,
    };
    if let Some(ref p) = ctrl_set_path {
        patch.insert("path".into(), Value::String(p.clone()));
    }
    if obj.contains_key("name") {
        patch.insert("name".into(), obj["name"].clone());
    }
    if let Some(Value::Bool(b)) = obj.get("watch") {
        patch.insert("watch".into(), Value::Bool(*b));
    }
    if obj.contains_key("icon") {
        patch.insert("icon".into(), obj["icon"].clone());
    }
    if obj.contains_key("excludedPaths") {
        // root = patch.path (if set) else String(body.path || '')
        let root = match &ctrl_set_path {
            Some(p) => p.clone(),
            None => match obj.get("path") {
                Some(Value::String(s)) => s.clone(),
                _ => String::new(),
            },
        };
        // Array.isArray(body.excludedPaths) || body.excludedPaths == null
        //   ? body.excludedPaths : []  (validation guarantees an array here)
        let raw = &obj["excludedPaths"];
        let mut value = if raw.is_array() || raw.is_null() {
            raw.clone()
        } else {
            Value::Array(Vec::new())
        };
        if !root.is_empty() {
            let normalized = normalize_excluded_paths(&root, &value);
            value = Value::Array(normalized.into_iter().map(Value::String).collect());
        }
        patch.insert("excludedPaths".into(), value);
    }

    let mut conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `updateById(Number(req.params.id), patch)`. A NaN / non-integer id binds a
    // value no row matches, so nothing changes and the response is still 200.
    if let Some(n) = number_id(&id) {
        if let Err(e) = repo::update_by_id(&mut conn, n, &patch) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_status_ok()
}

/// DELETE /api/WatchedFolder/:id
pub async fn delete_one(AxPath(id): AxPath<String>, Query(q): Query<WriteQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete a watched folder");
    }
    let mut conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `deleteById(Number(req.params.id))`. A NaN / non-integer id binds a value
    // no row matches, so the transaction deletes nothing and still returns 200.
    if let Some(n) = number_id(&id) {
        if let Err(e) = repo::delete_by_id(&mut conn, n) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_status_ok()
}
