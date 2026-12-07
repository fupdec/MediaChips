//! MediaInPlaylists controller — a faithful port of
//! `api/controllers/MediaInPlaylists.controller.ts` and its routes:
//!
//!   POST   /api/MediaInPlaylists        create -> [row, created]
//!   POST   /api/MediaInPlaylists/update update (array)  -> "OK"
//!   GET    /api/MediaInPlaylists/:id    findAll (by playlist) -> rows + media
//!   DELETE /api/MediaInPlaylists        deleteOne -> "OK"
//!
//! Validation reproduces MediaInPlaylistCreate / Update (array) / Delete.
//! Handlers take `?path=`; mutating ones keep the `confirm=1` safety gate.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::controllers::join_common::{num_to_i64, required_coerced, Issues};
use crate::db;
use crate::http;
use crate::repositories::media_in_playlists as repo;
use crate::validation::{coerce_number, number_id, type_name};

#[derive(Deserialize)]
pub struct PathQuery {
    pub path: String,
}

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

/// Coerce an `optionalNullableCoercedNumber` field in place; null is dropped.
fn take_nullable_order(obj: &mut Map<String, Value>, issues: &mut Issues) -> Option<Value> {
    match obj.remove("order") {
        None => None,
        Some(v) if v.is_null() => None,
        Some(v) => match coerce_number(&v) {
            Some(n) => Some(Value::Number(n)),
            None => {
                issues.push(("order".into(), "Expected number, received nan".into()));
                None
            }
        },
    }
}

/// GET /api/MediaInPlaylists/:id
pub async fn find_all(AxPath(id): AxPath<String>, Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let rows = match number_id(&id) {
        Some(n) => match repo::find_by_playlist_id(&conn, n) {
            Ok(v) => v,
            Err(e) => return http::send_server_error(e.to_string()),
        },
        None => Value::Array(Vec::new()),
    };
    http::send_ok(&rows)
}

/// POST /api/MediaInPlaylists (MediaInPlaylistCreateRequestSchema)
pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("add media to a playlist");
    }
    let mut obj = match parse_body(&body) {
        Value::Object(m) => m,
        other => {
            return http::send_validation_error(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let media_id = required_coerced(&mut obj, "mediaId", &mut issues);
    let playlist_id = required_coerced(&mut obj, "playlistId", &mut issues);
    let order = take_nullable_order(&mut obj, &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::find_or_create(
            &conn,
            num_to_i64(&media_id.unwrap()),
            num_to_i64(&playlist_id.unwrap()),
            order.as_ref(),
        ) {
            Ok((row, created)) => http::send_created(&json!([row, created])),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/MediaInPlaylists/update (MediaInPlaylistsUpdateRequestSchema: array)
pub async fn update(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update playlist media");
    }
    let arr = match parse_body(&body) {
        Value::Array(a) => a,
        other => {
            return http::send_validation_error(vec![(
                "(root)".into(),
                format!("Expected array, received {}", type_name(&other)),
            )])
        }
    };
    // Validate every element (path prefix "<i>.").
    let mut issues: Issues = Vec::new();
    let mut items: Vec<(i64, i64, Map<String, Value>)> = Vec::new();
    for (i, el) in arr.into_iter().enumerate() {
        let mut obj = match el {
            Value::Object(m) => m,
            other => {
                issues.push((
                    format!("{i}"),
                    format!("Expected object, received {}", type_name(&other)),
                ));
                continue;
            }
        };
        let media_id = required_coerced_at(&mut obj, "mediaId", i, &mut issues);
        let playlist_id = required_coerced_at(&mut obj, "playlistId", i, &mut issues);
        let order = take_nullable_order_at(&mut obj, i, &mut issues);
        if let (Some(m), Some(p)) = (media_id.as_ref(), playlist_id.as_ref()) {
            // Rebuild the validated item (coerced ids + order + passthrough).
            let mut data: Map<String, Value> = Map::new();
            data.insert("mediaId".into(), Value::Number(m.clone()));
            data.insert("playlistId".into(), Value::Number(p.clone()));
            if let Some(o) = order {
                data.insert("order".into(), o);
            }
            for (k, v) in obj.into_iter() {
                data.entry(k).or_insert(v);
            }
            items.push((num_to_i64(m), num_to_i64(p), data));
        }
    }
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    match db::open_rw(&q.path) {
        Ok(conn) => {
            for (media_id, playlist_id, data) in &items {
                if let Err(e) = repo::update_by_keys(&conn, *media_id, *playlist_id, data) {
                    return http::send_server_error(e.to_string());
                }
            }
            http::send_status_ok()
        }
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// DELETE /api/MediaInPlaylists (MediaInPlaylistsDeleteRequestSchema)
pub async fn delete_one(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("remove media from a playlist");
    }
    let mut obj = match parse_body(&body) {
        Value::Object(m) => m,
        other => {
            return http::send_validation_error(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let media_id = required_coerced(&mut obj, "mediaId", &mut issues);
    let playlist_id = required_coerced(&mut obj, "playlistId", &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    match db::open_rw(&q.path) {
        Ok(conn) => {
            match repo::delete_by_keys(&conn, num_to_i64(&media_id.unwrap()), num_to_i64(&playlist_id.unwrap())) {
                Ok(()) => http::send_status_ok(),
                Err(e) => http::send_server_error(e.to_string()),
            }
        }
        Err(e) => http::send_server_error(e.to_string()),
    }
}

// --- element-indexed validation helpers (array update) --------------------

fn required_coerced_at(
    obj: &mut Map<String, Value>,
    key: &str,
    i: usize,
    issues: &mut Issues,
) -> Option<serde_json::Number> {
    match obj.remove(key) {
        None => {
            issues.push((format!("{i}.{key}"), "Expected number, received nan".into()));
            None
        }
        Some(v) => match coerce_number(&v) {
            Some(n) => Some(n),
            None => {
                issues.push((format!("{i}.{key}"), "Expected number, received nan".into()));
                None
            }
        },
    }
}

fn take_nullable_order_at(
    obj: &mut Map<String, Value>,
    i: usize,
    issues: &mut Issues,
) -> Option<Value> {
    match obj.remove("order") {
        None => None,
        Some(v) if v.is_null() => None,
        Some(v) => match coerce_number(&v) {
            Some(n) => Some(Value::Number(n)),
            None => {
                issues.push((format!("{i}.order"), "Expected number, received nan".into()));
                None
            }
        },
    }
}
