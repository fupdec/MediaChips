//! HTTP response helpers that reproduce the Node backend's Express envelope
//! (see `api/types/errors.ts`), so the Rust handlers emit byte-identical bodies
//! and matching status codes.

use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{json, Value};

/// Mirror Express `res.status(status).send(body)` for a JSON-able value.
/// Express `res.send`: an object/array is sent as JSON; `null` (typeof
/// 'object') is coerced to an empty body. We emit the same compact JSON that
/// `JSON.stringify` / `res.json` would.
pub fn send_json(status: StatusCode, body: &Value) -> Response {
    if body.is_null() {
        // Express: res.send(null) coerces the body to '' and, treating it as a
        // string, defaults the Content-Type to text/html — an empty body.
        return (
            status,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            "",
        )
            .into_response();
    }
    let s = serde_json::to_string(body).unwrap_or_else(|_| "null".into());
    (
        status,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        s,
    )
        .into_response()
}

/// `sendOk(res, body)` with a body.
pub fn send_ok(body: &Value) -> Response {
    send_json(StatusCode::OK, body)
}

/// `sendOk(res, body)` for a body that is already serialized JSON. Used where
/// the body carries float fields that must match V8's number formatting
/// (serialized upstream with ryu-js); the string is always a non-null JSON
/// object here, so it takes the `application/json` path unconditionally.
pub fn send_ok_raw(body: String) -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        body,
    )
        .into_response()
}

/// `sendCreated(res, body)` — 201 with a body.
pub fn send_created(body: &Value) -> Response {
    send_json(StatusCode::CREATED, body)
}

/// `sendOk(res, "<string>")`: Express `res.send(string)` emits the raw string
/// with the default `text/html` content type (no JSON encoding).
pub fn send_text_html(body: impl Into<String>) -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        body.into(),
    )
        .into_response()
}

/// `sendOk(res)` with no body -> Express `res.sendStatus(200)`, whose body is
/// the status text "OK" (text/plain).
pub fn send_status_ok() -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        "OK",
    )
        .into_response()
}

/// `res.sendStatus(400)`: 400 with the status text "Bad Request" (text/plain),
/// as Express's `sendStatus` emits (no JSON body).
pub fn send_status_bad_request() -> Response {
    (
        StatusCode::BAD_REQUEST,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        "Bad Request",
    )
        .into_response()
}

/// `sendCreated(res)` with no body -> Express `res.sendStatus(201)`, whose body
/// is the status text "Created" (text/plain).
pub fn send_status_created() -> Response {
    (
        StatusCode::CREATED,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        "Created",
    )
        .into_response()
}

/// `validateBody` rejection: 400 `{ message, errors: [{ path, message }] }`.
pub fn send_validation_error(issues: Vec<(String, String)>) -> Response {
    let errors: Vec<Value> = issues
        .into_iter()
        .map(|(path, message)| json!({ "path": path, "message": message }))
        .collect();
    send_json(
        StatusCode::BAD_REQUEST,
        &json!({ "message": "Invalid request body", "errors": errors }),
    )
}

/// `validateQuery` rejection: 400 `{ message: "Invalid request query", errors }`.
/// Same shape as `send_validation_error` but with the `query` source string the
/// middleware uses for query validation failures.
pub fn send_query_validation_error(issues: Vec<(String, String)>) -> Response {
    let errors: Vec<Value> = issues
        .into_iter()
        .map(|(path, message)| json!({ "path": path, "message": message }))
        .collect();
    send_json(
        StatusCode::BAD_REQUEST,
        &json!({ "message": "Invalid request query", "errors": errors }),
    )
}

/// `sendBadRequest(res, message)`: 400 `{ message }` (no extra body fields).
pub fn send_bad_request(message: impl Into<String>) -> Response {
    send_json(
        StatusCode::BAD_REQUEST,
        &json!({ "message": message.into() }),
    )
}

/// `sendNotFound(res, message)` -> 404 `{ message }`.
pub fn send_not_found(message: impl Into<String>) -> Response {
    send_json(StatusCode::NOT_FOUND, &json!({ "message": message.into() }))
}

/// `sendControllerError` fallback for an unexpected failure: 500 `{ message }`.
pub fn send_server_error(message: impl Into<String>) -> Response {
    send_json(
        StatusCode::INTERNAL_SERVER_ERROR,
        &json!({ "message": message.into() }),
    )
}

/// Stream an NDJSON response (`runNdjsonAsyncGenerator`): the headers Node sets
/// (`Content-Type: application/x-ndjson`, `Cache-Control: no-cache`,
/// `X-Accel-Buffering: no`), then one `JSON.stringify(event) + "\n"` per event.
/// For a non-aborted request the whole stream is deterministic, so the port
/// builds every event up-front and sends the concatenated body at status 200 —
/// identical bytes to the incremental writes (a thrown generator also ends 200,
/// with a single `{type:'error',message}` line, which the caller passes in here).
pub fn send_ndjson(events: &[Value]) -> Response {
    let mut body = String::new();
    for e in events {
        body.push_str(&serde_json::to_string(e).unwrap_or_else(|_| "null".into()));
        body.push('\n');
    }
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/x-ndjson; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
            (header::HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        body,
    )
        .into_response()
}

/// The `confirm=1` write-gate rejection used across mc-backend's write
/// endpoints during the migration.
pub fn send_confirm_required(action: &str) -> Response {
    send_json(
        StatusCode::BAD_REQUEST,
        &json!({ "error": format!("refusing to write: pass confirm=1 to {action}") }),
    )
}
