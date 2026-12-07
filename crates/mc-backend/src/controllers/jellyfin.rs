//! Jellyfin controller — a faithful port of `api/routes/Jellyfin.routes.ts` +
//! `packages/plugin-jellyfin/src/server/ImportFromJellyfin.controller.ts`. This
//! is the BASE controller: the Emby plugin reuses it verbatim
//! (`createImportFromEmbyController = createImportFromJellyfinController(db,
//! { oldIdPrefix: 'emby' })`), and `oldIdPrefix` only affects the import engine,
//! not `listLibraries`. So `POST /api/jellyfin/listLibraries` and
//! `POST /api/emby/listLibraries` are byte-for-byte identical; `controllers::emby`
//! delegates here.
//!
//!   POST /api/jellyfin/listLibraries (validated) -> { ok, libraries } | 400 { ok, error }
//!   POST /api/jellyfin/streamImport (?path=) -> NDJSON progress / complete / error
//!   POST /api/jellyfin/streamPush  (?path=) -> NDJSON progress / complete / error
//!
//! `streamPush` is the reverse engine: it reads MediaChips media + their genre
//! tags from the library DB and POSTs `CommunityRating` / `Genres` back to each
//! matching Jellyfin item. It only *reads* the local DB, so the whole plan is
//! built synchronously before the async HTTP loop runs.
//!
//! `listLibraries` is auth-gated but never touches the library — it reads
//! `baseUrl` / `apiKey` from the body and proxies to the Jellyfin server.
//! `streamImport` reads the library DB from `?path=` (migration convention),
//! loads a snapshot from the Jellyfin server, then performs all DB side effects
//! via [`crate::services::jellyfin_import`]. The parity harness makes both
//! deterministic by passing a local mock server URL as `baseUrl` to both
//! runtimes and seeding the same synthetic DB.

use axum::body::Bytes;
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::Response;
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::controllers::media::PathQuery;
use crate::db;
use crate::http;
use crate::services::jellyfin;
use crate::services::jellyfin_import::{self, ImportOptions};
use crate::validation::{js_number_to_string, js_to_number, type_name};

type Issues = Vec<(String, String)>;

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// `ListJellyfinLibrariesRequestSchema` (= `ListEmbyLibrariesRequestSchema`):
/// `z.object({ baseUrl: z.string().min(1), apiKey: z.string().min(1) })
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
    for key in ["baseUrl", "apiKey"] {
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

/// POST /api/jellyfin/listLibraries (and, via `controllers::emby`,
/// POST /api/emby/listLibraries).
pub async fn list_libraries(body: Bytes) -> Response {
    let body = parse_body(&body);
    if let Err(issues) = validate_list_libraries(&body) {
        return http::send_validation_error(issues);
    }
    let base_url = string_or_empty(&body, "baseUrl");
    let api_key = string_or_empty(&body, "apiKey");
    match jellyfin::list_libraries(&base_url, &api_key).await {
        Ok(libraries) => {
            #[derive(Serialize)]
            struct Ok_ {
                ok: bool,
                libraries: Vec<jellyfin::Library>,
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
            // `apiErrorMessage(err) || 'Failed to list Jellyfin libraries'`.
            let error = if msg.is_empty() {
                "Failed to list Jellyfin libraries".to_string()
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

/// `ImportFromJellyfinRequestSchema` (= `ImportFromEmbyRequestSchema`):
/// `z.object({ baseUrl: z.string().min(1), apiKey: z.string().min(1),
///   libraryIds: z.array(z.union([z.string(), z.number()])).optional(),
///   createMissingMedia: optionalCoercedBoolean }).passthrough()`.
///
/// The route runs `validateBody(ImportFromJellyfinRequestSchema)` BEFORE the
/// controller, so an invalid body returns the 400 envelope and never reaches
/// the NDJSON path. Issues are collected in field-declaration order. A
/// present-but-invalid `libraryIds` element, and an out-of-domain
/// `createMissingMedia`, both surface the union's `"Invalid input"`.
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
    for key in ["baseUrl", "apiKey"] {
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
    // `z.array(z.union([string, number])).optional()`: absent is ok (optional
    // accepts only `undefined`, not `null`); a non-array (incl. `null`) is an
    // array type error; each non-string/non-number element is an `Invalid input`.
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

/// The `coercedBoolean` transform applied by `validateBody` to a valid value:
/// `value === true || value === 1 || value === '1' || value === 'true' ||
/// value === 'TRUE'`. `parseCreateMissingMedia` on the resulting boolean is the
/// identity, so this is the final `createMissingMedia`; absent → `true`.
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

/// POST /api/jellyfin/streamImport (?path=). Buffered NDJSON import: validate
/// `baseUrl` / `apiKey`, emit the `starting` progress event, load the Jellyfin
/// snapshot, then run the DB import, appending `progress` lines and a final
/// `complete` (or `error`) line. The whole non-aborted stream is deterministic,
/// so it is built up front and sent at status 200 — identical bytes to Node's
/// incremental `res.write`s.
pub async fn stream_import(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    stream_import_prefixed(q, body, "jellyfin").await
}

/// Shared import handler. Emby reuses the Jellyfin controller created with
/// `{ oldIdPrefix: 'emby' }`, so only the engine's oldId prefix differs — every
/// literal message stays `Jellyfin ...` exactly as the base controller emits it.
pub(crate) async fn stream_import_prefixed(q: PathQuery, body: Bytes, default_prefix: &str) -> Response {
    let body = parse_body(&body);
    // `validateBody(ImportFromJellyfinRequestSchema)` runs before the controller:
    // an invalid body is a 400 JSON envelope, never an NDJSON error event.
    if let Err(issues) = validate_import(&body) {
        return http::send_validation_error(issues);
    }
    let base_url = string_or_empty(&body, "baseUrl");
    let api_key = string_or_empty(&body, "apiKey");
    let mut events: Vec<Value> = Vec::new();

    if base_url.trim().is_empty() {
        events.push(json!({ "type": "error", "message": "Jellyfin server URL is required" }));
        return http::send_ndjson(&events);
    }
    if api_key.trim().is_empty() {
        events.push(json!({ "type": "error", "message": "Jellyfin API key is required" }));
        return http::send_ndjson(&events);
    }

    let options = ImportOptions {
        base_url,
        api_key,
        library_ids: parse_library_ids(&body),
        create_missing_media: coerce_create_missing_media(&body),
        old_id_prefix: default_prefix.to_string(),
    };
    let prefix = if options.old_id_prefix.is_empty() {
        default_prefix
    } else {
        options.old_id_prefix.as_str()
    };

    // `writeEvent({ type:'progress', phase:'starting', processed:0, total:0 })`.
    events.push(json!({ "type": "progress", "phase": "starting", "processed": 0, "total": 0 }));

    // Snapshot first (the only async step), so no `rusqlite::Connection` is held
    // across the await. A failure maps to the controller's outer catch:
    // `writeEvent({ type:'error', message: apiErrorMessage(err) || fallback })`.
    let snapshot = match jellyfin::load_library_snapshot(
        &options.base_url,
        &options.api_key,
        options.library_ids.clone(),
    )
    .await
    {
        Ok(s) => s,
        Err(msg) => {
            let message = if msg.is_empty() {
                "Jellyfin import failed".to_string()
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
            events.push(json!({ "type": "error", "message": "Jellyfin import failed" }));
            return http::send_ndjson(&events);
        }
    };

    match jellyfin_import::run_import(
        &conn,
        &snapshot,
        options.create_missing_media,
        prefix,
        jellyfin::map_jellyfin_rating_to_mediachips,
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
                "Jellyfin import failed".to_string()
            } else {
                msg
            };
            events.push(json!({ "type": "error", "message": message }));
        }
    }

    http::send_ndjson(&events)
}

/// `validateBody(PushToJellyfinRequestSchema)`: `z.object({ baseUrl:
/// z.string().min(1), apiKey: z.string().min(1), mediaIds:
/// z.array(z.union([z.string(), z.number()])).optional() }).passthrough()`.
/// Issues collected in field-declaration order.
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
    for key in ["baseUrl", "apiKey"] {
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

/// POST /api/jellyfin/streamPush (?path=). Buffered NDJSON push: validate
/// `baseUrl` / `apiKey`, emit `starting`, build the push plan from the library
/// DB synchronously (no `rusqlite::Connection` held across the await), run the
/// async HTTP loop, then append the final `complete` (or `error`) line.
pub async fn stream_push(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    if let Err(issues) = validate_push(&body) {
        return http::send_validation_error(issues);
    }
    let base_url = string_or_empty(&body, "baseUrl");
    let api_key = string_or_empty(&body, "apiKey");
    let mut events: Vec<Value> = Vec::new();

    if base_url.trim().is_empty() {
        events.push(json!({ "type": "error", "message": "Jellyfin server URL is required" }));
        return http::send_ndjson(&events);
    }
    if api_key.trim().is_empty() {
        events.push(json!({ "type": "error", "message": "Jellyfin API key is required" }));
        return http::send_ndjson(&events);
    }

    let media_ids = parse_media_ids(&body);
    let prefix = "jellyfin";

    // `writeEvent({ type:'progress', phase:'starting', processed:0, total:0 })`.
    events.push(json!({ "type": "progress", "phase": "starting", "processed": 0, "total": 0 }));

    // Build the plan synchronously, then drop the connection before the await.
    // Any DB failure maps to the controller's outer catch:
    // `writeEvent({ type:'error', message: apiErrorMessage(err) || fallback })`.
    let plan = {
        let conn = match db::open_rw(&q.path) {
            Ok(c) => c,
            Err(_) => {
                events.push(json!({ "type": "error", "message": "Jellyfin push failed" }));
                return http::send_ndjson(&events);
            }
        };
        match jellyfin_import::build_push_plan(&conn, prefix, media_ids.as_deref()) {
            Ok(p) => p,
            Err(msg) => {
                let message = if msg.is_empty() {
                    "Jellyfin push failed".to_string()
                } else {
                    msg
                };
                events.push(json!({ "type": "error", "message": message }));
                return http::send_ndjson(&events);
            }
        }
    };

    let result = jellyfin_import::run_push(&base_url, &api_key, &plan, &mut events).await;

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
