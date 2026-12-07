//! Stash controller — a faithful port of `api/routes/Stash.routes.ts` +
//! `packages/plugin-stash/src/server/ImportFromStash.controller.ts`
//! (`streamImportFromStash`).
//!
//!   POST /api/stash/streamImport (?path=) -> NDJSON progress / complete / error
//!
//! Unlike the Jellyfin / Emby / Plex importers, Stash reads from a *second local
//! SQLite file* — the user-selected Stash `db.sqlite` named by `body.path` — and
//! never touches the network. `?path=` (migration convention) is the MediaChips
//! library DB (opened read-write); `body.path` is the Stash DB (opened strictly
//! read-only). The whole import is therefore synchronous, so the MediaChips
//! connection is opened, used, and dropped in one sync span — the `!Send`
//! `rusqlite::Connection` never crosses an `.await`.
//!
//! `validateBody(ImportFromStashRequestSchema)` runs BEFORE the controller, so an
//! invalid body returns the 400 envelope and never reaches the NDJSON path; the
//! controller's own `path is required` / `File not found` errors fire only for a
//! body that passed validation but normalizes to an empty / missing path.

use axum::body::Bytes;
use axum::extract::Query;
use axum::response::Response;
use serde_json::{json, Map, Value};

use crate::controllers::media::PathQuery;
use crate::db;
use crate::http;
use crate::paths::normalize_media_path;
use crate::services::stash;
use crate::services::stash_import;
use crate::validation::{js_to_number, type_name};

type Issues = Vec<(String, String)>;

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// `ImportFromStashRequestSchema`:
/// `z.object({ path: z.string().min(1), createMissingMedia: optionalCoercedBoolean })
/// .passthrough()`. Issues are collected in field-declaration order.
fn validate_import(body: &Value) -> Result<(), Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    match obj.get("path") {
        None => issues.push(("path".into(), "Required".into())),
        Some(Value::String(s)) => {
            if s.is_empty() {
                issues.push((
                    "path".into(),
                    "String must contain at least 1 character(s)".into(),
                ));
            }
        }
        Some(other) => issues.push((
            "path".into(),
            format!("Expected string, received {}", type_name(other)),
        )),
    }
    // `optionalCoercedBoolean`: absent ok; else bool / number / null / enum.
    match obj.get("createMissingMedia") {
        None => {}
        Some(v) if is_coercible_boolean(v) => {}
        Some(_) => issues.push(("createMissingMedia".into(), "Invalid input".into())),
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

/// Domain of `coercedBooleanSchema`: `boolean | number | null | enum([...])`.
fn is_coercible_boolean(v: &Value) -> bool {
    match v {
        Value::Bool(_) | Value::Number(_) | Value::Null => true,
        Value::String(s) => {
            matches!(s.as_str(), "0" | "1" | "true" | "false" | "TRUE" | "FALSE")
        }
        _ => false,
    }
}

/// `createMissingMedia` after `validateBody`'s `coercedBoolean` transform:
/// `req.body.createMissingMedia !== false && !== 0 && !== '0'` is the identity on
/// the already-coerced boolean, so this reduces to absent→true, true→true,
/// false→false (identical to the Plex/Jellyfin coercion).
fn coerce_create_missing_media(body: &Value) -> bool {
    match body.get("createMissingMedia") {
        None => true,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() == Some(1.0),
        Some(Value::String(s)) => matches!(s.as_str(), "1" | "true" | "TRUE"),
        _ => false,
    }
}

/// `typeof req.body?.path === 'string' ? req.body.path : ''`.
fn string_or_empty(body: &Value, key: &str) -> String {
    match body.get(key) {
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

/// POST /api/stash/streamImport (?path=). Buffered NDJSON import.
pub async fn stream_import(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    if let Err(issues) = validate_import(&body) {
        return http::send_validation_error(issues);
    }

    let mut events: Vec<Value> = Vec::new();

    // `rawPath = typeof req.body?.path === 'string' ? req.body.path : ''`.
    let raw_path = string_or_empty(&body, "path");
    let stash_db_path = normalize_media_path(&raw_path);
    if stash_db_path.is_empty() {
        events.push(json!({ "type": "error", "message": "Stash database path is required" }));
        return http::send_ndjson(&events);
    }
    if !std::path::Path::new(&stash_db_path).exists() {
        events.push(json!({ "type": "error", "message": format!("File not found: {stash_db_path}") }));
        return http::send_ndjson(&events);
    }

    let create_missing_media = coerce_create_missing_media(&body);

    // `writeEvent({ type:'progress', phase:'starting', processed:0, total:0 })`.
    events.push(json!({ "type": "progress", "phase": "starting", "processed": 0, "total": 0 }));

    // Load the Stash snapshot (read-only). `loadStashLibraryFromPath` throws inside
    // `importStashLibrary`, propagating to the controller's outer catch:
    // `writeEvent({ type:'error', message: apiErrorMessage(err) || 'Stash import failed' })`.
    let snapshot = match stash::load_stash_library_from_path(&stash_db_path) {
        Ok(s) => s,
        Err(msg) => {
            let message = if msg.is_empty() {
                "Stash import failed".to_string()
            } else {
                msg
            };
            events.push(json!({ "type": "error", "message": message }));
            return http::send_ndjson(&events);
        }
    };

    // Open the MediaChips library DB (read-write). Synchronous from here on.
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(_) => {
            events.push(json!({ "type": "error", "message": "Stash import failed" }));
            return http::send_ndjson(&events);
        }
    };

    match stash_import::run_import(&conn, &snapshot, create_missing_media, &mut events) {
        Ok(result) => {
            // `writeEvent({ type:'complete', ...result })`.
            let mut complete = Map::new();
            complete.insert("type".into(), Value::String("complete".into()));
            if let Value::Object(m) = result {
                for (k, v) in m {
                    complete.insert(k, v);
                }
            }
            events.push(Value::Object(complete));
        }
        Err(msg) => {
            let message = if msg.is_empty() {
                "Stash import failed".to_string()
            } else {
                msg
            };
            events.push(json!({ "type": "error", "message": message }));
        }
    }

    http::send_ndjson(&events)
}

/// `validateBody(PushToStashRequestSchema)`: `z.object({ graphqlUrl:
/// z.string().min(1), apiKey: z.string().min(1), mediaIds:
/// z.array(z.union([z.string(), z.number()])).optional() }).passthrough()`.
/// Issues are collected in field-declaration order.
fn validate_push(body: &Value) -> Result<(), Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    for key in ["graphqlUrl", "apiKey"] {
        match obj.get(key) {
            None => issues.push((key.into(), "Required".into())),
            Some(Value::String(s)) => {
                if s.is_empty() {
                    issues.push((
                        key.into(),
                        "String must contain at least 1 character(s)".into(),
                    ));
                }
            }
            Some(other) => issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(other)),
            )),
        }
    }
    // `z.array(z.union([string, number])).optional()`: absent ok; a non-array
    // (incl. `null`) is an array type error; each non-string/non-number element
    // is an `Invalid input` (a `z.union` failure never yields "Required").
    match obj.get("mediaIds") {
        None => {}
        Some(Value::Array(arr)) => {
            for (i, el) in arr.iter().enumerate() {
                if !matches!(el, Value::String(_) | Value::Number(_)) {
                    issues.push((format!("mediaIds.{}", i), "Invalid input".into()));
                }
            }
        }
        Some(other) => issues.push((
            "mediaIds".into(),
            format!("Expected array, received {}", type_name(other)),
        )),
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

/// `Array.isArray(mediaIds) ? mediaIds.map(Number).filter(Number.isFinite && > 0)
/// : undefined`. A non-array body value → `None`; an array → `Some(vec)` (maybe
/// empty — the engine only applies the filter when the list is non-empty, so an
/// empty array behaves like "no filter", matching `options.mediaIds?.length`).
fn parse_media_ids(body: &Value) -> Option<Vec<f64>> {
    match body.get("mediaIds") {
        Some(Value::Array(arr)) => Some(
            arr.iter()
                .map(js_to_number)
                .filter(|n| n.is_finite() && *n > 0.0)
                .collect(),
        ),
        _ => None,
    }
}

/// POST /api/stash/streamPush (?path=). Buffered NDJSON push: validate
/// `graphqlUrl` / `apiKey`, emit `starting`, normalize the GraphQL endpoint
/// (reproducing `createStashGraphqlClient`'s empty-URL throw), build the push plan
/// from the MediaChips library DB synchronously (no `rusqlite::Connection` held
/// across the await), run the async GraphQL loop, then append the final
/// `complete` (or `error`) line.
pub async fn stream_push(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    if let Err(issues) = validate_push(&body) {
        return http::send_validation_error(issues);
    }
    let graphql_url = string_or_empty(&body, "graphqlUrl");
    let api_key = string_or_empty(&body, "apiKey");
    let mut events: Vec<Value> = Vec::new();

    if graphql_url.trim().is_empty() {
        events.push(json!({ "type": "error", "message": "Stash GraphQL URL is required" }));
        return http::send_ndjson(&events);
    }
    if api_key.trim().is_empty() {
        events.push(json!({ "type": "error", "message": "Stash API key is required" }));
        return http::send_ndjson(&events);
    }

    let media_ids = parse_media_ids(&body);

    // `writeEvent({ type:'progress', phase:'starting', processed:0, total:0 })`.
    events.push(json!({ "type": "progress", "phase": "starting", "processed": 0, "total": 0 }));

    // `createStashGraphqlClient` normalizes the URL and throws `Stash GraphQL URL
    // is required` when it collapses to empty (e.g. `"///"`); that throw is caught
    // by the controller's outer catch → an `error` event, before any `scenes`
    // progress. `apiKey.trim()` is already non-empty, so the client's key check
    // cannot fire.
    let endpoint = stash::normalize_stash_graphql_url(&graphql_url);
    if endpoint.is_empty() {
        events.push(json!({ "type": "error", "message": "Stash GraphQL URL is required" }));
        return http::send_ndjson(&events);
    }

    // Build the plan synchronously, then drop the connection before the await.
    let plan = {
        let conn = match db::open_rw(&q.path) {
            Ok(c) => c,
            Err(_) => {
                events.push(json!({ "type": "error", "message": "Stash push failed" }));
                return http::send_ndjson(&events);
            }
        };
        match stash_import::build_push_plan(&conn, media_ids.as_deref()) {
            Ok(p) => p,
            Err(msg) => {
                let message = if msg.is_empty() {
                    "Stash push failed".to_string()
                } else {
                    msg
                };
                events.push(json!({ "type": "error", "message": message }));
                return http::send_ndjson(&events);
            }
        }
    };

    let result = stash_import::run_push(&endpoint, &api_key, &plan, &mut events).await;

    // `writeEvent({ type:'complete', ...result })`.
    let mut complete = Map::new();
    complete.insert("type".into(), Value::String("complete".into()));
    if let Value::Object(m) = result {
        for (k, v) in m {
            complete.insert(k, v);
        }
    }
    events.push(Value::Object(complete));

    http::send_ndjson(&events)
}
