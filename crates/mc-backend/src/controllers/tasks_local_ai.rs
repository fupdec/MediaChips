//! `TasksLocalAi.controller.ts`: localAiStatus, setLocalAiEnabled,
//! downloadLocalAi (NDJSON), deleteLocalAi, localAiChat (NDJSON), localAiTools.
//! None of these routes has a zod validator.

use axum::body::{Body, Bytes};
use axum::extract::RawQuery;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{json, Map, Value};
use tokio::io::AsyncWriteExt;
use tokio_util::io::ReaderStream;

use crate::controllers::get_file::urldecode;
use crate::controllers::tasks_video_preview::library_folder;
use crate::db;
use crate::http;
use crate::services::local_ai;
use crate::services::scraper::v8_stringify;
use crate::validation::js_boolean;

fn query_path(raw: &Option<String>) -> String {
    for part in raw.as_deref().unwrap_or("").split('&') {
        let (k, v) = part.split_once('=').unwrap_or((part, ""));
        if urldecode(k) == "path" {
            return urldecode(v);
        }
    }
    String::new()
}

fn parse_body(body: &Bytes) -> Map<String, Value> {
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

fn databases_root(sqlite_path: &str) -> std::path::PathBuf {
    let db_path = library_folder(sqlite_path);
    std::path::Path::new(&db_path).parent().map(|p| p.to_path_buf()).unwrap_or_default()
}

fn ok(v: &Value) -> Response {
    http::send_ok_raw(v8_stringify(v))
}

async fn run_blocking<F>(path: String, f: F) -> Result<Value, String>
where
    F: FnOnce(&rusqlite::Connection, &std::path::Path) -> Result<Value, String> + Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let conn = db::open_rw(&path).map_err(|e| e.to_string())?;
        f(&conn, &databases_root(&path))
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()))
}

fn respond(res: Result<Value, String>, fallback: &str) -> Response {
    match res {
        Ok(v) => ok(&v),
        Err(e) => http::send_server_error(if e.is_empty() { fallback.to_string() } else { e }),
    }
}

/// Live NDJSON response: `job` runs on a blocking thread and writes events
/// through `emit`, which returns `false` once the client has disconnected
/// (`createStreamAbortSignal`).
pub(crate) fn ndjson_stream<F>(job: F) -> Response
where
    F: FnOnce(&mut dyn FnMut(Value) -> bool) + Send + 'static,
{
    let (mut writer, reader) = tokio::io::duplex(64 * 1024);
    let handle = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || {
        let mut alive = true;
        let mut emit = |event: Value| -> bool {
            if !alive {
                return false;
            }
            let mut line = v8_stringify(&event);
            line.push('\n');
            alive = handle
                .block_on(async { writer.write_all(line.as_bytes()).await?; writer.flush().await })
                .is_ok();
            alive
        };
        job(&mut emit);
    });
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/x-ndjson; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
            (header::HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        Body::from_stream(ReaderStream::new(reader)),
    )
        .into_response()
}

/// GET /api/Task/localAiStatus
pub async fn local_ai_status(RawQuery(raw): RawQuery) -> Response {
    let res = run_blocking(query_path(&raw), |conn, root| Ok(local_ai::get_status(conn, root))).await;
    respond(res, "Some error occurred while checking Local AI status.")
}

/// POST /api/Task/setLocalAiEnabled — `Boolean(req.body?.enabled)`.
pub async fn set_local_ai_enabled(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    let enabled = match parse_body(&body).get("enabled") {
        Some(Value::Object(_)) | Some(Value::Array(_)) => true,
        Some(v) => js_boolean(v),
        None => false,
    };
    let res = run_blocking(query_path(&raw), move |conn, root| {
        local_ai::set_enabled(conn, enabled)?;
        Ok(local_ai::get_status(conn, root))
    })
    .await;
    respond(res, "Some error occurred while updating Local AI settings.")
}

/// POST /api/Task/deleteLocalAi
pub async fn delete_local_ai(RawQuery(raw): RawQuery) -> Response {
    let res = run_blocking(query_path(&raw), |conn, root| {
        let mut out = local_ai::delete_model(root);
        let status = local_ai::get_status(conn, root);
        if let Value::Object(m) = &mut out {
            m.insert("status".into(), status);
        }
        Ok(out)
    })
    .await;
    respond(res, "Some error occurred while deleting Local AI model.")
}

/// GET /api/Task/localAiTools
pub async fn local_ai_tools() -> Response {
    ok(&json!({"tools": local_ai::assistant_tools()}))
}

/// POST /api/Task/downloadLocalAi (NDJSON)
pub async fn download_local_ai(RawQuery(raw): RawQuery) -> Response {
    let path = query_path(&raw);
    ndjson_stream(move |emit| match db::open_rw(&path) {
        Ok(conn) => local_ai::iterate_download(&conn, &databases_root(&path), emit),
        Err(e) => {
            let msg = e.to_string();
            emit(json!({"type": "error", "message": if msg.is_empty() { "Some error occurred while downloading Local AI model.".to_string() } else { msg }}));
        }
    })
}

fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// POST /api/Task/localAiChat (NDJSON)
pub async fn local_ai_chat(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    let path = query_path(&raw);
    let body = parse_body(&body);
    ndjson_stream(move |emit| {
        let conn = match db::open_rw(&path) {
            Ok(c) => c,
            Err(e) => {
                emit(json!({"type": "error", "message": e.to_string()}));
                return;
            }
        };
        let root = databases_root(&path);
        let mut chat_req = local_ai::ChatRequest {
            mode: body.get("mode").cloned(),
            locale: body.get("locale").cloned(),
            messages: match body.get("messages") {
                Some(Value::Array(a)) => a.clone(),
                _ => Vec::new(),
            },
            // `req.body?.context && typeof req.body.context === 'object'`
            context: match body.get("context") {
                Some(v @ (Value::Object(_) | Value::Array(_))) => v.clone(),
                _ => json!({}),
            },
            system: body.get("system").cloned(),
        };
        if matches!(&chat_req.mode, Some(Value::String(m)) if m == "search") {
            let q_src = match local_ai::context_get(&chat_req.context, "q").filter(|v| local_ai::truthy(Some(v))) {
                Some(v) => local_ai::value_text(v),
                None => {
                    let last = local_ai::pick_last_user_message_content(&chat_req.messages);
                    if local_ai::truthy(Some(&last)) { local_ai::value_text(&last) } else { String::new() }
                }
            };
            let q = crate::services::clip_runtime::js_trim(&q_src).to_string();
            let candidate_tags = local_ai::build_search_assist_candidates(&conn, &q);
            // `{...(chatReq.context || {}), q, candidateTags}` (an array spreads its indices)
            let mut ctx = match &chat_req.context {
                Value::Object(m) => m.clone(),
                Value::Array(a) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect(),
                _ => Map::new(),
            };
            ctx.insert("q".into(), json!(q));
            ctx.insert("candidateTags".into(), candidate_tags);
            chat_req.context = Value::Object(ctx);
        }
        // `req.body?.toolCall && typeof req.body.toolCall === 'object'`
        let tool_call = match body.get("toolCall") {
            Some(Value::Object(m)) => Some(m.clone()),
            Some(Value::Array(_)) => Some(Map::new()),
            _ => None,
        };
        if let Some(call) = tool_call {
            let confirmed = body.get("confirmTool").map(|v| matches!(v, Value::Object(_) | Value::Array(_)) || js_boolean(v)).unwrap_or(false);
            let id = match call.get("id") {
                Some(v @ (Value::Object(_) | Value::Array(_))) => v.clone(),
                Some(v) if js_boolean(v) => v.clone(),
                _ => json!(format!("tool_{}", now_ms())),
            };
            let name = call.get("name").cloned();
            if call.get("name").map(local_ai::tool_needs_confirmation).unwrap_or(false) && !confirmed {
                let mut ev = Map::new();
                ev.insert("type".into(), json!("tool_call"));
                ev.insert("id".into(), id);
                if let Some(n) = name {
                    ev.insert("name".into(), n);
                }
                let args = match call.get("arguments") {
                    Some(v) if matches!(v, Value::Object(_) | Value::Array(_)) || js_boolean(v) => v.clone(),
                    _ => json!({}),
                };
                ev.insert("arguments".into(), args);
                ev.insert("needsConfirmation".into(), json!(true));
                emit(Value::Object(ev));
                return;
            }
            match local_ai::execute_tool(&conn, &call, body.get("locale")) {
                Ok((ok, result)) => {
                    let mut ev = Map::new();
                    ev.insert("type".into(), json!("tool_result"));
                    ev.insert("id".into(), id);
                    if let Some(n) = name {
                        ev.insert("name".into(), n);
                    }
                    ev.insert("result".into(), result);
                    ev.insert("ok".into(), json!(ok));
                    emit(Value::Object(ev));
                }
                Err(e) => {
                    let msg = if e.is_empty() { "Some error occurred while running Local AI chat.".to_string() } else { e };
                    emit(json!({"type": "error", "message": msg}));
                }
            }
            return;
        }
        local_ai::iterate_chat(&conn, &root, &chat_req, emit);
    })
}
