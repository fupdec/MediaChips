//! Playlist controller — a faithful port of
//! `api/controllers/Playlist.controller.ts` and its routes:
//!
//!   POST   /api/Playlist                 create       -> row (201)
//!   GET    /api/Playlist                 findAll      -> row[] (non-deleted, name ASC)
//!   GET    /api/Playlist/summary          findSummary  -> card[] {id,name,count,previewIds}
//!   PUT    /api/Playlist/:id              update       -> "OK"
//!   DELETE /api/Playlist/:id              deleteOne    -> {deletedIds,softDeleted}
//!   GET    /api/Playlist/trash            listTrash    -> {items,count,retentionDays}
//!   POST   /api/Playlist/trash/restore    restoreTrash -> {restoredIds}
//!   POST   /api/Playlist/trash/purge      purgeTrash   -> {deletedIds}
//!   POST   /api/Playlist/trash/purgeExpired purgeExpiredTrash -> {deletedIds}
//!
//! Create/update validation reproduces `PlaylistWriteRequestSchema`; the trash
//! id-list bodies reproduce `MediaTrashIdsRequestSchema`. All write endpoints
//! (create/update/delete/restore/purge/purgeExpired) keep the `confirm=1` gate;
//! the two reads (findAll, summary, listTrash) do not.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::controllers::join_common::Issues;
use crate::controllers::trash_common::{usable_ids, validate_trash_ids};
use crate::db;
use crate::http;
use crate::repositories::{entity_trash, playlists};
use crate::validation::{js_boolean, js_string_to_number, parse_int_id, type_name};

#[derive(Deserialize)]
pub struct WriteQuery {
    pub path: String,
    pub confirm: Option<String>,
}

#[derive(Deserialize)]
pub struct PathQuery {
    pub path: String,
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

// --- validation (PlaylistWriteRequestSchema) ------------------------------

const KNOWN: &[&str] = &["name", "favorite"];

/// Validate the write body, returning the parsed body (schema fields + passthrough).
fn validate_write(body: Value) -> Result<Map<String, Value>, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let mut out: Map<String, Value> = Map::new();

    // name: z.string().nullable().optional()
    if let Some(v) = obj.get("name") {
        match v {
            Value::String(_) | Value::Null => {
                out.insert("name".into(), v.clone());
            }
            other => issues.push((
                "name".into(),
                format!("Expected string, received {}", type_name(other)),
            )),
        }
    }
    // favorite: z.boolean().optional()
    if let Some(v) = obj.get("favorite") {
        match v {
            Value::Bool(_) => {
                out.insert("favorite".into(), v.clone());
            }
            other => issues.push((
                "favorite".into(),
                format!("Expected boolean, received {}", type_name(other)),
            )),
        }
    }
    // .passthrough(): copy any other keys unchanged.
    for (k, v) in &obj {
        if !KNOWN.contains(&k.as_str()) {
            out.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(out)
}

// --- handlers -------------------------------------------------------------

/// POST /api/Playlist (PlaylistWriteRequestSchema)
pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a playlist");
    }
    let data = match validate_write(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match playlists::create(&conn, &data) {
        Ok(row) => http::send_created(&row),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/Playlist
pub async fn find_all(Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match playlists::find_all(&conn) {
        Ok(data) => http::send_ok(&data),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// PUT /api/Playlist/:id (PlaylistWriteRequestSchema)
pub async fn update(AxPath(id): AxPath<String>, Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update a playlist");
    }
    let data = match validate_write(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    if let Some(n) = parse_int_id(&id) {
        if let Err(e) = playlists::update_by_id(&conn, n, &data) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_status_ok()
}

#[derive(Deserialize)]
pub struct DeleteQuery {
    pub path: String,
    pub confirm: Option<String>,
    pub permanent: Option<String>,
}

#[derive(Deserialize)]
pub struct TrashListQuery {
    pub path: String,
    pub limit: Option<String>,
}

/// `Number(limitRaw); Number.isFinite(limit) ? limit : 200` (the 0/NaN -> 200
/// fold then happens inside `clampLimit`).
fn resolve_limit(raw: Option<&str>) -> f64 {
    match raw {
        Some(s) => match js_string_to_number(s) {
            Some(n) if n.is_finite() => n,
            _ => 200.0,
        },
        None => 200.0,
    }
}

/// GET /api/Playlist/summary
pub async fn find_summary(Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match playlists::summary(&conn) {
        Ok(data) => http::send_ok(&data),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// DELETE /api/Playlist/:id — soft-delete by default; hard cascade when
/// `permanent=1` (query) or a truthy `permanent` body field.
pub async fn delete_one(
    AxPath(id): AxPath<String>,
    Query(q): Query<DeleteQuery>,
    body: Bytes,
) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete a playlist");
    }
    let body_val = parse_body(&body);
    let permanent = q.permanent.as_deref() == Some("1")
        || js_boolean(body_val.get("permanent").unwrap_or(&Value::Null));

    // id = parseInt(params.id, 10); the response echoes it (NaN -> null).
    let id_opt = parse_int_id(&id);
    let id_json = id_opt.map(Value::from).unwrap_or(Value::Null);
    let valid = id_opt.filter(|n| *n > 0);

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let result = if !permanent {
        entity_trash::soft_delete_playlist(&conn, valid).map(|_| ())
    } else {
        entity_trash::hard_delete_playlist_cascade(&conn, valid)
    };
    if let Err(e) = result {
        return http::send_server_error(e.to_string());
    }
    http::send_ok(&json!({ "deletedIds": [id_json], "softDeleted": !permanent }))
}

/// GET /api/Playlist/trash
pub async fn list_trash(Query(q): Query<TrashListQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let limit = resolve_limit(q.limit.as_deref());
    let items = match entity_trash::list_trash_playlists(&conn, limit) {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let count = match entity_trash::count_trash_playlists(&conn) {
        Ok(n) => n,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    http::send_ok(&json!({
        "items": items,
        "count": count,
        "retentionDays": entity_trash::ENTITY_TRASH_RETENTION_DAYS,
    }))
}

/// POST /api/Playlist/trash/restore (MediaTrashIdsRequestSchema)
pub async fn restore_trash(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("restore playlists from trash");
    }
    let ids = match validate_trash_ids(parse_body(&body)) {
        Ok(v) => usable_ids(&v),
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match entity_trash::restore_trash_playlists(&conn, &ids) {
        Ok(restored) => http::send_ok(&json!({ "restoredIds": restored })),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/Playlist/trash/purge (MediaTrashIdsRequestSchema)
pub async fn purge_trash(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("purge playlists from trash");
    }
    let ids = match validate_trash_ids(parse_body(&body)) {
        Ok(v) => usable_ids(&v),
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match purge_playlist_ids(&conn, &ids) {
        Ok(deleted) => http::send_ok(&json!({ "deletedIds": deleted })),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/Playlist/trash/purgeExpired
pub async fn purge_expired_trash(Query(q): Query<WriteQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("purge expired playlists from trash");
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let ids = match entity_trash::list_expired_playlist_ids(&conn) {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match purge_playlist_ids(&conn, &ids) {
        Ok(deleted) => http::send_ok(&json!({ "deletedIds": deleted })),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// Shared purge body: resolve the in-trash targets for `ids`, hard-delete each,
/// and return the deleted ids in target order.
fn purge_playlist_ids(conn: &rusqlite::Connection, ids: &[i64]) -> rusqlite::Result<Vec<i64>> {
    let targets = entity_trash::get_trashed_playlists_for_purge(conn, ids)?;
    for &id in &targets {
        entity_trash::hard_delete_playlist_cascade(conn, Some(id))?;
    }
    Ok(targets)
}
