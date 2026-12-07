//! `BulkMeta.apply` service — a faithful port of
//! `api/services/bulkMetaEdit.js` (`applyBulkMetaEdit` + `applyPresetBulkEdit`)
//! and its row builders in `api/services/bulkMetaEditRows.js`.
//!
//! Applies a batch of meta edits to a set of media or tag ids. Each `change`
//! (keyed by `editType`: 1 = clear, 2 = replace, 3 = add) clears and/or inserts
//! array-tag links (`tagsInMedia` / `tagsInTags`) or scalar values
//! (`valuesInMedia` / `valuesInTags`); each `presetChange` writes a built-in
//! field (`rating` / `favorite` / `views`) through the entity repo's own
//! `updateByIds`. Returns `{ updated, changes }` where `updated` is the unique
//! item count and `changes` the number of applied change + preset entries.
//!
//! Faithful-port notes / documented divergences:
//!  * `uniqueItemIds` reproduces `[...new Set(itemIds.filter(Boolean)
//!    .map(Number))]` (falsy raw ids dropped, `Number()` coercion, NaN-aware
//!    Set-dedup) for the `updated` count. Only finite-integral ids become SQL
//!    operands: a non-integral / non-finite / NaN item id (pathological — the FK
//!    columns are integer PKs) is excluded from the DB ops but still counted in
//!    `updated`, matching `uniqueItemIds.length`. The harness exercises integer /
//!    numeric-string ids only.
//!  * A change's `metaId` and an array change's `tagId`s likewise reach SQL only
//!    when finite-integral; a non-integer `metaId` makes the change's DB ops a
//!    no-op (Node would bind NULL / REAL into integer columns), while the change
//!    is still counted. Realistic payloads always carry integer ids.
//!  * `invalidateMediaDerivedCaches()` (the controller's post-write call) is an
//!    in-memory cache flush on the Node process with no persisted effect, so it
//!    is intentionally not ported.

use rusqlite::Connection;
use serde_json::{json, Map, Number, Value};

use crate::repositories::{
    media, tags, tags_in_media, tags_in_tags, values_in_media, values_in_tags,
};

/// `BULK_INSERT_CHUNK_SIZE` — id-batch size for deletes and preset updates.
const BULK_INSERT_CHUNK_SIZE: usize = 200;
/// Row-batch size for the join-table bulk inserts (`chunkArray(rows, 500)`).
const ROW_CHUNK_SIZE: usize = 500;

/// `PRESET_FIELDS` (api/services/bulkMetaEditRows.js).
fn is_preset_field(field: &str) -> bool {
    matches!(field, "rating" | "favorite" | "views")
}

const MAX_SAFE_INT: f64 = 9.007_199_254_740_992e15;

/// JS truthiness of a raw JSON value (for `itemIds.filter(Boolean)`): null /
/// false / 0 / NaN / "" are falsy; every array and object is truthy.
fn truthy_value(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// JS `Number(value)` for a present JSON value.
fn js_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => crate::validation::js_string_to_number(s).unwrap_or(f64::NAN),
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::Null => 0.0,
        // Number([]) === 0 / Number([n]) === n / Number({}) === NaN are edge
        // cases that never carry an id; treat array/object as NaN.
        _ => f64::NAN,
    }
}

/// `Number(value)` for an optional field: an absent field is `undefined`,
/// `Number(undefined) === NaN`.
fn js_number_opt(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(x) => js_number(x),
    }
}

/// JS `!value` is false exactly when value is a non-zero, non-NaN number.
fn truthy_f64(n: f64) -> bool {
    n != 0.0 && !n.is_nan()
}

/// A finite integral f64 as an i64 SQL operand, else None (pathological id).
fn as_sql_id(n: f64) -> Option<i64> {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < MAX_SAFE_INT {
        Some(n as i64)
    } else {
        None
    }
}

/// JS `String(value)` for a JSON value (used by the value-row builder, where the
/// row value is `String(value ?? '')`). Scalars match exactly; an array joins its
/// elements (null/undefined -> "") with ","; an object -> "[object Object]".
fn js_string(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|e| match e {
                Value::Null => String::new(),
                other => js_string(other),
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// `String(value ?? '')`: null / undefined (absent) -> "", else `String(value)`.
fn string_nullish(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(other) => js_string(other),
    }
}

/// A finite f64 as a JSON number (integral -> integer form, else float).
fn f64_to_json(n: f64) -> Value {
    if n.fract() == 0.0 && n.is_finite() && n.abs() < MAX_SAFE_INT {
        Value::Number(Number::from(n as i64))
    } else {
        Number::from_f64(n).map(Value::Number).unwrap_or(Value::Null)
    }
}

/// `buildTagRows(itemType, itemIds, metaId, tagIds)` -> `(itemId, tagId, metaId)`
/// tuples in the column order both `tagsInMedia`/`tagsInTags` `bulkCreate` expect
/// (mediaId/parentTagId, tagId, metaId). Non-integral tag ids are skipped.
fn build_tag_rows(sql_ids: &[i64], meta_id: i64, tag_ids: &[Value]) -> Vec<(i64, i64, i64)> {
    let mut rows = Vec::new();
    for &item in sql_ids {
        for tv in tag_ids {
            if let Some(tag_id) = as_sql_id(js_number(tv)) {
                rows.push((item, tag_id, meta_id));
            }
        }
    }
    rows
}

/// `buildMediaValueRows` / `buildTagValueRows`: `(itemId, metaId,
/// Some(String(value ?? '')))` for each item (the storage-serialize step keeps
/// the already-stringified value verbatim).
fn build_value_rows(
    sql_ids: &[i64],
    meta_id: i64,
    value: Option<&Value>,
) -> Vec<(i64, i64, Option<Value>)> {
    let s = string_nullish(value);
    sql_ids
        .iter()
        .map(|&id| (id, meta_id, Some(Value::String(s.clone()))))
        .collect()
}

/// `normalizePresetValue(field, editType, value)`.
fn normalize_preset_value(field: &str, edit_type: f64, value: Option<&Value>) -> Value {
    if edit_type == 1.0 {
        // clear: favorite -> false, numeric field -> 0
        if field == "favorite" {
            Value::Bool(false)
        } else {
            Value::Number(Number::from(0))
        }
    } else if field == "favorite" {
        // value === true || value === 1 || value === '1'
        let b = matches!(value, Some(Value::Bool(true)))
            || matches!(value, Some(Value::Number(n)) if n.as_f64() == Some(1.0))
            || matches!(value, Some(Value::String(s)) if s == "1");
        Value::Bool(b)
    } else {
        // numeric = Number(value); Number.isFinite(numeric) ? numeric : 0
        let numeric = js_number_opt(value);
        if numeric.is_finite() {
            f64_to_json(numeric)
        } else {
            Value::Number(Number::from(0))
        }
    }
}

/// `applyPresetBulkEdit(db, itemType, itemIds, presetChanges)`.
fn apply_preset_bulk_edit(
    conn: &Connection,
    is_media: bool,
    sql_ids: &[i64],
    preset_changes: &[Value],
) -> Result<i64, String> {
    let mut applied = 0;
    for change in preset_changes {
        let edit_type = js_number_opt(change.get("editType"));
        // if (!editType || editType === 3) continue;
        if !truthy_f64(edit_type) || edit_type == 3.0 {
            continue;
        }
        // field = String(change.field || '')
        let field = match change.get("field") {
            Some(v) if truthy_value(v) => js_string(v),
            _ => String::new(),
        };
        if !is_preset_field(&field) {
            continue;
        }
        let value = normalize_preset_value(&field, edit_type, change.get("value"));
        let mut payload: Map<String, Value> = Map::new();
        payload.insert(field.clone(), value);
        for batch in sql_ids.chunks(BULK_INSERT_CHUNK_SIZE) {
            if is_media {
                media::update_by_ids(conn, batch, &payload, false)?;
            } else {
                tags::update_by_ids(conn, batch, &payload).map_err(|e| e.to_string())?;
            }
        }
        applied += 1;
    }
    Ok(applied)
}

/// `applyBulkMetaEdit(db, { itemType, itemIds, changes, presetChanges })`.
pub fn apply_bulk_meta_edit(
    conn: &Connection,
    item_type: &str,
    item_ids: &[Value],
    changes: &[Value],
    preset_changes: &[Value],
) -> Result<Value, String> {
    let is_media = item_type == "media";

    // uniqueItemIds = [...new Set(itemIds.filter(Boolean).map(Number))]
    let mut unique: Vec<f64> = Vec::new();
    for item in item_ids {
        if !truthy_value(item) {
            continue;
        }
        let n = js_number(item);
        let seen = unique
            .iter()
            .any(|x| *x == n || (x.is_nan() && n.is_nan()));
        if !seen {
            unique.push(n);
        }
    }
    if unique.is_empty() {
        return Ok(json!({ "updated": 0, "changes": 0 }));
    }
    let sql_ids: Vec<i64> = unique.iter().copied().filter_map(as_sql_id).collect();

    let mut applied: i64 = 0;
    for change in changes {
        let edit_type = js_number_opt(change.get("editType"));
        // if (!editType) continue;  (skips 0 / NaN)
        if !truthy_f64(edit_type) {
            continue;
        }
        let meta_id = as_sql_id(js_number_opt(change.get("metaId")));
        let is_array = change.get("metaType").and_then(Value::as_str) == Some("array");
        let value = change.get("value");

        if let Some(mid) = meta_id {
            // deletes: editType 1 (clear) or 2 (replace)
            if edit_type == 1.0 || edit_type == 2.0 {
                for batch in sql_ids.chunks(BULK_INSERT_CHUNK_SIZE) {
                    if is_array {
                        if is_media {
                            tags_in_media::delete_by_media_ids_and_meta(conn, batch, mid)
                        } else {
                            tags_in_tags::delete_by_parent_ids_and_meta(conn, batch, mid)
                        }
                    } else if is_media {
                        values_in_media::delete_by_media_ids_and_meta(conn, batch, mid)
                    } else {
                        values_in_tags::delete_by_tag_ids_and_meta(conn, batch, mid)
                    }
                    .map_err(|e| e.to_string())?;
                }
            }

            // inserts
            if edit_type == 2.0 {
                if is_array {
                    let tag_ids: &[Value] = match value {
                        Some(Value::Array(a)) => a,
                        _ => &[],
                    };
                    let rows = build_tag_rows(&sql_ids, mid, tag_ids);
                    for chunk in rows.chunks(ROW_CHUNK_SIZE) {
                        if is_media {
                            tags_in_media::bulk_create(conn, chunk)
                        } else {
                            tags_in_tags::bulk_create(conn, chunk)
                        }
                        .map_err(|e| e.to_string())?;
                    }
                } else {
                    let rows = build_value_rows(&sql_ids, mid, value);
                    for chunk in rows.chunks(ROW_CHUNK_SIZE) {
                        if is_media {
                            values_in_media::bulk_create(conn, chunk)
                        } else {
                            values_in_tags::bulk_create(conn, chunk)
                        }
                        .map_err(|e| e.to_string())?;
                    }
                }
            } else if edit_type == 3.0 && is_array {
                let tag_ids: &[Value] = match value {
                    Some(Value::Array(a)) => a,
                    _ => &[],
                };
                let rows = build_tag_rows(&sql_ids, mid, tag_ids);
                for chunk in rows.chunks(ROW_CHUNK_SIZE) {
                    if is_media {
                        tags_in_media::bulk_create(conn, chunk)
                    } else {
                        tags_in_tags::bulk_create(conn, chunk)
                    }
                    .map_err(|e| e.to_string())?;
                }
            }
        }

        // appliedChanges += 1 for every change with a truthy editType, even when
        // no branch matched (Node counts the change regardless).
        applied += 1;
    }

    let preset_applied = apply_preset_bulk_edit(conn, is_media, &sql_ids, preset_changes)?;

    Ok(json!({
        "updated": unique.len() as i64,
        "changes": applied + preset_applied,
    }))
}
