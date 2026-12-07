//! Port of `api/services/remotePlaybackSpeed.ts`: counts the bytes the playback
//! proxy sends for a `?playbackTransfer=<uuid>` stream (native video Range
//! requests included) so the player can show the remote download speed.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{Path, Request};
use axum::http::{header, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use futures_util::StreamExt;
use serde_json::json;

const MAX_TRANSFERS: usize = 1000;
const IDLE: Duration = Duration::from_secs(60);

struct Transfer {
    bytes: u64,
    updated: Instant,
}

fn transfers() -> &'static Mutex<HashMap<String, Transfer>> {
    static T: OnceLock<Mutex<HashMap<String, Transfer>>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(HashMap::new()))
}

fn prune(map: &mut HashMap<String, Transfer>) {
    let now = Instant::now();
    map.retain(|_, t| now.duration_since(t.updated) <= IDLE);
}

/// `GET /api/remote-playback-speed/:id`.
pub async fn get_speed(Path(id): Path<String>) -> Response {
    let bytes = {
        let mut map = transfers().lock().unwrap_or_else(|e| e.into_inner());
        prune(&mut map);
        map.get(&id).map(|t| t.bytes).unwrap_or(0)
    };
    ([(header::CACHE_CONTROL, "no-store")], Json(json!({ "bytes": bytes }))).into_response()
}

fn is_transfer_id(id: &str) -> bool {
    id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

fn playback_transfer(req: &Request) -> Option<String> {
    let query = req.uri().query()?;
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(k, _)| k == "playbackTransfer")
        .map(|(_, v)| v.into_owned())
}

/// A sent chunk (a stalled response may outlive the idle entry and then resume).
fn count(id: &str, len: usize) {
    let mut map = transfers().lock().unwrap_or_else(|e| e.into_inner());
    if !map.contains_key(id) {
        if map.len() >= MAX_TRANSFERS {
            return;
        }
        map.insert(id.to_string(), Transfer { bytes: 0, updated: Instant::now() });
    }
    if let Some(t) = map.get_mut(id) {
        t.bytes += len as u64;
        t.updated = Instant::now();
    }
}

/// Starts tracking `id`; false when the table is full.
fn register(id: &str) -> bool {
    let mut map = transfers().lock().unwrap_or_else(|e| e.into_inner());
    prune(&mut map);
    if !map.contains_key(id) && map.len() >= MAX_TRANSFERS {
        return false;
    }
    map.entry(id.to_string()).or_insert(Transfer { bytes: 0, updated: Instant::now() });
    true
}

/// The `app.use('/api', ...)` half: wraps the body of `GET /api/**/stream`.
pub async fn track(req: Request, next: Next) -> Response {
    let id = match playback_transfer(&req) {
        Some(id)
            if req.method() == Method::GET
                && req.uri().path().starts_with("/api/")
                && req.uri().path().ends_with("/stream")
                && is_transfer_id(&id) =>
        {
            id
        }
        _ => return next.run(req).await,
    };
    if !register(&id) {
        return next.run(req).await;
    }
    let response = next.run(req).await;
    if response.status().as_u16() >= 400 {
        return response;
    }
    let (parts, body) = response.into_parts();
    let stream = body.into_data_stream().map(move |chunk| {
        if let Ok(bytes) = &chunk {
            count(&id, bytes.len());
        }
        chunk
    });
    Response::from_parts(parts, Body::from_stream(stream))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfer_id_shape() {
        assert!(is_transfer_id("0b9e5c1a-3f2d-4c6b-9a8e-123456789abc"));
        assert!(!is_transfer_id("0b9e5c1a-3f2d-4c6b-9a8e-123456789ab"));
        assert!(!is_transfer_id("zb9e5c1a-3f2d-4c6b-9a8e-123456789abc"));
    }

    #[test]
    fn counts_and_prunes() {
        let id = "aaaaaaaa-0000-0000-0000-000000000001";
        count(id, 10);
        count(id, 5);
        assert_eq!(transfers().lock().unwrap().get(id).map(|t| t.bytes), Some(15));
    }
}
