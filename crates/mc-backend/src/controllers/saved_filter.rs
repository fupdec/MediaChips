//! SavedFilter controller — a faithful port of the pure-SQL subset of
//! `api/controllers/SavedFilter.controller.ts` and its routes:
//!
//!   POST   /api/SavedFilter               create       -> [row, created] (201)
//!   GET    /api/SavedFilter/:id            findOne      -> row | null
//!   POST   /api/SavedFilter/findAll        findAll      -> row[]
//!   PUT    /api/SavedFilter/:id            update       -> "OK"
//!   DELETE /api/SavedFilter/:id            deleteOne    -> {deletedIds,softDeleted}
//!   GET    /api/SavedFilter/trash          listTrash    -> {items,count,retentionDays}
//!   POST   /api/SavedFilter/trash/restore  restoreTrash -> {restoredIds}
//!   POST   /api/SavedFilter/trash/purge    purgeTrash   -> {deletedIds}
//!   POST   /api/SavedFilter/trash/purgeExpired purgeExpiredTrash -> {deletedIds}
//!
//!   POST   /api/SavedFilter/findAllHydrated      findAllHydrated      -> row[]
//!   POST   /api/SavedFilter/findOrCreateHydrated  findOrCreateHydrated -> [savedFilter, created] (201)
//!   GET    /api/SavedFilter/dynamicPlaylists/basic dynamicPlaylistsBasic   -> [{id,name}]
//!   GET    /api/SavedFilter/dynamicPlaylists       dynamicPlaylistsSummary -> [{id,name,count,previewIds}]
//!   GET    /api/SavedFilter/:id/summary            getPlaylistSummary   -> {count, previewIds}
//!   GET    /api/SavedFilter/:id/media              getPlaylistMedia     -> {items, count}
//!
//! The hydrated / dynamic-playlist / per-filter summary & media endpoints run on
//! top of `services::saved_filter_media`. The Node cache
//! invalidation is in-memory only and has no DB or response effect, so it is
//! omitted. Create/update validation reproduces `SavedFilterWriteRequestSchema`;
//! the trash id-list bodies reproduce `MediaTrashIdsRequestSchema`. All write
//! endpoints keep the `confirm=1` gate; the reads do not.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::controllers::join_common::Issues;
use crate::controllers::trash_common::{usable_ids, validate_trash_ids};
use crate::db;
use crate::http;
use crate::repositories::{entity_trash, saved_filters};
use crate::services::media_items_loader::number_or;
use crate::services::saved_filter_media;
use crate::validation::{
    coerce_number, js_boolean, js_string_to_number, number_id, parse_int_id, type_name,
};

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

// --- validation (SavedFilterWriteRequestSchema) ---------------------------

/// Keys covered by the explicit schema shape; everything else passes through.
const KNOWN: &[&str] = &["name", "mediaTypeId", "metaId", "tagId", "tabId"];

/// z.string().nullable().optional(): absent -> dropped; null/string -> kept;
/// anything else -> "Expected string, received X".
fn v_name(obj: &Map<String, Value>, out: &mut Map<String, Value>, issues: &mut Issues) {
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
}

/// optionalNullableCoercedNumberSchema: absent or present-null -> dropped; a
/// present value is coerced (NaN rejected).
fn v_opt_null_num(obj: &Map<String, Value>, key: &str, out: &mut Map<String, Value>, issues: &mut Issues) {
    match obj.get(key) {
        None => {}
        Some(Value::Null) => {}
        Some(v) => match coerce_number(v) {
            Some(n) => {
                out.insert(key.into(), Value::Number(n));
            }
            None => issues.push((key.into(), "Expected number, received nan".into())),
        },
    }
}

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
    // Schema shape order (drives issue order).
    v_name(&obj, &mut out, &mut issues);
    v_opt_null_num(&obj, "mediaTypeId", &mut out, &mut issues);
    v_opt_null_num(&obj, "metaId", &mut out, &mut issues);
    v_opt_null_num(&obj, "tagId", &mut out, &mut issues);
    v_opt_null_num(&obj, "tabId", &mut out, &mut issues);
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

/// JS `value ?? null` reading from a parsed body: absent/null -> Null, else value.
fn coalesce(body: &Map<String, Value>, key: &str) -> Value {
    match body.get(key) {
        Some(v) if !v.is_null() => v.clone(),
        _ => Value::Null,
    }
}

// --- handlers -------------------------------------------------------------

/// POST /api/SavedFilter (SavedFilterWriteRequestSchema)
pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a saved filter");
    }
    let parsed = match validate_write(parse_body(&body)) {
        Ok(p) => p,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    // payload = { ...12 fields: body.X ?? null }.
    let keys = [
        "name", "mediaTypeId", "metaId", "tagId", "tabId", "sortBy", "sortDir", "size", "view",
        "groupBy", "filtersJoin", "icon",
    ];
    let mut payload: Map<String, Value> = Map::new();
    for k in keys {
        payload.insert(k.into(), coalesce(&parsed, k));
    }

    // `payload.name` truthy -> create; else findOrCreate.
    let name_truthy = matches!(payload.get("name"), Some(Value::String(s)) if !s.is_empty());

    let (row, created) = if name_truthy {
        match saved_filters::create(&conn, &payload) {
            Ok(r) => (r, true),
            Err(e) => return http::send_server_error(e.to_string()),
        }
    } else {
        match saved_filters::find_or_create(&conn, &payload) {
            Ok(pair) => pair,
            Err(e) => return http::send_server_error(e.to_string()),
        }
    };

    http::send_created(&json!([row, created]))
}

/// GET /api/SavedFilter/:id
pub async fn find_one(AxPath(id): AxPath<String>, Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let data = match number_id(&id) {
        Some(n) => match saved_filters::find_by_id(&conn, n) {
            Ok(v) => v.unwrap_or(Value::Null),
            Err(e) => return http::send_server_error(e.to_string()),
        },
        None => Value::Null,
    };
    http::send_ok(&data)
}

/// POST /api/SavedFilter/findAll (SavedFilterWriteRequestSchema)
pub async fn find_all(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let filters = match validate_write(parse_body(&body)) {
        Ok(f) => f,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match saved_filters::find_all_named(&conn, &filters) {
        Ok(data) => http::send_ok(&data),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// PUT /api/SavedFilter/:id (SavedFilterWriteRequestSchema)
pub async fn update(AxPath(id): AxPath<String>, Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update a saved filter");
    }
    let data = match validate_write(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    if let Some(n) = number_id(&id) {
        if let Err(e) = saved_filters::update_by_id(&conn, n, &data) {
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

/// `Number(limitRaw); Number.isFinite(limit) ? limit : 200` (clampLimit folds
/// the remaining 0/NaN -> 200).
fn resolve_limit(raw: Option<&str>) -> f64 {
    match raw {
        Some(s) => match js_string_to_number(s) {
            Some(n) if n.is_finite() => n,
            _ => 200.0,
        },
        None => 200.0,
    }
}

/// DELETE /api/SavedFilter/:id — soft-delete by default; hard cascade when
/// `permanent=1` (query) or a truthy `permanent` body field. The id is parsed
/// with JS `Number()` (not `parseInt`), matching the Node controller.
pub async fn delete_one(
    AxPath(id): AxPath<String>,
    Query(q): Query<DeleteQuery>,
    body: Bytes,
) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete a saved filter");
    }
    let body_val = parse_body(&body);
    let permanent = q.permanent.as_deref() == Some("1")
        || js_boolean(body_val.get("permanent").unwrap_or(&Value::Null));

    // id = Number(params.id); the response echoes it (NaN / Infinity -> null).
    let parsed = js_string_to_number(&id);
    let id_json = match parsed {
        Some(n) if n.is_finite() && n.fract() == 0.0 => Value::from(n as i64),
        Some(n) if n.is_finite() => {
            serde_json::Number::from_f64(n).map(Value::Number).unwrap_or(Value::Null)
        }
        _ => Value::Null,
    };
    let valid = parsed.filter(|n| n.is_finite() && *n > 0.0 && n.fract() == 0.0).map(|n| n as i64);

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let result = if !permanent {
        entity_trash::soft_delete_saved_filter(&conn, valid).map(|_| ())
    } else {
        entity_trash::hard_delete_saved_filter_cascade(&conn, valid)
    };
    if let Err(e) = result {
        return http::send_server_error(e.to_string());
    }
    http::send_ok(&json!({ "deletedIds": [id_json], "softDeleted": !permanent }))
}

/// GET /api/SavedFilter/trash
pub async fn list_trash(Query(q): Query<TrashListQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let limit = resolve_limit(q.limit.as_deref());
    let items = match entity_trash::list_trash_saved_filters(&conn, limit) {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let count = match entity_trash::count_trash_saved_filters(&conn) {
        Ok(n) => n,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    http::send_ok(&json!({
        "items": items,
        "count": count,
        "retentionDays": entity_trash::ENTITY_TRASH_RETENTION_DAYS,
    }))
}

/// POST /api/SavedFilter/trash/restore (MediaTrashIdsRequestSchema)
pub async fn restore_trash(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("restore saved filters from trash");
    }
    let ids = match validate_trash_ids(parse_body(&body)) {
        Ok(v) => usable_ids(&v),
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match entity_trash::restore_trash_saved_filters(&conn, &ids) {
        Ok(restored) => http::send_ok(&json!({ "restoredIds": restored })),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/SavedFilter/trash/purge (MediaTrashIdsRequestSchema)
pub async fn purge_trash(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("purge saved filters from trash");
    }
    let ids = match validate_trash_ids(parse_body(&body)) {
        Ok(v) => usable_ids(&v),
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match purge_saved_filter_ids(&conn, &ids) {
        Ok(deleted) => http::send_ok(&json!({ "deletedIds": deleted })),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/SavedFilter/trash/purgeExpired
pub async fn purge_expired_trash(Query(q): Query<WriteQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("purge expired saved filters from trash");
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let ids = match entity_trash::list_expired_saved_filter_ids(&conn) {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match purge_saved_filter_ids(&conn, &ids) {
        Ok(deleted) => http::send_ok(&json!({ "deletedIds": deleted })),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// Shared purge body: resolve the in-trash targets for `ids`, hard-delete each
/// (cascading to filter rows / tag links), and return the deleted ids in target
/// order.
fn purge_saved_filter_ids(conn: &rusqlite::Connection, ids: &[i64]) -> rusqlite::Result<Vec<i64>> {
    let targets = entity_trash::get_trashed_saved_filters_for_purge(conn, ids)?;
    for &id in &targets {
        entity_trash::hard_delete_saved_filter_cascade(conn, Some(id))?;
    }
    Ok(targets)
}

// --- hydrated / dynamic-playlist / media handlers -------------------------

#[derive(Deserialize)]
pub struct PlaylistMediaQuery {
    pub path: String,
    pub mode: Option<String>,
    pub playback: Option<String>,
}

/// POST /api/SavedFilter/findAllHydrated (SavedFilterWriteRequestSchema) — read.
pub async fn find_all_hydrated(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let filters = match validate_write(parse_body(&body)) {
        Ok(f) => f,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match saved_filter_media::get_saved_filters_hydrated(&conn, &filters) {
        Ok(data) => http::send_ok(&data),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/SavedFilter/findOrCreateHydrated (SavedFilterWriteRequestSchema) — write.
pub async fn find_or_create_hydrated(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a saved filter");
    }
    let parsed = match validate_write(parse_body(&body)) {
        Ok(p) => p,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    // payload = { name, mediaTypeId, metaId, tagId, tabId: body.X ?? null }.
    let keys = ["name", "mediaTypeId", "metaId", "tagId", "tabId"];
    let mut payload: Map<String, Value> = Map::new();
    for k in keys {
        payload.insert(k.into(), coalesce(&parsed, k));
    }

    let result = match saved_filter_media::find_or_create_saved_filter_hydrated(&conn, &payload) {
        Ok(r) => r,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let saved_filter = result.get("savedFilter").cloned().unwrap_or(Value::Null);
    let created = result.get("created").cloned().unwrap_or(Value::Bool(false));
    http::send_created(&json!([saved_filter, created]))
}

/// GET /api/SavedFilter/dynamicPlaylists/basic
pub async fn dynamic_playlists_basic(Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match saved_filter_media::get_dynamic_playlists_basic(&conn) {
        Ok(data) => http::send_ok(&data),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/SavedFilter/dynamicPlaylists
pub async fn dynamic_playlists_summary(Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match saved_filter_media::get_dynamic_playlists_summary(&conn) {
        Ok(data) => http::send_ok(&data),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/SavedFilter/:id/summary
pub async fn get_playlist_summary(AxPath(id): AxPath<String>, Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let saved_filter_id = parse_int_id(&id);
    let data = match saved_filter_media::get_saved_filter_playlist_summary(&conn, saved_filter_id) {
        Ok(d) => d,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    http::send_ok(&json!({
        "count": number_or(data.get("count"), 0),
        "previewIds": data.get("previewIds").cloned().unwrap_or(Value::Array(Vec::new())),
    }))
}

/// GET /api/SavedFilter/:id/media
pub async fn get_playlist_media(
    AxPath(id): AxPath<String>,
    Query(q): Query<PlaylistMediaQuery>,
) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let saved_filter_id = parse_int_id(&id);
    let for_playback = q.mode.as_deref() == Some("play") || q.playback.as_deref() == Some("1");
    let result = if for_playback {
        saved_filter_media::get_filtered_media_for_playback(&conn, saved_filter_id)
    } else {
        saved_filter_media::get_filtered_media_for_saved_filter(&conn, saved_filter_id)
    };
    let data = match result {
        Ok(d) => d,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    http::send_ok(&json!({
        "items": data.get("items").cloned().unwrap_or(Value::Array(Vec::new())),
        "count": data.get("count").cloned().unwrap_or(Value::from(0)),
    }))
}
