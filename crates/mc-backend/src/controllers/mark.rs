//! Mark controller — the self-contained create + read subset of
//! `api/controllers/Mark.controller.ts` and its routes, plus the pure-DB clip
//! and trash endpoints:
//!
//!   POST /api/Mark             create          (validated body) -> row (201)
//!   GET  /api/Mark             findAll         -> row[] (with relations)
//!   GET  /api/Mark/video/:id   findAllForVideo -> row[] (flattened tag + meta)
//!   POST /api/Mark/clips       getClips        -> { items, count }
//!   POST /api/Mark/by-path     findChaptersByPath -> { found, mediaId, path, chapters }
//!   GET  /api/Mark/trash       listTrash       -> { items, count, retentionDays }
//!   POST /api/Mark/trash/restore restoreTrash  -> { restoredIds }
//!   POST /api/Mark/trash/purge   purgeTrash        -> { deletedIds }
//!   POST /api/Mark/trash/purgeExpired purgeExpiredTrash -> { deletedIds }
//!
//!   PUT    /api/Mark/:id       updateOne       -> updated row
//!   DELETE /api/Mark/:id       deleteOne       -> { deletedIds, softDeleted }
//!
//! The remaining endpoints are not ported: items / filter-metas (the mark
//! items-loader engine). The time-change branch of updateOne, the permanent
//! branch of deleteOne, and the purge paths now also remove the mark's generated
//! thumbnail from disk (`local_asset_cleanup::delete_mark_generated_asset`),
//! matching Node. Body validation reproduces
//! `MarkCreateRequestSchema` (create) and `MarkClipsRequestSchema` (clips); the
//! trash routes reuse `MediaTrashListQuerySchema` / `MediaTrashIdsRequestSchema`
//! exactly as Media's do. getClips `shuffle` sort is faithful but
//! nondeterministic (`RANDOM()`), so only its count / time / selection / paging
//! branches are parity-tested. Writes keep the `confirm=1` gate.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::controllers::trash_common::{usable_ids, validate_trash_ids};
use crate::db;
use crate::http;
use crate::paths;
use crate::repositories::entity_trash;
use crate::repositories::marks as repo;
use crate::repositories::media;
use crate::services::local_asset_cleanup;
use std::path::Path;
use crate::validation::{
    coerce_boolean, coerce_number, js_boolean, js_string_to_number, number_id, type_name,
};

#[derive(Deserialize)]
pub struct PathQuery {
    pub path: String,
}

#[derive(Deserialize)]
pub struct WriteQuery {
    pub path: String,
    pub confirm: Option<String>,
}

#[derive(Deserialize)]
pub struct DeleteQuery {
    pub path: String,
    pub confirm: Option<String>,
    pub permanent: Option<String>,
}

type Issues = Vec<(String, String)>;

/// Validate against `MarkCreateRequestSchema`:
///   type/text/icon: nullable string (string | null) optional
///   time/end/tagId/mediaId: nullable coerced number (null dropped)
/// Issues are reported in schema-declaration order; `.passthrough()` keeps the
/// remaining keys unchanged.
fn validate(body: Value) -> Result<Map<String, Value>, Issues> {
    let mut obj = match body {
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

    for key in ["type", "text", "icon"] {
        if let Some(value) = obj.remove(key) {
            match value {
                Value::String(_) | Value::Null => {
                    out.insert(key.into(), value);
                }
                other => issues.push((
                    key.into(),
                    format!("Expected string, received {}", type_name(&other)),
                )),
            }
        }
    }
    for key in ["time", "end", "tagId", "mediaId"] {
        if let Some(value) = obj.remove(key) {
            if value.is_null() {
                continue; // optionalNullableCoercedNumber: null -> dropped
            }
            match coerce_number(&value) {
                Some(n) => {
                    out.insert(key.into(), Value::Number(n));
                }
                None => issues.push((key.into(), "Expected number, received nan".into())),
            }
        }
    }

    if !issues.is_empty() {
        return Err(issues);
    }

    // .passthrough(): keep remaining unknown keys.
    for (key, value) in obj.into_iter() {
        out.insert(key, value);
    }
    Ok(out)
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// POST /api/Mark
pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a mark");
    }
    let data = match validate(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::create(&conn, &data) {
            Ok(row) => http::send_created(&row),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/Mark
pub async fn find_all(Query(q): Query<PathQuery>) -> Response {
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::find_all_with_relations(&conn) {
            Ok(rows) => http::send_ok(&rows),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/Mark/video/:id
pub async fn find_all_for_video(AxPath(id): AxPath<String>, Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `findAllForVideo(Number(req.params.id))`. A NaN / non-integer id binds a
    // value that matches no row, so the result is an empty list.
    match number_id(&id) {
        Some(n) => match repo::find_all_for_video(&conn, n) {
            Ok(rows) => http::send_ok(&rows),
            Err(e) => http::send_server_error(e.to_string()),
        },
        None => http::send_ok(&json!([])),
    }
}

/// POST /api/Mark/items (validateBody(ItemsListRequestSchema))
///
/// `getItems` -> `loadMarkItems(db, req.body || {})`. The harness oracle invokes
/// the controller directly (the route's `validateBody` middleware is not in that
/// path), and the controller itself does no validation, so this reads the body
/// and runs the SQL fast path. A pure-DB read: no `confirm` gate.
pub async fn get_items(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match crate::services::mark_items_loader::load_mark_items(&conn, &body) {
        Ok(result) => http::send_ok(&result),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/Mark/filter-metas
///
/// `getFilterMetas` -> `getMarkFilterMetas(db)`: the distinct `array` metas
/// referenced by `meta` marks, ordered by `order`, `name`. Pure-DB read.
pub async fn get_filter_metas(Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match crate::services::mark_items_loader::get_mark_filter_metas(&conn) {
        Ok(result) => http::send_ok(&result),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// `JSON.stringify(Number(param))` as a JSON value: NaN / ±Infinity -> null, an
/// integral number -> an integer (so `5`, not `5.0`), any other finite number
/// kept as-is (so `2.5`). This is the raw id the controller echoes in
/// `deletedIds`, independent of whether any row matched.
fn js_number_to_value(param: &str) -> Value {
    match js_string_to_number(param) {
        Some(f) if f.is_finite() => {
            if f.fract() == 0.0 && f.abs() < 9.007_199_254_740_992e15 {
                Value::from(f as i64)
            } else {
                serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null)
            }
        }
        _ => Value::Null,
    }
}

/// PUT /api/Mark/:id (validateBody(MarkCreateRequestSchema))
///
/// Controller: `markId = Number(req.params.id)`; reject with 400 `Invalid mark
/// id` unless it is a finite number > 0. `findById(markId)` -> 404 `Mark not
/// found` when absent. Each of type/text/icon/time/end/tagId/mediaId is
/// `body.x !== undefined ? body.x : existing.x` — the validated body keeps an
/// explicit null for the string fields but drops it for the numeric ones, so a
/// key present in it (null included) overrides, otherwise the existing value is
/// kept. `updateById` then returns the updated row. A changed `time`
/// (`body.time !== undefined && Number(body.time) !== Number(existing.time)`)
/// triggers `deleteMarkGeneratedAsset` (removes the mark thumbnail on disk).
/// Keeps the `confirm=1` write-gate.
pub async fn update_one(
    AxPath(id): AxPath<String>,
    Query(q): Query<WriteQuery>,
    body: Bytes,
) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update a mark");
    }
    // Capture the RAW `time` before validation: Node's time-change check reads
    // `req.body.time` (so a present `null` counts as a change), whereas `validate`
    // drops nulls. `time_in_body` == `body.time !== undefined` (an absent JSON key
    // is `undefined`; a present `null` is a value).
    let raw_body = parse_body(&body);
    let (time_in_body, body_time) = match &raw_body {
        Value::Object(m) => (
            m.contains_key("time"),
            m.get("time").cloned().unwrap_or(Value::Null),
        ),
        _ => (false, Value::Null),
    };
    let vbody = match validate(raw_body) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    // markId = Number(req.params.id); guard !Number.isFinite(markId) || <= 0.
    let mark_id = match js_string_to_number(&id) {
        Some(n) if n.is_finite() && n > 0.0 => n,
        _ => return http::send_bad_request("Invalid mark id"),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let existing = match repo::find_by_id(&conn, mark_id) {
        Ok(Some(row)) => row.as_object().cloned().unwrap_or_default(),
        Ok(None) => return http::send_not_found("Mark not found"),
        Err(e) => return http::send_server_error(e.to_string()),
    };

    // body.x !== undefined ? body.x : existing.x, for each updatable field.
    let mut merged: Map<String, Value> = Map::new();
    for key in ["type", "text", "icon", "time", "end", "tagId", "mediaId"] {
        let v = match vbody.get(key) {
            Some(val) => val.clone(),
            None => existing.get(key).cloned().unwrap_or(Value::Null),
        };
        merged.insert(key.to_string(), v);
    }
    let updated = match repo::update_by_id(&conn, mark_id, &merged) {
        Ok(row) => row,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    // `if (body.time !== undefined && Number(body.time) !== Number(existing.time))
    //   deleteMarkGeneratedAsset(getDbPath(), markId)` — a moved mark invalidates
    // its generated thumbnail, so drop it from disk (best-effort, post-update).
    let existing_time = existing.get("time").cloned().unwrap_or(Value::Null);
    if time_in_body && js_number(&body_time) != js_number(&existing_time) {
        let lib_dir = Path::new(&q.path).parent().unwrap_or_else(|| Path::new(""));
        local_asset_cleanup::delete_mark_generated_asset(lib_dir, mark_id as i64);
    }

    // Node returns `updated` (the row). `update_by_id` binds the same id that
    // `find_by_id` just matched on one synchronous connection, so a non-match is
    // unreachable; keep a benign 200 for the impossible None.
    match updated {
        Some(row) => http::send_ok(&row),
        None => http::send_ok(&Value::Null),
    }
}

/// DELETE /api/Mark/:id
///
/// Controller: `markId = Number(req.params.id)`;
/// `permanent = String(req.query?.permanent || '') === '1' ||
/// Boolean(req.body?.permanent)`. The soft branch stamps `deletedAt`
/// (`softDeleteMark`); the permanent branch deletes the generated asset on disk
/// (`local_asset_cleanup`) then hard-deletes the row. Either way the response echoes the raw
/// `Number(req.params.id)` in `deletedIds` (never checking that a row matched)
/// and reports `softDeleted`.
pub async fn delete_one(
    AxPath(id): AxPath<String>,
    Query(q): Query<DeleteQuery>,
    body: Bytes,
) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete a mark");
    }
    // permanent = query.permanent === '1' || Boolean(body.permanent)
    let permanent_q = q.permanent.as_deref() == Some("1");
    let permanent_body = match parse_body(&body) {
        Value::Object(m) => js_boolean(m.get("permanent").unwrap_or(&Value::Null)),
        _ => false,
    };
    let permanent = permanent_q || permanent_body;

    let echo = js_number_to_value(&id);
    // The DB op binds Number(params.id); a NaN / non-integer id matches no row
    // (a no-op), exactly as SQLite does for Node's bound value.
    let row_id = number_id(&id);

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    if !permanent {
        if let Err(e) = entity_trash::soft_delete_mark(&conn, row_id) {
            return http::send_server_error(e.to_string());
        }
        return http::send_ok(&json!({ "deletedIds": [echo], "softDeleted": true }));
    }
    // permanent: `deleteMarkGeneratedAsset(getDbPath(), markId)` then
    // `marksRepo.deleteById(markId)`. The asset removal (keyed by the id) runs
    // first, matching Node's order; it is best-effort and never alters the body.
    if let Some(n) = row_id {
        let lib_dir = Path::new(&q.path).parent().unwrap_or_else(|| Path::new(""));
        local_asset_cleanup::delete_mark_generated_asset(lib_dir, n);
        if let Err(e) = repo::delete_by_id(&conn, n) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_ok(&json!({ "deletedIds": [echo], "softDeleted": false }))
}

// --- clips (POST /api/Mark/clips) ---------------------------------------------

/// Validate against `MarkClipsRequestSchema`:
///   tagId:     optionalCoercedNumber  (`z.coerce.number().optional()`)
///   markIds:   `z.array(z.coerce.number()).optional()`
///   sort:      `z.enum(['time','shuffle','selection']).optional()`
///   countOnly: optionalCoercedBoolean
///   limit:     optionalCoercedNumber
///   offset:    optionalCoercedNumber
/// plus `.passthrough()`. Issues follow object-key order (and element order
/// inside `markIds`). The returned map carries the coerced values the handler
/// then reads back, exactly as the controller reads the zod-parsed `req.body`.
fn validate_clips(body: Value) -> Result<Map<String, Value>, Issues> {
    let mut obj = match body {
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

    // tagId: optionalCoercedNumber
    if let Some(value) = obj.remove("tagId") {
        match coerce_number(&value) {
            Some(n) => {
                out.insert("tagId".into(), Value::Number(n));
            }
            None => issues.push(("tagId".into(), "Expected number, received nan".into())),
        }
    }

    // markIds: z.array(z.coerce.number()).optional()
    if let Some(value) = obj.remove("markIds") {
        match value {
            Value::Array(arr) => {
                let mut nums: Vec<Value> = Vec::with_capacity(arr.len());
                for (i, el) in arr.iter().enumerate() {
                    match coerce_number(el) {
                        Some(n) => nums.push(Value::Number(n)),
                        None => issues
                            .push((format!("markIds.{i}"), "Expected number, received nan".into())),
                    }
                }
                if issues.is_empty() {
                    out.insert("markIds".into(), Value::Array(nums));
                }
            }
            other => issues.push((
                "markIds".into(),
                format!("Expected array, received {}", type_name(&other)),
            )),
        }
    }

    // sort: z.enum(['time','shuffle','selection']).optional()
    if let Some(value) = obj.remove("sort") {
        match value {
            Value::String(ref s) if s == "time" || s == "shuffle" || s == "selection" => {
                out.insert("sort".into(), value);
            }
            Value::String(ref s) => issues.push((
                "sort".into(),
                format!(
                    "Invalid enum value. Expected 'time' | 'shuffle' | 'selection', received '{s}'"
                ),
            )),
            other => issues.push((
                "sort".into(),
                format!(
                    "Expected 'time' | 'shuffle' | 'selection', received {}",
                    type_name(&other)
                ),
            )),
        }
    }

    // countOnly: optionalCoercedBoolean
    if let Some(value) = obj.remove("countOnly") {
        match coerce_boolean(&value) {
            Some(b) => {
                out.insert("countOnly".into(), Value::Bool(b));
            }
            None => issues.push(("countOnly".into(), "Invalid input".into())),
        }
    }

    // limit / offset: optionalCoercedNumber
    for key in ["limit", "offset"] {
        if let Some(value) = obj.remove(key) {
            match coerce_number(&value) {
                Some(n) => {
                    out.insert(key.into(), Value::Number(n));
                }
                None => issues.push((key.into(), "Expected number, received nan".into())),
            }
        }
    }

    if !issues.is_empty() {
        return Err(issues);
    }

    // .passthrough(): keep remaining unknown keys unchanged.
    for (key, value) in obj.into_iter() {
        out.insert(key, value);
    }
    Ok(out)
}

/// POST /api/Mark/clips (validateBody(MarkClipsRequestSchema))
///
/// A read, so no `confirm=1` gate.
pub async fn get_clips(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let data = match validate_clips(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };

    // markIds = Array.isArray(body.markIds) ? body.markIds.map(Number).filter(finite>0) : []
    let mark_ids: Vec<f64> = match data.get("markIds") {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(Value::as_f64)
            .filter(|n| n.is_finite() && *n > 0.0)
            .collect(),
        _ => Vec::new(),
    };
    // tagId = Number(body.tagId) (absent -> NaN)
    let tag_id = data.get("tagId").and_then(Value::as_f64).unwrap_or(f64::NAN);
    let has_mark_ids = !mark_ids.is_empty();
    let has_tag_id = tag_id.is_finite() && tag_id > 0.0;
    if !has_mark_ids && !has_tag_id {
        return http::send_bad_request("tagId or markIds is required");
    }

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    let count = if has_mark_ids {
        repo::count_clips_by_mark_ids(&conn, &mark_ids)
    } else {
        repo::count_clips_by_tag_id(&conn, tag_id)
    };
    let count = match count {
        Ok(n) => n,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    // countOnly = Boolean(body.countOnly) (absent -> false)
    let count_only = data
        .get("countOnly")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if count_only {
        return http::send_ok(&json!({ "items": [], "count": count }));
    }

    let sort = match data.get("sort").and_then(Value::as_str) {
        Some("shuffle") => "shuffle",
        Some("selection") => "selection",
        _ => "time",
    };
    // limit/offset: Number(body.x); (finite && > 0) ? x : undefined
    let resolve = |key: &str| -> Option<f64> {
        data.get(key)
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite() && *n > 0.0)
    };
    let limit = resolve("limit");
    let offset = resolve("offset");

    let items = if has_mark_ids {
        repo::find_clips_by_mark_ids(&conn, &mark_ids, sort, limit, offset)
    } else {
        repo::find_clips_by_tag_id(&conn, tag_id, sort, limit, offset)
    };
    let items = match items {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    http::send_ok(&json!({ "items": items, "count": count }))
}

// --- by-path (POST /api/Mark/by-path) -----------------------------------------
//
// `findChaptersByPath` + its services (markChaptersForPath / markChapterTitle /
// stripHtml). A read, so no `confirm=1` gate. The route is
// `validateBody(PathPayloadSchema)` then the controller, so a non-string / empty
// `path` is a 400 validation error (Invalid request body) and a whitespace-only
// `path` passes validation but trims empty -> 400 `{message:"path is required"}`.
// `localeCompare` tie-break in `marksToChapters` is ICU/locale-dependent and NOT
// reproduced (code-point order instead); it only decides ordering between marks
// with an identical `time`.

/// `PathPayloadSchema` = `z.object({ path: z.string().min(1) })` (strips unknown
/// keys). Returns the validated `path` string, or the zod issues: a non-object
/// body -> `(root)` "Expected object…"; a missing `path` -> "Required"; a
/// non-string -> "Expected string, received <type>"; an empty string -> the
/// min(1) message.
fn validate_path_payload(body: Value) -> Result<String, Issues> {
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
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(path)
}

/// JS truthiness of a JSON value.
fn value_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `String(value)` for the value kinds these mark fields hold. The title fields
/// (`tag.name`, `text`, `type`) are TEXT columns, so in practice this is the
/// string itself; the numeric / bool branches mirror JS `String()` for the
/// defensive case of a non-text value stored in the column.
fn value_to_js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        Value::Bool(b) => if *b { "true" } else { "false" }.into(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(f) = n.as_f64() {
                if f.fract() == 0.0 && f.is_finite() && f.abs() < 9.007_199_254_740_992e15 {
                    (f as i64).to_string()
                } else {
                    f.to_string()
                }
            } else {
                "null".into()
            }
        }
        _ => String::new(),
    }
}

/// `Number(value)` for a stored mark cell (`time`): null -> 0, number as-is,
/// string via `Number()` semantics (empty -> 0, non-numeric -> NaN), else NaN.
fn js_number(v: &Value) -> f64 {
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => js_string_to_number(s).unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

/// `JSON.stringify(Number)` for a finite, >= 0 chapter time: an integral value
/// renders as an integer token, else a float.
fn finite_number_value(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 9.007_199_254_740_992e15 {
        Value::from(x as i64)
    } else {
        serde_json::Number::from_f64(x)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

/// `stripHtmlTags(value)` (shared/stripHtml.ts): drop every `<[^>]*>` tag span
/// (replaced by a space), then collapse every run of JS `\s` whitespace to a
/// single space and trim. An unclosed `<` (no later `>`) is kept verbatim, as
/// the regex requires a closing `>`.
fn strip_html_tags(value: &str) -> String {
    // /<[^>]*>/g -> ' '
    let chars: Vec<char> = value.chars().collect();
    let mut stripped = String::with_capacity(value.len());
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '<' {
            if let Some(close) = chars[i + 1..].iter().position(|&c| c == '>') {
                stripped.push(' ');
                i = i + 1 + close + 1;
                continue;
            }
        }
        stripped.push(chars[i]);
        i += 1;
    }
    // /\s+/g -> ' ' then trim(): splitting on JS whitespace and dropping empty
    // segments collapses runs and strips the leading/trailing ones in one pass.
    stripped
        .split(paths::is_js_whitespace)
        .filter(|seg| !seg.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `str.charAt(0).toUpperCase() + str.slice(1)` for the lowercased `type`
/// fallback. Operates on Unicode scalars (identical to JS for a BMP first
/// character); a non-BMP first character — where JS `charAt(0)` yields a lone
/// surrogate — is not reproduced, but mark `type` values are short ASCII tokens.
fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// `chapterTitleFromMark(mark)` (api/services/markChapterTitle.ts) over a
/// `findAllForVideo` row (`tag.name` is flattened; `mark.tag` is absent).
fn chapter_title_from_mark(m: &Map<String, Value>) -> String {
    // tagName = mark['tag.name'] || mark.tag?.name
    if let Some(v) = m.get("tag.name") {
        if value_truthy(v) {
            return strip_html_tags(&value_to_js_string(v));
        }
    }
    if let Some(Value::Object(tag)) = m.get("tag") {
        if let Some(v) = tag.get("name") {
            if value_truthy(v) {
                return strip_html_tags(&value_to_js_string(v));
            }
        }
    }

    // type = String(mark.type || '').toLowerCase()
    let type_str = match m.get("type") {
        Some(v) if value_truthy(v) => value_to_js_string(v),
        _ => String::new(),
    };
    let type_lc = type_str.to_lowercase();

    if type_lc == "favorite" {
        return "Favorite".into();
    }
    if type_lc == "bookmark" {
        let text = match m.get("text") {
            Some(t) if value_truthy(t) => strip_html_tags(&value_to_js_string(t)),
            _ => String::new(),
        };
        return if text.is_empty() {
            "Bookmark".into()
        } else {
            text
        };
    }
    if let Some(t) = m.get("text") {
        if value_truthy(t) {
            let text = strip_html_tags(&value_to_js_string(t));
            if !text.is_empty() {
                return text;
            }
        }
    }
    let tag_id_truthy = m.get("tagId").map(value_truthy).unwrap_or(false);
    if type_lc == "meta" || tag_id_truthy {
        return "Mark".into();
    }
    if !type_lc.is_empty() {
        return capitalize_first(&type_lc);
    }
    "Mark".into()
}

/// `marksToChapters(marks)`: each mark with a finite, >= 0 `time` becomes
/// `{ title, time }`, sorted by `time` then title. The `time`-tie title sort is
/// `localeCompare` in Node (ICU, locale-dependent) — reproduced here with a
/// code-point comparison, which only diverges when two marks share a `time`.
pub(crate) fn marks_to_chapters(marks: &[Value]) -> Value {
    let mut items: Vec<(f64, String)> = Vec::new();
    for mark in marks {
        if let Value::Object(m) = mark {
            let time = js_number(m.get("time").unwrap_or(&Value::Null));
            if !time.is_finite() || time < 0.0 {
                continue;
            }
            items.push((time, chapter_title_from_mark(m)));
        }
    }
    // Array.prototype.sort is stable; `a.time - b.time || a.title.localeCompare`.
    items.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.cmp(&b.1))
    });
    let arr: Vec<Value> = items
        .into_iter()
        .map(|(time, title)| {
            let mut o = Map::new();
            o.insert("title".into(), Value::String(title));
            o.insert("time".into(), finite_number_value(time));
            Value::Object(o)
        })
        .collect();
    Value::Array(arr)
}

/// `{ found:false, mediaId:null, path:null, chapters:[] }`, key order preserved.
fn chapters_not_found() -> Value {
    let mut m = Map::new();
    m.insert("found".into(), Value::Bool(false));
    m.insert("mediaId".into(), Value::Null);
    m.insert("path".into(), Value::Null);
    m.insert("chapters".into(), Value::Array(Vec::new()));
    Value::Object(m)
}

/// `resolveMarkChaptersForPath(db, rawPath)`: strip any `file:` URL, build the
/// NFC/NFD + slash lookup variants, find the media row, and project its chapters.
/// A media row with a falsy `id` is treated as not found, exactly as Node's
/// `if (!medium?.id)` does.
pub(crate) fn resolve_mark_chapters_for_path(
    conn: &rusqlite::Connection,
    raw_path: &str,
) -> rusqlite::Result<Value> {
    let cleaned = paths::strip_file_url(raw_path);
    let variants = paths::build_path_lookup_variants(&cleaned);
    if variants.is_empty() {
        return Ok(chapters_not_found());
    }
    let medium = match media::find_by_path_variants(conn, &variants)? {
        Some(m) => m.as_object().cloned().unwrap_or_default(),
        None => return Ok(chapters_not_found()),
    };
    let id_v = match medium.get("id") {
        Some(v) if value_truthy(v) => v.clone(),
        _ => return Ok(chapters_not_found()),
    };
    // findAllForVideo(medium.id). The id column is an integer; a defensive
    // non-integer binds a value matching no mark row.
    let marks = match id_v.as_i64() {
        Some(n) => repo::find_all_for_video(conn, n)?,
        None => Value::Array(Vec::new()),
    };
    let marks_arr = marks.as_array().cloned().unwrap_or_default();
    // medium.path ?? null
    let path_val = match medium.get("path") {
        Some(v) if !v.is_null() => v.clone(),
        _ => Value::Null,
    };
    let mut out = Map::new();
    out.insert("found".into(), Value::Bool(true));
    out.insert("mediaId".into(), id_v);
    out.insert("path".into(), path_val);
    out.insert("chapters".into(), marks_to_chapters(&marks_arr));
    Ok(Value::Object(out))
}

/// POST /api/Mark/by-path (validateBody(PathPayloadSchema))
///
/// Controller: `pathValue = String(req.body?.path || '').trim()`; empty ->
/// 400 `{message:"path is required"}`; else `resolveMarkChaptersForPath` -> 200.
/// A read, so no `confirm=1` gate.
pub async fn find_chapters_by_path(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let path_value = match validate_path_payload(parse_body(&body)) {
        Ok(p) => p,
        Err(issues) => return http::send_validation_error(issues),
    };
    // String(req.body?.path || '').trim()
    let trimmed = paths::js_trim(&path_value);
    if trimmed.is_empty() {
        return http::send_bad_request("path is required");
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match resolve_mark_chapters_for_path(&conn, trimmed) {
        Ok(result) => http::send_ok(&result),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

// --- trash (GET /api/Mark/trash, POST /api/Mark/trash/restore) ----------------
//
// The trash endpoints, mirroring Media's. `purge` / `purgeExpired` delete each
// target's generated thumbnail on disk (best-effort — it never touches the DB or
// the returned JSON) before hard-deleting the row.

#[derive(Deserialize)]
pub struct TrashListQuery {
    pub path: String,
    pub limit: Option<String>,
}

/// Controller: `const limit = Number(req.query?.limit); listTrashMarks(db,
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

/// GET /api/Mark/trash (validateQuery(MediaTrashListQuerySchema))
///
/// A read, so no `confirm=1` gate. The schema is `{ limit: number|string
/// optional }.passthrough()`, which a single-valued query string always
/// satisfies, so no explicit query validation is reproduced here.
pub async fn list_trash(Query(q): Query<TrashListQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let limit = resolve_trash_limit(q.limit.as_deref());
    let items = match entity_trash::list_trash_marks(&conn, limit) {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let count = match entity_trash::count_trash_marks(&conn) {
        Ok(n) => n,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    http::send_ok(&json!({
        "items": items,
        "count": count,
        "retentionDays": entity_trash::ENTITY_TRASH_RETENTION_DAYS,
    }))
}

/// POST /api/Mark/trash/restore (validateBody(MediaTrashIdsRequestSchema))
///
/// Controller: `ids = (body.ids || []).map(Number).filter(n => isFinite(n) &&
/// n > 0)`, then `restoreTrashMarks(db, ids)`.
pub async fn restore_trash(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("restore marks from trash");
    }
    let ids = match validate_trash_ids(parse_body(&body)) {
        Ok(v) => usable_ids(&v),
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match entity_trash::restore_trash_marks(&conn, &ids) {
        Ok(restored) => http::send_ok(&json!({ "restoredIds": restored })),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

// --- purge (POST /api/Mark/trash/purge, /api/Mark/trash/purgeExpired) ----------
//
// Unlike the tag purge, a mark purge has no cascade: for each still-trashed
// target it deletes the generated asset on disk (best-effort — no DB effect) and
// hard-deletes the row, in `getTrashedMarksForPurge` order, collecting the ids.

/// `purgeTrashedMarkIds(ids)`: for each id that exists and is still in trash (in
/// SQLite result order), delete its generated thumbnail from disk
/// (`deleteMarkGeneratedAsset(dbPath, id)`, best-effort) and hard-delete the row,
/// recording the id.
fn purge_trashed_mark_ids(
    conn: &rusqlite::Connection,
    lib_dir: &Path,
    ids: &[i64],
) -> rusqlite::Result<Vec<i64>> {
    let targets = entity_trash::get_trashed_marks_for_purge(conn, ids)?;
    let mut deleted_ids: Vec<i64> = Vec::new();
    for target_id in targets {
        // deleteMarkGeneratedAsset(getDbPath(), target_id) then hard-delete the row.
        local_asset_cleanup::delete_mark_generated_asset(lib_dir, target_id);
        repo::delete_by_id(conn, target_id)?;
        deleted_ids.push(target_id);
    }
    Ok(deleted_ids)
}

/// POST /api/Mark/trash/purge (validateBody(MediaTrashIdsRequestSchema))
///
/// Controller: `ids = (body.ids || []).map(Number).filter(finite>0)`, then
/// `purgeTrashedMarkIds(ids)` -> `{ deletedIds }`.
pub async fn purge_trash(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("purge marks from trash");
    }
    let ids = match validate_trash_ids(parse_body(&body)) {
        Ok(v) => usable_ids(&v),
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let lib_dir = Path::new(&q.path).parent().unwrap_or_else(|| Path::new(""));
    match purge_trashed_mark_ids(&conn, lib_dir, &ids) {
        Ok(deleted) => http::send_ok(&json!({ "deletedIds": deleted })),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/Mark/trash/purgeExpired (no body validation)
///
/// Controller: `ids = listExpiredMarkIds(db)`, then `purgeTrashedMarkIds(ids)`
/// -> `{ deletedIds }`.
pub async fn purge_expired_trash(Query(q): Query<WriteQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("purge expired marks from trash");
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let ids = match entity_trash::list_expired_mark_ids(&conn) {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let lib_dir = Path::new(&q.path).parent().unwrap_or_else(|| Path::new(""));
    match purge_trashed_mark_ids(&conn, lib_dir, &ids) {
        Ok(deleted) => http::send_ok(&json!({ "deletedIds": deleted })),
        Err(e) => http::send_server_error(e.to_string()),
    }
}
