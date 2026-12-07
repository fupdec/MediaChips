//! PageSetting controller — a faithful port of
//! `api/controllers/PageSetting.controller.ts` and its routes:
//!
//!   POST /api/PageSetting        create   -> [row, created]   (findOrCreate)
//!   POST /api/PageSetting/find   find     -> row | null
//!   GET  /api/PageSetting        findOne  -> row | null       (metaId/mediaTypeId query)
//!   PUT  /api/PageSetting        update   -> [1]
//!
//! Body/query validation reproduces `PageSettingCriteriaSchema`,
//! `PageSettingFindQuerySchema` and `PageSettingUpdateRequestSchema`
//! (`shared/schemas/requests.ts`), including `optionalNullableCoercedNumber`'s
//! rule that a `null` id field is dropped from the parsed object. As elsewhere
//! during the migration, every handler takes `?path=<db.sqlite>` and the
//! mutating handlers keep the `confirm=1` safety gate.

use axum::body::Bytes;
use axum::extract::Query;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::db;
use crate::http;
use crate::repositories::page_settings as repo;
use crate::validation::{coerce_number, type_name};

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
pub struct FindOneQuery {
    pub path: String,
    #[serde(rename = "metaId")]
    pub meta_id: Option<String>,
    #[serde(rename = "mediaTypeId")]
    pub media_type_id: Option<String>,
}

type Issues = Vec<(String, String)>;

/// Validate against `PageSettingCriteriaSchema` (= `PageSettingCreateRequestSchema`).
fn validate_criteria(body: Value) -> Result<Map<String, Value>, Issues> {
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

    // Schema field order: page, size, view, limit, sortBy, sortDir, firstChar,
    // colors, metaId, mediaTypeId, tagId, filterId, tabId.
    take_coerced_number(&mut obj, "page", &mut out, &mut issues);
    take_coerced_number(&mut obj, "size", &mut out, &mut issues);
    if let Some(value) = obj.remove("view") {
        // z.union([z.number(), z.string()]).optional()
        match value {
            Value::Number(_) | Value::String(_) => {
                out.insert("view".into(), value);
            }
            _ => issues.push(("view".into(), "Invalid input".into())),
        }
    }
    take_coerced_number(&mut obj, "limit", &mut out, &mut issues);
    take_string(&mut obj, "sortBy", &mut out, &mut issues);
    take_string(&mut obj, "sortDir", &mut out, &mut issues);
    take_string(&mut obj, "firstChar", &mut out, &mut issues);
    if let Some(value) = obj.remove("colors") {
        // z.unknown().optional() — kept as-is, any type (null included).
        out.insert("colors".into(), value);
    }
    take_nullable_id(&mut obj, "metaId", &mut out, &mut issues);
    take_nullable_id(&mut obj, "mediaTypeId", &mut out, &mut issues);
    take_nullable_id(&mut obj, "tagId", &mut out, &mut issues);
    take_nullable_id(&mut obj, "filterId", &mut out, &mut issues);
    take_nullable_id(&mut obj, "tabId", &mut out, &mut issues);

    if !issues.is_empty() {
        return Err(issues);
    }

    // .passthrough(): keep remaining unknown keys.
    for (key, value) in obj.into_iter() {
        out.insert(key, value);
    }
    Ok(out)
}

/// `optionalCoercedNumber`: coerce a present value with `Number()`, reject NaN.
fn take_coerced_number(
    obj: &mut Map<String, Value>,
    key: &str,
    out: &mut Map<String, Value>,
    issues: &mut Issues,
) {
    if let Some(value) = obj.remove(key) {
        match coerce_number(&value) {
            Some(n) => {
                out.insert(key.into(), Value::Number(n));
            }
            None => issues.push((key.into(), "Expected number, received nan".into())),
        }
    }
}

fn take_string(
    obj: &mut Map<String, Value>,
    key: &str,
    out: &mut Map<String, Value>,
    issues: &mut Issues,
) {
    if let Some(value) = obj.remove(key) {
        match value {
            Value::String(_) => {
                out.insert(key.into(), value);
            }
            other => issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(&other)),
            )),
        }
    }
}

/// `optionalNullableCoercedNumber`: a `null` value is preprocessed to undefined
/// and therefore dropped; any other present value is coerced with `Number()`
/// and NaN is rejected.
fn take_nullable_id(
    obj: &mut Map<String, Value>,
    key: &str,
    out: &mut Map<String, Value>,
    issues: &mut Issues,
) {
    if let Some(value) = obj.remove(key) {
        if value.is_null() {
            return; // preprocess null -> undefined -> dropped
        }
        match coerce_number(&value) {
            Some(n) => {
                out.insert(key.into(), Value::Number(n));
            }
            None => issues.push((key.into(), "Expected number, received nan".into())),
        }
    }
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

// --- handlers -------------------------------------------------------------

/// POST /api/PageSetting — findOrCreate, responds `[row, created]`.
pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> axum::response::Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a page setting");
    }
    let criteria = match validate_criteria(parse_body(&body)) {
        Ok(c) => c,
        Err(issues) => return http::send_validation_error(issues),
    };
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::find_or_create(&conn, &criteria) {
            Ok((row, created)) => http::send_created(&json!([row, created])),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/PageSetting/find — non-mutating lookup (full criteria incl. nulls).
pub async fn find(Query(q): Query<PathQuery>, body: Bytes) -> axum::response::Response {
    let criteria = match validate_criteria(parse_body(&body)) {
        Ok(c) => c,
        Err(issues) => return http::send_validation_error(issues),
    };
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::find_one(&conn, &criteria) {
            Ok(row) => http::send_ok(&row),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/PageSetting — findOne by metaId/mediaTypeId (both always in the
/// criteria, defaulting to null, as the controller builds them).
pub async fn find_one(Query(q): Query<FindOneQuery>) -> axum::response::Response {
    // validateQuery(PageSettingFindQuerySchema): coerce each present id, reject NaN.
    let meta = match coerce_query_id(q.meta_id.as_deref(), "metaId") {
        Ok(v) => v,
        Err(issues) => return http::send_query_validation_error(issues),
    };
    let media = match coerce_query_id(q.media_type_id.as_deref(), "mediaTypeId") {
        Ok(v) => v,
        Err(issues) => return http::send_query_validation_error(issues),
    };

    // criteria = { metaId: q.metaId || null, mediaTypeId: q.mediaTypeId || null }
    let mut criteria = Map::new();
    criteria.insert("metaId".into(), value_or_null(meta));
    criteria.insert("mediaTypeId".into(), value_or_null(media));

    match db::open_rw(&q.path) {
        Ok(conn) => match repo::find_one(&conn, &criteria) {
            Ok(row) => http::send_ok(&row),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// PUT /api/PageSetting — update(query, data), responds `[1]`.
pub async fn update(Query(q): Query<WriteQuery>, body: Bytes) -> axum::response::Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update a page setting");
    }
    let (query, data) = match validate_update(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::update(&conn, &query, &data) {
            Ok(()) => http::send_ok(&json!([1])),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// `PageSettingUpdateRequestSchema`: `{ query: Criteria, data: Criteria }`.
fn validate_update(body: Value) -> Result<(Map<String, Value>, Map<String, Value>), Issues> {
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

    let query = validate_nested(obj.remove("query"), "query", &mut issues);
    let data = validate_nested(obj.remove("data"), "data", &mut issues);

    if !issues.is_empty() {
        return Err(issues);
    }
    Ok((query.unwrap_or_default(), data.unwrap_or_default()))
}

/// Validate a required nested Criteria field, prefixing issue paths (e.g.
/// `query.page`). A missing field is a zod "Required" issue.
fn validate_nested(
    value: Option<Value>,
    field: &str,
    issues: &mut Issues,
) -> Option<Map<String, Value>> {
    match value {
        None => {
            issues.push((field.into(), "Required".into()));
            None
        }
        Some(v) => match validate_criteria(v) {
            Ok(m) => Some(m),
            Err(nested) => {
                for (path, msg) in nested {
                    let joined = if path == "(root)" {
                        field.to_string()
                    } else {
                        format!("{field}.{path}")
                    };
                    issues.push((joined, msg));
                }
                None
            }
        },
    }
}

/// Coerce an optional query-string id with `Number()`; reject NaN with a
/// validation issue. Absent -> None.
fn coerce_query_id(raw: Option<&str>, key: &str) -> Result<Option<serde_json::Number>, Issues> {
    match raw {
        None => Ok(None),
        Some(s) => match coerce_number(&Value::String(s.to_string())) {
            Some(n) => Ok(Some(n)),
            None => Err(vec![(key.into(), "Expected number, received nan".into())]),
        },
    }
}

/// JS `value || null` for a validated numeric query param: 0 (falsy) and absent
/// both become null.
fn value_or_null(v: Option<serde_json::Number>) -> Value {
    match v {
        Some(n) if n.as_f64() != Some(0.0) => Value::Number(n),
        _ => Value::Null,
    }
}
