//! MetaSetting controller — a faithful port of
//! `api/controllers/MetaSetting.controller.ts` and its routes:
//!
//!   GET /api/MetaSetting/:id   findOne -> row | null
//!   PUT /api/MetaSetting/:id   update  (validated body) -> "OK"
//!
//! Body validation reproduces `MetaSettingUpdateRequestSchema` (= the strict
//! `MetaSettingSchema`): every known field is a strict boolean / number /
//! string (no coercion), unknown keys pass through. The controller passes the
//! validated body straight to the repository. Handlers take `?path=` and the
//! mutating one keeps the `confirm=1` safety gate.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::db;
use crate::http;
use crate::repositories::meta_settings as repo;
use crate::validation::{number_id, type_name};

#[derive(Deserialize)]
pub struct PathQuery {
    pub path: String,
}

#[derive(Deserialize)]
pub struct WriteQuery {
    pub path: String,
    pub confirm: Option<String>,
}

type Issues = Vec<(String, String)>;

#[derive(Clone, Copy)]
enum Kind {
    Bool,
    Number,
    Str,
}

/// MetaSettingSchema fields, in schema-declaration order (so issues are ordered
/// as zod reports them). All strict: `z.boolean()` / `z.number()` /
/// `z.string()`, each `.optional()`; the object is `.passthrough()`.
const FIELDS: &[(&str, Kind)] = &[
    ("synonyms", Kind::Bool),
    ("hidden", Kind::Bool),
    ("nested", Kind::Bool),
    ("marks", Kind::Bool),
    ("bookmark", Kind::Bool),
    ("parser", Kind::Bool),
    ("country", Kind::Bool),
    ("career", Kind::Bool),
    ("scraper", Kind::Bool),
    ("rating", Kind::Bool),
    ("favorite", Kind::Bool),
    ("chipOutlined", Kind::Bool),
    ("chipLabel", Kind::Bool),
    ("color", Kind::Bool),
    ("imageAspectRatio", Kind::Number),
    ("isLink", Kind::Bool),
    ("ratingIcon", Kind::Str),
    ("ratingIconEmpty", Kind::Str),
    ("ratingIconHalf", Kind::Str),
    ("ratingMax", Kind::Number),
    ("ratingColor", Kind::Str),
    ("ratingHalf", Kind::Bool),
    ("sortBy", Kind::Str),
    ("sortDir", Kind::Str),
    ("metaId", Kind::Number),
];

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

    for (key, kind) in FIELDS {
        if let Some(value) = obj.remove(*key) {
            let ok = match kind {
                Kind::Bool => value.is_boolean(),
                Kind::Number => value.is_number(),
                Kind::Str => value.is_string(),
            };
            if ok {
                out.insert((*key).into(), value);
            } else {
                let expected = match kind {
                    Kind::Bool => "boolean",
                    Kind::Number => "number",
                    Kind::Str => "string",
                };
                issues.push((
                    (*key).into(),
                    format!("Expected {expected}, received {}", type_name(&value)),
                ));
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

/// GET /api/MetaSetting/:id
pub async fn find_one(AxPath(id): AxPath<String>, Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `findByMetaId(Number(req.params.id)) ?? null`.
    let row = match number_id(&id) {
        Some(n) => match repo::find_by_meta_id(&conn, n) {
            Ok(v) => v,
            Err(e) => return http::send_server_error(e.to_string()),
        },
        None => Value::Null,
    };
    http::send_ok(&row)
}

/// PUT /api/MetaSetting/:id
pub async fn update(
    AxPath(id): AxPath<String>,
    Query(q): Query<WriteQuery>,
    body: Bytes,
) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update a meta setting");
    }
    let data = match validate(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // `updateByMetaId(Number(req.params.id), ...)`. A NaN id matches no row.
    if let Some(n) = number_id(&id) {
        if let Err(e) = repo::update_by_meta_id(&conn, n, &data) {
            return http::send_server_error(e.to_string());
        }
    }
    http::send_status_ok()
}
