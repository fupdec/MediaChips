//! FilterRow controller — a faithful port of
//! `api/controllers/FilterRow.controller.ts`, and its routes:
//!
//!   POST   /api/FilterRow        create -> filterRow (201)
//!   GET    /api/FilterRow/:id     findOne -> row | null
//!   PUT    /api/FilterRow/:id     update -> "OK"
//!   DELETE /api/FilterRow/:id     deleteOne -> "OK"
//!
//! `create` normalizes the incoming filter (array -> null val, country/ext
//! serialization, metaId param normalization), upserts the filter row, links it
//! to a saved filter, and rebuilds its tag links. The Node cache invalidation is
//! purely in-memory and has no DB effect, so it is omitted. Validation
//! reproduces FilterRowCreate/Update schemas. Writes keep the `confirm=1` gate.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::controllers::join_common::Issues;
use crate::db;
use crate::http;
use crate::repositories::{filter_rows, filter_rows_in_saved_filters as frsf, tags_in_filter_rows as tifr};
use crate::validation::{coerce_boolean, coerce_number, js_string_to_number, number_id, type_name};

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

// --- JS value helpers -----------------------------------------------------

/// JS `Boolean(value)`.
fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// JS `String(value)` for the scalar cases that reach these paths.
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        other => other.to_string(),
    }
}

/// JS `Number(value)` (may be NaN), for scalar inputs.
fn js_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => js_string_to_number(s).unwrap_or(f64::NAN),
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

fn num_to_value(f: f64) -> Value {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 9.007_199_254_740_992e15 {
        Value::from(f as i64)
    } else {
        serde_json::Number::from_f64(f)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

/// `resolveMetaId` (`api/utils/metaId.ts`).
fn resolve_meta_id(param: &Value) -> Option<f64> {
    match param {
        Value::Number(n) => n.as_f64().filter(|f| f.is_finite()),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                return None;
            }
            if t.bytes().all(|b| b.is_ascii_digit()) {
                return t.parse::<f64>().ok();
            }
            let num = js_string_to_number(t)?;
            if num.is_finite() && num.fract() == 0.0 {
                Some(num)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// `normalizeMetaIdParam`: resolved metaId (as a number) or the original param.
fn normalize_meta_id_param(param: &Value) -> Value {
    match resolve_meta_id(param) {
        Some(f) => num_to_value(f),
        None => param.clone(),
    }
}

/// `serializeCountries` (`shared/country.ts`).
fn serialize_countries(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        }
        Value::Array(a) => {
            if a.is_empty() {
                return None;
            }
            let parts: Vec<String> = a.iter().map(js_string).filter(|s| !s.is_empty()).collect();
            Some(parts.join("\u{1E}"))
        }
        _ => None,
    }
}

/// `normalizeExt` (`api/utils/ext.ts`).
fn normalize_ext(v: &Value) -> Option<String> {
    let base = if js_truthy(v) { js_string(v) } else { String::new() };
    let raw = base.trim().to_lowercase();
    if raw.is_empty() {
        None
    } else if raw.starts_with('.') {
        Some(raw)
    } else {
        Some(format!(".{raw}"))
    }
}

/// `serializeExtList`: parseExtList(value).join(',').
fn serialize_ext_list(v: &Value) -> String {
    let list: Vec<String> = match v {
        Value::Array(a) => a.iter().filter_map(normalize_ext).collect(),
        Value::Null => Vec::new(),
        Value::String(s) if s.is_empty() => Vec::new(),
        other => js_string(other)
            .split(',')
            .filter_map(|p| normalize_ext(&Value::String(p.to_string())))
            .collect(),
    };
    list.join(",")
}

// --- validation -----------------------------------------------------------

/// optionalNullableCoercedNumberSchema: absent or present-null -> dropped; a
/// present value is coerced (NaN rejected).
fn v_opt_null_num(obj: &Map<String, Value>, key: &str, prefix: &str, out: &mut Map<String, Value>, issues: &mut Issues) {
    match obj.get(key) {
        None => {}
        Some(Value::Null) => {}
        Some(v) => match coerce_number(v) {
            Some(n) => {
                out.insert(key.into(), Value::Number(n));
            }
            None => issues.push((format!("{prefix}{key}"), "Expected number, received nan".into())),
        },
    }
}

/// optionalCoercedBoolean: absent -> dropped; present (incl. null -> false)
/// coerced; an out-of-union value is a "Invalid input" issue.
fn v_opt_bool(obj: &Map<String, Value>, key: &str, prefix: &str, out: &mut Map<String, Value>, issues: &mut Issues) {
    if let Some(v) = obj.get(key) {
        match coerce_boolean(v) {
            Some(b) => {
                out.insert(key.into(), Value::Bool(b));
            }
            None => issues.push((format!("{prefix}{key}"), "Invalid input".into())),
        }
    }
}

/// z.union([string, number]).nullable().optional() (param).
fn v_union_str_num(obj: &Map<String, Value>, key: &str, prefix: &str, out: &mut Map<String, Value>, issues: &mut Issues) {
    if let Some(v) = obj.get(key) {
        match v {
            Value::String(_) | Value::Number(_) | Value::Null => {
                out.insert(key.into(), v.clone());
            }
            _ => issues.push((format!("{prefix}{key}"), "Invalid input".into())),
        }
    }
}

/// z.union([number, string]).nullable().optional() (filter.id).
fn v_union_num_str(obj: &Map<String, Value>, key: &str, prefix: &str, out: &mut Map<String, Value>, issues: &mut Issues) {
    if let Some(v) = obj.get(key) {
        match v {
            Value::Number(_) | Value::String(_) | Value::Null => {
                out.insert(key.into(), v.clone());
            }
            _ => issues.push((format!("{prefix}{key}"), "Invalid input".into())),
        }
    }
}

/// z.string().nullable().optional() (type/cond/note).
fn v_string_nullable(obj: &Map<String, Value>, key: &str, prefix: &str, out: &mut Map<String, Value>, issues: &mut Issues) {
    if let Some(v) = obj.get(key) {
        match v {
            Value::String(_) | Value::Null => {
                out.insert(key.into(), v.clone());
            }
            other => issues.push((
                format!("{prefix}{key}"),
                format!("Expected string, received {}", type_name(other)),
            )),
        }
    }
}

/// z.unknown().optional(): keep if present (any type).
fn v_unknown(obj: &Map<String, Value>, key: &str, out: &mut Map<String, Value>) {
    if let Some(v) = obj.get(key) {
        out.insert(key.into(), v.clone());
    }
}

/// Copy passthrough keys (not in the known shape) through unchanged.
fn copy_passthrough(obj: &Map<String, Value>, known: &[&str], out: &mut Map<String, Value>) {
    for (k, v) in obj {
        if !known.contains(&k.as_str()) {
            out.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
}

struct CreateBody {
    filter: Map<String, Value>,
    filter_id: Option<i64>,
    row_id: Option<i64>,
}

const FILTER_KNOWN: &[&str] = &[
    "id", "param", "type", "cond", "val", "note", "active", "lock", "order", "metaId",
];
const UPDATE_KNOWN: &[&str] = &[
    "param", "type", "cond", "val", "note", "active", "lock", "order", "union", "metaId",
];

fn validate_create(body: Value) -> Result<CreateBody, Issues> {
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
    let mut filter_out: Map<String, Value> = Map::new();

    // filter: required object, validated in declared field order.
    match obj.get("filter") {
        None => issues.push(("filter".into(), "Required".into())),
        Some(Value::Object(f)) => {
            v_union_num_str(f, "id", "filter.", &mut filter_out, &mut issues);
            v_union_str_num(f, "param", "filter.", &mut filter_out, &mut issues);
            v_string_nullable(f, "type", "filter.", &mut filter_out, &mut issues);
            v_string_nullable(f, "cond", "filter.", &mut filter_out, &mut issues);
            v_unknown(f, "val", &mut filter_out);
            v_string_nullable(f, "note", "filter.", &mut filter_out, &mut issues);
            v_opt_bool(f, "active", "filter.", &mut filter_out, &mut issues);
            v_opt_bool(f, "lock", "filter.", &mut filter_out, &mut issues);
            v_opt_null_num(f, "order", "filter.", &mut filter_out, &mut issues);
            v_opt_null_num(f, "metaId", "filter.", &mut filter_out, &mut issues);
            copy_passthrough(f, FILTER_KNOWN, &mut filter_out);
        }
        Some(other) => issues.push((
            "filter".into(),
            format!("Expected object, received {}", type_name(other)),
        )),
    }

    // Top-level coerced ids.
    let mut top_out: Map<String, Value> = Map::new();
    v_opt_null_num(&obj, "filterId", "", &mut top_out, &mut issues);
    v_opt_null_num(&obj, "rowId", "", &mut top_out, &mut issues);
    v_opt_null_num(&obj, "savedFilterId", "", &mut top_out, &mut issues);

    if !issues.is_empty() {
        return Err(issues);
    }
    let as_i64 = |m: &Map<String, Value>, k: &str| m.get(k).and_then(Value::as_i64);
    Ok(CreateBody {
        filter: filter_out,
        filter_id: as_i64(&top_out, "filterId"),
        row_id: as_i64(&top_out, "rowId"),
    })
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
    v_union_str_num(&obj, "param", "", &mut out, &mut issues);
    v_string_nullable(&obj, "type", "", &mut out, &mut issues);
    v_string_nullable(&obj, "cond", "", &mut out, &mut issues);
    v_unknown(&obj, "val", &mut out);
    v_string_nullable(&obj, "note", "", &mut out, &mut issues);
    v_opt_bool(&obj, "active", "", &mut out, &mut issues);
    v_opt_bool(&obj, "lock", "", &mut out, &mut issues);
    v_opt_null_num(&obj, "order", "", &mut out, &mut issues);
    v_unknown(&obj, "union", &mut out);
    v_opt_null_num(&obj, "metaId", "", &mut out, &mut issues);
    copy_passthrough(&obj, UPDATE_KNOWN, &mut out);
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(out)
}

// --- handlers -------------------------------------------------------------

/// POST /api/FilterRow (FilterRowCreateRequestSchema)
pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a filter row");
    }
    let parsed = match validate_create(parse_body(&body)) {
        Ok(p) => p,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    let mut filter_obj = parsed.filter;
    let val = filter_obj.get("val").cloned(); // original val (may be absent)
    let row_id_eff = parsed.row_id.filter(|n| *n != 0); // JS `rowId || null`
    let filter_id = parsed.filter_id;

    let type_is_array = filter_obj.get("type").and_then(Value::as_str) == Some("array");
    let param_is_country = filter_obj.get("param") == Some(&Value::String("country".into()));
    let param_is_ext = filter_obj.get("param") == Some(&Value::String("ext".into()));
    let array_tag_mode = type_is_array && !param_is_country && !param_is_ext;

    if array_tag_mode {
        filter_obj.insert("val".into(), Value::Null);
    }
    if param_is_country {
        if let Some(v) = val.as_ref().filter(|v| js_truthy(v)) {
            filter_obj.insert(
                "val".into(),
                serialize_countries(v).map(Value::String).unwrap_or(Value::Null),
            );
        }
    }
    if param_is_ext {
        if let Some(v) = val.as_ref().filter(|v| js_truthy(v)) {
            filter_obj.insert("val".into(), Value::String(serialize_ext_list(v)));
        }
    }

    // payload = pick allowed fields; normalize param.
    let allowed = ["param", "type", "cond", "val", "active", "note", "lock", "order"];
    let mut payload: Map<String, Value> = Map::new();
    for k in allowed {
        if let Some(v) = filter_obj.get(k) {
            payload.insert(k.into(), v.clone());
        }
    }
    if let Some(p) = payload.get("param").cloned() {
        if !p.is_null() {
            payload.insert("param".into(), normalize_meta_id_param(&p));
        }
    }

    // Upsert the filter row.
    let filter_row = match row_id_eff {
        Some(rid) => match filter_rows::find_by_id(&conn, rid) {
            Ok(Some(_)) => match filter_rows::update_by_id(&conn, rid, &payload) {
                Ok(Some(r)) => r,
                Ok(None) => Value::Null,
                Err(e) => return http::send_server_error(e.to_string()),
            },
            Ok(None) => match filter_rows::create(&conn, &payload) {
                Ok(r) => r,
                Err(e) => return http::send_server_error(e.to_string()),
            },
            Err(e) => return http::send_server_error(e.to_string()),
        },
        None => match filter_rows::create(&conn, &payload) {
            Ok(r) => r,
            Err(e) => return http::send_server_error(e.to_string()),
        },
    };

    let filter_row_id = filter_row.get("id").and_then(Value::as_i64).unwrap_or(0);
    let filter_row_param = filter_row.get("param").cloned().unwrap_or(Value::Null);

    // Link to the saved filter.
    if let Some(fid) = filter_id.filter(|n| *n != 0) {
        if let Err(e) = frsf::find_or_create(&conn, fid, filter_row_id) {
            return http::send_server_error(e.to_string());
        }
    }

    // Rebuild tag links for an array-type (non country/ext) filter.
    if array_tag_mode {
        if let Err(e) = tifr::delete_by_row_id(&conn, filter_row_id) {
            return http::send_server_error(e.to_string());
        }
        let cond_ok = match filter_obj.get("cond").and_then(Value::as_str) {
            Some(c) => !c.contains("null"),
            None => false,
        };
        let val_ok = match &val {
            Some(v) => !v.is_null() && *v != Value::String(String::new()),
            None => false,
        };
        if cond_ok && val_ok {
            let resolved = resolve_meta_id(&filter_row_param);
            let meta_num = resolved.unwrap_or_else(|| js_number(&filter_row_param));
            let meta_id = meta_num as i64;
            let tag_ids: Vec<Value> = match val.clone() {
                Some(Value::Array(a)) => a,
                Some(Value::String(s)) => s
                    .chars()
                    .map(|c| Value::String(c.to_string()))
                    .collect(),
                _ => Vec::new(),
            };
            for t in &tag_ids {
                let tag_id = js_number(t) as i64;
                if let Err(e) = tifr::find_or_create(&conn, tag_id, filter_row_id, meta_id) {
                    return http::send_server_error(e.to_string());
                }
            }
        }
    }

    http::send_created(&filter_row)
}

/// GET /api/FilterRow/:id
pub async fn find_one(AxPath(id): AxPath<String>, Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let data = match number_id(&id) {
        Some(n) => match filter_rows::find_by_id(&conn, n) {
            Ok(v) => v.unwrap_or(Value::Null),
            Err(e) => return http::send_server_error(e.to_string()),
        },
        None => Value::Null,
    };
    http::send_ok(&data)
}

/// PUT /api/FilterRow/:id (FilterRowUpdateRequestSchema)
pub async fn update(AxPath(id): AxPath<String>, Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update a filter row");
    }
    let data = match validate_update(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    if let Some(n) = number_id(&id) {
        if let Err(e) = filter_rows::update_by_id(&conn, n, &data) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_status_ok()
}

/// DELETE /api/FilterRow/:id
pub async fn delete_one(AxPath(id): AxPath<String>, Query(q): Query<WriteQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete a filter row");
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    if let Some(n) = number_id(&id) {
        if let Err(e) = filter_rows::delete_by_id(&conn, n) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_status_ok()
}
