//! `TasksMaintenance.controller.ts` tag-image AI upscale routes: status and the
//! NDJSON upscale stream.

use axum::extract::RawQuery;
use axum::response::Response;
use serde_json::json;

use crate::controllers::tasks_faces::{databases_root, parse_query, query_path};
use crate::controllers::tasks_local_ai::ndjson_stream;
use crate::db;
use crate::http;
use crate::services::scraper::v8_stringify;
use crate::services::tag_image_ai_upscale as up;

const STATUS_MSG: &str = "Some error occurred while checking tag image AI upscale status.";
const STREAM_MSG: &str = "Some error occurred while upscaling tag images.";

/// GET /api/Task/tagImageAiUpscaleStatus
pub async fn tag_image_ai_upscale_status(RawQuery(raw): RawQuery) -> Response {
    let path = query_path(&parse_query(&raw));
    let res = tokio::task::spawn_blocking(move || {
        let conn = db::open_rw(&path).map_err(|e| e.to_string())?;
        let (db_path, _) = databases_root(&path);
        up::get_tag_image_ai_upscale_status(&conn, &db_path)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    match res {
        Ok(v) => http::send_ok_raw(v8_stringify(&v)),
        Err(e) => http::send_server_error(if e.is_empty() { STATUS_MSG.to_string() } else { e }),
    }
}

/// POST /api/Task/streamTagImageAiUpscale (NDJSON)
pub async fn stream_tag_image_ai_upscale(RawQuery(raw): RawQuery) -> Response {
    let path = query_path(&parse_query(&raw));
    ndjson_stream(move |emit| {
        let conn = match db::open_rw(&path) {
            Ok(c) => c,
            Err(e) => {
                let msg = e.to_string();
                emit(json!({"type": "error", "message": if msg.is_empty() { STREAM_MSG.to_string() } else { msg }}));
                return;
            }
        };
        let (db_path, root) = databases_root(&path);
        up::iterate_tag_image_ai_upscale(&conn, &db_path, &root, emit);
    })
}
