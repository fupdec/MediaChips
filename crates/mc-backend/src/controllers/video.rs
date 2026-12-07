//! Video streaming + transcode bucket — a port of the `/api/video/*` and
//! `/api/transcode/*` routes from `app/server/builtinRoutes.ts`, wired to the
//! Rust `transcodeManager` port in [`crate::services::transcode`].
//!
//!   * `GET  /api/video/:id`                   → byte-range streaming; `?source=auto`
//!     resolves the playback plan (layout-remuxed MP4 from the cache when ready,
//!     503 "Use live transcode stream endpoint" for formats that need ffmpeg).
//!   * `GET  /api/video/:id/playable`          → the playback plan.
//!   * `GET  /api/video/:id/transcode/stream`  → live fMP4 ffmpeg stream.
//!   * `DELETE /api/video/:id/transcode/stream`→ stop that file's live sessions.
//!   * `GET  /api/video/:id/transcode/status`  → deprecated status (+ headers).
//!   * `DELETE /api/transcode/streams`         → stop every live session.
//!   * `GET|DELETE /api/transcode/cache`       → cache stats / clear.
//!
//! Every handler accepts an optional `?path=` (the db file); without it the
//! active library ([`crate::runtime::active_db`]) is used. The transcode cache
//! lives in `<library>/transcode_cache`.

use std::io::SeekFrom;

use axum::body::Body;
use axum::extract::{Path as AxPath, Query};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use crate::db;
use crate::http;
use crate::repositories::media;
use crate::runtime;
use crate::services::{file_resolver, nas_transport, transcode};
use crate::validation::{js_to_number, number_id};

#[derive(Deserialize, Default)]
pub struct VideoQuery {
    pub path: Option<String>,
    pub source: Option<String>,
    pub start: Option<String>,
    #[serde(rename = "maxHeight")]
    pub max_height: Option<String>,
    pub copy: Option<String>,
    /// Accepted for compatibility; live streams no longer use accurate seeks.
    #[allow(dead_code)]
    pub accurate: Option<String>,
}

/// The db file to use (`?path=` or the active library) and its library folder.
fn resolve_db(q: &VideoQuery) -> Option<(String, String)> {
    let db_file = q
        .path
        .clone()
        .filter(|p| !p.is_empty())
        .or_else(runtime::active_db)?;
    let lib = std::path::Path::new(&db_file)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some((db_file, lib))
}

fn no_active_db() -> Response {
    http::send_json(StatusCode::NOT_FOUND, &json!({ "message": "No active database" }))
}

/// `resolveMediaVideoPath` for a handler: `(videoPath, libraryDir)` or the error
/// response to send.
fn resolve_video(q: &VideoQuery, id: &str) -> Result<(String, String), Response> {
    let (db_file, lib) = resolve_db(q).ok_or_else(no_active_db)?;
    let p = resolve_media_video_path(&db_file, id)?;
    Ok((p, lib))
}

/// `resolveMediaVideoPath(db, resolveFilePath, mediaId)`: load the media row,
/// resolve its stored `path` to a file on disk, and confirm the file exists.
/// On any miss, returns the matching error `Response` (404) ready to send.
fn resolve_media_video_path(db_path: &str, media_id: &str) -> Result<String, Response> {
    let conn = db::open_readonly(db_path).map_err(|e| http::send_server_error(e.to_string()))?;

    // `createMediaRepository(db).findById(Number(mediaId))`. A non-numeric or
    // non-integral id binds to no row (Node binds NaN; SQLite matches nothing).
    let row = match number_id(media_id) {
        Some(id) => media::find_by_id(&conn, id).map_err(|e| http::send_server_error(e.to_string()))?,
        None => None,
    };

    // `if (!video || !video.path)` → 404 'Video not found in database'. A falsy
    // path (absent / empty string) counts as "not found".
    let stored_path = row
        .as_ref()
        .and_then(|v| v.get("path"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty());
    let stored_path = match stored_path {
        Some(p) => p.to_string(),
        None => {
            return Err(http::send_json(
                StatusCode::NOT_FOUND,
                &json!({ "message": "Video not found in database" }),
            ))
        }
    };

    // `const videoPath = resolveFilePath(video.path); if (!videoPath ||
    // !fs.existsSync(videoPath)) → 404 "Video file doesn't exist"`.
    match file_resolver::resolve_file_path(&stored_path) {
        Some(p) if std::path::Path::new(&p).exists() => Ok(p),
        _ => Err(http::send_json(
            StatusCode::NOT_FOUND,
            &json!({ "message": "Video file doesn't exist" }),
        )),
    }
}

/// `streamVideoFile(req, res, filePath, contentType)` — HTTP byte-range serving
/// through `parseSourceRange`: 416 for an unsatisfiable range, no body for HEAD.
async fn stream_video_file(
    file_path: &str,
    content_type: &str,
    range_header: Option<&HeaderValue>,
    head: bool,
) -> Response {
    let file_size = match tokio::fs::metadata(file_path).await {
        Ok(m) => m.len(),
        // `fs.statSync` throwing lands in the route's catch → 500.
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let range_str = range_header.and_then(|v| v.to_str().ok());
    let Some((start, end, partial)) = nas_transport::parse_range(range_str, file_size) else {
        return Response::builder()
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(header::ACCEPT_RANGES, "bytes")
            .header(header::CACHE_CONTROL, "private, no-store")
            .header(header::CONTENT_RANGE, format!("bytes */{file_size}"))
            .body(Body::empty())
            .unwrap_or_else(|_| http::send_server_error("response build failed"));
    };
    // `range.end - range.start + 1` (0 for an empty file).
    let length = if file_size == 0 { 0 } else { end - start + 1 };
    let mut builder = Response::builder()
        .status(if partial { StatusCode::PARTIAL_CONTENT } else { StatusCode::OK })
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CACHE_CONTROL, "private, no-store")
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CONTENT_LENGTH, length);
    if partial {
        builder = builder.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{file_size}"));
    }
    if head || file_size == 0 {
        return builder
            .body(Body::empty())
            .unwrap_or_else(|_| http::send_server_error("response build failed"));
    }
    let mut file = match File::open(file_path).await {
        Ok(f) => f,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    if start > 0 && file.seek(SeekFrom::Start(start)).await.is_err() {
        return http::send_server_error("seek failed");
    }
    // A read error ends the body stream, so the player can retry.
    let body = Body::from_stream(ReaderStream::new(file.take(length)));
    builder
        .body(body)
        .unwrap_or_else(|_| http::send_server_error("response build failed"))
}

/// `GET /api/video/:id` — byte-range streaming of the resolved file, or of the
/// layout-remuxed copy; 503 when the format needs the live transcode stream.
pub async fn stream(
    AxPath(id): AxPath<String>,
    Query(q): Query<VideoQuery>,
    method: Method,
    headers: axum::http::HeaderMap,
) -> Response {
    // `String(req.query.source || 'auto').toLowerCase()`.
    let source = q
        .source
        .clone()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "auto".into())
        .to_lowercase();
    let (video_path, lib) = match resolve_video(&q, &id) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let mut stream_path = video_path.clone();
    let mut content_type = file_resolver::stream_content_type(&video_path);
    let vp = video_path.clone();
    let src = source.clone();
    let info =
        tokio::task::spawn_blocking(move || transcode::resolve_stream_path(&lib, &vp, &src)).await;
    let (file, ct, plan) = match info {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => return http::send_server_error(e),
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match file {
        Some(f) => {
            stream_path = f;
            if let Some(c) = ct {
                content_type = c;
            }
        }
        None if source != "direct" => {
            return http::send_json(
                StatusCode::SERVICE_UNAVAILABLE,
                &json!({
                    "message": "Use live transcode stream endpoint for this format",
                    "mode": "stream",
                    "streamUrl": format!("/api/video/{id}/transcode/stream"),
                    "transcodeStatus": plan.transcode_status,
                }),
            )
        }
        None => {}
    }
    stream_video_file(&stream_path, content_type, headers.get(header::RANGE), method == Method::HEAD).await
}

/// `GET /api/video/:id/playable` — the playback plan for the file.
pub async fn playable(AxPath(id): AxPath<String>, Query(q): Query<VideoQuery>) -> Response {
    let (video_path, lib) = match resolve_video(&q, &id) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let plan = match tokio::task::spawn_blocking(move || {
        transcode::get_playback_plan(Some(&lib), &video_path, &transcode::get_transcode_settings())
    })
    .await
    {
        Ok(Ok(p)) => p,
        Ok(Err(e)) => return http::send_server_error(e),
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let url = if plan.stream_playback == Some(true) {
        format!("/api/video/{id}/transcode/stream")
    } else {
        format!("/api/video/{id}?source=auto")
    };
    let mut m = Map::new();
    m.insert("mode".into(), json!(plan.mode));
    m.insert("url".into(), json!(url));
    m.insert("transcodeRequired".into(), json!(plan.transcode_required));
    m.insert("transcodeEnabled".into(), json!(plan.transcode_enabled.unwrap_or(true)));
    m.insert("transcodeStatus".into(), json!(plan.transcode_status));
    if let Some(sp) = plan.stream_playback {
        m.insert("streamPlayback".into(), json!(sp));
    }
    m.insert("remuxCopy".into(), json!(plan.remux_copy));
    m.insert("progress".into(), json!(plan.progress));
    m.insert("error".into(), json!(plan.error));
    m.insert("reason".into(), json!(plan.reason));
    if let Some(p) = &plan.playability {
        m.insert("playability".into(), p.to_json());
    }
    http::send_ok(&Value::Object(m))
}

/// `DELETE /api/transcode/streams` — stop every live session.
pub async fn stop_all_streams() -> Response {
    transcode::stop_all_live_streams();
    http::send_ok(&json!({ "stopped": true }))
}

/// `DELETE /api/video/:id/transcode/stream` — stop the file's live sessions.
pub async fn stop_stream(AxPath(id): AxPath<String>, Query(q): Query<VideoQuery>) -> Response {
    let (video_path, lib) = match resolve_video(&q, &id) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let stopped = transcode::stop_live_stream(&lib, &video_path);
    http::send_ok(&json!({ "stopped": stopped }))
}

/// `req.query.x === '1' || req.query.x === 'true'`.
fn flag(v: &Option<String>) -> bool {
    matches!(v.as_deref(), Some("1") | Some("true"))
}

/// `GET /api/video/:id/transcode/stream` — live fMP4 transcode.
pub async fn transcode_stream(
    AxPath(id): AxPath<String>,
    Query(q): Query<VideoQuery>,
) -> Response {
    let (video_path, lib) = match resolve_video(&q, &id) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    // `Math.max(0, Number(req.query.start) || 0)`.
    let start = q
        .start
        .as_ref()
        .map(|s| js_to_number(&Value::String(s.clone())))
        .filter(|n| !n.is_nan() && *n != 0.0)
        .unwrap_or(0.0)
        .max(0.0);
    // `parseMaxHeightOverride`; only a non-null override is passed on.
    let max_height = transcode::parse_max_height_override(q.max_height.as_deref()).flatten();
    let opts = transcode::StreamLiveOptions {
        start_time: start,
        max_height,
        copy_codecs: flag(&q.copy),
    };
    match transcode::stream_live(&lib, &video_path, opts).await {
        Ok(transcode::LiveOutcome::Status(code, body)) => {
            let status = StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
            match body {
                Some(b) => http::send_json(status, &b),
                None => Response::builder()
                    .status(status)
                    .body(Body::empty())
                    .unwrap_or_else(|_| http::send_server_error("response build failed")),
            }
        }
        Ok(transcode::LiveOutcome::Stream(out)) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "video/mp4")
            .header(header::CACHE_CONTROL, "no-store")
            .header(header::ACCEPT_RANGES, "none")
            .body(Body::from_stream(ReaderStream::new(out)))
            .unwrap_or_else(|_| http::send_server_error("response build failed")),
        Err(e) => http::send_server_error(e),
    }
}

/// `GET /api/video/:id/transcode/status` — deprecated; status + successor link.
pub async fn transcode_status(
    AxPath(id): AxPath<String>,
    Query(q): Query<VideoQuery>,
) -> Response {
    let mut resp = match resolve_video(&q, &id) {
        Err(resp) => resp,
        Ok((video_path, lib)) => {
            match tokio::task::spawn_blocking(move || transcode::get_transcode_status(Some(&lib), &video_path))
                .await
            {
                Ok(Ok(mut m)) => {
                    let sp = m
                        .get("streamPlayback")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    m.insert(
                        "streamUrl".into(),
                        if sp {
                            json!(format!("/api/video/{id}/transcode/stream"))
                        } else {
                            Value::Null
                        },
                    );
                    http::send_ok(&Value::Object(m))
                }
                Ok(Err(e)) => http::send_server_error(e),
                Err(e) => http::send_server_error(e.to_string()),
            }
        }
    };
    let headers = resp.headers_mut();
    headers.insert("Deprecation", HeaderValue::from_static("true"));
    if let Ok(link) = HeaderValue::from_str(&format!(
        "</api/video/{id}/playable>; rel=\"successor-version\""
    )) {
        headers.insert(header::LINK, link);
    }
    resp
}

/// `GET /api/transcode/cache` — cache stats for the active library.
pub async fn cache_stats(Query(q): Query<VideoQuery>) -> Response {
    let lib = resolve_db(&q).map(|(_, l)| l);
    http::send_ok(&transcode::get_cache_stats(lib.as_deref()))
}

/// `DELETE /api/transcode/cache` — remove every cached file.
pub async fn clear_cache(Query(q): Query<VideoQuery>) -> Response {
    let lib = resolve_db(&q).map(|(_, l)| l);
    http::send_ok(&transcode::clear_cache(lib.as_deref()))
}
