//! `savedFilterMedia.js` port — hydrates saved filters with their normalized
//! filter rows and runs the saved-filter / dynamic-playlist media queries on top
//! of the already-ported filter engine (`media_filter_sql` + `media_items_loader`).
//!
//! The dynamic-playlist summary cache + concurrency queue in the Node version are
//! perf-only wrappers around `getFilteredMediaSummary`; the output is identical,
//! so they are omitted here (queries run sequentially).

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value};

use crate::repositories::{filter_rows, filter_rows_in_saved_filters, saved_filters, tags_in_filter_rows};
use crate::services::country_names;
use crate::services::media_filter_sql as mfs;
use crate::services::media_items_loader as mil;

// ---------------------------------------------------------------------------
// JS scalar coercion helpers (local, to mirror normalizeFilterRow exactly)
// ---------------------------------------------------------------------------

fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        other => other.to_string(),
    }
}

/// JS `Number(value)` (may be NaN) for scalar inputs.
fn js_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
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

/// JS truthiness for the scalar cases filter values use.
fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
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

/// `normalizeMetaIdParam`: resolved metaId (as a number) or the original param.
fn normalize_meta_id_param(param: &Value) -> Value {
    match mfs::resolve_meta_id_param(param) {
        Some(f) => num_to_value(f),
        None => param.clone(),
    }
}

// ---------------------------------------------------------------------------
// shared/country.ts parseCountries (with the full known-names set)
// ---------------------------------------------------------------------------

const COUNTRY_DELIMITER: char = '\u{1E}';

/// `parseCountries(stored, countryNames)` — the `../utils/country` wrapper passes
/// the full asset name set, so the comma path uses the greedy longest-prefix
/// matcher. Returns a JSON array of strings.
pub(crate) fn parse_countries(stored: &str) -> Value {
    if stored.is_empty() {
        return Value::Array(Vec::new());
    }
    if stored.contains(COUNTRY_DELIMITER) {
        let parts: Vec<Value> = stored
            .split(COUNTRY_DELIMITER)
            .filter(|s| !s.is_empty())
            .map(|s| Value::String(s.to_string()))
            .collect();
        return Value::Array(parts);
    }
    // namesByLength: sort by JS string length (UTF-16 units), descending, stable.
    let mut names: Vec<&str> = country_names::COUNTRY_NAMES.to_vec();
    names.sort_by(|a, b| utf16_len(b).cmp(&utf16_len(a)));

    let mut result: Vec<String> = Vec::new();
    let mut remaining: &str = stored;
    while !remaining.is_empty() {
        if let Some(r) = remaining.strip_prefix(',') {
            remaining = r;
            continue;
        }
        let mut matched = false;
        for name in &names {
            let is_exact = remaining == *name;
            let with_comma = {
                let mut pat = String::with_capacity(name.len() + 1);
                pat.push_str(name);
                pat.push(',');
                remaining.starts_with(&pat)
            };
            if is_exact || with_comma {
                result.push((*name).to_string());
                remaining = &remaining[name.len()..];
                if let Some(r) = remaining.strip_prefix(',') {
                    remaining = r;
                }
                matched = true;
                break;
            }
        }
        if !matched {
            match remaining.find(',') {
                None => {
                    result.push(remaining.to_string());
                    break;
                }
                Some(ci) => {
                    result.push(remaining[..ci].to_string());
                    remaining = &remaining[ci + 1..];
                }
            }
        }
    }
    Value::Array(
        result
            .into_iter()
            .filter(|s| !s.is_empty())
            .map(Value::String)
            .collect(),
    )
}

fn utf16_len(s: &str) -> usize {
    s.chars().map(|c| c.len_utf16()).sum()
}

// ---------------------------------------------------------------------------
// normalizeFilterRow
// ---------------------------------------------------------------------------

/// `normalizeFilterRow(row, tagsByRowId)` — see `normalizeFilterRow.js`. Mutates
/// the (schema-ordered) row's `param`, `val`, `active` in place so the JSON key
/// order is preserved.
fn normalize_filter_row(row: &Value, tags_by_row_id: &HashMap<i64, Vec<i64>>) -> Value {
    let mut m = row.as_object().cloned().unwrap_or_default();

    // param != null -> normalizeMetaIdParam
    let param_after = match m.get("param") {
        Some(p) if !p.is_null() => {
            let np = normalize_meta_id_param(p);
            m.insert("param".to_string(), np.clone());
            np
        }
        Some(p) => p.clone(),
        None => Value::Null,
    };

    let type_str = m.get("type").and_then(|v| v.as_str()).map(str::to_string);

    // number/rating: Number(val) unless null/undefined/''
    if matches!(type_str.as_deref(), Some("number") | Some("rating")) {
        if let Some(val) = m.get("val").cloned() {
            let skip = val.is_null() || matches!(&val, Value::String(s) if s.is_empty());
            if !skip {
                m.insert("val".to_string(), num_to_value(js_number(&val)));
            }
        }
    }

    // active present -> strict (true | 1 | '1')
    if let Some(active) = m.get("active").cloned() {
        let b = matches!(active, Value::Bool(true))
            || active.as_i64() == Some(1)
            || active.as_str() == Some("1");
        m.insert("active".to_string(), Value::Bool(b));
    }

    let is_array = type_str.as_deref() == Some("array");
    let param_is_country = param_after.as_str() == Some("country");
    let param_is_ext = param_after.as_str() == Some("ext");

    if is_array && !param_is_country && !param_is_ext {
        let id = m.get("id").map(js_number).and_then(|f| {
            if f.is_finite() {
                Some(f as i64)
            } else {
                None
            }
        });
        let tags = id
            .and_then(|k| tags_by_row_id.get(&k).cloned())
            .unwrap_or_default();
        m.insert(
            "val".to_string(),
            Value::Array(tags.into_iter().map(Value::from).collect()),
        );
    } else if param_is_country {
        if let Some(val) = m.get("val").cloned() {
            if js_truthy(&val) {
                let s = js_string(&val);
                m.insert("val".to_string(), parse_countries(&s));
            }
        }
    } else if param_is_ext {
        if let Some(val) = m.get("val").cloned() {
            if js_truthy(&val) {
                let parsed = mfs::parse_ext_list(&val);
                m.insert(
                    "val".to_string(),
                    Value::Array(parsed.into_iter().map(Value::String).collect()),
                );
            }
        }
    }

    Value::Object(m)
}

// ---------------------------------------------------------------------------
// saved-filter row loading
// ---------------------------------------------------------------------------

/// `resolveSavedFilterJoin(db, id, row?)`.
pub fn resolve_saved_filter_join(
    conn: &Connection,
    saved_filter_id: Option<i64>,
    saved_filter_row: Option<&Value>,
) -> &'static str {
    if let Some(row) = saved_filter_row {
        return mfs::normalize_filters_join_mode(row.get("filtersJoin").and_then(|v| v.as_str()));
    }
    let join = saved_filter_id
        .and_then(|id| saved_filters::find_by_id(conn, id).ok().flatten())
        .and_then(|row| row.get("filtersJoin").and_then(|v| v.as_str()).map(str::to_string));
    mfs::normalize_filters_join_mode(join.as_deref())
}

/// `loadSavedFilterRowsBatch(db, ids)`.
pub fn load_saved_filter_rows_batch(
    conn: &Connection,
    saved_filter_ids: &[i64],
) -> rusqlite::Result<HashMap<i64, Vec<Value>>> {
    let mut by_filter: HashMap<i64, Vec<Value>> = HashMap::new();
    // Preserve the insertion order of the requested ids for deterministic output.
    let mut order: Vec<i64> = Vec::with_capacity(saved_filter_ids.len());
    for &id in saved_filter_ids {
        by_filter.entry(id).or_insert_with(|| {
            order.push(id);
            Vec::new()
        });
    }
    if saved_filter_ids.is_empty() {
        return Ok(by_filter);
    }

    let links = filter_rows_in_saved_filters::find_by_filter_ids(conn, saved_filter_ids)?;

    // rowIds = unique, first-occurrence order.
    let mut row_ids: Vec<i64> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (_, row_id) in &links {
        if seen.insert(*row_id) {
            row_ids.push(*row_id);
        }
    }

    let filter_rows = filter_rows::fetch_ordered_by_ids(conn, &row_ids)?;
    let mut filter_rows_by_id: HashMap<i64, Value> = HashMap::new();
    for row in filter_rows {
        if let Some(id) = row.get("id").and_then(Value::as_i64) {
            filter_rows_by_id.insert(id, row);
        }
    }

    // tagsByRowId: tagId list per rowId, in tagRows (scan) order.
    let tag_rows = tags_in_filter_rows::find_by_row_ids(conn, &row_ids)?;
    let mut tags_by_row_id: HashMap<i64, Vec<i64>> = HashMap::new();
    for (row_id, tag_id) in tag_rows {
        tags_by_row_id.entry(row_id).or_default().push(tag_id);
    }

    for (filter_id, row_id) in &links {
        let Some(filter_row) = filter_rows_by_id.get(row_id) else {
            continue;
        };
        let cleaned = normalize_filter_row(filter_row, &tags_by_row_id);
        by_filter.entry(*filter_id).or_default().push(cleaned);
    }

    // sort each list by (order, id), Number-coerced with null -> 0.
    for rows in by_filter.values_mut() {
        rows.sort_by(|a, b| {
            let oa = order_key(a, "order");
            let ob = order_key(b, "order");
            match oa.partial_cmp(&ob).unwrap_or(std::cmp::Ordering::Equal) {
                std::cmp::Ordering::Equal => {
                    let ia = order_key(a, "id");
                    let ib = order_key(b, "id");
                    ia.partial_cmp(&ib).unwrap_or(std::cmp::Ordering::Equal)
                }
                other => other,
            }
        });
    }

    Ok(by_filter)
}

/// `Number(row[key] ?? 0)`.
fn order_key(row: &Value, key: &str) -> f64 {
    match row.get(key) {
        None | Some(Value::Null) => 0.0,
        Some(v) => js_number(v),
    }
}

/// `loadSavedFilterRows(db, id)` -> that filter's normalized rows (or empty).
pub fn load_saved_filter_rows(
    conn: &Connection,
    saved_filter_id: Option<i64>,
) -> rusqlite::Result<Vec<Value>> {
    let Some(id) = saved_filter_id else {
        return Ok(Vec::new());
    };
    let map = load_saved_filter_rows_batch(conn, &[id])?;
    Ok(map.get(&id).cloned().unwrap_or_default())
}

/// `getVideoMediaTypeId(db)` = `findByType('video')?.id || null`.
pub fn get_video_media_type_id(conn: &Connection) -> rusqlite::Result<Option<i64>> {
    let id: Option<i64> = conn
        .query_row(
            "SELECT id FROM mediaTypes WHERE type = ?1",
            ["video"],
            |r| r.get(0),
        )
        .optional()?;
    Ok(match id {
        Some(n) if n != 0 => Some(n),
        _ => None,
    })
}

// ---------------------------------------------------------------------------
// public service functions
// ---------------------------------------------------------------------------

/// `getFilteredMediaForSavedFilter` -> `{ items, count, previewIds }`.
pub fn get_filtered_media_for_saved_filter(
    conn: &Connection,
    saved_filter_id: Option<i64>,
) -> Result<Value, String> {
    let media_type_id = get_video_media_type_id(conn).map_err(|e| e.to_string())?;
    let Some(media_type_id) = media_type_id else {
        return Ok(serde_json::json!({ "items": [], "count": 0, "previewIds": [] }));
    };
    let filters = load_saved_filter_rows(conn, saved_filter_id).map_err(|e| e.to_string())?;
    let filters_join = resolve_saved_filter_join(conn, saved_filter_id, None);

    let ids_result = mil::load_filtered_media_ids(
        conn,
        &serde_json::json!({
            "mediaTypeId": media_type_id,
            "filters": filters,
            "filtersJoin": filters_join,
            "sortBy": "id",
            "direction": "desc",
            "find_duplicates": false,
            "duplicates_by": "filesize",
        }),
    )?;

    let ids = ids_result
        .get("ids")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    // previewLimit defaults to null -> targetIds = all ids.
    let items = mil::load_media_playlist_items(conn, &ids).map_err(|e| e.to_string())?;

    let preview_ids: Vec<Value> = ids
        .iter()
        .take(4)
        .map(|id| mil::number_or(Some(id), 0))
        .collect();

    Ok(serde_json::json!({
        "items": items,
        "count": ids_result.get("totalFiltered").cloned().unwrap_or(Value::from(0)),
        "previewIds": preview_ids,
    }))
}

/// `getFilteredMediaForPlayback` -> `{ items, count }` (full id set, no preview).
pub fn get_filtered_media_for_playback(
    conn: &Connection,
    saved_filter_id: Option<i64>,
) -> Result<Value, String> {
    let media_type_id = get_video_media_type_id(conn).map_err(|e| e.to_string())?;
    let Some(media_type_id) = media_type_id else {
        return Ok(serde_json::json!({ "items": [], "count": 0 }));
    };
    let filters = load_saved_filter_rows(conn, saved_filter_id).map_err(|e| e.to_string())?;
    let filters_join = resolve_saved_filter_join(conn, saved_filter_id, None);

    let ids_result = mil::load_filtered_media_ids(
        conn,
        &serde_json::json!({
            "mediaTypeId": media_type_id,
            "filters": filters,
            "filtersJoin": filters_join,
            "sortBy": "id",
            "direction": "desc",
            "find_duplicates": false,
            "duplicates_by": "filesize",
        }),
    )?;
    let ids = ids_result
        .get("ids")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let items = mil::load_media_playlist_items(conn, &ids).map_err(|e| e.to_string())?;

    Ok(serde_json::json!({
        "items": items,
        "count": ids_result.get("totalFiltered").cloned().unwrap_or(Value::from(0)),
    }))
}

/// `getSavedFilterPlaylistSummary` -> `{ count, previewIds }`.
pub fn get_saved_filter_playlist_summary(
    conn: &Connection,
    saved_filter_id: Option<i64>,
) -> Result<Value, String> {
    let media_type_id = get_video_media_type_id(conn).map_err(|e| e.to_string())?;
    let Some(media_type_id) = media_type_id else {
        return Ok(serde_json::json!({ "count": 0, "previewIds": [] }));
    };
    let filters = load_saved_filter_rows(conn, saved_filter_id).map_err(|e| e.to_string())?;
    let filters_join = resolve_saved_filter_join(conn, saved_filter_id, None);

    mil::get_filtered_media_summary(
        conn,
        &serde_json::json!({
            "mediaTypeId": media_type_id,
            "filters": filters,
            "filtersJoin": filters_join,
            "sortBy": "id",
            "direction": "desc",
            "previewLimit": 4,
            "find_duplicates": false,
            "duplicates_by": "filesize",
        }),
    )
}

/// `getSavedFiltersHydrated(db, filters)`.
pub fn get_saved_filters_hydrated(
    conn: &Connection,
    filters: &Map<String, Value>,
) -> rusqlite::Result<Value> {
    let rows = saved_filters::find_all_named(conn, filters)?;
    let rows = rows.as_array().cloned().unwrap_or_default();
    if rows.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }
    let ids: Vec<i64> = rows
        .iter()
        .filter_map(|r| r.get("id").and_then(Value::as_i64))
        .collect();
    let map = load_saved_filter_rows_batch(conn, &ids)?;
    let out: Vec<Value> = rows
        .into_iter()
        .map(|sf| {
            let id = sf.get("id").and_then(Value::as_i64);
            let mut obj = sf.as_object().cloned().unwrap_or_default();
            let filters = id.and_then(|k| map.get(&k).cloned()).unwrap_or_default();
            obj.insert("filters".to_string(), Value::Array(filters));
            Value::Object(obj)
        })
        .collect();
    Ok(Value::Array(out))
}

/// `findOrCreateSavedFilterHydrated(db, payload)` -> `{ savedFilter, created }`.
pub fn find_or_create_saved_filter_hydrated(
    conn: &Connection,
    payload: &Map<String, Value>,
) -> rusqlite::Result<Value> {
    let name_truthy = payload.get("name").map(js_truthy).unwrap_or(false);
    let (row, created) = if name_truthy {
        (saved_filters::create(conn, payload)?, true)
    } else {
        saved_filters::find_or_create(conn, payload)?
    };
    let id = row.get("id").and_then(Value::as_i64);
    let map = match id {
        Some(id) => load_saved_filter_rows_batch(conn, &[id])?,
        None => HashMap::new(),
    };
    let filters = id.and_then(|k| map.get(&k).cloned()).unwrap_or_default();
    let mut sf = row.as_object().cloned().unwrap_or_default();
    sf.insert("filters".to_string(), Value::Array(filters));
    Ok(serde_json::json!({
        "savedFilter": Value::Object(sf),
        "created": created,
    }))
}

/// `getDynamicPlaylistsBasic(db)` -> `[{ id, name }]`.
pub fn get_dynamic_playlists_basic(conn: &Connection) -> rusqlite::Result<Value> {
    let Some(media_type_id) = get_video_media_type_id(conn)? else {
        return Ok(Value::Array(Vec::new()));
    };
    let rows = saved_filters::find_dynamic_playlists(conn, media_type_id)?;
    // Already `{ id, name }`.
    Ok(Value::Array(rows))
}

/// `getDynamicPlaylistsSummary(db)` -> `[{ id, name, count, previewIds }]`.
pub fn get_dynamic_playlists_summary(conn: &Connection) -> Result<Value, String> {
    let media_type_id = get_video_media_type_id(conn).map_err(|e| e.to_string())?;
    let Some(media_type_id) = media_type_id else {
        return Ok(Value::Array(Vec::new()));
    };
    let saved = saved_filters::find_dynamic_playlists_full(conn, media_type_id)
        .map_err(|e| e.to_string())?;
    if saved.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }
    let ids: Vec<i64> = saved
        .iter()
        .filter_map(|r| r.get("id").and_then(Value::as_i64))
        .collect();
    let map = load_saved_filter_rows_batch(conn, &ids).map_err(|e| e.to_string())?;

    let mut out: Vec<Value> = Vec::with_capacity(saved.len());
    for sf in &saved {
        let id = sf.get("id").and_then(Value::as_i64);
        let filters = id.and_then(|k| map.get(&k).cloned()).unwrap_or_default();
        let filters_join = resolve_saved_filter_join(conn, id, Some(sf));
        let summary = mil::get_filtered_media_summary(
            conn,
            &serde_json::json!({
                "mediaTypeId": media_type_id,
                "filters": filters,
                "filtersJoin": filters_join,
                "sortBy": "id",
                "direction": "desc",
                "previewLimit": 4,
                "find_duplicates": false,
                "duplicates_by": "filesize",
            }),
        )?;
        out.push(serde_json::json!({
            "id": sf.get("id").cloned().unwrap_or(Value::Null),
            "name": sf.get("name").cloned().unwrap_or(Value::Null),
            "count": mil::number_or(summary.get("count"), 0),
            "previewIds": summary.get("previewIds").cloned().unwrap_or(Value::Array(Vec::new())),
        }));
    }
    Ok(Value::Array(out))
}
