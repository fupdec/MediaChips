//! Media controller — the self-contained read subset of
//! `api/controllers/Media.controller.ts` and its routes, plus the two pure-SQL
//! write endpoints:
//!
//!   GET  /api/Media/get-stats     getStats     -> { total, filesize }
//!   GET  /api/Media/:id           getOneById   -> full media row | null
//!   PUT  /api/Media/:id           update       -> [1]
//!   POST /api/Media/updatePath    updatePath   -> [1]
//!   GET  /api/Media/trash         listTrash    -> { items, count, retentionDays }
//!   POST /api/Media/trash/restore restoreTrash -> { restoredIds }
//!   POST /api/Media/deleteOne     deleteOne    -> { deletedIds, softDeleted, zipFileDeleted }
//!
//!   GET  /api/Media/numberOfMediaWithTag numberOfMediaWithTag -> { count }
//!   POST /api/Media/basics        getBasicsByIds -> { items }
//!
//! `getBasicsByIds` is pure SQL (`loadMediaBasicsByIds` is one self-contained
//! `queryAll`, not the items-loader engine), so it is ported here. The remaining
//! service-coupled endpoints (ids, thumbs, similar*, merge, duplicateGroups, and
//! trash purge / purgeExpired) are not ported — they depend on media services.
//! `deleteOne` IS ported (above): its asset cleanup is self-contained
//! (`local_asset_cleanup` + `media_trash`), and the response body does not depend
//! on any media service. The remaining trash purge / hard-delete paths delete
//! real files and generated assets (FS side effects), unlike the pure-DB
//! listTrash / restoreTrash ported here. `update`/`updatePath` drop the Node cache
//! invalidation (sidecar has no in-process cache) and add the `confirm=1` write
//! gate. Validation for `update` reproduces `EntityUpdateRequestSchema` (the
//! same schema Tag's update uses); `updatePath` reproduces
//! `MediaPathUpdateRequestSchema`.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::response::Response;
use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::controllers::join_common::Issues;
use crate::controllers::trash_common::{usable_ids, validate_trash_ids};
use crate::db;
use crate::http;
use crate::repositories::media as repo;
use crate::repositories::media_types;
use crate::repositories::tag_merge::MergeErr;
use crate::services::{
    check_files_exist, clip_embeddings, clip_runtime, local_asset_cleanup, media_clip_similarity,
    media_merge, media_trash, semantic_search, suggest_tags_from_similar,
};
use crate::validation::{
    coerce_boolean, coerce_number, js_id_string, js_string_to_number, number_id,
    order_like_js_object, type_name,
};

#[derive(Deserialize)]
pub struct PathQuery {
    pub path: String,
}

/// GET /api/Media/get-stats
pub async fn get_stats(Query(q): Query<PathQuery>) -> Response {
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::get_stats(&conn) {
            Ok(stats) => http::send_ok(&stats),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/Media/:id
pub async fn get_one_by_id(AxPath(id): AxPath<String>, Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `findById(Number(req.params.id)) ?? null`. A NaN / non-integer id binds a
    // value no row matches, so the response is `null` (HTTP 200, empty body).
    let found = match number_id(&id) {
        Some(n) => match repo::find_by_id(&conn, n) {
            Ok(v) => v,
            Err(e) => return http::send_server_error(e.to_string()),
        },
        None => None,
    };
    // `{...data, hasCopies: Boolean(...)}` appends the flag after the row's own keys.
    let found = match found {
        Some(Value::Object(mut row)) => {
            let id = row.get("id").and_then(Value::as_i64).unwrap_or(0);
            let has = conn
                .query_row(
                    "SELECT EXISTS (SELECT 1 FROM verifiedMediaCopies WHERE mediaId = ?) AS value",
                    [id],
                    |r| r.get::<_, i64>(0),
                )
                .map(|v| v != 0);
            match has {
                Ok(v) => {
                    row.insert("hasCopies".into(), Value::Bool(v));
                    Value::Object(row)
                }
                Err(e) => return http::send_server_error(e.to_string()),
            }
        }
        other => other.unwrap_or(Value::Null),
    };
    http::send_ok(&found)
}

#[derive(Deserialize)]
pub struct TagCountQuery {
    pub path: String,
    #[serde(rename = "tagId")]
    pub tag_id: Option<String>,
}

/// GET /api/Media/numberOfMediaWithTag
///
/// `validateQuery(MediaTagCountQuerySchema)` = `z.object({ tagId: z.coerce
/// .number() })`. The query value is a string; `z.coerce.number()` applies
/// `Number(value)` and rejects NaN. An absent `tagId` (undefined → NaN) or a
/// non-numeric one fails with the same 400 the middleware emits; an empty string
/// coerces to 0 (JS `Number('')`), which is valid.
pub async fn number_of_media_with_tag(Query(q): Query<TagCountQuery>) -> Response {
    let tag = match q
        .tag_id
        .as_deref()
        .and_then(|s| coerce_number(&Value::String(s.to_string())))
    {
        Some(n) => n.as_f64().unwrap_or(f64::NAN),
        None => {
            return http::send_query_validation_error(vec![(
                "tagId".into(),
                "Expected number, received nan".into(),
            )])
        }
    };
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::counts_with_tag(&conn, tag) {
            Ok(counts) => http::send_ok(&counts.to_json()),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

// --- getBasicsByIds (POST /api/Media/basics) ----------------------------------

/// `ids.filter(Boolean)` mapped to SQLite bind values, matching better-sqlite3:
/// a non-empty string binds as TEXT, a truthy number binds as INTEGER when it is
/// an integer value (`Number.isInteger`) else as REAL, and `0` / `-0` / `''`
/// (and a non-finite number, which JSON can't carry anyway) are dropped by
/// `Boolean(...)`. The IN comparison against the integer `id` column then
/// applies SQLite affinity just as it does under Node, so a string id still
/// matches its numeric row.
fn json_ids_to_binds(ids: &[Value]) -> Vec<SqlValue> {
    let mut out = Vec::new();
    for item in ids {
        match item {
            Value::String(s) => {
                if !s.is_empty() {
                    out.push(SqlValue::Text(s.clone()));
                }
            }
            Value::Number(n) => {
                let f = n.as_f64().unwrap_or(f64::NAN);
                if f != 0.0 && !f.is_nan() {
                    if f.is_finite() && f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0 {
                        out.push(SqlValue::Integer(f as i64));
                    } else {
                        out.push(SqlValue::Real(f));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// MediaBasicsRequestSchema = `z.object({ ids: z.array(z.union([z.number(),
/// z.string()])).optional() }).passthrough()`. A non-object body is a `(root)`
/// "Expected object…" issue; a non-array `ids` is an "Expected array…" issue; a
/// non-number/string element is an `ids.<i>` "Invalid input" (invalid_union)
/// issue. On success the surviving `filter(Boolean)` bind values are returned;
/// an absent `ids` yields an empty list. Passthrough keys are irrelevant here.
fn validate_media_basics(body: Value) -> Result<Vec<SqlValue>, Issues> {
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
    let mut ids: Vec<SqlValue> = Vec::new();
    if let Some(v) = obj.get("ids") {
        match v {
            Value::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    if !matches!(item, Value::Number(_) | Value::String(_)) {
                        issues.push((format!("ids.{i}"), "Invalid input".into()));
                    }
                }
                if issues.is_empty() {
                    ids = json_ids_to_binds(items);
                }
            }
            other => issues.push((
                "ids".into(),
                format!("Expected array, received {}", type_name(other)),
            )),
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(ids)
}

/// POST /api/Media/basics (MediaBasicsRequestSchema). A pure-DB read: no
/// `confirm` gate. `getBasicsByIds` -> `{ items: loadMediaBasicsByIds(ids) }`.
pub async fn get_basics_by_ids(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let ids = match validate_media_basics(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::load_media_basics_by_ids(&conn, &ids) {
            Ok(items) => http::send_ok(&json!({ "items": items })),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/Media/similarByVisual — `similarByVisual`: pure-DB visual-hash
/// nearest neighbors over stored `visualHash` / `visualHashTiles`. A read: no
/// `confirm` gate.
pub async fn similar_by_visual(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let (seed_id, limit) = match validate_similar_by_visual(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::find_visual_similar_ids(&conn, seed_id, limit) {
            Ok(r) => http::send_ok(&json!({
                "seedId": r.seed_id,
                "hasVisualHash": r.has_visual_hash,
                "ids": r.ids,
            })),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// `MediaSimilarByVisualRequestSchema`:
///   `{ seedId: z.coerce.number().int().positive(),
///      limit: z.coerce.number().int().positive().max(200).optional() }.passthrough()`.
/// Returns `(seedId, limit)`, the neighbor limit defaulting to 50 when absent.
fn validate_similar_by_visual(body: Value) -> Result<(i64, usize), Issues> {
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
    let seed_id = validate_coerced_int_positive(obj.get("seedId"), "seedId", None, &mut issues);
    // `.optional()` skips only `undefined` (an absent key); an explicit null is
    // coerced (`Number(null)` = 0, which then fails `.positive()`).
    let limit = match obj.get("limit") {
        None => None,
        Some(v) => validate_coerced_int_positive(Some(v), "limit", Some(200), &mut issues),
    };
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok((seed_id.unwrap(), limit.map(|n| n as usize).unwrap_or(50)))
}

/// One `z.coerce.number().int().positive()[.max(m)]` field. A missing key, or a
/// value that coerces to NaN, aborts with the `invalid_type` message; otherwise
/// the `.int()`, `.positive()` and `.max()` checks run in chain order and every
/// failing one accumulates an issue (as zod does with `status.dirty()`).
fn validate_coerced_int_positive(
    v: Option<&Value>,
    field: &str,
    max: Option<i64>,
    issues: &mut Issues,
) -> Option<i64> {
    let num = match v {
        None => None,
        Some(val) => coerce_number(val),
    };
    let n = match num {
        Some(n) => n,
        None => {
            issues.push((field.into(), "Expected number, received nan".into()));
            return None;
        }
    };
    let f = n.as_f64().unwrap_or(f64::NAN);
    let mut ok = true;
    if f.fract() != 0.0 {
        issues.push((field.into(), "Expected integer, received float".into()));
        ok = false;
    }
    if !(f > 0.0) {
        issues.push((field.into(), "Number must be greater than 0".into()));
        ok = false;
    }
    if let Some(m) = max {
        if f > m as f64 {
            issues.push((
                field.into(),
                format!("Number must be less than or equal to {m}"),
            ));
            ok = false;
        }
    }
    if ok {
        Some(f as i64)
    } else {
        None
    }
}

// --- similarByClip ------------------------------------------------------------

/// POST /api/Media/similarByClip — `similarByClip`: CLIP stored-embedding
/// neighbor search. Reads the seed's packed embedding and ranks other media of
/// the same type by best pairwise cosine (`findSimilarByClip`). Pure read; no
/// `confirm=1` gate. A seed with no stored embedding is encoded on demand from
/// its preview (`upsertClipEmbeddingForMedia`, errors swallowed) and re-queried.
/// The `hits[].score` cosine floats are serialized to match V8's
/// `JSON.stringify` (ryu-js), via `send_ok_raw`.
pub async fn similar_by_clip(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let (seed_id, limit) = match validate_similar_by_clip(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let path = q.path.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<String, String> {
        let conn = db::open_rw(&path).map_err(|e| e.to_string())?;
        let (db_path, root) = library_paths(&path);
        let encode = |c: &rusqlite::Connection, id: i64| {
            let _ = clip_embeddings::upsert_clip_embedding_for_media(c, &db_path, &root, id);
        };
        media_clip_similarity::find_similar_by_clip(&conn, &path, &db_path, seed_id, limit, &encode)
            .map(|r| media_clip_similarity::response_json(&r))
            .map_err(|e| e.to_string())
    })
    .await;
    match res {
        Ok(Ok(raw)) => http::send_ok_raw(raw),
        Ok(Err(e)) => http::send_server_error(e),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// `MediaSimilarHybridRequestSchema` = `{ seedId: coerce int positive,
/// limit: coerce int positive max(200) optional }.passthrough()`.
fn validate_similar_hybrid(body: Value) -> Result<(i64, Option<i64>), Issues> {
    let obj = match body {
        Value::Object(m) => m,
        Value::Null => Map::new(),
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let seed_id = validate_coerced_int_positive(obj.get("seedId"), "seedId", None, &mut issues);
    let limit = match obj.get("limit") {
        None => None,
        Some(v) => validate_coerced_int_positive(Some(v), "limit", Some(200), &mut issues),
    };
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok((seed_id.unwrap(), limit))
}

/// POST /api/Media/similarHybrid — CLIP + tag-Jaccard neighbors fused by RRF,
/// one per filename series (`findSimilarHybrid`, `encodeSeedIfMissing: true`).
pub async fn similar_hybrid(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    const MSG: &str = "Some error occurred while finding similar media.";
    let (seed_id, limit) = match validate_similar_hybrid(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let path = q.path.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<String, String> {
        let conn = db::open_rw(&path).map_err(|e| e.to_string())?;
        let (db_path, root) = library_paths(&path);
        let encode = |c: &rusqlite::Connection, id: i64| {
            let _ = clip_embeddings::upsert_clip_embedding_for_media(c, &db_path, &root, id);
        };
        crate::services::media_hybrid_similarity::find_similar_hybrid(
            &conn,
            seed_id,
            limit.map(|n| n as f64),
            true,
            &[],
            &encode,
        )
        .map(|r| crate::services::media_hybrid_similarity::hybrid_response_json(&r))
        .map_err(|e| e.to_string())
    })
    .await;
    match res {
        Ok(Ok(raw)) => http::send_ok_raw(raw),
        _ => http::send_server_error(MSG),
    }
}

/// `(db.path, db.path_databases)`: the library folder and its parent.
fn library_paths(sqlite_path: &str) -> (String, std::path::PathBuf) {
    let db_path = crate::controllers::tasks_video_preview::library_folder(sqlite_path);
    let root = std::path::Path::new(&db_path)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    (db_path, root)
}

// --- semanticSearch -------------------------------------------------------------

struct SemanticBody {
    query: String,
    media_type_id: Option<f64>,
    limit: Option<f64>,
    locale: Option<String>,
}

/// `MediaSemanticSearchRequestSchema`:
///   `{ query: z.string().trim().min(1),
///      mediaTypeId: z.union([z.number(), z.string()]).optional().nullable(),
///      limit: z.coerce.number().int().positive().max(1000).optional(),
///      locale: z.string().trim().min(1).max(16).optional().nullable() }.passthrough()`
/// then the controller's `Number(..)` / `String(..)` normalization.
fn validate_semantic_search(body: Value) -> Result<SemanticBody, Issues> {
    use crate::services::clip_runtime::js_trim;
    let obj = match body {
        Value::Object(m) => m,
        Value::Null => Map::new(),
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();

    let mut query = String::new();
    match obj.get("query") {
        None => issues.push(("query".into(), "Required".into())),
        Some(Value::String(s)) => {
            let t = js_trim(s);
            if t.is_empty() {
                issues.push(("query".into(), "String must contain at least 1 character(s)".into()));
            } else {
                query = t.to_string();
            }
        }
        Some(other) => issues.push((
            "query".into(),
            format!("Expected string, received {}", type_name(other)),
        )),
    }

    let mut media_raw: Option<Value> = None;
    match obj.get("mediaTypeId") {
        None | Some(Value::Null) => {}
        Some(v @ Value::Number(_)) | Some(v @ Value::String(_)) => media_raw = Some(v.clone()),
        Some(_) => issues.push(("mediaTypeId".into(), "Invalid input".into())),
    }

    let limit = match obj.get("limit") {
        None => None,
        Some(v) => validate_coerced_int_positive(Some(v), "limit", Some(1000), &mut issues),
    };

    let mut locale: Option<String> = None;
    match obj.get("locale") {
        None | Some(Value::Null) => {}
        Some(Value::String(s)) => {
            let t = js_trim(s);
            let len = t.encode_utf16().count();
            if len < 1 {
                issues.push(("locale".into(), "String must contain at least 1 character(s)".into()));
            } else if len > 16 {
                issues.push(("locale".into(), "String must contain at most 16 character(s)".into()));
            } else {
                locale = Some(t.to_string());
            }
        }
        Some(other) => issues.push((
            "locale".into(),
            format!("Expected string, received {}", type_name(other)),
        )),
    }

    if !issues.is_empty() {
        return Err(issues);
    }
    let media_type_id = media_raw.map(|v| body_number(&v)).filter(|n| n.is_finite());
    Ok(SemanticBody {
        query,
        media_type_id,
        limit: limit.map(|n| n as f64),
        locale,
    })
}

/// POST /api/Media/semanticSearch — CLIP text query -> ranked media ids, with
/// per-hit grid tile + seek time (`semanticSearchMedia`).
pub async fn semantic_search(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    const MSG: &str = "Some error occurred while running semantic search.";
    let parsed = match validate_semantic_search(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let path = q.path.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let conn = db::open_rw(&path).map_err(|e| e.to_string())?;
        let (db_path, root) = library_paths(&path);
        let input = semantic_search::SemanticSearchInput {
            query: &parsed.query,
            media_type_id: parsed.media_type_id,
            limit: parsed.limit,
            locale: parsed.locale.as_deref(),
        };
        let mut result = semantic_search::semantic_search_media(&conn, &path, &db_path, &root, &input);
        // `modelStatus: result.modelStatus || model.status`.
        let truthy = match result.get("modelStatus") {
            Some(Value::String(s)) => !s.is_empty(),
            Some(Value::Null) | None => false,
            Some(_) => true,
        };
        if !truthy {
            let st = clip_runtime::get_status(&root).get("status").cloned().unwrap_or(Value::Null);
            if let Value::Object(m) = &mut result {
                m.insert("modelStatus".into(), st);
            }
        }
        Ok(result)
    })
    .await;
    match res {
        Ok(Ok(v)) => http::send_ok(&v),
        _ => http::send_server_error(MSG),
    }
}

/// `MediaSimilarByClipRequestSchema`:
///   `{ seedId: z.coerce.number().int().positive(),
///      limit: z.coerce.number().int().positive().max(1000).optional() }.passthrough()`.
/// Returns `(seedId, Option<limit>)`; an absent `limit` lets the service default
/// to 500 (matching `clampLimit(undefined)`).
fn validate_similar_by_clip(body: Value) -> Result<(i64, Option<i64>), Issues> {
    let obj = match body {
        Value::Object(m) => m,
        // `validateBody` runs `schema.safeParse(req.body ?? {})`, so a JSON `null`
        // body is coalesced to `{}` (then fails on the missing `seedId`), not
        // reported as "Expected object, received null".
        Value::Null => Map::new(),
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let seed_id = validate_coerced_int_positive(obj.get("seedId"), "seedId", None, &mut issues);
    let limit = match obj.get("limit") {
        None => None,
        Some(v) => validate_coerced_int_positive(Some(v), "limit", Some(1000), &mut issues),
    };
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok((seed_id.unwrap(), limit))
}

// --- suggestTagsFromSimilar ---------------------------------------------------

/// Validated `MediaSuggestTagsFromSimilarRequestSchema` body.
struct SuggestTagsReq {
    /// `method: z.enum(['visual', 'clip']).optional()` — `true` for `'clip'`.
    clip: bool,
    media_ids: Option<Vec<i64>>,
    seed_id: Option<i64>,
    neighbor_limit: Option<i64>,
    tag_limit: Option<i64>,
    min_count: Option<i64>,
    apply: bool,
}

/// POST /api/Media/suggestTagsFromSimilar — `suggestTagsFromSimilar`: suggest
/// tags carried by a media's visually-similar neighbors (reuses the ported
/// visual-hash neighbor search), optionally applying them to `tagsInMedia`. The
/// optional `apply` write is gated by `confirm=1`; a pure suggestion is a read
/// and ungated. Mirrors the controller's `mediaIds` (batch) vs `seedId` (single)
/// branch, including the "seedId or mediaIds is required" 500.
pub async fn suggest_tags_from_similar(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    let req = match validate_suggest_tags(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    if req.clip {
        // `body.method === 'clip'`: editor suggestions are read-only (accepting a
        // chip edits the local form), so no confirm gate and `apply` is ignored.
        // `Number(body.seedId)` of an absent seed is NaN -> the empty result.
        let seed_id = req.seed_id.unwrap_or(0);
        let path = q.path.clone();
        let res = tokio::task::spawn_blocking(move || -> Result<Value, String> {
            let conn = db::open_rw(&path).map_err(|e| e.to_string())?;
            crate::services::editor_tag_suggestions::suggest_editor_tags_from_similar(&conn, seed_id)
                .map_err(|e| e.to_string())
        })
        .await;
        return match res {
            Ok(Ok(v)) => http::send_ok(&v),
            Ok(Err(e)) => http::send_server_error(e),
            Err(e) => http::send_server_error(e.to_string()),
        };
    }
    if req.apply && q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("apply suggested tags");
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let opts = suggest_tags_from_similar::SuggestOptions {
        neighbor_limit: req.neighbor_limit,
        tag_limit: req.tag_limit,
        min_count: req.min_count,
        apply: req.apply,
    };
    // `const mediaIds = Array.isArray(body.mediaIds) ? body.mediaIds : [];
    //  if (mediaIds.length) { ...forMediaIds }` — the schema makes a present
    //  `mediaIds` non-empty, so `Some` here is the batch branch.
    if let Some(ids) = req.media_ids {
        return match suggest_tags_from_similar::suggest_for_media_ids(&conn, &ids, &opts) {
            Ok(v) => http::send_ok(&v),
            Err(e) => http::send_server_error(e.to_string()),
        };
    }
    // `const seedId = Number(body.seedId); if (!isFinite || <= 0) -> Error`.
    // After the schema a present seedId is a positive int; an absent one is the
    // error path (`Number(undefined)` -> NaN).
    let seed_id = match req.seed_id {
        Some(n) => n,
        None => return http::send_server_error("seedId or mediaIds is required"),
    };
    match suggest_tags_from_similar::suggest_for_media(&conn, seed_id, &opts) {
        Ok(v) => http::send_ok(&v),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// `MediaSuggestTagsFromSimilarRequestSchema`:
///   `{ mediaIds: z.array(z.coerce.number().int().positive()).min(1).max(200).optional(),
///      seedId: z.coerce.number().int().positive().optional(),
///      neighborLimit: z.coerce.number().int().positive().max(80).optional(),
///      tagLimit: z.coerce.number().int().positive().max(40).optional(),
///      minCount: z.coerce.number().int().positive().max(20).optional(),
///      apply: z.boolean().optional() }.passthrough()`.
///
/// Keys validate in definition order, accumulating issues across all of them (zod
/// object parsing is non-short-circuiting). Within `mediaIds` the array-length
/// checks (min then max) precede the per-element coercions, in index order. The
/// returned `media_ids` is de-duplicated, order-preserving (`uniquePositiveIds`).
fn validate_suggest_tags(body: Value) -> Result<SuggestTagsReq, Issues> {
    // `validateBody(req.body ?? {})`: a JSON `null` (or empty body) becomes `{}`;
    // any other non-object is an `Expected object` root issue.
    let obj = match body {
        Value::Object(m) => m,
        Value::Null => Map::new(),
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();

    // method: `z.enum(['visual', 'clip']).optional()` (first key of the schema).
    let clip = match obj.get("method") {
        None => false,
        Some(Value::String(s)) if s == "visual" || s == "clip" => s == "clip",
        Some(Value::String(s)) => {
            issues.push((
                "method".into(),
                format!("Invalid enum value. Expected 'visual' | 'clip', received '{s}'"),
            ));
            false
        }
        Some(other) => {
            issues.push((
                "method".into(),
                format!("Expected 'visual' | 'clip', received {}", type_name(other)),
            ));
            false
        }
    };

    // mediaIds: array, min(1) then max(200), then each element coerced.
    let media_ids = match obj.get("mediaIds") {
        None => None,
        Some(Value::Array(a)) => {
            if a.is_empty() {
                issues.push((
                    "mediaIds".into(),
                    "Array must contain at least 1 element(s)".into(),
                ));
            }
            if a.len() > 200 {
                issues.push((
                    "mediaIds".into(),
                    "Array must contain at most 200 element(s)".into(),
                ));
            }
            let mut out: Vec<i64> = Vec::with_capacity(a.len());
            for (i, el) in a.iter().enumerate() {
                if let Some(n) = validate_coerced_int_positive(
                    Some(el),
                    &format!("mediaIds.{i}"),
                    None,
                    &mut issues,
                ) {
                    out.push(n);
                }
            }
            Some(out)
        }
        Some(other) => {
            issues.push((
                "mediaIds".into(),
                format!("Expected array, received {}", type_name(other)),
            ));
            None
        }
    };

    // seedId, neighborLimit, tagLimit, minCount: optional coerced positive ints.
    let seed_id = match obj.get("seedId") {
        None => None,
        Some(v) => validate_coerced_int_positive(Some(v), "seedId", None, &mut issues),
    };
    let neighbor_limit = match obj.get("neighborLimit") {
        None => None,
        Some(v) => validate_coerced_int_positive(Some(v), "neighborLimit", Some(80), &mut issues),
    };
    let tag_limit = match obj.get("tagLimit") {
        None => None,
        Some(v) => validate_coerced_int_positive(Some(v), "tagLimit", Some(40), &mut issues),
    };
    let min_count = match obj.get("minCount") {
        None => None,
        Some(v) => validate_coerced_int_positive(Some(v), "minCount", Some(20), &mut issues),
    };

    // apply: `z.boolean()` is NOT coerced — a present non-bool is an issue.
    let apply = match obj.get("apply") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(other) => {
            issues.push((
                "apply".into(),
                format!("Expected boolean, received {}", type_name(other)),
            ));
            false
        }
    };

    if !issues.is_empty() {
        return Err(issues);
    }

    // `uniquePositiveIds(mediaIds)` = `[...new Set(...)]` — drop duplicates,
    // keeping first-occurrence order. (Elements are already positive ints here.)
    let media_ids = media_ids.map(|ids| {
        let mut seen: Vec<i64> = Vec::with_capacity(ids.len());
        for id in ids {
            if !seen.contains(&id) {
                seen.push(id);
            }
        }
        seen
    });

    Ok(SuggestTagsReq {
        clip,
        media_ids,
        seed_id,
        neighbor_limit,
        tag_limit,
        min_count,
        apply,
    })
}

// --- folderBrowse -------------------------------------------------------------

/// POST /api/Media/folderBrowse — `browseLibraryFolders`. Finder-style browse of
/// indexed media paths (DB only, not the filesystem).
pub async fn folder_browse(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let (path, media_type_id) = match validate_folder_browse(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    match db::open_rw(&q.path) {
        Ok(conn) => {
            if let Err(e) = crate::services::media_folder_browse::register_group_disk_root(&conn) {
                return http::send_server_error(e.to_string());
            }
            match crate::services::media_folder_browse::browse_library_folders(
                &conn,
                path.as_deref(),
                media_type_id,
            ) {
                Ok(result) => http::send_ok(&result),
                Err(e) => http::send_server_error(e),
            }
        }
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// `MediaFolderBrowseRequestSchema`:
///   `{ path: z.string().nullable().optional(),
///      mediaTypeId: optionalNullableCoercedNumberSchema }.passthrough()`.
/// `optionalNullableCoercedNumberSchema` preprocesses `null -> undefined`, then
/// `z.coerce.number().optional()`. Returns `(path, mediaTypeId)` where a null or
/// absent path is `None` (the service maps it to `''` -> browse roots).
fn validate_folder_browse(body: Value) -> Result<(Option<String>, Option<f64>), Issues> {
    // validateBody feeds `req.body ?? {}` to the schema, so a null (or undefined)
    // body is parsed as an empty object (-> browse roots), not a root error.
    let obj = match body {
        Value::Object(m) => m,
        Value::Null => Map::new(),
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();

    // path: z.string().nullable().optional() — absent/null skip; string kept.
    let mut path: Option<String> = None;
    match obj.get("path") {
        None | Some(Value::Null) => {}
        Some(Value::String(s)) => path = Some(s.clone()),
        Some(other) => issues.push((
            "path".into(),
            format!("Expected string, received {}", type_name(other)),
        )),
    }

    // mediaTypeId: null -> undefined (skip); present -> Number(), NaN -> issue.
    let mut media_type_id: Option<f64> = None;
    match obj.get("mediaTypeId") {
        None | Some(Value::Null) => {}
        Some(v) => match coerce_number(v) {
            Some(n) => media_type_id = n.as_f64(),
            None => issues.push(("mediaTypeId".into(), "Expected number, received nan".into())),
        },
    }

    if !issues.is_empty() {
        return Err(issues);
    }
    Ok((path, media_type_id))
}

// --- duplicateGroups ----------------------------------------------------------

/// POST /api/Media/duplicateGroups — `listMediaDuplicateGroups`. Groups the
/// library (or a filtered scope / the target cards) by a chosen column, visual
/// near-duplicates, matched scenes or similarity. The similarity comparison
/// reports progress under `progressId` and stops when the client goes away.
pub async fn duplicate_groups(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let body = match validate_duplicate_groups(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let path = q.path.clone();
    // Dropped with the request future: a client that stops waiting cancels the
    // similarity comparison.
    struct CancelOnDrop(std::sync::Arc<std::sync::atomic::AtomicBool>);
    impl Drop for CancelOnDrop {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
    let cancelled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let _guard = CancelOnDrop(cancelled.clone());
    let task = tokio::task::spawn_blocking(move || run_duplicate_groups(&path, body, &cancelled));
    match task.await {
        Ok(Ok(result)) => http::send_ok(&result),
        Ok(Err(DuplicateGroupsFailure::TooLarge)) => {
            http::send_json(axum::http::StatusCode::BAD_REQUEST, &json!({ "message": "similarity_scope_too_large" }))
        }
        Ok(Err(DuplicateGroupsFailure::Server(message))) => http::send_server_error(message),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

enum DuplicateGroupsFailure {
    TooLarge,
    Server(String),
}

/// The validated `MediaDuplicateGroupsRequestSchema` body.
struct DuplicateGroupsBody {
    duplicates_by: String,
    media_type_id: Option<f64>,
    media_ids: Option<Vec<Value>>,
    filters: Option<Vec<Value>>,
    filters_join: Option<String>,
    target_media_id: Value,
    target_media_ids: Option<Vec<Value>>,
    progress_id: Option<String>,
}

/// `.map(Number).filter(id => Number.isFinite(id) && id > 0)`; a fraction can
/// match no row, so only integral ids are kept.
fn positive_ids(values: &[Value]) -> Vec<i64> {
    values
        .iter()
        .map(body_number)
        .filter(|n| n.is_finite() && *n > 0.0 && n.fract() == 0.0 && *n < 9.2e18)
        .map(|n| n as i64)
        .collect()
}

fn run_duplicate_groups(path: &str, body: DuplicateGroupsBody, cancelled: &std::sync::atomic::AtomicBool) -> Result<Value, DuplicateGroupsFailure> {
    use crate::services::media_duplicate_groups::{self as mdg, DuplicateGroupsInput, GroupsError};
    let conn = db::open_rw(path).map_err(|e| DuplicateGroupsFailure::Server(e.to_string()))?;
    let mut input = DuplicateGroupsInput {
        duplicates_by: body.duplicates_by.clone(),
        media_type_id: body.media_type_id,
        ..Default::default()
    };
    let target = if body.target_media_id.is_null() { f64::NAN } else { body_number(&body.target_media_id) };
    let mut targeted = false;
    if target.is_finite() && target > 0.0 {
        input.target_media_id = Some(target);
        targeted = true;
    } else if let Some(targets) = &body.target_media_ids {
        input.target_media_ids = Some(positive_ids(targets));
        targeted = true;
    } else if let Some(ids) = &body.media_ids {
        input.media_ids = Some(positive_ids(ids));
    } else if let Some(filters) = body.filters.as_ref().filter(|f| !f.is_empty()) {
        let options = json!({
            "mediaTypeId": body.media_type_id.map(|n| json!(n)).unwrap_or(Value::Null),
            "filters": filters,
            "filtersJoin": body.filters_join,
            "find_duplicates": false,
            "skipTotals": true,
        });
        let result = crate::services::media_items_loader::load_filtered_media_ids(&conn, &options).map_err(DuplicateGroupsFailure::Server)?;
        let ids: Vec<Value> = result.get("ids").and_then(Value::as_array).cloned().unwrap_or_default();
        input.media_ids = Some(positive_ids(&ids));
    }
    let progress_id = if !targeted && body.duplicates_by == "similarity" { body.progress_id.clone() } else { None };
    let outcome = mdg::list_media_duplicate_groups(&conn, &input, |done, total| {
        if let Some(id) = &progress_id {
            crate::controllers::media_ops::report_duplicate_search_progress(id, "comparing", done as u64, total as u64);
        }
        !cancelled.load(std::sync::atomic::Ordering::Relaxed)
    });
    if let Some(id) = &progress_id {
        crate::controllers::media_ops::clear_duplicate_search_progress(id);
    }
    match outcome {
        Ok(v) => Ok(v),
        Err(GroupsError::TooLarge) => Err(DuplicateGroupsFailure::TooLarge),
        // Nobody is waiting for the answer.
        Err(GroupsError::Cancelled) => Err(DuplicateGroupsFailure::Server("cancelled".into())),
        Err(GroupsError::Db(e)) => Err(DuplicateGroupsFailure::Server(e.to_string())),
    }
}

/// `z.array(z.union([z.number(), z.string()])).optional().nullable()`.
fn v_id_array(obj: &Map<String, Value>, key: &str, issues: &mut Issues) -> Option<Vec<Value>> {
    match obj.get(key) {
        None | Some(Value::Null) => None,
        Some(Value::Array(items)) => {
            for (i, item) in items.iter().enumerate() {
                if !matches!(item, Value::Number(_) | Value::String(_)) {
                    issues.push((format!("{key}.{i}"), "Invalid input".into()));
                }
            }
            Some(items.clone())
        }
        Some(other) => {
            issues.push((key.into(), format!("Expected array, received {}", type_name(other))));
            None
        }
    }
}

/// `FilterObjectSchema` (passthrough) for one filter, defaults applied.
fn v_filter_object(value: &Value, at: &str, issues: &mut Issues) -> Value {
    let Value::Object(obj) = value else {
        issues.push((at.into(), format!("Expected object, received {}", type_name(value))));
        return Value::Null;
    };
    let mut out = Map::new();
    let mut push = |key: &str, message: String| issues.push((format!("{at}.{key}"), message));
    // Nullable primitives with a null default.
    for (key, kind) in [("id", "number"), ("param", "union"), ("type", "string"), ("cond", "string")] {
        let v = obj.get(key).cloned().unwrap_or(Value::Null);
        let ok = match (&v, kind) {
            (Value::Null, _) => true,
            (Value::Number(_), "number") | (Value::String(_), "string") => true,
            (Value::Number(_) | Value::String(_), "union") => true,
            _ => false,
        };
        if !ok {
            push(key, if kind == "union" { "Invalid input".into() } else { format!("Expected {kind}, received {}", type_name(&v)) });
        }
        out.insert(key.into(), v);
    }
    out.insert("val".into(), obj.get("val").cloned().unwrap_or(Value::Null));
    let note = obj.get("note").cloned().unwrap_or(Value::Null);
    if !matches!(note, Value::Null | Value::String(_)) {
        push("note", format!("Expected string, received {}", type_name(&note)));
    }
    out.insert("note".into(), note);
    for (key, default) in [("active", Some(true)), ("lock", Some(false)), ("removed", None)] {
        match obj.get(key) {
            None => {
                if let Some(d) = default {
                    out.insert(key.into(), json!(d));
                }
            }
            Some(v) => match crate::validation::coerce_boolean(v) {
                Some(b) => {
                    out.insert(key.into(), json!(b));
                }
                None => push(key, "Invalid input".into()),
            },
        }
    }
    match obj.get("metaId") {
        None => {}
        Some(v @ (Value::Null | Value::Number(_))) => {
            out.insert("metaId".into(), v.clone());
        }
        Some(v) => push("metaId", format!("Expected number, received {}", type_name(v))),
    }
    match obj.get("order") {
        None | Some(Value::Null) => {}
        Some(v) => {
            let n = body_number(v);
            match serde_json::Number::from_f64(n) {
                Some(num) if n.is_finite() => {
                    out.insert("order".into(), Value::Number(num));
                }
                _ => push("order", "Expected number, received nan".into()),
            }
        }
    }
    match obj.get("clientKey") {
        None => {}
        Some(v @ Value::String(_)) => {
            out.insert("clientKey".into(), v.clone());
        }
        Some(v) => push("clientKey", format!("Expected string, received {}", type_name(v))),
    }
    match obj.get("includeDescendants") {
        None => {}
        Some(v) => match crate::validation::coerce_boolean(v) {
            Some(b) => {
                out.insert("includeDescendants".into(), json!(b));
            }
            None => push("includeDescendants", "Invalid input".into()),
        },
    }
    for (key, v) in obj {
        if !out.contains_key(key) && !matches!(key.as_str(), "active" | "lock" | "removed" | "metaId" | "order" | "clientKey" | "includeDescendants") {
            out.insert(key.clone(), v.clone());
        }
    }
    Value::Object(out)
}

/// `MediaDuplicateGroupsRequestSchema` (no passthrough: unknown keys are
/// stripped), then the controller's `String(body.duplicates_by || 'filesize')`
/// and `mediaTypeId` → finite `Number` or none.
fn validate_duplicate_groups(body: Value) -> Result<DuplicateGroupsBody, Issues> {
    // validateBody feeds `req.body ?? {}`, so a null/undefined body is `{}`.
    let obj = match body {
        Value::Object(m) => m,
        Value::Null => Map::new(),
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();

    // duplicates_by: z.string().trim().min(1).optional().
    let mut duplicates_by: Option<String> = None;
    match obj.get("duplicates_by") {
        None => {}
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                issues.push((
                    "duplicates_by".into(),
                    "String must contain at least 1 character(s)".into(),
                ));
            } else {
                duplicates_by = Some(trimmed.to_string());
            }
        }
        Some(other) => issues.push((
            "duplicates_by".into(),
            format!("Expected string, received {}", type_name(other)),
        )),
    }

    // mediaTypeId: z.union([z.number(), z.string()]).optional().nullable().
    let mut media_raw: Option<Value> = None;
    match obj.get("mediaTypeId") {
        None | Some(Value::Null) => {}
        Some(v @ Value::Number(_)) | Some(v @ Value::String(_)) => media_raw = Some(v.clone()),
        Some(_) => issues.push(("mediaTypeId".into(), "Invalid input".into())),
    }

    let media_ids = v_id_array(&obj, "mediaIds", &mut issues);

    // filters: z.array(FilterObjectSchema).optional().
    let filters = match obj.get("filters") {
        None => None,
        Some(Value::Array(items)) => Some(
            items.iter().enumerate().map(|(i, f)| v_filter_object(f, &format!("filters.{i}"), &mut issues)).collect::<Vec<_>>(),
        ),
        Some(other) => {
            issues.push(("filters".into(), format!("Expected array, received {}", type_name(other))));
            None
        }
    };

    // filtersJoin: z.enum(['and', 'or']).optional().
    let filters_join = match obj.get("filtersJoin") {
        None => None,
        Some(Value::String(s)) if s == "and" || s == "or" => Some(s.clone()),
        Some(Value::String(s)) => {
            issues.push(("filtersJoin".into(), format!("Invalid enum value. Expected 'and' | 'or', received '{s}'")));
            None
        }
        Some(other) => {
            issues.push(("filtersJoin".into(), format!("Expected 'and' | 'or', received {}", type_name(other))));
            None
        }
    };

    // targetMediaId: z.union([z.number(), z.string()]).optional().nullable().
    let target_media_id = match obj.get("targetMediaId") {
        None | Some(Value::Null) => Value::Null,
        Some(v @ (Value::Number(_) | Value::String(_))) => v.clone(),
        Some(_) => {
            issues.push(("targetMediaId".into(), "Invalid input".into()));
            Value::Null
        }
    };

    let target_media_ids = v_id_array(&obj, "targetMediaIds", &mut issues);

    // progressId: z.string().trim().min(1).max(64).optional().
    let progress_id = match obj.get("progressId") {
        None => None,
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            let units = trimmed.encode_utf16().count();
            if units < 1 {
                issues.push(("progressId".into(), "String must contain at least 1 character(s)".into()));
            } else if units > 64 {
                issues.push(("progressId".into(), "String must contain at most 64 character(s)".into()));
            }
            Some(trimmed.to_string())
        }
        Some(other) => {
            issues.push(("progressId".into(), format!("Expected string, received {}", type_name(other))));
            None
        }
    };

    if !issues.is_empty() {
        return Err(issues);
    }

    let media_type_id = media_raw.map(|v| body_number(&v)).filter(|n| n.is_finite());
    Ok(DuplicateGroupsBody {
        duplicates_by: duplicates_by.unwrap_or_else(|| "filesize".to_string()),
        media_type_id,
        media_ids,
        filters,
        filters_join,
        target_media_id,
        target_media_ids,
        progress_id,
    })
}

// --- list / ids (SQL fast path) -----------------------------------------------

/// `Number(v)` for the controller-level body normalization (null/"" → 0,
/// numeric string → value, non-numeric → NaN).
fn body_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                js_string_to_number(t).unwrap_or(f64::NAN)
            }
        }
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::Null => 0.0,
        _ => f64::NAN,
    }
}

/// JS truthiness (`Boolean(v)`), for `ids.filter(Boolean)`.
fn body_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn body_get<'a>(body: &'a Value, key: &str) -> &'a Value {
    body.get(key).unwrap_or(&Value::Null)
}

/// POST /api/Media/items — `getAll`. No zod validation (Node reads the body
/// directly). A pure-DB read: no `confirm` gate.
pub async fn get_all(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    let ids: Vec<Value> = body
        .get("ids")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter(|v| body_truthy(v)).cloned().collect())
        .unwrap_or_default();
    let limit = body_number(body_get(&body, "limit"));
    let page = {
        let p = body_number(body_get(&body, "page"));
        if p.is_finite() && p != 0.0 {
            p
        } else {
            1.0
        }
    };
    let filters_join = if body_get(&body, "filtersJoin") == &Value::String("or".to_string()) {
        "or"
    } else {
        "and"
    };
    let duplicates_by = {
        let d = body_get(&body, "duplicates_by");
        if body_truthy(d) {
            d.clone()
        } else {
            Value::String("filesize".to_string())
        }
    };
    let include_navigation =
        body_get(&body, "includeNavigation") == &Value::Bool(true) && ids.is_empty();
    let skip_totals = body_get(&body, "skipTotals") == &Value::Bool(true);

    let options = json!({
        "mediaTypeId": body_get(&body, "mediaTypeId"),
        "ids": ids,
        "filters": body_get(&body, "filters"),
        "filtersJoin": filters_join,
        "sortBy": body_get(&body, "sortBy"),
        "direction": body_get(&body, "direction"),
        "find_duplicates": body_get(&body, "find_duplicates"),
        "duplicates_by": duplicates_by,
        "page": page,
        "limit": if limit > 0.0 { json!(limit) } else { Value::Null },
        "includeNavigation": include_navigation,
        "skipTotals": skip_totals,
        "groupBy": body_get(&body, "groupBy"),
    });

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match crate::services::media_items_loader::load_media_items(&conn, &options) {
        Ok(result) => http::send_ok(&result),
        Err(e) => http::send_server_error(e),
    }
}

/// POST /api/Media/ids — `getFilteredIds`. No zod validation; pure-DB read.
pub async fn get_filtered_ids(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    let filters_join = if body_get(&body, "filtersJoin") == &Value::String("or".to_string()) {
        "or"
    } else {
        "and"
    };
    let duplicates_by = {
        let d = body_get(&body, "duplicates_by");
        if body_truthy(d) {
            d.clone()
        } else {
            Value::String("filesize".to_string())
        }
    };
    let include_navigation = body_get(&body, "includeNavigation") == &Value::Bool(true);
    let skip_totals = body_get(&body, "skipTotals") == &Value::Bool(true);

    let options = json!({
        "mediaTypeId": body_get(&body, "mediaTypeId"),
        "filters": body_get(&body, "filters"),
        "filtersJoin": filters_join,
        "sortBy": body_get(&body, "sortBy"),
        "direction": body_get(&body, "direction"),
        "find_duplicates": body_get(&body, "find_duplicates"),
        "duplicates_by": duplicates_by,
        "includeNavigation": include_navigation,
        "skipTotals": skip_totals,
    });

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match crate::services::media_items_loader::load_filtered_media_ids(&conn, &options) {
        Ok(result) => http::send_ok(&result),
        Err(e) => http::send_server_error(e),
    }
}

// --- getThumbs (POST /api/Media/thumbs) ---------------------------------------
// (js_id_string / v8_array_index / order_like_js_object live in `validation.rs`,
// shared with Tag.getThumbs.)

/// `MediaThumbsRequestSchema`:
///   `{ ids: z.array(z.union([z.number(), z.string()])).optional(),
///      mediaType: z.string().optional() }.passthrough()`.
/// Returns the `filter(Boolean)`-surviving ids (in order) and the resolved media
/// subfolder (`String(body.mediaType || 'videos')`). `ids` is `.optional()` but
/// not nullable, so an explicit null is an "Expected array, received null" issue;
/// `mediaType` likewise rejects null. Issue order follows the schema shape (ids
/// then mediaType).
fn validate_thumbs(body: Value) -> Result<(Vec<Value>, String), Issues> {
    // validateBody feeds `req.body ?? {}`, so a null/undefined body is `{}`.
    let obj = match body {
        Value::Object(m) => m,
        Value::Null => Map::new(),
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();

    // ids: z.array(z.union([z.number(), z.string()])).optional().
    match obj.get("ids") {
        None => {}
        Some(Value::Array(items)) => {
            for (i, item) in items.iter().enumerate() {
                if !matches!(item, Value::Number(_) | Value::String(_)) {
                    issues.push((format!("ids.{i}"), "Invalid input".into()));
                }
            }
        }
        Some(other) => issues.push((
            "ids".into(),
            format!("Expected array, received {}", type_name(other)),
        )),
    }

    // mediaType: z.string().optional() (not nullable).
    let mut media_type = String::from("videos");
    match obj.get("mediaType") {
        None => {}
        Some(Value::String(s)) => {
            // Controller derivation `String(body.mediaType || 'videos')`: an empty
            // string is valid but falls back to 'videos'.
            if !s.is_empty() {
                media_type = s.clone();
            }
        }
        Some(other) => issues.push((
            "mediaType".into(),
            format!("Expected string, received {}", type_name(other)),
        )),
    }

    if !issues.is_empty() {
        return Err(issues);
    }

    // `ids = Array.isArray(body.ids) ? body.ids.filter(Boolean) : []`.
    let ids: Vec<Value> = match obj.get("ids") {
        Some(Value::Array(items)) => items.iter().filter(|v| body_truthy(v)).cloned().collect(),
        _ => Vec::new(),
    };
    Ok((ids, media_type))
}

/// POST /api/Media/thumbs — `getThumbs`. Reads `<db dir>/media/<mediaType>/{thumbs,
/// grids}/<id>.jpg` for each requested id and returns `{ thumbs: { <id>: dataUrl } }`.
/// The DB directory is the parent of the sqlite file (`db.path` in Node, which is
/// `join(databasesPath, id)` — the library folder holding `db.sqlite`). A pure
/// filesystem read: it never opens the database, so there is no `confirm` gate and
/// a missing directory simply yields `{ thumbs: {} }`.
pub async fn get_thumbs(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let (ids, media_type) = match validate_thumbs(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let sqlite = std::path::Path::new(&q.path);
    let lib_dir = sqlite.parent().unwrap_or_else(|| std::path::Path::new(""));
    let base = lib_dir.join("media").join(&media_type);

    let mut thumbs = Map::new();
    for id in &ids {
        let name = js_id_string(id);
        let file_name = format!("{name}.jpg");
        if let Some(data_url) = crate::services::thumb_encoding::read_first_existing_image_data_url(
            &base,
            &file_name,
            &["thumbs", "grids"],
        ) {
            // `thumbs[String(id)] = dataUrl` — first-occurrence order, later
            // duplicates overwrite the value but keep the position.
            thumbs.insert(name, Value::String(data_url));
        }
    }
    let thumbs = order_like_js_object(thumbs);
    http::send_ok(&json!({ "thumbs": Value::Object(thumbs) }))
}

// --- write side ---------------------------------------------------------------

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

/// `Number(id)` for a JSON `number | string`, restricted to a usable row id: an
/// integral finite value binds; anything else (NaN, a fraction) binds a value no
/// row matches, so the update is a no-op — exactly as Node binding `NaN` / a
/// float behaves against the integer `id` column.
fn json_number_id(v: &Value) -> Option<i64> {
    let f = match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => crate::validation::js_string_to_number(s),
        _ => None,
    }?;
    if f.is_finite() && f.fract() == 0.0 {
        Some(f as i64)
    } else {
        None
    }
}

// --- EntityUpdateRequestSchema (shared with Tag.update) -----------------------

const ENTITY_UPDATE_KNOWN: &[&str] = &[
    "name", "color", "synonyms", "rating", "favorite", "views", "bookmark", "country", "viewedAt",
    "silent",
];

/// z.string().nullable().optional()
fn v_string_nullable(obj: &Map<String, Value>, key: &str, out: &mut Map<String, Value>, issues: &mut Issues) {
    if let Some(v) = obj.get(key) {
        match v {
            Value::String(_) | Value::Null => {
                out.insert(key.into(), v.clone());
            }
            other => issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(other)),
            )),
        }
    }
}

/// z.string().optional() (not nullable): null is an error.
fn v_string_opt(obj: &Map<String, Value>, key: &str, out: &mut Map<String, Value>, issues: &mut Issues) {
    if let Some(v) = obj.get(key) {
        match v {
            Value::String(_) => {
                out.insert(key.into(), v.clone());
            }
            other => issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(other)),
            )),
        }
    }
}

/// optionalCoercedNumber: absent -> dropped; present coerced (incl. null -> 0),
/// NaN -> issue.
fn v_coerced_num(obj: &Map<String, Value>, key: &str, out: &mut Map<String, Value>, issues: &mut Issues) {
    if let Some(v) = obj.get(key) {
        match coerce_number(v) {
            Some(n) => {
                out.insert(key.into(), Value::Number(n));
            }
            None => issues.push((key.into(), "Expected number, received nan".into())),
        }
    }
}

/// optionalCoercedBoolean: absent -> dropped; present (incl. null -> false)
/// coerced; out-of-union -> "Invalid input".
fn v_coerced_bool(obj: &Map<String, Value>, key: &str, out: &mut Map<String, Value>, issues: &mut Issues) {
    if let Some(v) = obj.get(key) {
        match coerce_boolean(v) {
            Some(b) => {
                out.insert(key.into(), Value::Bool(b));
            }
            None => issues.push((key.into(), "Invalid input".into())),
        }
    }
}

fn validate_entity_update(body: Value) -> Result<Map<String, Value>, Issues> {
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
    v_string_nullable(&obj, "name", &mut out, &mut issues);
    v_string_nullable(&obj, "color", &mut out, &mut issues);
    v_string_nullable(&obj, "synonyms", &mut out, &mut issues);
    v_coerced_num(&obj, "rating", &mut out, &mut issues);
    v_coerced_bool(&obj, "favorite", &mut out, &mut issues);
    v_coerced_num(&obj, "views", &mut out, &mut issues);
    v_string_nullable(&obj, "bookmark", &mut out, &mut issues);
    v_string_nullable(&obj, "country", &mut out, &mut issues);
    v_string_opt(&obj, "viewedAt", &mut out, &mut issues);
    v_coerced_bool(&obj, "silent", &mut out, &mut issues);
    // .passthrough()
    for (k, v) in &obj {
        if !ENTITY_UPDATE_KNOWN.contains(&k.as_str()) {
            out.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(out)
}

/// PUT /api/Media/:id (EntityUpdateRequestSchema)
pub async fn update(AxPath(id): AxPath<String>, Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update a media");
    }
    let mut data = match validate_entity_update(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    // Controller: `{ silent: Boolean(body.silent) }`; `pickMediaFields` ignores
    // `silent` (not a mutable column) anyway.
    let silent = matches!(data.remove("silent"), Some(Value::Bool(true)));

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `Number(req.params.id)`: a NaN / non-integer id binds a value no row
    // matches (no-op), still returning [1].
    if let Some(n) = number_id(&id) {
        if let Err(e) = repo::update_by_id(&conn, n, &data, silent) {
            return http::send_server_error(e);
        }
    }
    http::send_ok(&json!([1]))
}

// --- MediaPathUpdateRequestSchema --------------------------------------------

/// `parseMediaFilePath(filePath)` (shared/mediaPath.ts): split a path into
/// `{ path, basename, name, ext }`. Separators (`/`, `\`) and the extension dot
/// are ASCII, so byte offsets land on char boundaries.
pub(crate) fn parse_media_file_path(file_path: &str) -> Map<String, Value> {
    let normalized = file_path;
    let sep = normalized
        .rfind('/')
        .map(|a| normalized.rfind('\\').map_or(a, |b| a.max(b)))
        .or_else(|| normalized.rfind('\\'));
    let basename = match sep {
        Some(i) => &normalized[i + 1..],
        None => normalized,
    };
    // `lastDot > 0`: a leading dot (dotfile) is NOT an extension.
    let last_dot = basename.rfind('.');
    let has_ext = matches!(last_dot, Some(i) if i > 0);
    let (name, ext) = match (has_ext, last_dot) {
        (true, Some(i)) => (&basename[..i], &basename[i..]),
        _ => (basename, ""),
    };
    let mut m = Map::new();
    m.insert("path".into(), Value::String(normalized.to_string()));
    m.insert("basename".into(), Value::String(basename.to_string()));
    m.insert("name".into(), Value::String(name.to_string()));
    m.insert("ext".into(), Value::String(ext.to_string()));
    m
}

/// Validate `MediaPathUpdateRequestSchema`:
/// `{ id: number|string, path: string().min(1), ids: (number|string)[]? }
/// .passthrough()`. Returns `(id value, normalized path)` or the 400 issues, in
/// shape order (id, path, ids).
fn validate_path_update(body: Value) -> Result<(Value, String), Issues> {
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

    // id: z.union([z.number(), z.string()]) — absent or wrong type -> invalid_union.
    let id = match obj.get("id") {
        Some(v @ Value::Number(_)) | Some(v @ Value::String(_)) => v.clone(),
        _ => {
            issues.push(("id".into(), "Invalid input".into()));
            Value::Null
        }
    };

    // path: z.string().min(1).
    let mut path = String::new();
    match obj.get("path") {
        None => issues.push(("path".into(), "Required".into())),
        Some(Value::String(s)) => {
            if s.is_empty() {
                issues.push((
                    "path".into(),
                    "String must contain at least 1 character(s)".into(),
                ));
            } else {
                path = s.clone();
            }
        }
        Some(other) => issues.push((
            "path".into(),
            format!("Expected string, received {}", type_name(other)),
        )),
    }

    // ids: z.array(z.union([z.number(), z.string()])).optional().
    if let Some(v) = obj.get("ids") {
        match v {
            Value::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    if !matches!(item, Value::Number(_) | Value::String(_)) {
                        issues.push((format!("ids.{i}"), "Invalid input".into()));
                    }
                }
            }
            other => issues.push((
                "ids".into(),
                format!("Expected array, received {}", type_name(other)),
            )),
        }
    }

    if !issues.is_empty() {
        return Err(issues);
    }
    Ok((id, path))
}

/// POST /api/Media/updatePath (MediaPathUpdateRequestSchema)
pub async fn update_path(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update a media path");
    }
    let (id, path) = match validate_path_update(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    // Controller: `parseMediaFilePath(String(body.path ?? ''))`, then
    // `updateById(Number(body.id), data, { silent: true })`.
    let data = parse_media_file_path(&path);

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    if let Some(n) = json_number_id(&id) {
        if let Err(e) = repo::update_by_id(&conn, n, &data, true) {
            return http::send_server_error(e);
        }
    }
    http::send_ok(&json!([1]))
}

// --- trash (GET /api/Media/trash, POST /api/Media/trash/restore) --------------
//
// The pure-DB trash endpoints. `purge`, `purgeExpired` and the permanent branch
// of `deleteOne` are NOT ported: they delete real media files and generated
// assets (FS side effects), so they have no DB-only oracle and would touch app
// data.

#[derive(Deserialize)]
pub struct TrashListQuery {
    pub path: String,
    pub limit: Option<String>,
}

/// Controller: `const limit = Number(req.query?.limit); listTrashMedia(db,
/// Number.isFinite(limit) ? limit : 200)`. The query value is a string (or
/// absent); the repo's `clampLimit` folds the remaining 0 / NaN into 200.
fn resolve_trash_limit(raw: Option<&str>) -> f64 {
    match raw {
        Some(s) => match js_string_to_number(s) {
            Some(n) if n.is_finite() => n,
            _ => 200.0,
        },
        None => 200.0,
    }
}

/// GET /api/Media/trash (validateQuery(MediaTrashListQuerySchema))
///
/// A read, so no `confirm=1` gate. The schema is `{ limit: number|string
/// optional }.passthrough()`, which a single-valued query string always
/// satisfies, so (like the SavedFilter trash list) no explicit body/query
/// validation is reproduced here.
pub async fn list_trash(Query(q): Query<TrashListQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let limit = resolve_trash_limit(q.limit.as_deref());
    let items = match repo::list_trash_media(&conn, limit) {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let count = match repo::count_trash_media(&conn) {
        Ok(n) => n,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    http::send_ok(&json!({
        "items": items,
        "count": count,
        "retentionDays": repo::MEDIA_TRASH_RETENTION_DAYS,
    }))
}

/// POST /api/Media/trash/restore (validateBody(MediaTrashIdsRequestSchema))
///
/// Controller: `ids = (body.ids || []).map(Number).filter(n => isFinite(n) &&
/// n > 0)`, then `restoreTrashMedia(db, ids)`. `usable_ids` applies the same
/// finite / positive / integral filter (a non-integer id matches no row, so
/// dropping it is equivalent to Node binding it against the integer id column).
pub async fn restore_trash(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("restore media from trash");
    }
    let ids = match validate_trash_ids(parse_body(&body)) {
        Ok(v) => usable_ids(&v),
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match repo::restore_trash_media(&conn, &ids) {
        Ok(restored) => http::send_ok(&json!({ "restoredIds": restored })),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// Map each `mapTrashRow` item (keys id, name, basename, path, originalPath,
/// mediaTypeId, deletedAt, purgeFile, filesize) to the `hardDeleteTargets`
/// target shape the controller builds: `{ id, path, trashOriginalPath (=
/// originalPath), trashPurgeFile (= purgeFile), mediaTypeId, basename, name }`.
fn purge_targets_from_items(items: &[Value]) -> Vec<Value> {
    items
        .iter()
        .map(|item| {
            let get = |k: &str| item.get(k).cloned().unwrap_or(Value::Null);
            let mut t = Map::new();
            t.insert("id".into(), get("id"));
            t.insert("path".into(), get("path"));
            t.insert("trashOriginalPath".into(), get("originalPath"));
            t.insert("trashPurgeFile".into(), get("purgeFile"));
            t.insert("mediaTypeId".into(), get("mediaTypeId"));
            t.insert("basename".into(), get("basename"));
            t.insert("name".into(), get("name"));
            Value::Object(t)
        })
        .collect()
}

/// `hardDeleteTargets(targets, { id: 0, with_file: false })` body: `with_file`
/// is false and `path` is absent, so the fallback purge path comes only from the
/// per-target fields and an unlink happens only when a target's `trashPurgeFile`
/// is set.
fn purge_body_map() -> Map<String, Value> {
    let mut b = Map::new();
    b.insert("id".into(), Value::from(0));
    b.insert("with_file".into(), Value::Bool(false));
    b
}

/// POST /api/Media/trash/purge (validateBody(MediaTrashIdsRequestSchema))
///
/// Controller: `ids = usableIds(body.ids)`; `items = getTrashMediaForPurge(db,
/// ids)`; map to targets; `deletedIds = hardDeleteTargets(targets, { id: 0,
/// with_file: false })`; `sendOk({ deletedIds })`. The purge is a write, so it is
/// gated on `confirm=1` (migration-only; Node has no such gate).
pub async fn purge_trash(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("purge media trash");
    }
    let ids = match validate_trash_ids(parse_body(&body)) {
        Ok(v) => usable_ids(&v),
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let lib_dir = std::path::Path::new(&q.path)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    let items = match repo::get_trash_media_for_purge(&conn, &ids) {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let targets = purge_targets_from_items(&items);
    match hard_delete_targets(&conn, &lib_dir, &targets, &purge_body_map()) {
        Ok(deleted) => http::send_ok(&json!({ "deletedIds": deleted })),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/Media/trash/purgeExpired (no validateBody)
///
/// Controller: `ids = listExpiredTrashIds(db)`; `!ids.length` →
/// `sendOk({ deletedIds: [] })`; else `items = getTrashMediaForPurge(db, ids)`;
/// map to targets; `hardDeleteTargets(targets, { id: 0, with_file: false })` →
/// `sendOk({ deletedIds })`. Gated on `confirm=1` (migration-only).
pub async fn purge_expired_trash(Query(q): Query<WriteQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("purge expired media trash");
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let ids = match repo::list_expired_trash_ids(&conn) {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    if ids.is_empty() {
        return http::send_ok(&json!({ "deletedIds": [] }));
    }
    let lib_dir = std::path::Path::new(&q.path)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    let items = match repo::get_trash_media_for_purge(&conn, &ids) {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let targets = purge_targets_from_items(&items);
    match hard_delete_targets(&conn, &lib_dir, &targets, &purge_body_map()) {
        Ok(deleted) => http::send_ok(&json!({ "deletedIds": deleted })),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

// --- deleteOne (POST /api/Media/deleteOne) ------------------------------------
//
// The DB + filesystem delete. The non-permanent branch soft-deletes each target
// (moves the row to Trash, optionally flags its file for later purge). The
// permanent branch hard-deletes the rows (FK cascade removes dependents), wipes
// the per-media generated assets on disk, and optionally unlinks the original
// file(s) and the backing ZIP archive. Node's `invalidateMediaDerivedCaches()`
// is a no-op here: the sidecar has no in-process derived caches, so it cannot
// affect the HTTP response.
//
// Validation reproduces `DeleteEntityOneRequestSchema`
// (`shared/schemas/requests.ts`, `.passthrough()`), shared with Tag.deleteOne.

/// `getZipArchivePath(fp)` via `parseVirtualZipPath` (`shared/zipPath.ts`): the
/// RAW archive path (substring before `!/`, un-normalized) when `fp` is a
/// virtual-zip path whose entry name (after `!/`, `\`→`/`, leading `/` stripped)
/// is non-empty; otherwise `None`. Note the shared variant keeps `zipPath` raw,
/// unlike the service `resolveExistingPath` normalization.
fn shared_get_zip_archive_path(fp: &str) -> Option<String> {
    if !check_files_exist::is_virtual_zip_path_raw(fp) {
        return None;
    }
    let idx = fp.find("!/")?;
    if idx == 0 {
        return None;
    }
    let zip_path = &fp[..idx];
    let entry_name = fp[idx + 2..].replace('\\', "/");
    let entry_name = entry_name.trim_start_matches('/');
    if zip_path.is_empty() || entry_name.is_empty() {
        return None;
    }
    Some(zip_path.to_string())
}

/// JS `a || b || … || ''` over path-like fields (each a string or null) followed
/// by `String(...)`: the first non-empty string, else "". These fields are only
/// ever strings or null in practice, so a non-string truthy value is ignored.
fn first_truthy_string(vals: &[&Value]) -> String {
    for v in vals {
        if let Value::String(s) = v {
            if !s.is_empty() {
                return s.clone();
            }
        }
    }
    String::new()
}

/// `validateBody(DeleteEntityOneRequestSchema)` — `.passthrough()`, so the parsed
/// body keeps every key (none of the typed fields coerce), returned as-is on
/// success. Issue order matches zod's object-key order: id, metaId, with_file,
/// permanent, delete_zip_gallery, delete_zip_file, path, type.
fn validate_delete_entity_one(body: Value) -> Result<Map<String, Value>, Issues> {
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

    // id: z.union([z.number(), z.string()]) — REQUIRED (union fail → "Invalid input").
    match obj.get("id") {
        Some(Value::Number(_)) | Some(Value::String(_)) => {}
        _ => issues.push(("id".into(), "Invalid input".into())),
    }
    // metaId: z.union([z.number(), z.string()]).nullable().optional()
    match obj.get("metaId") {
        None | Some(Value::Null) | Some(Value::Number(_)) | Some(Value::String(_)) => {}
        Some(_) => issues.push(("metaId".into(), "Invalid input".into())),
    }
    // with_file / permanent / delete_zip_gallery / delete_zip_file: z.boolean().optional()
    for key in ["with_file", "permanent", "delete_zip_gallery", "delete_zip_file"] {
        match obj.get(key) {
            None | Some(Value::Bool(_)) => {}
            Some(other) => issues.push((
                key.into(),
                format!("Expected boolean, received {}", type_name(other)),
            )),
        }
    }
    // path / type: z.string().nullable().optional()
    for key in ["path", "type"] {
        match obj.get(key) {
            None | Some(Value::Null) | Some(Value::String(_)) => {}
            Some(other) => issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(other)),
            )),
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(obj)
}

/// `hardDeleteTargets(targets, body)`: per target, wipe generated assets, maybe
/// unlink the original file, then delete the row (FK cascade). Returns the ids of
/// the rows removed (skipping non-finite / non-positive ids, as Node does).
pub(crate) fn hard_delete_targets(
    conn: &Connection,
    lib_dir: &std::path::Path,
    targets: &[Value],
    body: &Map<String, Value>,
) -> rusqlite::Result<Vec<i64>> {
    let mut deleted_ids: Vec<i64> = Vec::new();
    let with_file = matches!(body.get("with_file"), Some(Value::Bool(true)));
    let body_path = body.get("path").cloned().unwrap_or(Value::Null);
    for target in targets {
        let target_id = match json_number_id(target.get("id").unwrap_or(&Value::Null)) {
            Some(n) if n > 0 => n,
            _ => continue,
        };
        // `target.mediaTypeId ? mediaTypesRepo.findById(Number(...)) : undefined`,
        // then `mediaType?.type || ''`.
        let mt_val = target.get("mediaTypeId").unwrap_or(&Value::Null);
        let media_type = if body_truthy(mt_val) {
            match json_number_id(mt_val) {
                Some(mt_id) => media_types::find_by_id(conn, mt_id)?
                    .get("type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                None => String::new(),
            }
        } else {
            String::new()
        };
        local_asset_cleanup::delete_media_generated_assets(conn, lib_dir, target_id, &media_type)?;

        // purgePath = String(trashOriginalPath || path || body.path || '').
        let purge_path = first_truthy_string(&[
            target.get("trashOriginalPath").unwrap_or(&Value::Null),
            target.get("path").unwrap_or(&Value::Null),
            &body_path,
        ]);
        let trash_purge_file = body_truthy(target.get("trashPurgeFile").unwrap_or(&Value::Null));
        let should_unlink = (with_file || trash_purge_file)
            && !purge_path.is_empty()
            && !check_files_exist::is_virtual_zip_path_raw(&purge_path);
        if should_unlink {
            // Node logs on failure / absence; the unlink result is otherwise ignored.
            let _ = check_files_exist::unlink_resolved_path(&purge_path);
        }
        repo::delete_by_id(conn, target_id)?;
        deleted_ids.push(target_id);
    }
    Ok(deleted_ids)
}

/// POST /api/Media/deleteOne (validateBody(DeleteEntityOneRequestSchema))
pub async fn delete_one(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete a media");
    }
    let body = match validate_delete_entity_one(parse_body(&body)) {
        Ok(b) => b,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `getDbPath() = db.path` = the library directory (holds db.sqlite + media/).
    let lib_dir = std::path::Path::new(&q.path)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();

    // `mediaRepo.findById(Number(body.id))`.
    let id_val = body.get("id").cloned().unwrap_or(Value::Null);
    let media = match json_number_id(&id_val) {
        Some(n) => match repo::find_by_id(&conn, n) {
            Ok(v) => v,
            Err(e) => return http::send_server_error(e.to_string()),
        },
        None => None,
    };
    let media = match media {
        Some(m) => m,
        None => return http::send_not_found("Media not found."),
    };

    let body_path = body.get("path").cloned().unwrap_or(Value::Null);
    let media_path = first_truthy_string(&[
        media.get("path").unwrap_or(&Value::Null),
        &body_path,
    ]);

    let delete_zip_gallery = matches!(body.get("delete_zip_gallery"), Some(Value::Bool(true)))
        && check_files_exist::is_virtual_zip_path_raw(&media_path);
    let zip_archive_path = if delete_zip_gallery {
        shared_get_zip_archive_path(&media_path)
    } else {
        None
    };
    let delete_zip_file = matches!(body.get("delete_zip_file"), Some(Value::Bool(true)))
        && zip_archive_path.is_some();
    let permanent =
        matches!(body.get("permanent"), Some(Value::Bool(true))) || delete_zip_gallery;

    // targets: the single media, unless a zip archive prefix resolves rows.
    let targets: Vec<Value> = match &zip_archive_path {
        None => vec![media],
        Some(zip) => match repo::find_by_zip_archive_prefix(&conn, zip) {
            Ok(gallery) if !gallery.is_empty() => gallery,
            Ok(_) => vec![media],
            Err(e) => return http::send_server_error(e.to_string()),
        },
    };

    if !permanent {
        let with_file = matches!(body.get("with_file"), Some(Value::Bool(true)));
        let mut deleted_ids: Vec<i64> = Vec::new();
        for target in &targets {
            let target_id = match json_number_id(target.get("id").unwrap_or(&Value::Null)) {
                Some(n) if n > 0 => n,
                _ => continue,
            };
            if let Err(e) = media_trash::soft_delete_media(&conn, target_id, with_file) {
                return http::send_server_error(e.to_string());
            }
            deleted_ids.push(target_id);
        }
        return http::send_ok(&json!({
            "deletedIds": deleted_ids,
            "softDeleted": true,
            "zipFileDeleted": false,
        }));
    }

    let deleted_ids = match hard_delete_targets(&conn, &lib_dir, &targets, &body) {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let mut zip_file_deleted = false;
    if delete_zip_file {
        if let Some(zip) = &zip_archive_path {
            zip_file_deleted = matches!(
                check_files_exist::unlink_resolved_path(zip),
                check_files_exist::UnlinkOutcome::Deleted
            );
        }
    }
    http::send_ok(&json!({
        "deletedIds": deleted_ids,
        "softDeleted": false,
        "zipFileDeleted": zip_file_deleted,
    }))
}

// --- validation (MergeMediaRequestSchema) ---------------------------------
// `z.object({ survivorId: z.union([z.number(), z.string()]),
//             sourceIds: z.array(z.union([z.number(), z.string()])).min(1),
//             with_file: z.boolean().optional() })`.
// Field order (survivorId, sourceIds, with_file) drives issue order.

/// Returns `(survivorId raw, sourceIds elements, with_file)` — passed straight to
/// `mergeMediaItems`. `with_file` is the validated boolean or `false` (absent).
fn validate_merge_media(body: Value) -> Result<(Value, Vec<Value>, bool), Issues> {
    // validateBody does `schema.safeParse(req.body ?? {})`, so a null body (the
    // `??` only coalesces null/undefined) is validated as an empty object.
    let obj = match body {
        Value::Object(m) => m,
        Value::Null => Map::new(),
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();

    // survivorId: z.union([number, string]) (required). A missing union field
    // surfaces as "Invalid input" (not "Required").
    match obj.get("survivorId") {
        Some(Value::Number(_)) | Some(Value::String(_)) => {}
        _ => issues.push(("survivorId".into(), "Invalid input".into())),
    }

    // sourceIds: z.array(z.union([number, string])).min(1) (required).
    let mut source_ids: Vec<Value> = Vec::new();
    match obj.get("sourceIds") {
        None => issues.push(("sourceIds".into(), "Required".into())),
        Some(Value::Array(a)) => {
            if a.is_empty() {
                issues.push((
                    "sourceIds".into(),
                    "Array must contain at least 1 element(s)".into(),
                ));
            } else {
                for (i, el) in a.iter().enumerate() {
                    if !matches!(el, Value::Number(_) | Value::String(_)) {
                        issues.push((format!("sourceIds.{i}"), "Invalid input".into()));
                    }
                }
                source_ids = a.clone();
            }
        }
        Some(other) => issues.push((
            "sourceIds".into(),
            format!("Expected array, received {}", type_name(other)),
        )),
    }

    // with_file: z.boolean().optional(). Absent is fine; present-and-not-boolean
    // (null included, since optional != nullable) -> "Expected boolean, received <t>".
    let mut with_file = false;
    match obj.get("with_file") {
        None => {}
        Some(Value::Bool(b)) => with_file = *b,
        Some(other) => issues.push((
            "with_file".into(),
            format!("Expected boolean, received {}", type_name(other)),
        )),
    }

    if !issues.is_empty() {
        return Err(issues);
    }
    let survivor = obj.get("survivorId").cloned().unwrap_or(Value::Null);
    Ok((survivor, source_ids, with_file))
}

/// `sendControllerError` for a `MediaMergeError` (duck-typed error with `.status`;
/// `name`/`status` omitted from the body): `{ message }` at its status (400 for
/// the input guards, 404 for not-found); a propagated DB error maps to the 500
/// fallback.
fn merge_err_response(err: MergeErr) -> Response {
    match err {
        MergeErr::Merge { status, message } => {
            if status == 404 {
                http::send_not_found(message)
            } else {
                http::send_bad_request(message)
            }
        }
        MergeErr::Db(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/Media/merge (validateBody(MergeMediaRequestSchema)).
/// `confirm` gate. Mirrors `Media.merge` -> `mergeMediaItems`.
pub async fn merge(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("merge media");
    }
    let (survivor_raw, source_ids, with_file) = match validate_merge_media(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let mut conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `getDbPath() = db.path` = the library directory (holds db.sqlite + media/).
    let lib_dir = std::path::Path::new(&q.path)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();

    match media_merge::merge_media_items(
        &mut conn,
        Some(lib_dir.as_path()),
        &survivor_raw,
        &source_ids,
        with_file,
    ) {
        Ok(data) => http::send_ok(&data),
        Err(e) => merge_err_response(e),
    }
}
