//! Plex controller — a faithful port of `api/routes/Plex.routes.ts` +
//! `packages/plugin-plex/src/server/ImportFromPlex.controller.ts`.
//!
//!   POST /api/plex/listLibraries (validated) -> { ok, libraries } | 400 { ok, error }
//!   POST /api/plex/streamImport (?path=)     -> NDJSON progress / complete / error
//!
//! Unlike Emby/Jellyfin, Plex uses its own client and a `{ baseUrl, token }`
//! body (not `apiKey`). `streamImport` runs the SAME DB import engine as Jellyfin
//! ([`crate::services::jellyfin_import::run_import`]); `importPlexLibrary.js` is
//! byte-identical to `importJellyfinLibrary.js` except for the `plex:` oldId
//! prefix and the rating mapper ([`plex::map_plex_rating`]), both injected here.
//! The Plex-specific client/snapshot lives in [`crate::services::plex`].
//!
//! `listLibraries` never touches the library — it reads `baseUrl` / `token` from
//! the body and proxies to the Plex server. `streamImport` reads the library DB
//! from `?path=` (migration convention), loads a snapshot from the Plex server,
//! then performs all DB side effects. The parity harness makes both deterministic
//! by passing a local mock server URL as `baseUrl` to both runtimes.

use axum::body::Bytes;
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::Response;
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::controllers::media::PathQuery;
use crate::db;
use crate::http;
use crate::services::jellyfin_import;
use crate::services::plex;
use crate::validation::{js_number_to_string, js_to_number, type_name};

type Issues = Vec<(String, String)>;

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// `ListPlexLibrariesRequestSchema`:
/// `z.object({ baseUrl: z.string().min(1), token: z.string().min(1) })
/// .passthrough()`. Collects zod issues in field-declaration order.
fn validate_list_libraries(body: &Value) -> Result<(), Issues> {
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
    for key in ["baseUrl", "token"] {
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
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

/// `typeof req.body?.<field> === 'string' ? req.body.<field> : ''`.
fn string_or_empty(body: &Value, key: &str) -> String {
    match body.get(key) {
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

/// POST /api/plex/listLibraries
pub async fn list_libraries(body: Bytes) -> Response {
    let body = parse_body(&body);
    if let Err(issues) = validate_list_libraries(&body) {
        return http::send_validation_error(issues);
    }
    let base_url = string_or_empty(&body, "baseUrl");
    let token = string_or_empty(&body, "token");
    match plex::list_libraries(&base_url, &token).await {
        Ok(libraries) => {
            #[derive(Serialize)]
            struct Ok_ {
                ok: bool,
                libraries: Vec<plex::Library>,
            }
            http::send_ok_raw(
                serde_json::to_string(&Ok_ {
                    ok: true,
                    libraries,
                })
                .unwrap_or_default(),
            )
        }
        Err(msg) => {
            // `apiErrorMessage(err) || 'Failed to list Plex libraries'`.
            let error = if msg.is_empty() {
                "Failed to list Plex libraries".to_string()
            } else {
                msg
            };
            http::send_json(
                StatusCode::BAD_REQUEST,
                &json!({ "ok": false, "error": error }),
            )
        }
    }
}

/// `ImportFromPlexRequestSchema`:
/// `z.object({ baseUrl: z.string().min(1), token: z.string().min(1),
///   libraryIds: z.array(z.union([z.string(), z.number()])).optional(),
///   createMissingMedia: optionalCoercedBoolean }).passthrough()`.
///
/// `validateBody` runs BEFORE the controller, so an invalid body returns the 400
/// envelope and never reaches the NDJSON path. Issues are collected in
/// field-declaration order; a present-but-invalid `libraryIds` element, and an
/// out-of-domain `createMissingMedia`, both surface the union's `"Invalid input"`.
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
    for key in ["baseUrl", "token"] {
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
    // is an `Invalid input`.
    match obj.get("libraryIds") {
        None => {}
        Some(Value::Array(arr)) => {
            for (i, el) in arr.iter().enumerate() {
                if !matches!(el, Value::String(_) | Value::Number(_)) {
                    issues.push((format!("libraryIds.{}", i), "Invalid input".into()));
                }
            }
        }
        Some(other) => issues.push((
            "libraryIds".into(),
            format!("Expected array, received {}", type_name(other)),
        )),
    }
    // `optionalCoercedBoolean`: absent ok; else must be bool / number / null /
    // enum(['0','1','true','false','TRUE','FALSE']).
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

/// `parseCreateMissingMedia` after `validateBody`'s `coercedBoolean` transform.
/// The schema coerces the raw value to `value === true || === 1 || === '1' ||
/// === 'true' || === 'TRUE'`, then `parseCreateMissingMedia(bool)` = `bool !==
/// false && bool !== 0 && bool !== '0'` is the identity on that boolean. Absent →
/// `true`.
fn coerce_create_missing_media(body: &Value) -> bool {
    match body.get("createMissingMedia") {
        None => true,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() == Some(1.0),
        Some(Value::String(s)) => matches!(s.as_str(), "1" | "true" | "TRUE"),
        _ => false,
    }
}

/// `String(item).trim()` for a library-id entry.
fn js_string_trim(v: &Value) -> String {
    let s = match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(_) => js_number_to_string(js_to_number(v)),
        _ => String::new(),
    };
    s.trim().to_string()
}

/// `parseLibraryIds(value)`: an array → `map(String(item).trim()).filter(Boolean)`
/// then `ids.length ? ids : undefined`; a non-array → `undefined`.
fn parse_library_ids(body: &Value) -> Option<Vec<String>> {
    match body.get("libraryIds") {
        Some(Value::Array(arr)) => {
            let ids: Vec<String> = arr
                .iter()
                .map(js_string_trim)
                .filter(|s| !s.is_empty())
                .collect();
            if ids.is_empty() {
                None
            } else {
                Some(ids)
            }
        }
        _ => None,
    }
}

/// POST /api/plex/streamImport (?path=). Buffered NDJSON import: validate
/// `baseUrl` / `token`, emit the `starting` progress event, load the Plex
/// snapshot, then run the shared DB import engine with the `plex:` prefix and the
/// Plex rating mapper, appending `progress` lines and a final `complete` (or
/// `error`) line. The whole non-aborted stream is deterministic, so it is built
/// up front and sent at status 200 — identical bytes to Node's `res.write`s.
pub async fn stream_import(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    if let Err(issues) = validate_import(&body) {
        return http::send_validation_error(issues);
    }
    let base_url = string_or_empty(&body, "baseUrl");
    let token = string_or_empty(&body, "token");
    let mut events: Vec<Value> = Vec::new();

    if base_url.trim().is_empty() {
        events.push(json!({ "type": "error", "message": "Plex server URL is required" }));
        return http::send_ndjson(&events);
    }
    if token.trim().is_empty() {
        events.push(json!({ "type": "error", "message": "Plex token is required" }));
        return http::send_ndjson(&events);
    }

    let library_ids = parse_library_ids(&body);
    let create_missing_media = coerce_create_missing_media(&body);

    // `writeEvent({ type:'progress', phase:'starting', processed:0, total:0 })`.
    events.push(json!({ "type": "progress", "phase": "starting", "processed": 0, "total": 0 }));

    // Snapshot first (the only async step), so no `rusqlite::Connection` is held
    // across the await. A failure maps to the controller's outer catch:
    // `writeEvent({ type:'error', message: apiErrorMessage(err) || 'Plex import failed' })`.
    let snapshot = match plex::load_library_snapshot(&base_url, &token, library_ids).await {
        Ok(s) => s,
        Err(msg) => {
            let message = if msg.is_empty() {
                "Plex import failed".to_string()
            } else {
                msg
            };
            events.push(json!({ "type": "error", "message": message }));
            return http::send_ndjson(&events);
        }
    };

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(_) => {
            events.push(json!({ "type": "error", "message": "Plex import failed" }));
            return http::send_ndjson(&events);
        }
    };

    match jellyfin_import::run_import(
        &conn,
        &snapshot,
        create_missing_media,
        "plex",
        plex::map_plex_rating,
        &mut events,
    ) {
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
                "Plex import failed".to_string()
            } else {
                msg
            };
            events.push(json!({ "type": "error", "message": message }));
        }
    }

    http::send_ndjson(&events)
}
