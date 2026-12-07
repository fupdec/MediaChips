//! `TasksMaintenance.controller.ts` auto-chapter routes: status, one-media
//! generation and the batch NDJSON stream.

use axum::body::Bytes;
use axum::extract::RawQuery;
use axum::response::Response;
use serde_json::{json, Map, Value};

use crate::controllers::tasks_faces::{
    databases_root, parse_body, parse_query, query_path, root_object, v_coerce_number, v_opt_bool, Issues,
};
use crate::controllers::tasks_local_ai::ndjson_stream;
use crate::db;
use crate::http;
use crate::services::auto_chapters::{self as ac, Ctl, Options};
use crate::services::local_ai::value_text;
use crate::services::scraper::v8_stringify;
use crate::validation::{js_boolean, js_to_number, type_name};

const GEN_MSG: &str = "Some error occurred while generating auto chapters.";

fn v_numbers(obj: &mut Map<String, Value>, issues: &mut Issues) {
    for key in ["threshold", "minGapSec", "maxChapters"] {
        v_coerce_number(obj, key, false, issues);
    }
}

/// `GenerateAutoChaptersRequestSchema`.
fn validate_generate(v: Value) -> Result<Map<String, Value>, Issues> {
    let mut issues = Issues::new();
    let Some(mut obj) = root_object(v, &mut issues) else { return Err(issues) };
    if !matches!(obj.get("mediaId"), Some(Value::Number(_)) | Some(Value::String(_))) {
        issues.push(("mediaId".into(), "Invalid input".into()));
    }
    v_opt_bool(&mut obj, "force", &mut issues);
    v_numbers(&mut obj, &mut issues);
    if issues.is_empty() { Ok(obj) } else { Err(issues) }
}

/// `AutoChapterStreamRequestSchema`.
fn validate_stream(v: Value) -> Result<Map<String, Value>, Issues> {
    let mut issues = Issues::new();
    let Some(mut obj) = root_object(v, &mut issues) else { return Err(issues) };
    v_opt_bool(&mut obj, "force", &mut issues);
    match obj.get("mediaIds") {
        None => {}
        Some(Value::Array(items)) => {
            for (i, item) in items.iter().enumerate() {
                if !matches!(item, Value::Number(_) | Value::String(_)) {
                    issues.push((format!("mediaIds.{i}"), "Invalid input".into()));
                }
            }
        }
        Some(other) => issues.push(("mediaIds".into(), format!("Expected array, received {}", type_name(other)))),
    }
    v_numbers(&mut obj, &mut issues);
    if issues.is_empty() { Ok(obj) } else { Err(issues) }
}

fn present(b: &Map<String, Value>, key: &str) -> Option<Value> {
    match b.get(key) {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.clone()),
    }
}

fn flag(b: &Map<String, Value>, key: &str) -> bool {
    b.get(key).map(js_boolean).unwrap_or(false)
}

fn options(b: &Map<String, Value>, force: bool) -> Options {
    let num = |k: &str| present(b, k).map(|v| js_to_number(&v));
    Options {
        force,
        threshold: num("threshold"),
        min_gap_sec: num("minGapSec"),
        max_chapters: num("maxChapters"),
        use_silence: present(b, "useSilence").map(|v| js_boolean(&v)).unwrap_or(true),
        silence_noise_db: None,
        silence_min_duration: None,
        use_llm_titles: flag(b, "useLlmTitles"),
        locale: present(b, "locale").map(|v| value_text(&v)),
    }
}

fn reply(res: Result<Value, String>, fallback: &str) -> Response {
    match res {
        Ok(v) => http::send_ok_raw(v8_stringify(&v)),
        Err(e) => http::send_server_error(if e.is_empty() { fallback.to_string() } else { e }),
    }
}

/// GET /api/Task/autoChapterGenerationStatus
pub async fn auto_chapter_generation_status(RawQuery(raw): RawQuery) -> Response {
    let path = query_path(&parse_query(&raw));
    let res = tokio::task::spawn_blocking(move || {
        let conn = db::open_rw(&path).map_err(|e| e.to_string())?;
        ac::get_auto_chapter_generation_status(&conn)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    reply(res, "Some error occurred while checking auto chapter status.")
}

/// POST /api/Task/generateAutoChapters
pub async fn generate_auto_chapters(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    let path = query_path(&parse_query(&raw));
    let b = match validate_generate(parse_body(&body)) {
        Ok(b) => b,
        Err(issues) => return http::send_validation_error(issues),
    };
    let media_id = b.get("mediaId").map(js_to_number).unwrap_or(f64::NAN);
    if !media_id.is_finite() || media_id <= 0.0 {
        return http::send_server_error("mediaId is required");
    }
    let opts = options(&b, flag(&b, "force"));
    let res = tokio::task::spawn_blocking(move || {
        let conn = db::open_rw(&path).map_err(|e| e.to_string())?;
        let (db_path, root) = databases_root(&path);
        let never = || false;
        let mut ctl = Ctl { should_stop: &never, on_item_progress: None };
        ac::generate_auto_chapters_for_media(&conn, &db_path, &root, media_id, &opts, &mut ctl)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    reply(res, GEN_MSG)
}

/// POST /api/Task/streamAutoChapterGeneration (NDJSON)
pub async fn stream_auto_chapter_generation(RawQuery(raw): RawQuery, body: Bytes) -> Response {
    let q = parse_query(&raw);
    let path = query_path(&q);
    let b = match validate_stream(parse_body(&body)) {
        Ok(b) => b,
        Err(issues) => return http::send_validation_error(issues),
    };
    // String(req.query.force || '').toLowerCase() === 'true'
    let q_force = match q.get("force") {
        Some(Value::String(s)) => s.to_lowercase() == "true",
        Some(Value::Array(a)) => {
            a.iter().map(|v| v.as_str().unwrap_or("").to_string()).collect::<Vec<_>>().join(",").to_lowercase() == "true"
        }
        _ => false,
    };
    let opts = options(&b, flag(&b, "force") || q_force);
    let media_ids = b.get("mediaIds").and_then(Value::as_array).cloned();
    ndjson_stream(move |emit| {
        let conn = match db::open_rw(&path) {
            Ok(c) => c,
            Err(e) => {
                let msg = e.to_string();
                emit(json!({"type": "error", "message": if msg.is_empty() { GEN_MSG.to_string() } else { msg }}));
                return;
            }
        };
        let (db_path, root) = databases_root(&path);
        ac::iterate_auto_chapter_generation(&conn, &db_path, &root, media_ids, &opts, emit);
    })
}
