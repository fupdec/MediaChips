//! Meta controller — a port of `api/controllers/Meta.controller.ts` and its
//! routes:
//!
//!   POST   /api/Meta                 create          -> 201 row
//!   GET    /api/Meta                 findAll         -> meta row[]
//!   POST   /api/Meta/mergeCategories mergeCategories -> merge summary
//!   POST   /api/Meta/duplicate       duplicate       -> 201 { meta, copied }
//!   GET    /api/Meta/:id             findOne         -> row | null
//!   POST   /api/Meta/latest          findLatest      -> row[] (1 newest)
//!   PUT    /api/Meta/:id             update          -> {} | {conversion}
//!   DELETE /api/Meta/:id             deleteOne       -> 200 "OK"
//!   POST   /api/Meta/exportChipRecipe exportRecipe   -> chip-recipe pack
//!   POST   /api/Meta/previewChipRecipe previewRecipe -> dry-run apply summary
//!   POST   /api/Meta/importChipRecipe  importRecipe  -> apply summary (writes)
//!
//! Deferred (out of scope for this paso, NOT registered): chipRecipeCatalog,
//! chipRecipeCatalogFile (network + filesystem I/O).
//!
//! `previewChipRecipe` = `applyChipRecipe(db, recipe, dryRun=true)`: a pure READ
//! (no meta/tag create, no metaInMediaTypes insert, no FS mkdir), so NO
//! `confirm=1` gate and no `createdAt` in the output.
//!
//! `importChipRecipe` = `applyChipRecipe(db, recipe, dryRun=false)`: the same
//! logic but with real metaIds and real writes (meta/tag/nested-link/pin creates
//! + array-meta `mkdir` + `ensureArrayMetaResources`), so it IS gated by
//! `confirm=1`. Node's controller wraps no transaction (autocommit per statement).
//!
//! `exportChipRecipe` is a READ (no DB writes) so it has NO `confirm=1` gate.
//! Its one non-reproducible output is `createdAt` (`new Date().toISOString()` in
//! Node, `timestamps::now_iso` here — same ISO-8601 ms format); the parity
//! harness normalizes that field.
//!
//! Faithful-port notes / documented divergences:
//!  * The write handlers keep the `confirm=1` safety gate.
//!  * `validateMetaPathRegex`: a syntactically invalid `pathRegex` is rejected
//!    with 400 `{message}` carrying V8's exact `new RegExp(p, 'iu')` message
//!    (see [`crate::services::js_regex_validate`]).
//!  * `create`/`update`/`deleteOne` touch the meta's `<db.path>/meta/<id>` asset
//!    folder (mkdir on array create, rmSync on delete). Node's `db.path` is the
//!    DIRECTORY holding `db.sqlite` (`app/server/database.ts`), so the folder
//!    base is the parent of the `?path=` sqlite file, not the file itself. These
//!    filesystem effects mirror Node but are not covered by the DB parity harness.
//!  * `:id` coercion matches Node: `update` uses `parseInt` (a non-integer id
//!    falls back to a no-match sentinel of 0, reproducing Node's NaN-binds-no-row
//!    behaviour except for the theoretical id 0); `deleteOne` uses `Number`.

use std::path::{Path, PathBuf};

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::controllers::join_common::Issues;
use crate::db;
use crate::http;
use crate::repositories::measurement::apply_measurement_unit_change;
use crate::repositories::meta_category_duplicate::{duplicate_tag_category, DuplicateErr};
use crate::repositories::meta_category_merge::{merge_tag_categories, MergeErr};
use crate::repositories::tag_category_tree::{
    assert_new_meta_parent, parse_optional_parent_id, reparent_meta, TreeErr,
};
use crate::repositories::chip_recipe::{
    export_chip_recipe, import_chip_recipe, preview_chip_recipe, ExportErr, ExportInput,
    PreviewField, PreviewPin, PreviewRecipe, PreviewSeed,
};
use crate::repositories::{meta, meta_in_media_types, pinned_metas};
use crate::validation::{coerce_boolean, coerce_number, number_id, parse_int_id, type_name};

#[derive(Deserialize)]
pub struct PathQuery {
    pub path: String,
}

#[derive(Deserialize)]
pub struct WriteQuery {
    pub path: String,
    pub confirm: Option<String>,
}

/// `path.join(db.path, 'meta')` where Node's `db.path` is the directory holding
/// `db.sqlite`: the meta asset folder is `<dirname(path)>/meta`.
fn meta_folder(db_sqlite_path: &str) -> PathBuf {
    Path::new(db_sqlite_path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
        .join("meta")
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

// --- error mapping --------------------------------------------------------

/// `sendControllerError` for a `TagCategoryTreeError` (an `HttpError` whose body
/// is `{ code }` when a code is set): `{ message, code? }` at its status; a
/// propagated DB error maps to the 500 fallback.
fn tree_err_response(err: TreeErr) -> Response {
    match err {
        TreeErr::Http {
            status,
            message,
            code,
        } => {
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

/// `sendControllerError` for a `MetaCategoryMergeError` (a duck-typed error with
/// `.status`; `name`/`status` are omitted from the body): `{ message }` at its
/// status; a propagated DB error maps to the 500 fallback.
fn merge_err_response(err: MergeErr) -> Response {
    match err {
        MergeErr::Merge { status, message } => {
            let code_status = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_REQUEST);
            http::send_json(code_status, &json!({ "message": message }))
        }
        MergeErr::Db(e) => http::send_server_error(e.to_string()),
    }
}

/// `sendControllerError` for `duplicate`'s `HttpError` (no `body`, so just
/// `{ message }` at its status); a propagated DB error maps to the 500 fallback.
fn dup_err_response(err: DuplicateErr) -> Response {
    match err {
        DuplicateErr::Http { status, message } => {
            let code_status = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_REQUEST);
            http::send_json(code_status, &json!({ "message": message }))
        }
        DuplicateErr::Db(e) => http::send_server_error(e.to_string()),
    }
}

// --- MetaWriteRequestSchema -----------------------------------------------
// `MetaSchema.omit({ id: true }).partial().passthrough()`. Every field is
// optional; validation runs in MetaSchema key order (drives issue order) and
// builds the coerced body that `validateBody` would hand the repository.

/// Schema-declared keys (14), so `.passthrough()` can tell unknown keys apart.
const META_KNOWN: &[&str] = &[
    "name",
    "parser",
    "icon",
    "chipVariant",
    "color",
    "rating",
    "favorite",
    "synonyms",
    "imageAspectRatio",
    "tagPageDesign",
    "hidden",
    "order",
    "parentMetaId",
    "type",
];

/// `optionalNullableStringSchema` = `z.preprocess(v => v === null ? undefined :
/// v, z.string().optional())`: absent / null -> dropped; string -> kept;
/// anything else -> "Expected string, received X".
fn v_nullable_string(
    obj: &Map<String, Value>,
    key: &str,
    out: &mut Map<String, Value>,
    issues: &mut Issues,
) {
    match obj.get(key) {
        None | Some(Value::Null) => {}
        Some(Value::String(s)) => {
            out.insert(key.into(), Value::String(s.clone()));
        }
        Some(other) => issues.push((
            key.into(),
            format!("Expected string, received {}", type_name(other)),
        )),
    }
}

/// `z.boolean().optional()`: absent -> dropped; boolean -> kept; null / other ->
/// "Expected boolean, received X".
fn v_boolean_opt(
    obj: &Map<String, Value>,
    key: &str,
    out: &mut Map<String, Value>,
    issues: &mut Issues,
) {
    match obj.get(key) {
        None => {}
        Some(Value::Bool(b)) => {
            out.insert(key.into(), Value::Bool(*b));
        }
        Some(other) => issues.push((
            key.into(),
            format!("Expected boolean, received {}", type_name(other)),
        )),
    }
}

/// `optionalCoercedBooleanSchema`: absent -> dropped; boolean/number/null/enum
/// coerced (null -> false, kept); out-of-union -> "Invalid input".
fn v_coerced_bool(
    obj: &Map<String, Value>,
    key: &str,
    out: &mut Map<String, Value>,
    issues: &mut Issues,
) {
    if let Some(v) = obj.get(key) {
        match coerce_boolean(v) {
            Some(b) => {
                out.insert(key.into(), Value::Bool(b));
            }
            None => issues.push((key.into(), "Invalid input".into())),
        }
    }
}

/// `optionalNullableCoercedNumberSchema` = `z.preprocess(v => v === null ?
/// undefined : v, z.coerce.number().optional())`: absent / null -> dropped;
/// else `Number(v)`, NaN -> "Expected number, received nan".
fn v_nullable_coerced_num(
    obj: &Map<String, Value>,
    key: &str,
    out: &mut Map<String, Value>,
    issues: &mut Issues,
) {
    match obj.get(key) {
        None | Some(Value::Null) => {}
        Some(v) => match coerce_number(v) {
            Some(n) => {
                out.insert(key.into(), Value::Number(n));
            }
            None => issues.push((key.into(), "Expected number, received nan".into())),
        },
    }
}

/// `parentMetaId: z.coerce.number().nullable().optional()`: absent -> dropped;
/// null -> kept as null (NOT the preprocess variant); else `Number(v)`, NaN ->
/// "Expected number, received nan".
fn v_parent_meta_id(obj: &Map<String, Value>, out: &mut Map<String, Value>, issues: &mut Issues) {
    match obj.get("parentMetaId") {
        None => {}
        Some(Value::Null) => {
            out.insert("parentMetaId".into(), Value::Null);
        }
        Some(v) => match coerce_number(v) {
            Some(n) => {
                out.insert("parentMetaId".into(), Value::Number(n));
            }
            None => issues.push(("parentMetaId".into(), "Expected number, received nan".into())),
        },
    }
}

/// Validate a body against `MetaWriteRequestSchema`, returning the coerced body
/// (`validateBody`'s output) or the collected issues.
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

    v_nullable_string(&obj, "name", &mut out, &mut issues);
    v_boolean_opt(&obj, "parser", &mut out, &mut issues);
    v_nullable_string(&obj, "icon", &mut out, &mut issues);
    v_nullable_string(&obj, "chipVariant", &mut out, &mut issues);
    v_boolean_opt(&obj, "color", &mut out, &mut issues);
    v_boolean_opt(&obj, "rating", &mut out, &mut issues);
    v_coerced_bool(&obj, "favorite", &mut out, &mut issues);
    v_boolean_opt(&obj, "synonyms", &mut out, &mut issues);
    v_nullable_coerced_num(&obj, "imageAspectRatio", &mut out, &mut issues);
    v_nullable_string(&obj, "tagPageDesign", &mut out, &mut issues);
    v_boolean_opt(&obj, "hidden", &mut out, &mut issues);
    v_nullable_coerced_num(&obj, "order", &mut out, &mut issues);
    v_parent_meta_id(&obj, &mut out, &mut issues);
    v_nullable_string(&obj, "type", &mut out, &mut issues);

    // .passthrough(): unknown keys pass through unchanged.
    for (k, v) in &obj {
        if !META_KNOWN.contains(&k.as_str()) {
            out.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }

    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(out)
}

// --- MergeCategoriesRequestSchema -----------------------------------------
// `z.object({ survivorId: z.union([z.number(), z.string()]),
//             sourceIds: z.array(z.union([z.number(), z.string()])).min(1) })`.

/// Returns `(survivorId raw value, sourceIds elements)`.
fn validate_merge(body: Value) -> Result<(Value, Vec<Value>), Issues> {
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

    // survivorId: z.union([number, string]) (required). A missing union field
    // surfaces as an invalid_union issue ("Invalid input"), NOT "Required"
    // (zod only emits "Required" for a missing invalid_type field like an array).
    match obj.get("survivorId") {
        None => issues.push(("survivorId".into(), "Invalid input".into())),
        Some(Value::Number(_)) | Some(Value::String(_)) => {}
        Some(_) => issues.push(("survivorId".into(), "Invalid input".into())),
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
    let survivor = obj.get("survivorId").cloned().unwrap_or(Value::Null);
    Ok((survivor, source_ids))
}

// --- DuplicateCategoryRequestSchema ---------------------------------------
// `z.object({ id: z.union([z.number(), z.string()]),
//             name: z.string().nullable().optional() })` (no `.passthrough()`:
// unknown keys are stripped, but `duplicate` only reads `id`/`name`).

/// Returns `(id raw value, name)` where `name` is `None` when absent, else the
/// validated string-or-null `Value`.
fn validate_duplicate(body: Value) -> Result<(Value, Option<Value>), Issues> {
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

    // id: z.union([number, string]) (required). A missing/out-of-union value
    // surfaces as an invalid_union issue ("Invalid input").
    match obj.get("id") {
        None => issues.push(("id".into(), "Invalid input".into())),
        Some(Value::Number(_)) | Some(Value::String(_)) => {}
        Some(_) => issues.push(("id".into(), "Invalid input".into())),
    }

    // name: z.string().nullable().optional(): absent -> undefined (dropped);
    // null -> kept; string -> kept; anything else -> "Expected string, …".
    let name = match obj.get("name") {
        None => None,
        Some(Value::Null) => Some(Value::Null),
        Some(Value::String(s)) => Some(Value::String(s.clone())),
        Some(other) => {
            issues.push((
                "name".into(),
                format!("Expected string, received {}", type_name(other)),
            ));
            None
        }
    };

    if !issues.is_empty() {
        return Err(issues);
    }
    let id = obj.get("id").cloned().unwrap_or(Value::Null);
    Ok((id, name))
}

// --- ExportChipRecipeRequestSchema ----------------------------------------
// z.object({ metaIds: z.array(z.union([number, string])).optional(),
//            name: z.string().trim().min(1),
//            id: z.string().trim().min(1).optional(),
//            description: z.string().optional(),
//            author: z.string().optional(),
//            category: z.string().optional(),
//            sfw: z.boolean().optional(),
//            includeTags: z.boolean().optional() })  (no .passthrough()).
// Issues are collected in this schema key order.

/// `z.string().trim().min(1)` (required): absent -> "Required"; non-string ->
/// "Expected string, received X"; empty-after-trim -> the min(1) message. The
/// stored value is the trimmed string.
fn v_required_trim_min1(
    obj: &Map<String, Value>,
    key: &str,
    issues: &mut Issues,
) -> Option<String> {
    match obj.get(key) {
        None => {
            issues.push((key.into(), "Required".into()));
            None
        }
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                issues.push((key.into(), "String must contain at least 1 character(s)".into()));
                None
            } else {
                Some(t.to_string())
            }
        }
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(other)),
            ));
            None
        }
    }
}

/// `z.string().trim().min(1).optional()`: absent -> None (no issue); null ->
/// "Expected string, received null" (optional allows only undefined); non-string
/// -> "Expected string, received X"; empty-after-trim -> min(1) message. The
/// stored value is the trimmed string.
fn v_optional_trim_min1(
    obj: &Map<String, Value>,
    key: &str,
    issues: &mut Issues,
) -> Option<String> {
    match obj.get(key) {
        None => None,
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                issues.push((key.into(), "String must contain at least 1 character(s)".into()));
                None
            } else {
                Some(t.to_string())
            }
        }
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(other)),
            ));
            None
        }
    }
}

/// `z.string().optional()` (no trim): absent -> None; non-string (null included)
/// -> "Expected string, received X"; string -> kept verbatim.
fn v_optional_string(
    obj: &Map<String, Value>,
    key: &str,
    issues: &mut Issues,
) -> Option<String> {
    match obj.get(key) {
        None => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(other)),
            ));
            None
        }
    }
}

/// `z.boolean().optional()`: absent -> None; boolean -> kept; else "Expected
/// boolean, received X".
fn v_optional_bool(
    obj: &Map<String, Value>,
    key: &str,
    issues: &mut Issues,
) -> Option<bool> {
    match obj.get(key) {
        None => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected boolean, received {}", type_name(other)),
            ));
            None
        }
    }
}

/// Validate a body against `ExportChipRecipeRequestSchema`, returning the
/// `ExportInput` the service receives or the collected issues.
fn validate_export(body: Value) -> Result<ExportInput, Issues> {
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

    // metaIds: z.array(z.union([number, string])).optional(). `.optional()`
    // allows only undefined, so null -> "Expected array, received null".
    let meta_ids = match obj.get("metaIds") {
        None => None,
        Some(Value::Array(a)) => {
            for (i, el) in a.iter().enumerate() {
                if !matches!(el, Value::Number(_) | Value::String(_)) {
                    issues.push((format!("metaIds.{i}"), "Invalid input".into()));
                }
            }
            Some(a.clone())
        }
        Some(other) => {
            issues.push((
                "metaIds".into(),
                format!("Expected array, received {}", type_name(other)),
            ));
            None
        }
    };

    let name = v_required_trim_min1(&obj, "name", &mut issues);
    let id = v_optional_trim_min1(&obj, "id", &mut issues);
    let description = v_optional_string(&obj, "description", &mut issues);
    let author = v_optional_string(&obj, "author", &mut issues);
    let category = v_optional_string(&obj, "category", &mut issues);
    let sfw = v_optional_bool(&obj, "sfw", &mut issues);
    let include_tags = v_optional_bool(&obj, "includeTags", &mut issues);

    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(ExportInput {
        meta_ids,
        // name is validated non-empty, so this unwrap never trips.
        name: name.unwrap_or_default(),
        id,
        description,
        author,
        category,
        sfw,
        // includeTags = Boolean(input.includeTags): absent -> false.
        include_tags: include_tags.unwrap_or(false),
    })
}

// --- ImportChipRecipeRequestSchema validation (preview/import body) --------
//
// `z.object({ recipe: ChipRecipeSchema })`. These path-aware helpers mirror the
// flat `v_*` validators above but take the leaf key to look up and the full
// dotted path to report, so nested issues read e.g. `recipe.fields.0.name`.
// Issue order follows zod: object keys in shape-definition order, arrays with the
// `.min()` issue before per-element issues, each element parsed to completion
// before the next.

const RECIPE_FIELD_TYPES: [&str; 6] = ["array", "string", "number", "boolean", "date", "rating"];
const RECIPE_TYPE_EXPECTED: &str =
    "'array' | 'string' | 'number' | 'boolean' | 'date' | 'rating'";

/// `z.string().trim().min(1)` (required) at `path`.
fn vt_req_trim_min1(
    obj: &Map<String, Value>,
    leaf: &str,
    path: &str,
    issues: &mut Issues,
) -> Option<String> {
    match obj.get(leaf) {
        None => {
            issues.push((path.into(), "Required".into()));
            None
        }
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                issues.push((path.into(), "String must contain at least 1 character(s)".into()));
                None
            } else {
                Some(t.to_string())
            }
        }
        Some(other) => {
            issues.push((path.into(), format!("Expected string, received {}", type_name(other))));
            None
        }
    }
}

/// `z.string().optional()` (no trim) at `path`: absent -> None; null/other ->
/// "Expected string, received X"; string -> kept verbatim.
fn vt_opt_string(
    obj: &Map<String, Value>,
    leaf: &str,
    path: &str,
    issues: &mut Issues,
) -> Option<String> {
    match obj.get(leaf) {
        None => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => {
            issues.push((path.into(), format!("Expected string, received {}", type_name(other))));
            None
        }
    }
}

/// `z.string().nullable().optional()` at `path`: absent/null/string ok (value
/// unused by the dry run); other -> "Expected string, received X".
fn vt_nullable_opt_string(obj: &Map<String, Value>, leaf: &str, path: &str, issues: &mut Issues) {
    match obj.get(leaf) {
        None | Some(Value::Null) | Some(Value::String(_)) => {}
        Some(other) => {
            issues.push((path.into(), format!("Expected string, received {}", type_name(other))));
        }
    }
}

/// `z.boolean().optional()` at `path`.
fn vt_opt_bool(
    obj: &Map<String, Value>,
    leaf: &str,
    path: &str,
    issues: &mut Issues,
) -> Option<bool> {
    match obj.get(leaf) {
        None => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(other) => {
            issues.push((path.into(), format!("Expected boolean, received {}", type_name(other))));
            None
        }
    }
}

/// `z.number().optional()` at `path` (value unused by the dry run).
fn vt_opt_number(obj: &Map<String, Value>, leaf: &str, path: &str, issues: &mut Issues) {
    match obj.get(leaf) {
        None | Some(Value::Number(_)) => {}
        Some(other) => {
            issues.push((path.into(), format!("Expected number, received {}", type_name(other))));
        }
    }
}

/// `z.literal("mediachips.chip-recipe")` at `path`.
fn vt_literal_str(obj: &Map<String, Value>, leaf: &str, path: &str, expected: &str, issues: &mut Issues) {
    let ok = matches!(obj.get(leaf), Some(Value::String(s)) if s == expected);
    if !ok {
        issues.push((path.into(), format!("Invalid literal value, expected \"{expected}\"")));
    }
}

/// `z.literal(1)` at `path` (numeric equality: 1 and 1.0 both match).
fn vt_literal_num1(obj: &Map<String, Value>, leaf: &str, path: &str, issues: &mut Issues) {
    let ok = matches!(obj.get(leaf), Some(Value::Number(n)) if n.as_f64() == Some(1.0));
    if !ok {
        issues.push((path.into(), "Invalid literal value, expected 1".into()));
    }
}

/// `z.enum([...])` for a field `type` at `path`.
fn vt_enum_type(
    obj: &Map<String, Value>,
    leaf: &str,
    path: &str,
    issues: &mut Issues,
) -> Option<String> {
    match obj.get(leaf) {
        Some(Value::String(s)) => {
            if RECIPE_FIELD_TYPES.contains(&s.as_str()) {
                Some(s.clone())
            } else {
                issues.push((
                    path.into(),
                    format!(
                        "Invalid enum value. Expected {RECIPE_TYPE_EXPECTED}, received '{s}'"
                    ),
                ));
                None
            }
        }
        None => {
            // not a string, received undefined -> invalid_type "Required"
            issues.push((path.into(), "Required".into()));
            None
        }
        Some(other) => {
            issues.push((
                path.into(),
                format!("Expected {RECIPE_TYPE_EXPECTED}, received {}", type_name(other)),
            ));
            None
        }
    }
}

/// `z.union([z.enum(CATEGORIES), z.string()]).optional()` at `path`: any string
/// passes (the second member); absent -> None; anything else -> "Invalid input".
fn vt_category(
    obj: &Map<String, Value>,
    leaf: &str,
    path: &str,
    issues: &mut Issues,
) -> Option<String> {
    match obj.get(leaf) {
        None => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => {
            issues.push((path.into(), "Invalid input".into()));
            None
        }
    }
}

/// `z.array(z.string().trim().min(1))` at `path`, optionally `.min(1)` and
/// optionally required. Returns the trimmed, non-empty elements.
fn vt_string_array(
    v: Option<&Value>,
    path: &str,
    issues: &mut Issues,
    array_min1: bool,
    required: bool,
) -> Vec<String> {
    let arr = match v {
        None => {
            if required {
                issues.push((path.into(), "Required".into()));
            }
            return Vec::new();
        }
        Some(Value::Array(a)) => a,
        Some(other) => {
            issues.push((path.into(), format!("Expected array, received {}", type_name(other))));
            return Vec::new();
        }
    };
    if array_min1 && arr.is_empty() {
        issues.push((path.into(), "Array must contain at least 1 element(s)".into()));
    }
    let mut out = Vec::new();
    for (i, el) in arr.iter().enumerate() {
        let ep = format!("{path}.{i}");
        match el {
            Value::String(s) => {
                let t = s.trim();
                if t.is_empty() {
                    issues.push((ep, "String must contain at least 1 character(s)".into()));
                } else {
                    out.push(t.to_string());
                }
            }
            other => {
                issues.push((ep, format!("Expected string, received {}", type_name(other))));
            }
        }
    }
    out
}

/// `ChipRecipeSeedTagSchema` element at `path`.
fn validate_seed(v: &Value, path: &str, issues: &mut Issues) -> PreviewSeed {
    let obj = match v {
        Value::Object(m) => m,
        other => {
            issues.push((path.into(), format!("Expected object, received {}", type_name(other))));
            return PreviewSeed {
                name: String::new(),
                parent_names: Vec::new(),
                raw: serde_json::Map::new(),
            };
        }
    };
    let name = vt_req_trim_min1(obj, "name", &format!("{path}.name"), issues);
    vt_opt_string(obj, "synonyms", &format!("{path}.synonyms"), issues);
    vt_nullable_opt_string(obj, "color", &format!("{path}.color"), issues);
    vt_nullable_opt_string(obj, "country", &format!("{path}.country"), issues);
    vt_opt_bool(obj, "favorite", &format!("{path}.favorite"), issues);
    vt_opt_number(obj, "rating", &format!("{path}.rating"), issues);
    vt_nullable_opt_string(obj, "bookmark", &format!("{path}.bookmark"), issues);
    let parent_names =
        vt_string_array(obj.get("parentNames"), &format!("{path}.parentNames"), issues, false, false);
    PreviewSeed { name: name.unwrap_or_default(), parent_names, raw: obj.clone() }
}

/// `ChipRecipeFieldSchema` element at `path`.
fn validate_field(v: &Value, path: &str, issues: &mut Issues) -> PreviewField {
    let obj = match v {
        Value::Object(m) => m,
        other => {
            issues.push((path.into(), format!("Expected object, received {}", type_name(other))));
            return PreviewField {
                key: String::new(),
                type_: String::new(),
                name: String::new(),
                tags: Vec::new(),
                raw: serde_json::Map::new(),
            };
        }
    };
    let key = vt_req_trim_min1(obj, "key", &format!("{path}.key"), issues);
    let type_ = vt_enum_type(obj, "type", &format!("{path}.type"), issues);
    let name = vt_req_trim_min1(obj, "name", &format!("{path}.name"), issues);
    vt_opt_string(obj, "icon", &format!("{path}.icon"), issues);
    vt_opt_string(obj, "hint", &format!("{path}.hint"), issues);
    vt_opt_string(obj, "chipVariant", &format!("{path}.chipVariant"), issues);
    vt_opt_bool(obj, "chipLabel", &format!("{path}.chipLabel"), issues);
    vt_opt_bool(obj, "color", &format!("{path}.color"), issues);
    vt_opt_bool(obj, "autoColorFromImage", &format!("{path}.autoColorFromImage"), issues);
    vt_opt_bool(obj, "synonyms", &format!("{path}.synonyms"), issues);
    vt_opt_bool(obj, "nested", &format!("{path}.nested"), issues);
    vt_opt_bool(obj, "favorite", &format!("{path}.favorite"), issues);
    vt_opt_bool(obj, "rating", &format!("{path}.rating"), issues);
    vt_opt_bool(obj, "bookmark", &format!("{path}.bookmark"), issues);
    vt_opt_bool(obj, "country", &format!("{path}.country"), issues);
    vt_opt_bool(obj, "parser", &format!("{path}.parser"), issues);
    vt_nullable_opt_string(obj, "pathRegex", &format!("{path}.pathRegex"), issues);
    vt_nullable_opt_string(obj, "pathRegexReplace", &format!("{path}.pathRegexReplace"), issues);
    vt_opt_bool(obj, "pathRegexCreateTags", &format!("{path}.pathRegexCreateTags"), issues);
    vt_opt_bool(obj, "pathRegexEnabled", &format!("{path}.pathRegexEnabled"), issues);
    vt_opt_number(obj, "imageAspectRatio", &format!("{path}.imageAspectRatio"), issues);
    vt_opt_string(obj, "tagPageDesign", &format!("{path}.tagPageDesign"), issues);
    vt_opt_bool(obj, "hidden", &format!("{path}.hidden"), issues);
    vt_opt_bool(obj, "marks", &format!("{path}.marks"), issues);
    vt_opt_bool(obj, "scraper", &format!("{path}.scraper"), issues);
    vt_nullable_opt_string(obj, "measurementUnit", &format!("{path}.measurementUnit"), issues);
    vt_opt_number(obj, "ratingMax", &format!("{path}.ratingMax"), issues);
    let tags = validate_tags(obj.get("tags"), &format!("{path}.tags"), issues);
    PreviewField {
        key: key.unwrap_or_default(),
        type_: type_.unwrap_or_default(),
        name: name.unwrap_or_default(),
        tags,
        raw: obj.clone(),
    }
}

/// `z.array(ChipRecipeSeedTagSchema).optional()` at `path`.
fn validate_tags(v: Option<&Value>, path: &str, issues: &mut Issues) -> Vec<PreviewSeed> {
    let arr = match v {
        None => return Vec::new(),
        Some(Value::Array(a)) => a,
        Some(other) => {
            issues.push((path.into(), format!("Expected array, received {}", type_name(other))));
            return Vec::new();
        }
    };
    arr.iter()
        .enumerate()
        .map(|(i, el)| validate_seed(el, &format!("{path}.{i}"), issues))
        .collect()
}

/// `z.array(ChipRecipeFieldSchema).min(1)` at `path` (required).
fn validate_fields(v: Option<&Value>, path: &str, issues: &mut Issues) -> Vec<PreviewField> {
    let arr = match v {
        None => {
            issues.push((path.into(), "Required".into()));
            return Vec::new();
        }
        Some(Value::Array(a)) => a,
        Some(other) => {
            issues.push((path.into(), format!("Expected array, received {}", type_name(other))));
            return Vec::new();
        }
    };
    if arr.is_empty() {
        issues.push((path.into(), "Array must contain at least 1 element(s)".into()));
    }
    arr.iter()
        .enumerate()
        .map(|(i, el)| validate_field(el, &format!("{path}.{i}"), issues))
        .collect()
}

/// `ChipRecipeMediaTypePinSchema` element at `path`.
fn validate_pin(v: &Value, path: &str, issues: &mut Issues) -> PreviewPin {
    let obj = match v {
        Value::Object(m) => m,
        other => {
            issues.push((path.into(), format!("Expected object, received {}", type_name(other))));
            return PreviewPin { media_type_name: String::new(), field_keys: Vec::new() };
        }
    };
    let media_type_name =
        vt_req_trim_min1(obj, "mediaTypeName", &format!("{path}.mediaTypeName"), issues);
    let field_keys =
        vt_string_array(obj.get("fieldKeys"), &format!("{path}.fieldKeys"), issues, true, true);
    PreviewPin { media_type_name: media_type_name.unwrap_or_default(), field_keys }
}

/// `z.array(ChipRecipeMediaTypePinSchema).optional()` at `path`.
fn validate_pins(v: Option<&Value>, path: &str, issues: &mut Issues) -> Vec<PreviewPin> {
    let arr = match v {
        None => return Vec::new(),
        Some(Value::Array(a)) => a,
        Some(other) => {
            issues.push((path.into(), format!("Expected array, received {}", type_name(other))));
            return Vec::new();
        }
    };
    arr.iter()
        .enumerate()
        .map(|(i, el)| validate_pin(el, &format!("{path}.{i}"), issues))
        .collect()
}

/// `ChipRecipeSchema` at `path` -> the captured `PreviewRecipe`.
fn validate_recipe(v: Option<&Value>, path: &str, issues: &mut Issues) -> PreviewRecipe {
    let obj = match v {
        Some(Value::Object(m)) => m,
        None => {
            issues.push((path.into(), "Required".into()));
            return empty_preview_recipe();
        }
        Some(other) => {
            issues.push((path.into(), format!("Expected object, received {}", type_name(other))));
            return empty_preview_recipe();
        }
    };
    vt_literal_str(obj, "format", &format!("{path}.format"), "mediachips.chip-recipe", issues);
    vt_literal_num1(obj, "version", &format!("{path}.version"), issues);
    let id = vt_req_trim_min1(obj, "id", &format!("{path}.id"), issues);
    let name = vt_req_trim_min1(obj, "name", &format!("{path}.name"), issues);
    let description = vt_opt_string(obj, "description", &format!("{path}.description"), issues);
    let author = vt_opt_string(obj, "author", &format!("{path}.author"), issues);
    let category = vt_category(obj, "category", &format!("{path}.category"), issues);
    let sfw = vt_opt_bool(obj, "sfw", &format!("{path}.sfw"), issues);
    vt_opt_string(obj, "createdAt", &format!("{path}.createdAt"), issues);
    let fields = validate_fields(obj.get("fields"), &format!("{path}.fields"), issues);
    let media_type_pins =
        validate_pins(obj.get("mediaTypePins"), &format!("{path}.mediaTypePins"), issues);
    PreviewRecipe {
        id: id.unwrap_or_default(),
        name: name.unwrap_or_default(),
        description,
        author,
        category,
        sfw,
        fields,
        media_type_pins,
    }
}

fn empty_preview_recipe() -> PreviewRecipe {
    PreviewRecipe {
        id: String::new(),
        name: String::new(),
        description: None,
        author: None,
        category: None,
        sfw: None,
        fields: Vec::new(),
        media_type_pins: Vec::new(),
    }
}

/// Validate a body against `ImportChipRecipeRequestSchema`
/// (`z.object({ recipe: ChipRecipeSchema })`), returning the validated recipe or
/// the collected issues.
fn validate_import(body: Value) -> Result<PreviewRecipe, Issues> {
    let root = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let recipe = validate_recipe(root.get("recipe"), "recipe", &mut issues);
    if issues.is_empty() {
        Ok(recipe)
    } else {
        Err(issues)
    }
}

// --- handlers -------------------------------------------------------------

/// POST /api/Meta (MetaWriteRequestSchema)
/// `validateMetaPathRegex(body)`: a non-blank `pathRegex` that `new RegExp(p,
/// 'iu')` rejects → 400 `{message: "Invalid regex: ..."}`.
fn meta_path_regex_error(body: &Map<String, Value>) -> Option<Response> {
    let pattern = match body.get("pathRegex") {
        None | Some(Value::Null) => return None,
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
    };
    if crate::paths::js_trim(&pattern).is_empty() {
        return None;
    }
    crate::services::js_regex_validate::validate_path_regex(&pattern)
        .err()
        .map(http::send_bad_request)
}

pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a meta");
    }
    let mut out = match validate_write(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    if let Some(resp) = meta_path_regex_error(&out) {
        return resp;
    }

    let mut conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    // parentMetaId = hasOwnProperty ? parseOptionalParentId(body.parentMetaId) : undefined
    if out.contains_key("parentMetaId") {
        if let Some(Some(pid)) = parse_optional_parent_id(out.get("parentMetaId")) {
            // if (parentMetaId) { transaction(assertNewMetaParent); body.parentMetaId = parentMetaId; }
            let tx = match conn.transaction() {
                Ok(t) => t,
                Err(e) => return http::send_server_error(e.to_string()),
            };
            if let Err(e) = assert_new_meta_parent(&tx, pid) {
                return tree_err_response(e);
            }
            if let Err(e) = tx.commit() {
                return http::send_server_error(e.to_string());
            }
            out.insert("parentMetaId".into(), Value::from(pid));
        }
    }

    let data = match meta::create(&conn, &out) {
        Ok(d) => d,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    // if (data.type === 'array') { mkdir <metaFolder>/<id>; ensureArrayMetaResources(id); }
    if data.get("type").and_then(Value::as_str) == Some("array") {
        if let Some(id) = data.get("id").and_then(Value::as_i64) {
            let dir = meta_folder(&q.path).join(id.to_string());
            let _ = std::fs::create_dir_all(&dir); // existsSync + mkdirSync(recursive)
            if let Err(e) = meta::ensure_array_meta_resources(&conn, id) {
                return http::send_server_error(e.to_string());
            }
        }
    }

    http::send_created(&data)
}

/// PUT /api/Meta/:id (MetaWriteRequestSchema)
pub async fn update(AxPath(id): AxPath<String>, Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update a meta");
    }
    let mut out = match validate_write(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    if let Some(resp) = meta_path_regex_error(&out) {
        return resp;
    }

    // metaId = parseInt(paramString(req.params.id), 10). A non-integer id falls
    // back to 0, a no-match sentinel (and <= 0 trips reparent's id guard, as
    // Node's NaN does).
    let meta_id = parse_int_id(&id).unwrap_or(0);

    let mut conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    // if hasOwnProperty('parentMetaId') { transaction(reparentMeta(metaId, parentMetaId ?? null)); delete body.parentMetaId; }
    if out.contains_key("parentMetaId") {
        let raw = out.get("parentMetaId").cloned().unwrap_or(Value::Null);
        let tx = match conn.transaction() {
            Ok(t) => t,
            Err(e) => return http::send_server_error(e.to_string()),
        };
        if let Err(e) = reparent_meta(&tx, meta_id, &raw) {
            return tree_err_response(e);
        }
        if let Err(e) = tx.commit() {
            return http::send_server_error(e.to_string());
        }
        out.remove("parentMetaId");
    }

    // conversion = hasOwnProperty('measurementUnit') ? applyMeasurementUnitChange(metaId, body.measurementUnit) : null
    let conversion = if out.contains_key("measurementUnit") {
        match apply_measurement_unit_change(&conn, meta_id, out.get("measurementUnit")) {
            Ok(c) => Some(c),
            Err(e) => return http::send_server_error(e.to_string()),
        }
    } else {
        None
    };

    // ratioBefore: the stored imageAspectRatio when the body changes it (None = no row).
    let ratio_before: Option<Option<f64>> = if out.contains_key("imageAspectRatio") {
        conn.query_row("SELECT imageAspectRatio FROM meta WHERE id = ?1", [meta_id], |r| r.get::<_, Option<f64>>(0))
            .ok()
    } else {
        None
    };

    if let Err(e) = meta::update_by_id(&conn, meta_id, &out) {
        return http::send_server_error(e.to_string());
    }

    // Number(ratioBefore) !== Number(body.imageAspectRatio) -> rerenderCategorySlots in the background.
    if let Some(before) = ratio_before {
        let after = match out.get("imageAspectRatio") {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
            Some(Value::Null) => 0.0,
            Some(Value::String(s)) => crate::validation::js_string_to_number(s).unwrap_or(f64::NAN),
            Some(Value::Bool(b)) => f64::from(u8::from(*b)),
            _ => f64::NAN,
        };
        if before.unwrap_or(0.0) != after {
            let db_file = q.path.clone();
            std::thread::spawn(move || {
                let lib = std::path::Path::new(&db_file).parent().and_then(|p| p.to_str()).map(str::to_string);
                if let (Ok(conn), Some(lib)) = (db::open_rw(&db_file), lib) {
                    crate::services::tag_covers::rerender_category_slots(&conn, &lib, meta_id);
                }
            });
        }
    }

    match conversion {
        Some(c) => http::send_ok(&json!({ "conversion": c })),
        None => http::send_ok(&json!({})),
    }
}

/// POST /api/Meta/mergeCategories (MergeCategoriesRequestSchema)
pub async fn merge_categories(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("merge categories");
    }
    let (survivor_raw, source_ids) = match validate_merge(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };

    let mut conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match merge_tag_categories(&mut conn, &q.path, &survivor_raw, &source_ids) {
        Ok(result) => http::send_ok(&result),
        Err(e) => merge_err_response(e),
    }
}

/// POST /api/Meta/duplicate (DuplicateCategoryRequestSchema)
pub async fn duplicate(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("duplicate a category");
    }
    let (id_raw, name_raw) = match validate_duplicate(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match duplicate_tag_category(&conn, &q.path, &id_raw, name_raw.as_ref()) {
        Ok(result) => http::send_created(&result),
        Err(e) => dup_err_response(e),
    }
}

/// DELETE /api/Meta/:id
pub async fn delete_one(AxPath(id): AxPath<String>, Query(q): Query<WriteQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete a meta");
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // id = Number(req.params.id): a non-integer id binds no row, so the deletes
    // are no-ops (and still return 200).
    if let Some(n) = number_id(&id) {
        if let Err(e) = meta_in_media_types::delete_by_meta_id(&conn, n) {
            return http::send_server_error(e.to_string());
        }
        if let Err(e) = pinned_metas::delete_by_meta_id(&conn, n) {
            return http::send_server_error(e.to_string());
        }
        if let Err(e) = meta::delete_by_id(&conn, n) {
            return http::send_server_error(e.to_string());
        }
    }
    // rmSync(path.join(metaFolder, paramString(req.params.id)), { recursive, force }).
    let dir = meta_folder(&q.path).join(&id);
    let _ = std::fs::remove_dir_all(&dir); // force: ignore a missing path

    http::send_status_ok()
}

// --- read handlers --------------------------------------------------------

/// GET /api/Meta
pub async fn find_all(Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match meta::find_all(&conn) {
        Ok(data) => http::send_ok(&data),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/Meta/:id
pub async fn find_one(AxPath(id): AxPath<String>, Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let data = match number_id(&id) {
        Some(n) => match meta::find_by_id(&conn, n) {
            Ok(v) => v.unwrap_or(Value::Null),
            Err(e) => return http::send_server_error(e.to_string()),
        },
        None => Value::Null,
    };
    http::send_ok(&data)
}

/// POST /api/Meta/latest (EmptyObjectRequestSchema)
pub async fn find_latest(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    // EmptyObjectRequestSchema = z.object({}).passthrough(): the body must be an
    // object, otherwise validateBody rejects it.
    if let Err(issues) = validate_object(parse_body(&body)) {
        return http::send_validation_error(issues);
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match meta::find_latest(&conn, 1) {
        Ok(data) => http::send_ok(&data),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

fn validate_object(body: Value) -> Result<(), Issues> {
    match body {
        Value::Object(_) => Ok(()),
        other => Err(vec![(
            "(root)".into(),
            format!("Expected object, received {}", type_name(&other)),
        )]),
    }
}

/// POST /api/Meta/exportChipRecipe (ExportChipRecipeRequestSchema). A READ: no
/// `confirm=1` gate. On no selectable fields the service throws
/// `HttpError(400, 'No metadata fields selected for export.')`.
pub async fn export_recipe(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let input = match validate_export(parse_body(&body)) {
        Ok(d) => d,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match export_chip_recipe(&conn, &input) {
        Ok(recipe) => http::send_ok(&recipe),
        Err(ExportErr::NoFields) => http::send_json(
            StatusCode::BAD_REQUEST,
            &json!({ "message": "No metadata fields selected for export." }),
        ),
        Err(ExportErr::Db(e)) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/Meta/previewChipRecipe (ImportChipRecipeRequestSchema). Runs
/// `applyChipRecipe(db, recipe, dryRun=true)`, a pure READ: no `confirm=1` gate,
/// no writes (no meta/tag create, no metaInMediaTypes insert, no FS mkdir), and
/// the result carries no `createdAt`.
pub async fn preview_recipe(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let recipe = match validate_import(parse_body(&body)) {
        Ok(r) => r,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match preview_chip_recipe(&conn, &recipe) {
        Ok(result) => http::send_ok(&result),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/Meta/importChipRecipe (ImportChipRecipeRequestSchema). Runs
/// `applyChipRecipe(db, recipe, dryRun=false)`, a WRITE: gated by `confirm=1`.
/// Creates metas/tags/nested links/pins for real (autocommit per statement; the
/// Node controller wraps no transaction), does the array-meta FS `mkdir`, and
/// returns the same count/recipe/fieldNames shape as preview.
pub async fn import_recipe(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("import a chip recipe");
    }
    let recipe = match validate_import(parse_body(&body)) {
        Ok(r) => r,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match import_chip_recipe(&conn, &recipe, &meta_folder(&q.path)) {
        Ok(result) => http::send_ok(&result),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

use crate::services::chip_recipe_catalog as catalog;

/// Maps a `CatalogError` (a thrown `HttpError`) to the controller's
/// `sendControllerError` envelope: `{ message }` at the error's status.
fn catalog_error_response(err: catalog::CatalogError) -> Response {
    let status =
        StatusCode::from_u16(err.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    http::send_json(status, &json!({ "message": err.message }))
}

/// GET /api/Meta/chipRecipeCatalog — `fetchChipRecipeCatalog()` then
/// `sendOk({ ...catalog, discord })`. No DB / no library path; the auth gate
/// lets it through (see `auth::auth_gate`).
pub async fn chip_recipe_catalog() -> Response {
    match catalog::fetch_chip_recipe_catalog().await {
        Ok(cat) => {
            let mut obj = match cat {
                Value::Object(m) => m,
                other => return http::send_ok(&other),
            };
            obj.insert("discord".into(), catalog::chip_recipe_discord_info());
            http::send_ok(&Value::Object(obj))
        }
        Err(e) => catalog_error_response(e),
    }
}

#[derive(Deserialize)]
pub struct CatalogFileQuery {
    pub path: Option<String>,
}

/// GET /api/Meta/chipRecipeCatalogFile — `validateQuery(ChipRecipeCatalogFileQuerySchema)`
/// then `fetchChipRecipeFromCatalog(req.query.path)` and `sendOk(recipe)`. The
/// `path` query here is the recipe-relative path (not a library db), so the auth
/// gate lets this route through without a library.
pub async fn chip_recipe_catalog_file(Query(q): Query<CatalogFileQuery>) -> Response {
    // validateQuery(ChipRecipeCatalogFileQuerySchema) = { path: z.string().trim().min(1) }.
    let trimmed = match q.path.as_deref() {
        None => {
            return http::send_query_validation_error(vec![(
                "path".into(),
                "Required".into(),
            )])
        }
        Some(raw) => catalog::js_trim(raw).to_string(),
    };
    if trimmed.is_empty() {
        return http::send_query_validation_error(vec![(
            "path".into(),
            "String must contain at least 1 character(s)".into(),
        )]);
    }
    match catalog::fetch_chip_recipe_from_catalog(&trimmed).await {
        Ok(recipe) => http::send_ok(&recipe),
        Err(e) => catalog_error_response(e),
    }
}
