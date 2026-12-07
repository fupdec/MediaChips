//! Tag controller — the self-contained subset of
//! `api/controllers/Tag.controller.ts` and its routes:
//!
//!   GET /api/Tag/count                getCount           -> {count}
//!   GET /api/Tag/:id/assignmentCounts getAssignmentCounts-> {media, tags}
//!   GET /api/Tag/:id                  findOne            -> row | null
//!   GET /api/Tag                      getAll             -> catalog row[]
//!   PUT /api/Tag/:id                  update             -> [1]
//!
//!   GET  /api/Tag/:id/cooccurring     getCooccurring     -> tag row[]
//!   GET  /api/Tag/trash               listTrash          -> {items,count,retentionDays}
//!   POST /api/Tag/trash/restore       restoreTrash       -> {restoredIds}
//!   POST /api/Tag/trash/purge         purgeTrash         -> {deletedIds}
//!   POST /api/Tag/trash/purgeExpired  purgeExpiredTrash  -> {deletedIds}
//!
//!   POST /api/Tag                     create             -> created tag row[]
//!   POST /api/Tag/duplicate           duplicate          -> {tag, copied}
//!   POST /api/Tag/merge               merge              -> {survivor, deletedIds, migrated}
//!   POST /api/Tag/moveToCategory      moveToCategory     -> {movedIds, mergedIds, targetMetaId, survivors}
//!   POST /api/Tag/deleteOne           deleteOne          -> {deletedIds, softDeleted}
//!
//!   POST /api/Tag/items              getAllForItems     -> items payload
//!   POST /api/Tag/thumbs             getThumbs          -> {thumbs}
//!
//! `deleteOne`'s and the two purge routes' permanent-branch disk cleanup
//! (`deleteTagGeneratedAssets`) is now wired via
//! `local_asset_cleanup::delete_tag_generated_assets` (best-effort; it never
//! touches the DB or the returned result). `deleteOne` ports both the soft and
//! permanent branches in full (soft rename + mark/child cascade; permanent mark
//! conversion + asset cleanup + hard delete), and `purgeTrash` /
//! `purgeExpiredTrash` port the full `purgeTrashedTagIds` loop (mark conversion +
//! asset cleanup + hard delete per trashed/expired id). `merge` now also deletes
//! each merged-away source tag's images after the transaction
//! (`deleteTagGeneratedAssets`, best-effort). `moveToCategory` replays the move's
//! asset plan after commit: `moveTagAssetsBetweenCategories` per source category,
//! then `deleteTagGeneratedAssets` for each merged-away tag (best-effort).
//! The trash routes reuse `MediaTrashListQuerySchema` /
//! `MediaTrashIdsRequestSchema` exactly as Media's do. Validation for update
//! reproduces `EntityUpdateRequestSchema`; create / duplicate reproduce
//! `CreateTagsRequestSchema` / `DuplicateTagRequestSchema`. `create` resolves the
//! default tag category and asserts each target is a tag leaf (via the
//! category-tree service) exactly as the Node controller's transaction does.
//! Writes keep the `confirm=1` gate.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::controllers::join_common::Issues;
use crate::controllers::trash_common::{usable_ids, validate_trash_ids};
use crate::db;
use crate::http;
use crate::repositories::tag_category_tree::{self, TreeErr};
use crate::repositories::tag_merge::{self, MergeErr};
use crate::repositories::tag_move_to_category::{self, MoveErr};
use crate::repositories::{entity_trash, marks, tags};
use crate::services::local_asset_cleanup;
use crate::validation::{
    coerce_boolean, coerce_number, js_boolean, js_id_string, js_number_to_string, js_string_to_number,
    number_id, order_like_js_object, type_name,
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

#[derive(Deserialize)]
pub struct CooccurQuery {
    pub path: String,
    #[serde(rename = "mediaTypeId")]
    pub media_type_id: Option<String>,
}

#[derive(Deserialize)]
pub struct TrashListQuery {
    pub path: String,
    pub limit: Option<String>,
}

/// `Number(req.query.limit)` with the `Number.isFinite` guard, falling back to
/// 200 (the Node default) on absent / unparseable / non-finite.
fn resolve_trash_limit(raw: Option<&str>) -> f64 {
    match raw {
        Some(s) => match js_string_to_number(s) {
            Some(n) if n.is_finite() => n,
            _ => 200.0,
        },
        None => 200.0,
    }
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

// --- items (POST /api/Tag/items) ------------------------------------------

/// `Number(v)` for the controller-level body normalization (null/"" → 0,
/// numeric string → value, non-numeric → NaN). Matches Media's `body_number`.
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

/// POST /api/Tag/items — `getAllForItems`. No zod validation (Node reads the
/// body directly). A pure-DB read: no `confirm=1` gate.
pub async fn get_all_for_items(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);

    // metaId = Number(body.metaId); require finite (Number(undefined) = NaN).
    let meta_id_num = match body.get("metaId") {
        None => f64::NAN,
        Some(v) => body_number(v),
    };
    if !meta_id_num.is_finite() {
        return http::send_bad_request("metaId is required");
    }

    // ids = Array.isArray(body.ids) ? body.ids.map(Number).filter(isFinite) : [].
    let ids: Vec<Value> = match body.get("ids") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|v| {
                let n = body_number(v);
                if n.is_finite() {
                    Some(crate::services::media_items_loader::js_number_from_f64(n))
                } else {
                    None
                }
            })
            .collect(),
        _ => Vec::new(),
    };

    // filters: body.filters ?? [] (?? skips only null/undefined).
    let filters = match body.get("filters") {
        Some(v) if !v.is_null() => v.clone(),
        _ => Value::Array(Vec::new()),
    };
    let filters_join = if body.get("filtersJoin") == Some(&Value::String("or".to_string())) {
        "or"
    } else {
        "and"
    };
    // sortBy / direction: body.X ?? default.
    let sort_by = match body.get("sortBy") {
        Some(v) if !v.is_null() => v.clone(),
        _ => Value::String("id".to_string()),
    };
    let direction = match body.get("direction") {
        Some(v) if !v.is_null() => v.clone(),
        _ => Value::String("desc".to_string()),
    };
    // find_duplicates: body.find_duplicates ?? false.
    let find_duplicates = match body.get("find_duplicates") {
        Some(v) if !v.is_null() => v.clone(),
        _ => Value::Bool(false),
    };
    // page = Number(body.page) || 1.
    let page = {
        let p = match body.get("page") {
            None => f64::NAN,
            Some(v) => body_number(v),
        };
        if p.is_finite() && p != 0.0 {
            p
        } else {
            1.0
        }
    };
    // limit = Number(body.limit) > 0 ? Number(body.limit) : null.
    let limit_value = {
        let l = match body.get("limit") {
            None => f64::NAN,
            Some(v) => body_number(v),
        };
        if l > 0.0 {
            crate::services::media_items_loader::js_number_from_f64(l)
        } else {
            Value::Null
        }
    };
    let skip_totals = body.get("skipTotals") == Some(&Value::Bool(true));
    let group_by = body.get("groupBy").cloned().unwrap_or(Value::Null);

    let mut options = Map::new();
    options.insert(
        "metaId".into(),
        crate::services::media_items_loader::js_number_from_f64(meta_id_num),
    );
    options.insert("ids".into(), Value::Array(ids));
    options.insert("filters".into(), filters);
    options.insert("filtersJoin".into(), Value::String(filters_join.into()));
    options.insert("sortBy".into(), sort_by);
    options.insert("direction".into(), direction);
    options.insert("find_duplicates".into(), find_duplicates);
    options.insert(
        "page".into(),
        crate::services::media_items_loader::js_number_from_f64(page),
    );
    options.insert("limit".into(), limit_value);
    options.insert("skipTotals".into(), Value::Bool(skip_totals));
    // search: typeof body.search === 'string' ? body.search
    //         : (typeof body.query === 'string' ? body.query : undefined).
    if let Some(Value::String(s)) = body.get("search") {
        options.insert("search".into(), Value::String(s.clone()));
    } else if let Some(Value::String(s)) = body.get("query") {
        options.insert("search".into(), Value::String(s.clone()));
    }
    // namePrefix / colorFilter: typeof body.X === 'string' ? body.X : undefined.
    if let Some(Value::String(s)) = body.get("namePrefix") {
        options.insert("namePrefix".into(), Value::String(s.clone()));
    }
    if let Some(Value::String(s)) = body.get("colorFilter") {
        options.insert("colorFilter".into(), Value::String(s.clone()));
    }
    options.insert("groupBy".into(), group_by);

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match crate::services::tag_items_loader::load_tag_items(&conn, &Value::Object(options)) {
        Ok(result) => http::send_ok(&result),
        Err(e) => http::send_server_error(e),
    }
}

// --- thumbs (POST /api/Tag/thumbs) ----------------------------------------

/// `TagThumbsRequestSchema`:
///   `{ metaId: z.union([z.number(), z.string()]),
///      ids: z.array(z.union([z.number(), z.string()])).optional(),
///      types: z.array(z.string()).optional() }.passthrough()`.
/// Returns `(metaId raw value, ids, types)` on success. `metaId` is required: a
/// missing or wrong-typed value is a union failure (`"Invalid input"`). Issue
/// order follows the schema shape (metaId, ids, types). The `filter(Boolean)` /
/// `Number(metaId)` / default-types controller derivation is left to the handler.
fn validate_thumbs(body: Value) -> Result<(Value, Vec<Value>, Vec<String>), Issues> {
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

    // metaId: z.union([z.number(), z.string()]) — required. Missing or any other
    // type is a union failure -> "Invalid input".
    match obj.get("metaId") {
        Some(Value::Number(_)) | Some(Value::String(_)) => {}
        _ => issues.push(("metaId".into(), "Invalid input".into())),
    }

    // ids: z.array(z.union([z.number(), z.string()])).optional() (not nullable).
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

    // types: z.array(z.string()).optional() (not nullable).
    match obj.get("types") {
        None => {}
        Some(Value::Array(items)) => {
            for (i, item) in items.iter().enumerate() {
                if !matches!(item, Value::String(_)) {
                    issues.push((
                        format!("types.{i}"),
                        format!("Expected string, received {}", type_name(item)),
                    ));
                }
            }
        }
        Some(other) => issues.push((
            "types".into(),
            format!("Expected array, received {}", type_name(other)),
        )),
    }

    if !issues.is_empty() {
        return Err(issues);
    }

    let meta_id = obj.get("metaId").cloned().unwrap_or(Value::Null);
    // ids = Array.isArray(body.ids) ? body.ids.filter(Boolean) : [].
    let ids: Vec<Value> = match obj.get("ids") {
        Some(Value::Array(items)) => items.iter().filter(|v| js_boolean(v)).cloned().collect(),
        _ => Vec::new(),
    };
    // types = Array.isArray(body.types) && body.types.length ? body.types : [defaults].
    let types: Vec<String> = match obj.get("types") {
        Some(Value::Array(items)) if !items.is_empty() => items
            .iter()
            .map(|v| match v {
                Value::String(s) => s.clone(),
                _ => String::new(),
            })
            .collect(),
        _ => ["main", "avatar", "alt", "custom1", "custom2"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
    };
    Ok((meta_id, ids, types))
}

/// POST /api/Tag/thumbs — `getThumbs`. Reads `<db dir>/meta/<metaId>/<id>_<type>.jpg`
/// for each requested id × type and returns `{ thumbs: { <id>: { <type>: dataUrl } } }`.
/// The DB directory is the parent of the sqlite file (Node `db.path`). A pure
/// filesystem read: it never opens the database, so there is no `confirm` gate.
/// `metaId` is coerced with JS `Number(...)`; a non-finite result is a 400
/// (`metaId is required`) exactly as the Node controller guards.
pub async fn get_thumbs(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let (meta_id_raw, ids, types) = match validate_thumbs(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };

    // metaId = Number(body.metaId); Number.isFinite guard.
    let meta_id_num = body_number(&meta_id_raw);
    if !meta_id_num.is_finite() {
        return http::send_bad_request("metaId is required");
    }
    let meta_seg = js_number_to_string(meta_id_num);

    let sqlite = std::path::Path::new(&q.path);
    let lib_dir = sqlite.parent().unwrap_or_else(|| std::path::Path::new(""));
    let meta_dir = lib_dir.join("meta").join(&meta_seg);

    let mut thumbs = Map::new();
    for id in &ids {
        let id_str = js_id_string(id);
        let mut tag_thumbs = Map::new();
        for ty in &types {
            let file_name = format!("{id_str}_{ty}.jpg");
            let file_path = meta_dir.join(&file_name);
            if let Some(data_url) =
                crate::services::thumb_encoding::read_image_as_data_url(&file_path)
            {
                tag_thumbs.insert(ty.clone(), Value::String(data_url));
            }
        }
        // `Object.keys(tagThumbs).length ? [String(id), tagThumbs] : null` — an id
        // with no readable type is omitted. `thumbs[String(id)] = tagThumbs`.
        if !tag_thumbs.is_empty() {
            thumbs.insert(id_str, Value::Object(order_like_js_object(tag_thumbs)));
        }
    }
    let thumbs = order_like_js_object(thumbs);
    http::send_ok(&json!({ "thumbs": Value::Object(thumbs) }))
}

// --- validation (EntityUpdateRequestSchema) -------------------------------

const KNOWN: &[&str] = &[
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

fn validate_update(body: Value) -> Result<Map<String, Value>, Issues> {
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
        if !KNOWN.contains(&k.as_str()) {
            out.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(out)
}

/// Map a `TagCategoryTreeError` (HttpError subclass) to its response:
/// `res.status(status).send({ message, ...(code ? {code} : {}) })`.
fn tree_err_response(err: TreeErr) -> Response {
    match err {
        TreeErr::Http { status, message, code } => {
            let code_status = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_REQUEST);
            let body = match code {
                Some(c) => json!({ "message": message, "code": c }),
                None => json!({ "message": message }),
            };
            http::send_json(code_status, &body)
        }
        TreeErr::Db(e) => http::send_server_error(e.to_string()),
    }
}

// --- validation (CreateTagsRequestSchema) ---------------------------------

const CREATE_KNOWN: &[&str] = &["name", "metaId", "color", "synonyms"];

/// `z.array(CreateTagItemRequestSchema).min(1)` where each item is
/// `z.object({ name: z.string().min(1), metaId: optionalNullableCoercedNumber,
/// color: z.string().optional(), synonyms: z.string().optional() }).passthrough()`.
/// Returns the parsed items (schema keys coerced, extras passed through); the
/// controller then resolves `metaId` and sets `name` / `parentTagId`.
fn validate_create(body: Value) -> Result<Vec<Map<String, Value>>, Issues> {
    let arr = match body {
        Value::Array(a) => a,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected array, received {}", type_name(&other)),
            )])
        }
    };
    if arr.is_empty() {
        return Err(vec![(
            "(root)".into(),
            "Array must contain at least 1 element(s)".into(),
        )]);
    }
    let mut issues: Issues = Vec::new();
    let mut items: Vec<Map<String, Value>> = Vec::new();
    for (i, el) in arr.iter().enumerate() {
        let obj = match el {
            Value::Object(m) => m,
            other => {
                issues.push((
                    format!("{}", i),
                    format!("Expected object, received {}", type_name(other)),
                ));
                continue;
            }
        };
        let mut out: Map<String, Value> = Map::new();
        // name: z.string().min(1)
        match obj.get("name") {
            None => issues.push((format!("{}.name", i), "Required".into())),
            Some(Value::String(s)) => {
                if s.is_empty() {
                    issues.push((
                        format!("{}.name", i),
                        "String must contain at least 1 character(s)".into(),
                    ));
                } else {
                    out.insert("name".into(), Value::String(s.clone()));
                }
            }
            Some(other) => issues.push((
                format!("{}.name", i),
                format!("Expected string, received {}", type_name(other)),
            )),
        }
        // metaId: preprocess(null -> undefined) then z.coerce.number().optional()
        match obj.get("metaId") {
            None | Some(Value::Null) => {}
            Some(v) => match coerce_number(v) {
                Some(n) => {
                    out.insert("metaId".into(), Value::Number(n));
                }
                None => issues.push((
                    format!("{}.metaId", i),
                    "Expected number, received nan".into(),
                )),
            },
        }
        // color: z.string().optional()
        match obj.get("color") {
            None => {}
            Some(Value::String(s)) => {
                out.insert("color".into(), Value::String(s.clone()));
            }
            Some(other) => issues.push((
                format!("{}.color", i),
                format!("Expected string, received {}", type_name(other)),
            )),
        }
        // synonyms: z.string().optional()
        match obj.get("synonyms") {
            None => {}
            Some(Value::String(s)) => {
                out.insert("synonyms".into(), Value::String(s.clone()));
            }
            Some(other) => issues.push((
                format!("{}.synonyms", i),
                format!("Expected string, received {}", type_name(other)),
            )),
        }
        // .passthrough(): keep unknown keys
        for (k, v) in obj {
            if !CREATE_KNOWN.contains(&k.as_str()) {
                out.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        items.push(out);
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(items)
}

// --- validation (DuplicateTagRequestSchema) -------------------------------

/// `z.object({ id: z.union([z.number(), z.string()]), name:
/// z.string().nullable().optional() })` (no passthrough). Returns
/// `(Number(body.id), name)` — the controller passes these straight to
/// `duplicateTag`.
fn validate_duplicate(body: Value) -> Result<(f64, Option<Value>), Issues> {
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
    // id: z.union([z.number(), z.string()]) — anything else (incl. absent) is
    // "Invalid input".
    let id_val = obj.get("id");
    if !matches!(id_val, Some(Value::Number(_)) | Some(Value::String(_))) {
        issues.push(("id".into(), "Invalid input".into()));
    }
    // name: z.string().nullable().optional()
    let mut name_out: Option<Value> = None;
    match obj.get("name") {
        None => {}
        Some(Value::String(s)) => name_out = Some(Value::String(s.clone())),
        Some(Value::Null) => name_out = Some(Value::Null),
        Some(other) => issues.push((
            "name".into(),
            format!("Expected string, received {}", type_name(other)),
        )),
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    // id_num = Number(body.id)
    let id_num = match id_val {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => js_string_to_number(s).unwrap_or(f64::NAN),
        _ => f64::NAN,
    };
    Ok((id_num, name_out))
}

// --- validation (DeleteEntityOneRequestSchema) ----------------------------
// `z.object({ id: z.union([z.number(), z.string()]),
//             metaId: z.union([z.number(), z.string()]).nullable().optional(),
//             with_file: z.boolean().optional(),
//             permanent: z.boolean().optional(),
//             delete_zip_gallery: z.boolean().optional(),
//             delete_zip_file: z.boolean().optional(),
//             path: z.string().nullable().optional(),
//             type: z.string().nullable().optional() }).passthrough()`.
// Field order (id, metaId, with_file, permanent, delete_zip_gallery,
// delete_zip_file, path, type) drives issue order. Known fields are plain
// (never coerced), so a passing parse returns the body object unchanged; the
// controller reads `id` / `metaId` / `permanent` straight off it.

const DELETE_ONE_KNOWN: &[&str] = &[
    "id", "metaId", "with_file", "permanent", "delete_zip_gallery", "delete_zip_file", "path",
    "type",
];

/// z.boolean().optional(): present non-boolean (null included) -> invalid_type.
fn v_boolean_opt(obj: &Map<String, Value>, key: &str, issues: &mut Issues) {
    if let Some(v) = obj.get(key) {
        if !matches!(v, Value::Bool(_)) {
            issues.push((
                key.into(),
                format!("Expected boolean, received {}", type_name(v)),
            ));
        }
    }
}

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
    // id: z.union([number, string]) (required). Missing/other -> "Invalid input".
    if !matches!(obj.get("id"), Some(Value::Number(_)) | Some(Value::String(_))) {
        issues.push(("id".into(), "Invalid input".into()));
    }
    // metaId: z.union([number, string]).nullable().optional(). Absent/null OK; a
    // wrong-typed present value fails the union -> "Invalid input".
    match obj.get("metaId") {
        None | Some(Value::Null) | Some(Value::Number(_)) | Some(Value::String(_)) => {}
        Some(_) => issues.push(("metaId".into(), "Invalid input".into())),
    }
    v_boolean_opt(&obj, "with_file", &mut issues);
    v_boolean_opt(&obj, "permanent", &mut issues);
    v_boolean_opt(&obj, "delete_zip_gallery", &mut issues);
    v_boolean_opt(&obj, "delete_zip_file", &mut issues);
    // path / type: z.string().nullable().optional().
    {
        let mut scratch = Map::new();
        v_string_nullable(&obj, "path", &mut scratch, &mut issues);
        v_string_nullable(&obj, "type", &mut scratch, &mut issues);
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    // .passthrough(): the parsed object is the input (no coercion on known fields).
    let _ = DELETE_ONE_KNOWN; // documents the schema's known keys
    Ok(obj)
}

// --- handlers -------------------------------------------------------------

/// GET /api/Tag/count
pub async fn get_count(Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match tags::count_all(&conn) {
        Ok(n) => http::send_ok(&json!({ "count": n })),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/Tag
pub async fn get_all(Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match tags::find_all_catalog(&conn) {
        Ok(data) => http::send_ok(&data),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/Tag/:id
pub async fn find_one(AxPath(id): AxPath<String>, Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let data = match number_id(&id) {
        Some(n) => match tags::find_by_id(&conn, n) {
            Ok(v) => v.unwrap_or(Value::Null),
            Err(e) => return http::send_server_error(e.to_string()),
        },
        None => Value::Null,
    };
    http::send_ok(&data)
}

/// GET /api/Tag/:id/assignmentCounts
pub async fn get_assignment_counts(AxPath(id): AxPath<String>, Query(q): Query<PathQuery>) -> Response {
    // tagId = Number(req.params.id); require finite > 0.
    let tag_id = js_string_to_number(&id).unwrap_or(f64::NAN);
    if !tag_id.is_finite() || tag_id <= 0.0 {
        return http::send_bad_request("tag id is required");
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match tags::count_assignments(&conn, tag_id) {
        Ok(data) => http::send_ok(&data),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// PUT /api/Tag/:id (EntityUpdateRequestSchema)
pub async fn update(AxPath(id): AxPath<String>, Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update a tag");
    }
    let mut data = match validate_update(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    // Controller: strip `silent` (option) and `parentTagId` (never updated here).
    let silent = matches!(data.remove("silent"), Some(Value::Bool(true)));
    data.remove("parentTagId");

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    if let Some(n) = number_id(&id) {
        if let Err(e) = tags::update_by_id(&conn, n, &data, silent) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_ok(&json!([1]))
}

/// GET /api/Tag/:id/cooccurring
pub async fn get_cooccurring(AxPath(id): AxPath<String>, Query(q): Query<CooccurQuery>) -> Response {
    // tagId = Number(req.params.id); require finite > 0.
    let tag_id = js_string_to_number(&id).unwrap_or(f64::NAN);
    if !tag_id.is_finite() || tag_id <= 0.0 {
        return http::send_bad_request("tag id is required");
    }
    // mediaTypeId = (raw != null && raw !== '') ? Number(raw) : null; NaN -> 400.
    let media_type_id = match q.media_type_id.as_deref() {
        None | Some("") => None,
        Some(s) => {
            let n = js_string_to_number(s).unwrap_or(f64::NAN);
            if !n.is_finite() {
                return http::send_bad_request("mediaTypeId must be a number");
            }
            Some(n)
        }
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match tags::find_cooccurring_tags(&conn, tag_id, media_type_id) {
        Ok(data) => http::send_ok(&data),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/Tag/trash (validateQuery(MediaTrashListQuerySchema))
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
    let items = match entity_trash::list_trash_tags(&conn, limit) {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let count = match entity_trash::count_trash_tags(&conn) {
        Ok(n) => n,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    http::send_ok(&json!({
        "items": items,
        "count": count,
        "retentionDays": entity_trash::ENTITY_TRASH_RETENTION_DAYS,
    }))
}

/// POST /api/Tag/trash/restore (validateBody(MediaTrashIdsRequestSchema))
pub async fn restore_trash(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("restore tags from trash");
    }
    let ids = match validate_trash_ids(parse_body(&body)) {
        Ok(v) => usable_ids(&v),
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match entity_trash::restore_trash_tags(&conn, &ids) {
        Ok(restored) => http::send_ok(&json!({ "restoredIds": restored })),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/Tag (validateBody(CreateTagsRequestSchema))
///
/// Resolves each item's `metaId` (falling back to the default tag category),
/// rejects when none can be resolved, asserts every target is a tag leaf, then
/// bulk-inserts. Mirrors the Node controller's transaction + `bulkCreate`.
pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create tags");
    }
    let mut items = match validate_create(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // findDefaultTagCategoryId(db.sqlite); a failure here maps to the catch
    // fallback, like any non-HttpError thrown inside the controller's try.
    let default_meta = match tags::find_default_tag_category_id(&conn) {
        Ok(v) => v,
        Err(_) => return http::send_server_error("Some error occurred while performing query."),
    };
    // Per item: requested = Number(item.metaId); metaId = finite && > 0 ?
    // requested : defaultMetaId; then { ...item, name: String(name ?? ''),
    // metaId: metaId > 0 ? metaId : null, parentTagId: null }.
    for item in items.iter_mut() {
        let requested = item.get("metaId").and_then(Value::as_f64).unwrap_or(f64::NAN);
        let resolved: Option<i64> = if requested.is_finite() && requested > 0.0 {
            Some(requested as i64)
        } else {
            default_meta
        };
        let final_meta: Option<i64> = match resolved {
            Some(m) if (m as f64) > 0.0 => Some(m),
            _ => None,
        };
        let name = item.get("name").and_then(Value::as_str).unwrap_or("").to_string();
        item.insert("name".into(), Value::String(name));
        match final_meta {
            Some(m) => {
                item.insert("metaId".into(), Value::Number(m.into()));
            }
            None => {
                item.insert("metaId".into(), Value::Null);
            }
        }
        item.insert("parentTagId".into(), Value::Null);
    }
    // if items.some(item => item.metaId == null)
    if items
        .iter()
        .any(|it| matches!(it.get("metaId"), None | Some(Value::Null)))
    {
        return http::send_bad_request("Tag category is required. Create a Tags category first.");
    }
    // transaction: for each item assertMetaCanHoldTags(tx, Number(item.metaId)).
    // The first failing assert throws (HttpError) and is the response.
    for item in &items {
        if let Some(m) = item.get("metaId").and_then(Value::as_i64) {
            if let Err(e) = tag_category_tree::assert_meta_can_hold_tags(&conn, m) {
                return tree_err_response(e);
            }
        }
    }
    match tags::bulk_create(&conn, &items) {
        Ok(data) => http::send_created(&data),
        Err(_) => http::send_server_error("Some error occurred while performing query."),
    }
}

/// POST /api/Tag/duplicate (validateBody(DuplicateTagRequestSchema))
pub async fn duplicate(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("duplicate a tag");
    }
    let (id_num, name) = match validate_duplicate(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // db.path == the library dir holding db.sqlite (always set by the router).
    let lib_dir = std::path::Path::new(&q.path)
        .parent()
        .unwrap_or_else(|| std::path::Path::new(""));
    match tags::duplicate_tag(&conn, id_num, name.as_ref(), Some(lib_dir)) {
        Ok(data) => http::send_created(&data),
        Err(tags::DupErr::Http { status, message }) => {
            let code = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_REQUEST);
            http::send_json(code, &json!({ "message": message }))
        }
        Err(tags::DupErr::Db(e)) => {
            eprintln!("duplicateTag: {e}");
            http::send_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "message": "Some error occurred while duplicating tag." }),
            )
        }
    }
}

// --- validation (MergeTagsRequestSchema) ----------------------------------
// `z.object({ metaId: z.union([z.number(), z.string()]),
//             survivorId: z.union([z.number(), z.string()]),
//             sourceIds: z.array(z.union([z.number(), z.string()])).min(1) })`.
// Field order (metaId, survivorId, sourceIds) drives issue order.

/// Returns `(metaId raw, survivorId raw, sourceIds elements)` — passed straight
/// to `mergeTagsInCategory`.
fn validate_merge_tags(body: Value) -> Result<(Value, Value, Vec<Value>), Issues> {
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

    // metaId / survivorId: z.union([number, string]) (required). A missing union
    // field surfaces as "Invalid input" (not "Required").
    match obj.get("metaId") {
        Some(Value::Number(_)) | Some(Value::String(_)) => {}
        _ => issues.push(("metaId".into(), "Invalid input".into())),
    }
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

    if !issues.is_empty() {
        return Err(issues);
    }
    let meta = obj.get("metaId").cloned().unwrap_or(Value::Null);
    let survivor = obj.get("survivorId").cloned().unwrap_or(Value::Null);
    Ok((meta, survivor, source_ids))
}

/// `sendControllerError` for a `TagMergeError` (duck-typed error with `.status`;
/// `name`/`status` omitted from the body): `{ message }` at its status; a
/// propagated DB error maps to the 500 fallback.
fn merge_err_response(err: MergeErr) -> Response {
    match err {
        MergeErr::Merge { status, message } => {
            let code_status = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_REQUEST);
            http::send_json(code_status, &json!({ "message": message }))
        }
        MergeErr::Db(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/Tag/merge (validateBody(MergeTagsRequestSchema))
pub async fn merge(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("merge tags");
    }
    let (meta_raw, survivor_raw, source_ids) = match validate_merge_tags(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let mut conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match tag_merge::merge_tags_in_category(&mut conn, &meta_raw, &survivor_raw, &source_ids) {
        Ok(data) => {
            // tagMerge.ts: after the merge transaction commits, delete each merged-
            // away source tag's generated images (meta/<metaId>/<sourceId>_*).
            // Best-effort and after the DB work, so it never affects `data`.
            if let Some(meta_id) = asset_meta_id(&meta_raw) {
                let lib_dir = std::path::Path::new(&q.path)
                    .parent()
                    .unwrap_or_else(|| std::path::Path::new(""));
                for sid in &source_ids {
                    if let Some(tag_id) = asset_meta_id(sid) {
                        local_asset_cleanup::delete_tag_generated_assets(lib_dir, meta_id, tag_id);
                    }
                }
            }
            http::send_ok(&data)
        }
        Err(e) => merge_err_response(e),
    }
}

// --- validation (MoveTagsToCategoryRequestSchema) -------------------------
// `z.object({ tagIds: z.array(z.union([z.number(), z.string()])).min(1),
//             targetMetaId: z.union([z.number(), z.string()]),
//             onConflict: z.enum(['merge', 'abort']) })`.
// Field order (tagIds, targetMetaId, onConflict) drives issue order.

/// Returns `(tagIds elements, targetMetaId raw, onConflict)` — passed straight
/// to `moveTagsToCategory`.
fn validate_move_to_category(body: Value) -> Result<(Vec<Value>, Value, String), Issues> {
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

    // tagIds: z.array(z.union([number, string])).min(1) (required).
    let mut tag_ids: Vec<Value> = Vec::new();
    match obj.get("tagIds") {
        None => issues.push(("tagIds".into(), "Required".into())),
        Some(Value::Array(a)) => {
            if a.is_empty() {
                issues.push((
                    "tagIds".into(),
                    "Array must contain at least 1 element(s)".into(),
                ));
            } else {
                for (i, el) in a.iter().enumerate() {
                    if !matches!(el, Value::Number(_) | Value::String(_)) {
                        issues.push((format!("tagIds.{i}"), "Invalid input".into()));
                    }
                }
                tag_ids = a.clone();
            }
        }
        Some(other) => issues.push((
            "tagIds".into(),
            format!("Expected array, received {}", type_name(other)),
        )),
    }

    // targetMetaId: z.union([number, string]) (required). A missing union field
    // surfaces as "Invalid input".
    match obj.get("targetMetaId") {
        Some(Value::Number(_)) | Some(Value::String(_)) => {}
        _ => issues.push(("targetMetaId".into(), "Invalid input".into())),
    }

    // onConflict: z.enum(['merge', 'abort']) (required). Missing -> "Required";
    // a non-string -> invalid_type; a string outside the set -> invalid_enum_value.
    match obj.get("onConflict") {
        None | Some(Value::Null) => {
            // z.enum rejects a non-string first; null's parsedType is "null".
            match obj.get("onConflict") {
                None => issues.push(("onConflict".into(), "Required".into())),
                _ => issues.push((
                    "onConflict".into(),
                    "Expected 'merge' | 'abort', received null".into(),
                )),
            }
        }
        Some(Value::String(s)) => {
            if s != "merge" && s != "abort" {
                issues.push((
                    "onConflict".into(),
                    format!("Invalid enum value. Expected 'merge' | 'abort', received '{s}'"),
                ));
            }
        }
        Some(other) => issues.push((
            "onConflict".into(),
            format!("Expected 'merge' | 'abort', received {}", type_name(other)),
        )),
    }

    if !issues.is_empty() {
        return Err(issues);
    }
    let target_meta = obj.get("targetMetaId").cloned().unwrap_or(Value::Null);
    let on_conflict = obj
        .get("onConflict")
        .and_then(Value::as_str)
        .unwrap_or("abort")
        .to_string();
    Ok((tag_ids, target_meta, on_conflict))
}

/// `sendControllerError` for a `TagMoveToCategoryError` / `TagCategoryTreeError`
/// / `TagMergeError`: `{ message, code?, conflicts?, unassignedMediaTypes? }` (in
/// that key order, only defined extras) at the error's status; a propagated DB
/// error maps to the 500 fallback.
fn move_err_response(err: MoveErr) -> Response {
    match err {
        MoveErr::Move {
            status,
            message,
            code,
            conflicts,
            unassigned,
        } => {
            let code_status = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_REQUEST);
            let mut body = Map::new();
            body.insert("message".into(), Value::from(message));
            if let Some(c) = code {
                body.insert("code".into(), Value::from(c));
            }
            if let Some(cf) = conflicts {
                body.insert("conflicts".into(), cf);
            }
            if let Some(u) = unassigned {
                body.insert("unassignedMediaTypes".into(), u);
            }
            http::send_json(code_status, &Value::Object(body))
        }
        MoveErr::Db(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/Tag/moveToCategory (validateBody(MoveTagsToCategoryRequestSchema))
pub async fn move_to_category(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("move tags to category");
    }
    let (tag_ids, target_meta_raw, on_conflict) =
        match validate_move_to_category(parse_body(&body)) {
            Ok(v) => v,
            Err(issues) => return http::send_validation_error(issues),
        };
    let mut conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match tag_move_to_category::move_tags_to_category(
        &mut conn,
        &tag_ids,
        &target_meta_raw,
        &on_conflict,
    ) {
        Ok((data, plan)) => {
            // tagMoveToCategory.ts async tail (`if (db.path)`): first move each
            // source category's tag images into the target, then delete the
            // images of tags merged away into a same-name survivor. Best-effort,
            // after commit, never alters `data`.
            let lib_dir = std::path::Path::new(&q.path)
                .parent()
                .unwrap_or_else(|| std::path::Path::new(""));
            if let Some(target_meta_id) = data.get("targetMetaId").and_then(Value::as_i64) {
                for (source_meta_id, ids) in &plan.moves {
                    local_asset_cleanup::move_tag_assets_between_categories(
                        lib_dir,
                        *source_meta_id,
                        target_meta_id,
                        ids,
                    );
                }
            }
            for (meta_id, ids) in &plan.merged_cleanups {
                for tag_id in ids {
                    local_asset_cleanup::delete_tag_generated_assets(lib_dir, *meta_id, *tag_id);
                }
            }
            http::send_ok(&data)
        }
        Err(e) => move_err_response(e),
    }
}

/// `displayName` for the permanent-delete mark conversion:
/// `(typeof tag.trashOriginalName === 'string' && tag.trashOriginalName.trim())
///   ? tag.trashOriginalName.trim()
///   : (typeof tag.name === 'string' ? tag.name.trim() : '')`.
fn delete_display_name(tag: &Value) -> String {
    if let Some(Value::String(s)) = tag.get("trashOriginalName") {
        let t = s.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    if let Some(Value::String(s)) = tag.get("name") {
        return s.trim().to_string();
    }
    String::new()
}

/// `String(metaId)` reduced to the i64 the asset path (`meta/<metaId>/`) uses.
/// The caller has already asserted the value is truthy; a number truncates toward
/// zero and a numeric string parses (anything else yields `None`, skipping the
/// cleanup — the folder could not exist under a non-numeric id anyway).
fn asset_meta_id(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

/// POST /api/Tag/deleteOne (validateBody(DeleteEntityOneRequestSchema))
///
/// Soft branch (`permanent` falsy): `softDeleteTag(db, id)` ->
/// `{ deletedIds: [id], softDeleted: true }`. Permanent branch: resolve
/// `assetMetaId = body.metaId ?? tag.metaId` and 400 if falsy, convert the tag's
/// meta-marks to bookmarks, delete its generated assets on disk
/// (`deleteTagGeneratedAssets`, best-effort — between the two pure-DB ops), then
/// hard-delete the row -> `{ deletedIds: [id], softDeleted: false }`.
pub async fn delete_one(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete a tag");
    }
    let obj = match validate_delete_entity_one(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    // id = Number(body.id).
    let id_f = match obj.get("id") {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => js_string_to_number(s).unwrap_or(f64::NAN),
        _ => f64::NAN,
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // tagsRepo.findById(id): Node binds the JS number, so a non-integral, <= 0,
    // or absent id matches no row.
    let tag = if id_f.is_finite() && id_f.fract() == 0.0 && id_f >= 1.0 {
        match tags::find_by_id(&conn, id_f as i64) {
            Ok(v) => v,
            Err(e) => return http::send_server_error(e.to_string()),
        }
    } else {
        None
    };
    let tag = match tag {
        Some(t) => t,
        None => return http::send_not_found("Tag not found."),
    };
    let id_int = id_f as i64;
    // permanent = Boolean(body.permanent).
    let permanent = js_boolean(obj.get("permanent").unwrap_or(&Value::Null));
    if !permanent {
        if let Err(e) = entity_trash::soft_delete_tag(&conn, id_int) {
            return http::send_server_error(e.to_string());
        }
        return http::send_ok(&json!({ "deletedIds": [id_int], "softDeleted": true }));
    }
    // assetMetaId = body.metaId ?? tag.metaId (?? skips only null/undefined).
    let asset_meta = match obj.get("metaId") {
        Some(v) if !v.is_null() => v.clone(),
        _ => tag.get("metaId").cloned().unwrap_or(Value::Null),
    };
    // if (!assetMetaId) -> 400 (JS falsy: 0, "", null).
    if !js_boolean(&asset_meta) {
        return http::send_bad_request("metaId is required to delete tag assets.");
    }
    let display_name = delete_display_name(&tag);
    if let Err(e) = marks::convert_meta_marks_to_bookmarks_by_tag_id(&conn, id_f, &display_name) {
        return http::send_server_error(e.to_string());
    }
    // deleteTagGeneratedAssets(getDbPath(), assetMetaId, id): remove the tag's
    // images under meta/<assetMetaId>/ (best-effort; never alters the body), wedged
    // between the mark conversion and the hard delete, matching Node's order.
    if let Some(meta_id) = asset_meta_id(&asset_meta) {
        let lib_dir = std::path::Path::new(&q.path)
            .parent()
            .unwrap_or_else(|| std::path::Path::new(""));
        local_asset_cleanup::delete_tag_generated_assets(lib_dir, meta_id, id_int);
    }
    // removeTagPhotoFiles(db, id): the tag's gallery photos on disk (best-effort).
    if let Some(lib) = std::path::Path::new(&q.path).parent().and_then(|p| p.to_str()) {
        crate::services::tag_photos::remove_tag_photo_files(&conn, lib, id_int);
    }
    if let Err(e) = tags::delete_by_id(&conn, id_int) {
        return http::send_server_error(e.to_string());
    }
    http::send_ok(&json!({ "deletedIds": [id_int], "softDeleted": false }))
}

/// `purgeTrashedTagIds(ids)`: for each id still in trash (in SQLite result
/// order), convert its meta-marks to bookmarks, delete its generated assets on
/// disk (`deleteTagGeneratedAssets`, gated on a truthy `tag.metaId`, best-effort),
/// then hard-delete the row, collecting the ids actually removed.
fn purge_trashed_tag_ids(
    conn: &rusqlite::Connection,
    lib_dir: &std::path::Path,
    ids: &[i64],
) -> rusqlite::Result<Vec<i64>> {
    let targets = entity_trash::get_trashed_tags_for_purge(conn, ids)?;
    let mut deleted_ids: Vec<i64> = Vec::new();
    for target_id in targets {
        // tag = tagsRepo.findById(target.id); if (!tag) continue;
        let tag = match tags::find_by_id(conn, target_id)? {
            Some(t) => t,
            None => continue,
        };
        let display_name = delete_display_name(&tag);
        marks::convert_meta_marks_to_bookmarks_by_tag_id(conn, target_id as f64, &display_name)?;
        // if (tag.metaId) deleteTagGeneratedAssets(getDbPath(), tag.metaId, target.id)
        // — remove the tag's images on disk (best-effort), gated on a truthy metaId.
        let meta_val = tag.get("metaId").cloned().unwrap_or(Value::Null);
        if js_boolean(&meta_val) {
            if let Some(meta_id) = asset_meta_id(&meta_val) {
                local_asset_cleanup::delete_tag_generated_assets(lib_dir, meta_id, target_id);
            }
        }
        if let Some(lib) = lib_dir.to_str() {
            crate::services::tag_photos::remove_tag_photo_files(conn, lib, target_id);
        }
        tags::delete_by_id(conn, target_id)?;
        deleted_ids.push(target_id);
    }
    Ok(deleted_ids)
}

/// POST /api/Tag/trash/purge (validateBody(MediaTrashIdsRequestSchema))
///
/// Permanently removes the trashed tags named by `ids` via
/// [`purge_trashed_tag_ids`] -> `{ deletedIds }`.
pub async fn purge_trash(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("purge tags from trash");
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
        .unwrap_or_else(|| std::path::Path::new(""));
    match purge_trashed_tag_ids(&conn, lib_dir, &ids) {
        Ok(deleted) => http::send_ok(&json!({ "deletedIds": deleted })),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/Tag/trash/purgeExpired (no body validation)
///
/// Purges every tag whose trash retention has lapsed: `listExpiredTagIds(db)`
/// then [`purge_trashed_tag_ids`] -> `{ deletedIds }`.
pub async fn purge_expired_trash(Query(q): Query<WriteQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("purge expired tags from trash");
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let ids = match entity_trash::list_expired_tag_ids(&conn) {
        Ok(v) => v,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let lib_dir = std::path::Path::new(&q.path)
        .parent()
        .unwrap_or_else(|| std::path::Path::new(""));
    match purge_trashed_tag_ids(&conn, lib_dir, &ids) {
        Ok(deleted) => http::send_ok(&json!({ "deletedIds": deleted })),
        Err(e) => http::send_server_error(e.to_string()),
    }
}
