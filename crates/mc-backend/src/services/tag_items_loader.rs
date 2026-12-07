//! Port of `api/services/tagItemsLoader.js` (the SQL fast path) plus the tag
//! helpers it reaches on that path:
//!
//!   * `tagItemsListSql.js`  — resolveTagListSqlParts / assembleTagListResult
//!   * `tagFilterSql.js`     — getTagMediaTypeCounts (DB-backed, ported here)
//!   * `tags.js` repository  — getItemsForMeta (ids path) / buildTagItemsQueryForIds
//!   * `filterItems.js`      — parseItemsFromDb (+ parseTagsAndValues)
//!   * `itemsGroupBy.js`     — resolveListGroupBy('tag') activity + the
//!                             `mc_group_first_letter` scalar fn (for the
//!                             firstLetter filter strip)
//!   * `shared/tagColorFilter.js` — normalizeTagColorFilter (gate only)
//!
//! Reuses `tag_filter_sql` (the pure SQL builders) and the `media_items_loader`
//! JS-faithful primitives (rawQuery, pagination, number coercion, option
//! accessors). Output is produced to match the compiled Node byte-for-byte
//! (serde_json `preserve_order`).
//!
//! Search / single-letter `namePrefix` / `colorFilter` narrow the id set
//! before the SQL path (as Node does); grouping aggregates slim rows through
//! `items_group_by`.

#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;
use rusqlite::functions::FunctionFlags;
use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::services::items_group_by as igb;
use crate::services::media_items_loader as mil;
use crate::services::tag_filter_sql as tfs;

// ---------------------------------------------------------------------------
// gate helpers
// ---------------------------------------------------------------------------

/// `normalizeTagColorFilter(value)` truthiness (shared/tagColorFilter.js):
/// non-string → false; else trim+lowercase; '' → false; 'none' → true; a
/// `#[0-9a-f]{3,8}` hex → true; anything else → false.
fn normalize_tag_color_filter_truthy(value: Option<&Value>) -> bool {
    let s = match value {
        Some(Value::String(s)) => s,
        _ => return false,
    };
    let trimmed = s.trim().to_lowercase();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed == "none" {
        return true;
    }
    let bytes = trimmed.as_bytes();
    if bytes.first() != Some(&b'#') {
        return false;
    }
    let hex = &bytes[1..];
    (3..=8).contains(&hex.len()) && hex.iter().all(|b| b.is_ascii_hexdigit() && *b != b'#')
}

/// `String(value ?? '')` for the groupBy parse (null → "").
fn group_by_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        _ => mil::js_value_to_string(v),
    }
}

const TAG_GROUP_BY_VALUES: &[&str] = &[
    "none",
    "firstLetter",
    "dateMonth",
    "dateYear",
    "dateDay",
    "rating",
    "favorite",
    "path",
    "diskRoot",
    "ext",
    "filesize",
    "duration",
    "views",
    "codec",
    "fps",
    "bitrate",
    "resolution",
    "pinnedMeta",
];

const MEDIA_ONLY_GROUP_BY: &[&str] = &[
    "path",
    "diskRoot",
    "ext",
    "filesize",
    "duration",
    "codec",
    "fps",
    "bitrate",
    "resolution",
];

/// `resolveListGroupBy(options.groupBy, 'tag').groupBy !== 'none'`.
fn tag_group_by_is_active(group_by: &Value) -> bool {
    // parseGroupBySetting
    let parsed: String = match group_by {
        Value::String(s) if s == "letter" || s == "1" => "firstLetter".to_string(),
        Value::Number(n) if n.as_i64() == Some(1) => "firstLetter".to_string(),
        Value::Bool(true) => "firstLetter".to_string(),
        _ => {
            let raw = group_by_string(group_by);
            let raw = raw.trim();
            if raw == "pinnedMeta" {
                "pinnedMeta".to_string()
            } else if raw
                .strip_prefix("pinnedMeta:")
                .map(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
                .unwrap_or(false)
            {
                "pinnedMeta".to_string()
            } else if TAG_GROUP_BY_VALUES.contains(&raw) {
                raw.to_string()
            } else {
                "none".to_string()
            }
        }
    };
    if parsed == "none" {
        return false;
    }
    // resolveListGroupBy: MEDIA_ONLY_GROUP_BY with itemsType != 'media' → 'none'.
    if MEDIA_ONLY_GROUP_BY.contains(&parsed.as_str()) {
        return false;
    }
    true
}

// ---------------------------------------------------------------------------
// mc_group_first_letter scalar fn (api/db/mediaGroupByFunctions.js)
// ---------------------------------------------------------------------------

fn first_letter_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\p{L}").unwrap())
}

/// `getItemFirstLetterKey(value)` (shared/itemsGroupBy.js): trim; empty → "#";
/// first Unicode scalar; not a letter → "#"; else locale-uppercase.
fn mc_group_first_letter_key(value: Option<&str>) -> String {
    let trimmed = value.unwrap_or("").trim();
    if trimmed.is_empty() {
        return "#".to_string();
    }
    let first = trimmed.chars().next().unwrap();
    let mut buf = [0u8; 4];
    let first_str = first.encode_utf8(&mut buf);
    if !first_letter_re().is_match(first_str) {
        return "#".to_string();
    }
    first.to_uppercase().collect()
}

fn register_group_first_letter(conn: &Connection) -> rusqlite::Result<()> {
    conn.create_scalar_function(
        "mc_group_first_letter",
        1,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            // `value == null ? '' : String(value)` — NULL → "".
            let arg: Option<String> = ctx.get::<Option<String>>(0)?;
            Ok(mc_group_first_letter_key(arg.as_deref()))
        },
    )
}

// ---------------------------------------------------------------------------
// filterItems.js — parseItemsFromDb / parseTagsAndValues
// ---------------------------------------------------------------------------

/// `GROUP_CONCAT` split: `/,(?=[^,]*\^)/` — split at a comma iff a `^` occurs
/// before the next comma. Commas and `^` are ASCII, so a byte scan is safe
/// across UTF-8.
fn split_group_concat(s: &str) -> Vec<&str> {
    let bytes = s.as_bytes();
    let n = bytes.len();
    let mut result = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < n {
        if bytes[i] == b',' {
            let mut j = i + 1;
            let mut is_split = false;
            while j < n {
                match bytes[j] {
                    b'^' => {
                        is_split = true;
                        break;
                    }
                    b',' => break,
                    _ => j += 1,
                }
            }
            if is_split {
                result.push(&s[start..i]);
                start = i + 1;
            }
        }
        i += 1;
    }
    result.push(&s[start..]);
    result
}

/// `Number(part)` → JS number value, with NaN / undefined → JSON `null`.
fn js_number_of_part(part: Option<&str>) -> Value {
    match part {
        None => Value::Null, // Number(undefined) = NaN → null
        Some(t) => match mil::js_number_of(&Value::String(t.to_string())) {
            Some(f) if f.is_finite() => mil::js_number_from_f64(f),
            _ => Value::Null,
        },
    }
}

/// `item.media_tags || item.tag_tags` then `if (item_tags)` — the first truthy
/// (non-empty) string of the two aliases.
fn pick_concat<'a>(row: &'a Value, media_key: &str, tag_key: &str) -> Option<&'a str> {
    for key in [media_key, tag_key] {
        if let Some(Value::String(s)) = row.get(key) {
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

/// `parseItemsFromDb(items)` specialised to the SQL page-hydrate rows (unique
/// ids, so the dedup branch never fires — but it is ported faithfully anyway).
fn parse_items_from_db(rows: &[Value]) -> Vec<Value> {
    const SKIP_KEYS: [&str; 4] = ["media_tags", "media_values", "tag_tags", "tag_values"];
    let mut parsed: Vec<Value> = Vec::new();
    let mut index_by_id: HashMap<i64, usize> = HashMap::new();
    for item in rows {
        // parseTagsAndValues
        let mut tags: Vec<Value> = Vec::new();
        let mut values: Vec<Value> = Vec::new();
        if let Some(item_tags) = pick_concat(item, "media_tags", "tag_tags") {
            for entry in split_group_concat(item_tags) {
                let row: Vec<&str> = entry.split('^').collect();
                let mut t = Map::new();
                t.insert("tagId".to_string(), js_number_of_part(row.first().copied()));
                t.insert("metaId".to_string(), js_number_of_part(row.get(1).copied()));
                tags.push(Value::Object(t));
            }
        }
        if let Some(item_values) = pick_concat(item, "media_values", "tag_values") {
            for entry in split_group_concat(item_values) {
                let row: Vec<&str> = entry.split('^').collect();
                let mut v = Map::new();
                // value: row[0] kept as the raw string.
                v.insert(
                    "value".to_string(),
                    Value::String(row.first().copied().unwrap_or("").to_string()),
                );
                v.insert("metaId".to_string(), js_number_of_part(row.get(1).copied()));
                values.push(Value::Object(v));
            }
        }

        // `delete item.*_tags/_values`, then merged = { ...item, tags, values, key }.
        let id_value = item.get("id").cloned().unwrap_or(Value::Null);
        let item_id = item.get("id").and_then(mil::number_finite_i64);

        // Index by id instead of scanning `parsed` on every row (Node `indexById`).
        let existing_index = item_id.and_then(|id| index_by_id.get(&id).copied());

        let mut merged = Map::new();
        if let Some(obj) = item.as_object() {
            for (k, v) in obj {
                if !SKIP_KEYS.contains(&k.as_str()) {
                    merged.insert(k.clone(), v.clone());
                }
            }
        }

        if let Some(index) = existing_index {
            // uniqBy([...existing.tags, ...tags], 'tagId') / (...values, 'metaId')
            let existing = &parsed[index];
            let merged_tags = uniq_by(
                existing.get("tags").and_then(|v| v.as_array()).cloned().unwrap_or_default(),
                tags,
                "tagId",
            );
            let merged_values = uniq_by(
                existing.get("values").and_then(|v| v.as_array()).cloned().unwrap_or_default(),
                values,
                "metaId",
            );
            // replaced = { ...existing, tags, values }
            let mut replaced = existing.as_object().cloned().unwrap_or_default();
            replaced.insert("tags".to_string(), Value::Array(merged_tags));
            replaced.insert("values".to_string(), Value::Array(merged_values));
            parsed[index] = Value::Object(replaced);
        } else {
            merged.insert("tags".to_string(), Value::Array(tags));
            merged.insert("values".to_string(), Value::Array(values));
            // key = `${item.id}_${Date.now()}` — non-deterministic; harness strips it.
            merged.insert(
                "key".to_string(),
                Value::String(format!("{}_0", mil::js_value_to_string(&id_value))),
            );
            if let Some(id) = item_id {
                index_by_id.insert(id, parsed.len());
            }
            parsed.push(Value::Object(merged));
        }
    }
    parsed
}

/// `uniqBy([...a, ...b], key)` keeping first occurrence by the key's value.
fn uniq_by(a: Vec<Value>, b: Vec<Value>, key: &str) -> Vec<Value> {
    let mut seen: Vec<String> = Vec::new();
    let mut out: Vec<Value> = Vec::new();
    for item in a.into_iter().chain(b.into_iter()) {
        let k = item
            .get(key)
            .map(mil::js_value_to_string)
            .unwrap_or_else(|| "undefined".to_string());
        if !seen.contains(&k) {
            seen.push(k);
            out.push(item);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// tags.js repository — getItemsForMeta (ids path)
// ---------------------------------------------------------------------------

/// `getItemsForMeta(metaId, pageIds)`. Ids path: named `:ids` (×3) + `:metaId`
/// in textual order give the Node bind order `[...ids, ...ids, metaId, ...ids]`;
/// no ids: `TAG_ITEMS_QUERY` (every live tag of the category).
fn get_items_for_meta(
    conn: &Connection,
    meta_id: &Value,
    page_ids: &[Value],
) -> rusqlite::Result<Vec<Value>> {
    if page_ids.is_empty() {
        const ALL_SQL: &str = "SELECT tags.*, tags_in_tags.tag_tags, values_in_tags.tag_values\n\
FROM tags\n\
         LEFT JOIN (SELECT tagsInTags.parentTagId id, GROUP_CONCAT(tagsInTags.tagId || '^' || tagsInTags.metaId) tag_tags\n\
                    FROM tagsInTags\n\
                    GROUP BY id) AS tags_in_tags ON tags.id = tags_in_tags.id\n\
         LEFT JOIN (SELECT valuesInTags.tagId id, GROUP_CONCAT(valuesInTags.value || '^' || valuesInTags.metaId) tag_values\n\
                    FROM valuesInTags\n\
                    GROUP BY id) AS values_in_tags ON tags.id = values_in_tags.id\n\
WHERE tags.metaId = :metaId AND (tags.deletedAt IS NULL OR tags.deletedAt = '')";
        return mil::query_all(conn, ALL_SQL, &mil::map_one("metaId", meta_id.clone()));
    }
    const SQL: &str = "SELECT tags.*, tags_in_tags.tag_tags, values_in_tags.tag_values\n\
FROM tags\n\
         LEFT JOIN (SELECT tagsInTags.parentTagId id, GROUP_CONCAT(tagsInTags.tagId || '^' || tagsInTags.metaId) tag_tags\n\
                    FROM tagsInTags\n\
                    WHERE tagsInTags.parentTagId IN (:ids)\n\
                    GROUP BY id) AS tags_in_tags ON tags.id = tags_in_tags.id\n\
         LEFT JOIN (SELECT valuesInTags.tagId id, GROUP_CONCAT(valuesInTags.value || '^' || valuesInTags.metaId) tag_values\n\
                    FROM valuesInTags\n\
                    WHERE valuesInTags.tagId IN (:ids)\n\
                    GROUP BY id) AS values_in_tags ON tags.id = values_in_tags.id\n\
         WHERE tags.metaId = :metaId AND tags.id IN (:ids) AND (tags.deletedAt IS NULL OR tags.deletedAt = '')";
    let mut reps = Map::new();
    reps.insert("ids".to_string(), Value::Array(page_ids.to_vec()));
    reps.insert("metaId".to_string(), meta_id.clone());
    mil::query_all(conn, SQL, &reps)
}

// ---------------------------------------------------------------------------
// tagFilterSql.js — getTagMediaTypeCounts
// ---------------------------------------------------------------------------

/// `getTagMediaTypeCounts(db, tagIds)` → map tagId → (videoCount, imageCount).
fn get_tag_media_type_counts(
    conn: &Connection,
    page_ids: &[Value],
) -> rusqlite::Result<HashMap<i64, (Value, Value)>> {
    let mut map = HashMap::new();
    if page_ids.is_empty() {
        return Ok(map);
    }
    const SQL: &str = "SELECT tim.tagId AS id,\n\
             SUM(CASE WHEN mediaTypes.type = 'video' THEN 1 ELSE 0 END) AS videoCount,\n\
             SUM(CASE WHEN mediaTypes.type = 'image' THEN 1 ELSE 0 END) AS imageCount\n\
      FROM tagsInMedia tim\n\
      INNER JOIN media ON media.id = tim.mediaId\n\
      INNER JOIN mediaTypes ON mediaTypes.id = media.mediaTypeId\n\
      WHERE tim.tagId IN (:tagIds)\n\
      GROUP BY tim.tagId";
    let mut reps = Map::new();
    reps.insert("tagIds".to_string(), Value::Array(page_ids.to_vec()));
    let rows = mil::query_all(conn, SQL, &reps)?;
    for row in &rows {
        if let Some(id) = row.get("id").and_then(mil::number_finite_i64) {
            // Number(x) || 0
            let video = mil::number_or(row.get("videoCount"), 0);
            let image = mil::number_or(row.get("imageCount"), 0);
            map.insert(id, (video, image));
        }
    }
    Ok(map)
}

// ---------------------------------------------------------------------------
// tagItemsListSql.js — assembleTagListResult
// ---------------------------------------------------------------------------

fn assemble_tag_list_result(
    items: Vec<Value>,
    total_unfiltered: Value,
    total_filtered: Value,
    should_paginate: bool,
    safe_page: i64,
    page_limit: Option<i64>,
    skip_totals: bool,
    groups: Option<Vec<Value>>,
) -> Value {
    let items_len = items.len() as i64;
    let mut result = Map::new();
    result.insert("items".to_string(), Value::Array(items));
    result.insert("total".to_string(), total_unfiltered);
    result.insert("totalFiltered".to_string(), total_filtered.clone());
    result.insert(
        "page".to_string(),
        Value::from(if should_paginate { safe_page } else { 1 }),
    );
    // limit = shouldPaginate ? pageLimit : (totalFiltered ?? items.length)
    let limit_value = if should_paginate {
        Value::from(page_limit.unwrap_or(0))
    } else {
        match &total_filtered {
            Value::Null => Value::from(items_len),
            other => other.clone(),
        }
    };
    result.insert("limit".to_string(), limit_value);
    if let Some(groups) = groups {
        result.insert("groups".to_string(), Value::Array(groups));
    }
    if !skip_totals && should_paginate {
        if let (Value::Number(tf), Some(pl)) = (&total_filtered, page_limit) {
            if let Some(tf) = tf.as_f64() {
                let pages = ((tf / pl as f64).ceil() as i64).max(1);
                result.insert("pages".to_string(), Value::from(pages));
            }
        }
    }
    Value::Object(result)
}

// ---------------------------------------------------------------------------
// entry points
// ---------------------------------------------------------------------------

const SEARCH_ID_RESOLVE_LIMIT: usize = 500;
const CHUNK: usize = 500;

fn err(e: rusqlite::Error) -> String {
    e.to_string()
}

fn row_ids(rows: &[Value]) -> Vec<Value> {
    rows.iter().map(row_id).collect()
}

fn row_id(r: &Value) -> Value {
    match r.get("id").and_then(mil::js_number_of) {
        Some(f) => mil::js_number_from_f64(f),
        None => Value::Null,
    }
}

fn id_key(v: &Value) -> Option<i64> {
    mil::js_number_of(v).filter(|f| f.is_finite()).map(|f| f as i64)
}

fn meta_param(options: &Value) -> Map<String, Value> {
    mil::map_one("metaId", options.get("metaId").cloned().unwrap_or(Value::Null))
}

fn skip_totals_of(options: &Value) -> bool {
    options.get("skipTotals") == Some(&Value::Bool(true))
}

/// `countTagsInMeta(db, metaId)`.
fn count_tags_in_meta(conn: &Connection, options: &Value) -> Result<Value, String> {
    let rows = mil::query_all(
        conn,
        "SELECT COUNT(*) AS totalUnfiltered FROM tags WHERE tags.metaId = :metaId",
        &meta_param(options),
    )
    .map_err(err)?;
    Ok(mil::number_or(rows.first().and_then(|r| r.get("totalUnfiltered")), 0))
}

/// `emptyTagItemsResult(options, totalUnfiltered)`.
fn empty_tag_items_result(options: &Value, total_unfiltered: Value) -> Value {
    let limit = mil::opt_limit(options);
    let ids = mil::opt_array(options, "ids");
    assemble_tag_list_result(
        vec![],
        total_unfiltered,
        Value::from(0),
        mil::should_paginate(&ids, limit),
        mil::safe_page(options),
        mil::resolve_page_limit(limit),
        skip_totals_of(options),
        None,
    )
}

fn with_ids(options: &Value, ids: Vec<Value>) -> Value {
    let mut obj = options.as_object().cloned().unwrap_or_default();
    obj.insert("ids".to_string(), Value::Array(ids));
    Value::Object(obj)
}

fn keep_matching(ids: Vec<Value>, matched: &[Value]) -> Vec<Value> {
    let set: std::collections::HashSet<i64> = matched.iter().filter_map(id_key).collect();
    ids.into_iter().filter(|id| id_key(id).is_some_and(|k| set.contains(&k))).collect()
}

/// `intersectResolvedTagIds` → `Ok(resolvedOptions)` or `Err(emptyResult)`.
fn intersect_resolved_tag_ids(
    conn: &Connection,
    options: &Value,
    resolved: Value,
    matched: Vec<Value>,
) -> Result<Result<Value, Value>, String> {
    if matched.is_empty() {
        let total = if skip_totals_of(options) { Value::Null } else { count_tags_in_meta(conn, options)? };
        return Ok(Err(empty_tag_items_result(options, total)));
    }
    let existing = mil::opt_array(&resolved, "ids");
    let ids = if existing.is_empty() { matched } else { keep_matching(existing, &matched) };
    if ids.is_empty() {
        return Ok(Err(empty_tag_items_result(options, Value::Null)));
    }
    Ok(Ok(with_ids(&resolved, ids)))
}

fn str_field<'a>(row: &'a Value, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or("")
}

/// `String(options.search || '')`.
fn search_string(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) if n.as_f64() != Some(0.0) => igb::js_num_str(n.as_f64().unwrap_or(0.0)),
        Some(Value::Bool(true)) => "true".to_string(),
        _ => String::new(),
    }
}

/// `loadTagItems(db, options)`.
pub fn load_tag_items(conn: &Connection, options: &Value) -> Result<Value, String> {
    let mut resolved = options.clone();

    // 1. search (autocomplete typing-filter semantics, capped at 500 matches)
    let search_raw = search_string(options.get("search"));
    let search = igb::js_trim(&search_raw).to_string();
    if !search.is_empty() {
        let substring = options.get("searchMode").and_then(Value::as_str) == Some("substring");
        let rows = mil::query_all(conn, "SELECT id, name, synonyms\n     FROM tags\n     WHERE metaId = :metaId", &meta_param(options))
            .map_err(err)?;
        let mut matched: Vec<Value> = Vec::new();
        for row in &rows {
            if !igb::matches_tag_autocomplete(str_field(row, "name"), str_field(row, "synonyms"), &search, substring) {
                continue;
            }
            matched.push(row_id(row));
            if matched.len() >= SEARCH_ID_RESOLVE_LIMIT {
                break;
            }
        }
        if matched.is_empty() {
            let total = if skip_totals_of(options) { Value::Null } else { count_tags_in_meta(conn, options)? };
            return Ok(empty_tag_items_result(options, total));
        }
        let requested = mil::opt_array(options, "ids");
        let ids = if requested.is_empty() { matched } else { keep_matching(requested, &matched) };
        if ids.is_empty() {
            return Ok(empty_tag_items_result(options, Value::Null));
        }
        resolved = with_ids(&resolved, ids);
    }

    // 2. one alphabet entry (`getTagLetterKey(name) === namePrefix`)
    let name_prefix = match options.get("namePrefix") {
        Some(Value::String(s)) => igb::js_trim(s).to_string(),
        _ => String::new(),
    };
    if !name_prefix.is_empty() && name_prefix.chars().count() == 1 {
        let rows = mil::query_all(conn, "SELECT id, name FROM tags WHERE metaId = :metaId", &meta_param(options)).map_err(err)?;
        let matched: Vec<Value> =
            rows.iter().filter(|r| igb::tag_letter_key(str_field(r, "name")) == name_prefix).map(row_id).collect();
        match intersect_resolved_tag_ids(conn, options, resolved, matched)? {
            Ok(next) => resolved = next,
            Err(empty) => return Ok(empty),
        }
    }

    // 3. color bucket
    if let Some(color) = igb::normalize_tag_color_filter(options.get("colorFilter")) {
        let mut matched: Vec<Value> = Vec::new();
        if color == "none" {
            let rows = mil::query_all(conn, "SELECT id FROM tags WHERE metaId = :metaId AND color IS NULL", &meta_param(options))
                .map_err(err)?;
            matched = row_ids(&rows);
        } else if let Some(wanted) = igb::approximate_tag_color(Some(&Value::String(color.clone()))) {
            let rows =
                mil::query_all(conn, "SELECT id, color FROM tags WHERE metaId = :metaId", &meta_param(options)).map_err(err)?;
            for row in &rows {
                if igb::approximate_tag_color(row.get("color")) == Some(wanted) {
                    matched.push(row_id(row));
                }
            }
        }
        match intersect_resolved_tag_ids(conn, options, resolved, matched)? {
            Ok(next) => resolved = next,
            Err(empty) => return Ok(empty),
        }
    }

    // 4. getTagFilterSqlFallbackReason({ metaId, ids, filters, find_duplicates })
    let mut gate_options = Map::new();
    gate_options.insert("metaId".to_string(), resolved.get("metaId").cloned().unwrap_or(Value::Null));
    gate_options.insert("ids".to_string(), Value::Array(mil::opt_array(&resolved, "ids")));
    gate_options.insert("filters".to_string(), Value::Array(mil::opt_array(&resolved, "filters")));
    if let Some(fd) = resolved.get("find_duplicates") {
        gate_options.insert("find_duplicates".to_string(), fd.clone());
    }
    if let Some(reason) = tfs::get_tag_filter_sql_fallback_reason(&Value::Object(gate_options)) {
        let reason = reason.to_string();
        return load_tag_items_legacy(conn, &resolved, Some(&reason));
    }

    load_tag_items_sql(conn, &resolved)
}

/// `loadTagItemsLegacy(db, options, reason)` (the JS filter engine path).
fn load_tag_items_legacy(conn: &Connection, options: &Value, reason: Option<&str>) -> Result<Value, String> {
    if let Some(reason) = reason {
        mil::enter_legacy_list_loader("tag", reason)?;
    }
    let err = |e: rusqlite::Error| e.to_string();
    let meta_id = options.get("metaId").cloned().unwrap_or(Value::Null);
    let ids = mil::opt_array(options, "ids");
    let filters = mil::opt_array(options, "filters");
    let sort_by = match mil::opt(options, "sortBy") {
        Some(Value::Number(n)) => mil::js_value_to_string(&Value::Number(n.clone())),
        _ => mil::opt_str(options, "sortBy", "id").to_string(),
    };
    let direction = mil::opt_str(options, "direction", "desc");
    let find_duplicates = mil::opt(options, "find_duplicates").is_some_and(|v| match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Null => false,
        _ => true,
    });
    let skip_totals = options.get("skipTotals") == Some(&Value::Bool(true));

    let data = get_items_for_meta(conn, &meta_id, &ids).map_err(err)?;
    let items_all = parse_items_from_db(&data);
    let total_unfiltered = items_all.len();
    let sort_meta_type = mil::resolve_sort_meta_type(conn, &sort_by).map_err(err)?;
    let filtered = crate::services::filter_items::filter_items(
        &filters,
        items_all,
        &sort_by,
        direction,
        find_duplicates,
        "filesize",
        sort_meta_type.as_deref(),
        options.get("filtersJoin").and_then(Value::as_str),
    )?;
    let total_filtered = filtered.len();

    let limit_opt = mil::opt_limit(options);
    let page_limit = mil::resolve_page_limit(limit_opt);
    let should_pag = mil::should_paginate(&ids, limit_opt);
    let safe_pg = mil::safe_page(options);
    let group = igb::resolve_list_group_by(options.get("groupBy").unwrap_or(&Value::Null), "tag");

    let mut groups: Option<Vec<Value>> = None;
    let page_items: Vec<Value> = if group.group_by != "none" {
        let group_meta_type =
            mil::opt(options, "groupByMetaType").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        let aggregated =
            build_tag_groups_from_slim_rows(conn, filtered.clone(), &group, &sort_by, group_meta_type, direction)?;
        groups = Some(aggregated.groups);
        let page_ids =
            if should_pag { igb::slice_page(&aggregated.ordered_ids, safe_pg, limit_opt) } else { aggregated.ordered_ids };
        let key = |v: Option<&Value>| v.and_then(mil::js_number_of).map(f64::to_bits);
        page_ids
            .iter()
            .filter_map(|id| {
                let want = key(Some(id))?;
                filtered.iter().find(|i| key(i.get("id")) == Some(want)).cloned()
            })
            .collect()
    } else if should_pag {
        igb::slice_page(&filtered, safe_pg, limit_opt)
    } else {
        filtered
    };

    Ok(assemble_tag_list_result(
        page_items,
        Value::from(total_unfiltered),
        Value::from(total_filtered),
        should_pag,
        safe_pg,
        page_limit,
        skip_totals,
        groups,
    ))
}

const TAG_GROUP_SLIM_SELECT: &str = "SELECT\n  tags.id,\n  tags.name,\n  tags.rating,\n  tags.favorite,\n  tags.views,\n  tags.viewedAt,\n  tags.createdAt,\n  tags.updatedAt,\n  tags.metaId";

/// `attachTagPinnedMetaForGrouping(db, items, metaId, metaType)`.
fn attach_tag_pinned_meta_for_grouping(
    conn: &Connection,
    items: &mut [Value],
    meta_id: f64,
    meta_type: Option<String>,
) -> Result<igb::GroupOptions, String> {
    let tag_ids: Vec<Value> = items
        .iter()
        .filter_map(|i| i.get("id").and_then(mil::js_number_of).filter(|f| f.is_finite()).map(mil::js_number_from_f64))
        .collect();
    if tag_ids.is_empty() {
        return Ok(igb::GroupOptions { meta_id: Some(meta_id), meta_type, ..Default::default() });
    }
    let type_ = meta_type.clone().unwrap_or_default();
    let is_tag_meta = type_.is_empty() || type_ == "array" || type_ == "select";
    let meta_value = mil::js_number_from_f64(meta_id);
    let mut tags_by_parent: HashMap<i64, Vec<Value>> = HashMap::new();
    let mut values_by_parent: HashMap<i64, Vec<Value>> = HashMap::new();
    let mut names: HashMap<i64, String> = HashMap::new();
    for chunk in tag_ids.chunks(CHUNK) {
        let mut reps = Map::new();
        reps.insert("tagIds".to_string(), Value::Array(chunk.to_vec()));
        reps.insert("metaId".to_string(), meta_value.clone());
        if is_tag_meta {
            let rows = mil::query_all(
                conn,
                "SELECT parentTagId, tagId, metaId FROM tagsInTags\n         WHERE parentTagId IN (:tagIds) AND metaId = :metaId",
                &reps,
            )
            .map_err(err)?;
            for row in &rows {
                let parent = row.get("parentTagId").and_then(mil::js_number_of).filter(|f| f.is_finite());
                let linked = row.get("tagId").and_then(mil::js_number_of).filter(|f| f.is_finite());
                let (Some(parent), Some(linked)) = (parent, linked) else { continue };
                let meta = row.get("metaId").and_then(mil::js_number_of).unwrap_or(f64::NAN);
                let mut entry = Map::new();
                entry.insert("tagId".to_string(), mil::js_number_from_f64(linked));
                entry.insert("metaId".to_string(), mil::js_number_from_f64(meta));
                tags_by_parent.entry(parent as i64).or_default().push(Value::Object(entry));
            }
        } else {
            let rows = mil::query_all(
                conn,
                "SELECT tagId, value, metaId FROM valuesInTags\n         WHERE tagId IN (:tagIds) AND metaId = :metaId",
                &reps,
            )
            .map_err(err)?;
            for row in &rows {
                let Some(parent) = row.get("tagId").and_then(mil::js_number_of).filter(|f| f.is_finite()) else { continue };
                let meta = row.get("metaId").and_then(mil::js_number_of).unwrap_or(f64::NAN);
                let mut entry = Map::new();
                entry.insert("metaId".to_string(), mil::js_number_from_f64(meta));
                entry.insert("value".to_string(), row.get("value").cloned().unwrap_or(Value::Null));
                values_by_parent.entry(parent as i64).or_default().push(Value::Object(entry));
            }
        }
    }
    if is_tag_meta && !tags_by_parent.is_empty() {
        let mut linked: Vec<Value> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for rows in tags_by_parent.values() {
            for r in rows {
                if let Some(k) = r.get("tagId").and_then(id_key) {
                    if seen.insert(k) {
                        linked.push(Value::from(k));
                    }
                }
            }
        }
        for chunk in linked.chunks(CHUNK) {
            let rows = mil::query_all(conn, "SELECT id, name FROM tags WHERE id IN (:ids)", &mil::map_one("ids", Value::Array(chunk.to_vec())))
                .map_err(err)?;
            for row in &rows {
                if let Some(id) = row.get("id").and_then(id_key) {
                    names.insert(id, str_field(row, "name").to_string());
                }
            }
        }
    }
    for item in items.iter_mut() {
        let id = item.get("id").and_then(id_key).unwrap_or(i64::MIN);
        if let Some(obj) = item.as_object_mut() {
            obj.insert("tags".to_string(), Value::Array(tags_by_parent.get(&id).cloned().unwrap_or_default()));
            obj.insert("values".to_string(), Value::Array(values_by_parent.get(&id).cloned().unwrap_or_default()));
        }
    }
    let resolved_type = if !type_.is_empty() {
        type_
    } else if is_tag_meta {
        "array".to_string()
    } else {
        "string".to_string()
    };
    Ok(igb::GroupOptions { meta_id: Some(meta_id), meta_type: Some(resolved_type), tag_names: Some(names), direction: String::new() })
}

/// `buildTagGroupsFromSlimRows(db, rows, groupBy, sortBy, groupMetaId, groupByMetaType, direction)`.
fn build_tag_groups_from_slim_rows(
    conn: &Connection,
    mut items: Vec<Value>,
    group: &igb::GroupBySetting,
    sort_by: &str,
    group_by_meta_type: Option<String>,
    direction: &str,
) -> Result<igb::Aggregated, String> {
    let direction = if direction.is_empty() { "asc".to_string() } else { direction.to_string() };
    let mut opts = igb::GroupOptions {
        meta_id: group.meta_id,
        meta_type: group_by_meta_type.clone(),
        tag_names: None,
        direction: direction.clone(),
    };
    if group.group_by == "pinnedMeta" {
        if let Some(meta_id) = group.meta_id {
            let meta_type = match group_by_meta_type {
                Some(t) => t,
                None => conn
                    .query_row("SELECT type FROM meta WHERE id = ?1", [meta_id as i64], |r| r.get::<_, Option<String>>(0))
                    .ok()
                    .flatten()
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| "array".to_string()),
            };
            opts = attach_tag_pinned_meta_for_grouping(conn, &mut items, meta_id, Some(meta_type))?;
            opts.direction = direction;
        }
    }
    Ok(igb::aggregate_grouped_items(&items, &group.group_by, sort_by, &opts))
}

/// `loadTagSortedIds(db, { metaId, sortBy, direction })`: every tag id of a
/// category in list order (name / id tie-breaks).
pub fn load_tag_sorted_ids(conn: &Connection, meta_id: f64, sort_by: &str, direction: &str) -> Result<Vec<Value>, String> {
    register_group_first_letter(conn).map_err(|e| e.to_string())?;
    let meta = mil::js_number_from_f64(meta_id);
    let fq = tfs::build_tag_filter_query(&[], &meta, &[], None);
    if fq.get("ok") != Some(&Value::Bool(true)) {
        let mut legacy = Map::new();
        legacy.insert("metaId".to_string(), meta);
        legacy.insert("sortBy".to_string(), Value::String(sort_by.to_string()));
        legacy.insert("direction".to_string(), Value::String(direction.to_string()));
        legacy.insert("skipTotals".to_string(), Value::Bool(true));
        let result = load_tag_items_legacy(conn, &Value::Object(legacy), None)?;
        return Ok(result
            .get("items")
            .and_then(Value::as_array)
            .map(|items| items.iter().map(|i| i.get("id").cloned().unwrap_or(Value::Null)).collect())
            .unwrap_or_default());
    }
    let where_sql = fq.get("whereSql").and_then(|v| v.as_str()).unwrap_or("");
    let join_sql = fq.get("joinSql").and_then(|v| v.as_str()).unwrap_or("");
    let needs_distinct = fq.get("needsDistinct") == Some(&Value::Bool(true));
    let replacements: Map<String, Value> =
        fq.get("replacements").and_then(|v| v.as_object()).cloned().unwrap_or_default();
    let sort_meta_type = mil::resolve_sort_meta_type(conn, sort_by).map_err(|e| e.to_string())?;
    let sort_plan = tfs::get_tag_sort_plan(sort_by, sort_meta_type.as_deref());
    let combined_join = [join_sql, sort_plan.join_sql.as_str()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("
");
    let sort_dir = if direction == "asc" { "ASC" } else { "DESC" };
    let query = format!(
        "{}
    {}
    WHERE {}
    ORDER BY {} {}, tags.name COLLATE NOCASE ASC, tags.id ASC",
        tfs::build_tag_id_select(needs_distinct),
        tfs::get_tag_from_clause(&combined_join),
        where_sql,
        sort_plan.expression,
        sort_dir
    );
    let rows = mil::query_all(conn, &query, &replacements).map_err(|e| e.to_string())?;
    Ok(rows
        .iter()
        .map(|r| match r.get("id").and_then(mil::js_number_of) {
            Some(f) => mil::js_number_from_f64(f),
            None => Value::Null,
        })
        .collect())
}

fn load_tag_items_sql(conn: &Connection, options: &Value) -> Result<Value, String> {
    // The firstLetter filter strip compiles to `mc_group_first_letter(tags.name)`.
    register_group_first_letter(conn).map_err(|e| e.to_string())?;

    let meta_id = options.get("metaId").cloned().unwrap_or(Value::Null);
    let ids = mil::opt_array(options, "ids");
    let filters = mil::opt_array(options, "filters");
    let sort_by = mil::opt_str(options, "sortBy", "id");
    let direction = mil::opt_str(options, "direction", "desc");
    let skip_totals = options.get("skipTotals") == Some(&Value::Bool(true));
    let filters_join = options.get("filtersJoin").and_then(|v| v.as_str());

    let fq = tfs::build_tag_filter_query(&filters, &meta_id, &ids, filters_join);
    if fq.get("ok") != Some(&Value::Bool(true)) {
        let reason = fq.get("reason").and_then(Value::as_str).map(str::to_string);
        return load_tag_items_legacy(conn, options, reason.as_deref());
    }
    let where_sql = fq.get("whereSql").and_then(|v| v.as_str()).unwrap_or("");
    let join_sql = fq.get("joinSql").and_then(|v| v.as_str()).unwrap_or("");
    let needs_distinct = fq.get("needsDistinct") == Some(&Value::Bool(true));
    let replacements: Map<String, Value> = fq
        .get("replacements")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();

    let sort_meta_type = mil::resolve_sort_meta_type(conn, sort_by).map_err(|e| e.to_string())?;
    let sort_plan = tfs::get_tag_sort_plan(sort_by, sort_meta_type.as_deref());
    let sort_expr = sort_plan.expression;

    // resolveTagListSqlParts
    let combined_join = [join_sql, sort_plan.join_sql.as_str()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    let where_clause = format!("WHERE {where_sql}");
    let from_clause = tfs::get_tag_from_clause(&combined_join);
    let id_select = tfs::build_tag_id_select(needs_distinct);
    let sort_dir = if direction == "asc" { "ASC" } else { "DESC" };

    let limit_opt = mil::opt_limit(options);
    let page_limit = mil::resolve_page_limit(limit_opt);
    let should_pag = mil::should_paginate(&ids, limit_opt);
    let safe_pg = mil::safe_page(options);

    let group = igb::resolve_list_group_by(options.get("groupBy").unwrap_or(&Value::Null), "tag");
    let mut groups: Option<Vec<Value>> = None;
    let order_by = format!("ORDER BY {} {}, tags.name COLLATE NOCASE ASC, tags.id ASC", sort_expr, sort_dir);
    let page_ids: Vec<Value> = if group.group_by != "none" {
        let slim_rows: Vec<Value> = if needs_distinct {
            let all_rows = mil::query_all(
                conn,
                &format!("{}\n        {}\n        {}\n        {}", id_select, from_clause, where_clause, order_by),
                &replacements,
            )
            .map_err(err)?;
            let all_ids = row_ids(&all_rows);
            let mut by_id: HashMap<i64, Value> = HashMap::new();
            for chunk in all_ids.chunks(CHUNK) {
                let rows = mil::query_all(
                    conn,
                    &format!("{TAG_GROUP_SLIM_SELECT}\n           FROM tags\n           WHERE tags.id IN (:ids)"),
                    &mil::map_one("ids", Value::Array(chunk.to_vec())),
                )
                .map_err(err)?;
                for row in rows {
                    if let Some(k) = row.get("id").and_then(id_key) {
                        by_id.insert(k, row);
                    }
                }
            }
            all_ids.iter().filter_map(|id| id_key(id).and_then(|k| by_id.get(&k).cloned())).collect()
        } else {
            mil::query_all(
                conn,
                &format!("{TAG_GROUP_SLIM_SELECT}\n        {}\n        {}\n        {}", from_clause, where_clause, order_by),
                &replacements,
            )
            .map_err(err)?
        };
        let meta_type = options.get("groupByMetaType").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        let aggregated = build_tag_groups_from_slim_rows(conn, slim_rows, &group, sort_by, meta_type, direction)?;
        groups = Some(aggregated.groups);
        if should_pag {
            igb::slice_page(&aggregated.ordered_ids, safe_pg, limit_opt)
        } else {
            aggregated.ordered_ids
        }
    } else {
        // --- page ids (appendIdQueryLimitOffset) --------------------------
        let mut query_replacements = replacements.clone();
        let base_id_query = format!("{}\n      {}\n      {}\n      {}", id_select, from_clause, where_clause, order_by);
        let id_query = match (should_pag, page_limit) {
            (true, Some(pl)) => {
                query_replacements.insert("limit".to_string(), Value::from(pl));
                query_replacements.insert("offset".to_string(), Value::from((safe_pg - 1) * pl));
                format!("{base_id_query} LIMIT :limit OFFSET :offset")
            }
            _ => base_id_query,
        };
        let id_rows = mil::query_all(conn, &id_query, &query_replacements).map_err(err)?;
        row_ids(&id_rows)
    };

    // --- totals -----------------------------------------------------------
    let mut total_unfiltered = Value::Null;
    let mut total_filtered = Value::Null;
    if !skip_totals && ids.is_empty() {
        let totals_rows = mil::query_all(
            conn,
            &tfs::build_filtered_count_sql(&from_clause, &where_clause, needs_distinct, "tags.id"),
            &replacements,
        )
        .map_err(|e| e.to_string())?;
        let unfiltered_rows = mil::query_all(
            conn,
            "SELECT COUNT(*) AS totalUnfiltered\n         FROM tags\n         WHERE tags.metaId = :metaId",
            &mil::map_one("metaId", meta_id.clone()),
        )
        .map_err(|e| e.to_string())?;
        total_filtered = mil::number_or(
            totals_rows.first().and_then(|r| r.get("totalFiltered")),
            0,
        );
        total_unfiltered = mil::number_or(
            unfiltered_rows.first().and_then(|r| r.get("totalUnfiltered")),
            0,
        );
    }

    // --- hydrate items ----------------------------------------------------
    let raw_rows = if page_ids.is_empty() {
        vec![]
    } else {
        get_items_for_meta(conn, &meta_id, &page_ids).map_err(|e| e.to_string())?
    };
    let ordered = mil::order_rows_by_ids(raw_rows, &page_ids);
    let items = parse_items_from_db(&ordered);

    Ok(assemble_tag_list_result(
        items,
        total_unfiltered,
        total_filtered,
        should_pag,
        safe_pg,
        page_limit,
        skip_totals,
        groups,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn db(name: &str) -> (Connection, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("mc-tag-loader-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("db.sqlite");
        let migrations = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../api/db/migrations-drizzle");
        crate::migrations::apply(&path, &migrations).unwrap();
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "INSERT INTO meta (id, type, name, createdAt, updatedAt) VALUES (1, 'array', 'Genres', '2024-01-01 00:00:00.000 +00:00', '2024-01-01 00:00:00.000 +00:00'), (2, 'array', 'Studios', '2024-01-01 00:00:00.000 +00:00', '2024-01-01 00:00:00.000 +00:00');
             INSERT INTO tags (id, name, metaId, color, synonyms, rating, createdAt, updatedAt) VALUES
               (1, 'Action', 1, '#ff0000', NULL, 3, '2024-01-01 00:00:00.000 +00:00', '2024-01-01 00:00:00.000 +00:00'), (2, 'adventure', 1, '#00ff00', 'quest', 0, '2024-01-01 00:00:00.000 +00:00', '2024-01-01 00:00:00.000 +00:00'),
               (3, 'Ёлка', 1, NULL, NULL, 3, '2024-01-01 00:00:00.000 +00:00', '2024-01-01 00:00:00.000 +00:00'), (4, '9 lives', 1, '#808080', NULL, 5, '2024-01-01 00:00:00.000 +00:00', '2024-01-01 00:00:00.000 +00:00'),
               (5, 'Acme', 2, NULL, NULL, 0, '2024-01-01 00:00:00.000 +00:00', '2024-01-01 00:00:00.000 +00:00'), (6, 'Beta', 2, NULL, NULL, 0, '2024-01-01 00:00:00.000 +00:00', '2024-01-01 00:00:00.000 +00:00');
             INSERT INTO tagsInTags (parentTagId, tagId, metaId) VALUES (1, 6, 2), (2, 5, 2), (3, 6, 2);",
        )
        .unwrap();
        (conn, dir)
    }

    fn ids(v: &Value) -> Vec<i64> {
        v["items"].as_array().unwrap().iter().map(|i| i["id"].as_i64().unwrap()).collect()
    }

    #[test]
    fn narrows_and_groups() {
        let (conn, dir) = db("narrow");
        let r = load_tag_items(&conn, &json!({"metaId": 1, "search": "qst", "sortBy": "id", "direction": "asc"})).unwrap();
        assert_eq!(ids(&r), vec![2]);
        let r = load_tag_items(&conn, &json!({"metaId": 1, "search": "zzz"})).unwrap();
        assert_eq!(r, json!({"items": [], "total": 4, "totalFiltered": 0, "page": 1, "limit": 0}));
        let r = load_tag_items(&conn, &json!({"metaId": 1, "namePrefix": "A", "sortBy": "id", "direction": "asc"})).unwrap();
        assert_eq!(ids(&r), vec![1, 2]);
        let r = load_tag_items(&conn, &json!({"metaId": 1, "namePrefix": "#"})).unwrap();
        assert_eq!(ids(&r), vec![4]);
        let r = load_tag_items(&conn, &json!({"metaId": 1, "colorFilter": "#ee1111"})).unwrap();
        assert_eq!(ids(&r), vec![1]);
        let r = load_tag_items(&conn, &json!({"metaId": 1, "colorFilter": "none"})).unwrap();
        assert_eq!(ids(&r), vec![3]);

        let r = load_tag_items(&conn, &json!({"metaId": 1, "groupBy": "rating", "sortBy": "name", "direction": "asc", "limit": 2})).unwrap();
        assert_eq!(r["groups"], json!([
            {"key": "0", "label": "No rating", "count": 1, "filter": null},
            {"key": "3", "label": "★ 3", "count": 2, "filter": null},
            {"key": "5", "label": "★ 5", "count": 1, "filter": null},
        ]));
        assert_eq!(ids(&r), vec![2, 1]);
        assert_eq!(r["pages"], json!(2));

        let r = load_tag_items(&conn, &json!({"metaId": 1, "groupBy": "pinnedMeta:2", "sortBy": "id", "direction": "asc"})).unwrap();
        assert_eq!(r["groups"][0], json!({"key": "5", "label": "Acme", "count": 1, "filter": {"metaId": 2, "type": "array", "tagIds": [5]}}));
        assert_eq!(r["groups"][1]["count"], json!(2));
        assert_eq!(r["groups"][2]["key"], json!("#"));
        assert_eq!(ids(&r), vec![2, 1, 3, 4]);
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }
}
