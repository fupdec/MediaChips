//! BulkMeta controller — a port of `api/controllers/BulkMeta.controller.js` and
//! its route:
//!
//!   POST /api/bulk-meta/apply   apply   -> 200 { updated, changes }
//!
//! Faithful-port notes / documented divergences:
//!  * The write handler keeps the `confirm=1` safety gate.
//!  * `invalidateMediaDerivedCaches()` (the controller's post-write call) is an
//!    in-memory cache flush with no persisted effect and is not ported.
//!  * The 500 fallback message mirrors `sendControllerError(res, err,
//!    'Some error occurred while applying bulk edits.')`. No valid request
//!    reaches it; the service's error paths are pathological (see the service).

use axum::body::Bytes;
use axum::extract::Query;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::controllers::join_common::Issues;
use crate::db;
use crate::http;
use crate::repositories::bulk_meta_edit;
use crate::validation::type_name;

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

// --- BulkMetaApplyRequestSchema -------------------------------------------
// z.object({
//   itemType: z.enum(['media','tag']),
//   itemIds: z.array(z.union([z.number(), z.string()])).min(1),
//   changes: z.array(z.object({ editType: union?, metaId: union?,
//                               metaType: string?, value: unknown? })
//            .passthrough()).optional().default([]),
//   presetChanges: z.array(z.object({ editType: union?, field: string?,
//                                     value: unknown? })
//                  .passthrough()).optional().default([]),
// })  — root object is NOT .passthrough(): unknown root keys are stripped.

/// `z.union([z.number(), z.string()]).optional()` on an object field at `path`: an
/// absent field is fine; a present null / boolean / array / object is an
/// invalid_union issue ("Invalid input").
fn v_union_opt(obj: &Map<String, Value>, key: &str, path_prefix: &str, issues: &mut Issues) {
    match obj.get(key) {
        None => {}
        Some(Value::Number(_)) | Some(Value::String(_)) => {}
        Some(_) => issues.push((format!("{path_prefix}.{key}"), "Invalid input".into())),
    }
}

/// `z.string().optional()` on an object field at `path`: absent -> fine; present
/// non-string -> "Expected string, received X".
fn v_string_opt(obj: &Map<String, Value>, key: &str, path_prefix: &str, issues: &mut Issues) {
    match obj.get(key) {
        None => {}
        Some(Value::String(_)) => {}
        Some(other) => issues.push((
            format!("{path_prefix}.{key}"),
            format!("Expected string, received {}", type_name(other)),
        )),
    }
}

/// Validate one `z.array(z.object({...}).passthrough())` entry list, pushing
/// element and field issues under `<field>.<i>[.<key>]`. `string_field` names the
/// element's string-typed key (`metaType` for changes, `field` for presetChanges).
fn validate_change_array(
    obj: &Map<String, Value>,
    field: &str,
    string_field: &str,
    issues: &mut Issues,
) -> Vec<Value> {
    match obj.get(field) {
        // optional().default([]): only `undefined` (absent) takes the default.
        None => Vec::new(),
        Some(Value::Array(a)) => {
            for (i, el) in a.iter().enumerate() {
                let prefix = format!("{field}.{i}");
                match el {
                    Value::Object(m) => {
                        // key order: editType, (metaType | field), value(unknown)
                        v_union_opt(m, "editType", &prefix, issues);
                        if string_field == "metaType" {
                            v_union_opt(m, "metaId", &prefix, issues);
                        }
                        v_string_opt(m, string_field, &prefix, issues);
                    }
                    other => issues.push((
                        prefix,
                        format!("Expected object, received {}", type_name(other)),
                    )),
                }
            }
            a.clone()
        }
        Some(other) => {
            issues.push((
                field.into(),
                format!("Expected array, received {}", type_name(other)),
            ));
            Vec::new()
        }
    }
}

type Validated = (String, Vec<Value>, Vec<Value>, Vec<Value>);

fn validate_apply(body: Value) -> Result<Validated, Issues> {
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

    // itemType: z.enum(['media','tag']) (required).
    let mut item_type = String::new();
    match obj.get("itemType") {
        None => issues.push(("itemType".into(), "Required".into())),
        Some(Value::String(s)) => {
            if s == "media" || s == "tag" {
                item_type = s.clone();
            } else {
                issues.push((
                    "itemType".into(),
                    format!("Invalid enum value. Expected 'media' | 'tag', received '{s}'"),
                ));
            }
        }
        Some(other) => issues.push((
            "itemType".into(),
            format!("Expected 'media' | 'tag', received {}", type_name(other)),
        )),
    }

    // itemIds: z.array(z.union([number, string])).min(1) (required).
    let mut item_ids: Vec<Value> = Vec::new();
    match obj.get("itemIds") {
        None => issues.push(("itemIds".into(), "Required".into())),
        Some(Value::Array(a)) => {
            if a.is_empty() {
                issues.push((
                    "itemIds".into(),
                    "Array must contain at least 1 element(s)".into(),
                ));
            } else {
                for (i, el) in a.iter().enumerate() {
                    if !matches!(el, Value::Number(_) | Value::String(_)) {
                        issues.push((format!("itemIds.{i}"), "Invalid input".into()));
                    }
                }
                item_ids = a.clone();
            }
        }
        Some(other) => issues.push((
            "itemIds".into(),
            format!("Expected array, received {}", type_name(other)),
        )),
    }

    let changes = validate_change_array(&obj, "changes", "metaType", &mut issues);
    let preset_changes = validate_change_array(&obj, "presetChanges", "field", &mut issues);

    if !issues.is_empty() {
        return Err(issues);
    }
    Ok((item_type, item_ids, changes, preset_changes))
}

// --- handler --------------------------------------------------------------

/// POST /api/bulk-meta/apply (BulkMetaApplyRequestSchema)
pub async fn apply(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("apply bulk edits");
    }
    let (item_type, item_ids, changes, preset_changes) = match validate_apply(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match crate::services::change_history::with_change_operation("bulk-edit", || {
        bulk_meta_edit::apply_bulk_meta_edit(&conn, &item_type, &item_ids, &changes, &preset_changes)
    })
    {
        Ok(result) => http::send_ok(&result),
        Err(_) => http::send_server_error("Some error occurred while applying bulk edits."),
    }
}
