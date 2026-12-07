//! Port of `api/services/mediaItemsLoader.js` (the SQL fast path) together with
//! every helper it reaches on that path:
//!
//!   * `mediaItemsListSql.js`    — resolveMediaListSqlParts / appendIdQueryLimitOffset /
//!                                 assembleMediaListResult / parseListTotalsRows /
//!                                 shouldComputeListTotals
//!   * `mediaItemsRelations.js`  — MEDIA_BASE_SELECT / fetchBaseMediaRows / attachMediaRelations
//!   * `filteredListSql.js`      — buildMediaIdSelect / buildFilteredTotalsSql
//!   * `mediaItemsPresentation.js` — pushUniqueTagLink / toNavigationItem / createItemShell /
//!                                 usesVisualNearDuplicates
//!   * `mediaInheritedFolderTags.js` — folder-prefix inheritance index + matcher
//!   * `shared/listPagination.js` — resolvePageLimit / shouldPaginateMediaList / orderRowsByIds
//!   * `db/utils/rawQuery.js`    — bindNamedParameters + queryAll (better-sqlite3 raw rows)
//!   * `relatedTagsFilterExpansion.js` + `relatedTags.expandWithRelatedTagIds`
//!   * `resolveSortMetaType.js`
//!
//! Output is produced to match the compiled Node byte-for-byte (serde_json is
//! built with `preserve_order`, so object key order mirrors JS insertion order;
//! integer-valued SQLite REALs are emitted as JS integers the way
//! `JSON.stringify` prints a JS number).
//!
//! DEFERRED — these return `Err` (the controller maps that to HTTP 500); none is
//! on the app's happy path for the Rust sidecar:
//!   * grouping (`groupBy != 'none'`) — needs mediaGroupBySql + the grouping caches.
//!   * visual near-duplicate lists (`duplicates_by` ∈ visualHash/visual/visualHashNear)
//!     — needs the CLIP / visual-hash neighbour engine.
//!   * the legacy JS filter-worker fallback (only reached when the SQL fallback
//!     reason is non-null; the ported core returns `ok` for every expressible
//!     filter, so this branch is unreachable from here).
//!   * the in-memory totals / grouping caches — output-equivalent on a fresh
//!     process, so skipped with no observable difference.

use std::collections::{HashMap, HashSet};

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{json, Map, Number, Value};

use crate::services::items_group_by as igb;
use crate::services::media_filter_sql as mfs;
use crate::services::media_group_by_sql as mgs;
use crate::services::media_list_totals_cache as ltc;

/// `MEDIA_BASE_SELECT` from `mediaItemsRelations.js` — list/inspector hydrate
/// projection (no fingerprint/hash blobs).
static MEDIA_BASE_SELECT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| format!(
    "SELECT\n  EXISTS (SELECT 1 FROM verifiedMediaCopies mc WHERE mc.mediaId = media.id) AS hasCopies,\n  {} AS sourceTokens,\n  {} AS availability,\n  (SELECT group_concat(COALESCE(CASE WHEN json_valid(sc.config) THEN json_extract(sc.config, '$.name') END, sc.id), ', ')\n    FROM mediaLocations ml JOIN sourceConnections sc ON sc.id = ml.connectionId WHERE ml.mediaId = media.id) AS sourceNames,\n  media.id,\n  media.path,\n  media.basename,\n  media.name,\n  media.ext,\n  media.filesize,\n  media.rating,\n  media.favorite,\n  media.bookmark,\n  media.views,\n  media.viewedAt,\n  media.mediaTypeId,\n  media.createdAt,\n  media.updatedAt,\n  media.mediaCreatedAt,\n  videoMetadata.duration,\n  videoMetadata.bitrate,\n  videoMetadata.codec,\n  videoMetadata.fps,\n  videoMetadata.time,\n  videoMetadata.title,\n  videoMetadata.artist,\n  videoMetadata.album,\n  COALESCE(videoMetadata.width, imageMetadata.width) AS width,\n  COALESCE(videoMetadata.height, imageMetadata.height) AS height,\n  imageMetadata.orientation,\n  textContent.excerpt AS textExcerpt\nFROM media\nLEFT JOIN videoMetadata ON media.id = videoMetadata.mediaId\nLEFT JOIN imageMetadata ON media.id = imageMetadata.mediaId\nLEFT JOIN textContent ON media.id = textContent.mediaId",
    crate::services::media_catalog_sources::catalog_source_tokens_sql(),
    crate::services::media_catalog_sources::catalog_availability_sql(),
));

/// `metaValueSort.SORTABLE_META_TYPES`.
fn is_sortable_meta_type(type_: &str) -> bool {
    matches!(type_, "number" | "rating" | "date" | "string" | "boolean")
}

// ---------------------------------------------------------------------------
// JS-faithful value helpers
// ---------------------------------------------------------------------------

/// Truthiness of a JS value (`!!v`) for the handful of scalars we test.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `Number(v)` for the shapes that appear in rows/options (null → 0, "" → 0,
/// numeric string → its value, non-numeric string → NaN → `None`).
pub(crate) fn js_number_of(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                Some(0.0)
            } else {
                crate::validation::js_string_to_number(t)
            }
        }
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::Null => Some(0.0),
        _ => None,
    }
}

/// `Number(v)` restricted to a finite integer id (used for map keys / id sets).
pub(crate) fn number_finite_i64(v: &Value) -> Option<i64> {
    let f = js_number_of(v)?;
    if f.is_finite() {
        Some(f as i64)
    } else {
        None
    }
}

/// JS `(number).toString()` — integer-valued numbers print without a decimal.
fn js_number_to_string(n: &Number) -> String {
    if let Some(i) = n.as_i64() {
        return i.to_string();
    }
    if let Some(u) = n.as_u64() {
        return u.to_string();
    }
    if let Some(f) = n.as_f64() {
        if f.is_finite() && f.fract() == 0.0 {
            return format!("{}", f as i64);
        }
        return format!("{}", f);
    }
    String::new()
}

/// `String(v)` (null → `"null"`), used for `createItemShell`'s `key`.
pub(crate) fn js_value_to_string(v: &Value) -> String {
    match v {
        Value::Null => "null".to_string(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => js_number_to_string(n),
        _ => String::new(),
    }
}

/// `String(v ?? '')` (null/undefined → ""), used for the groupBy parse.
fn js_string_coalesced(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => js_number_to_string(n),
        _ => String::new(),
    }
}

/// Emit a SQLite value as the JSON a better-sqlite3 raw row would stringify to.
fn sql_value_to_json(v: SqlValue) -> Value {
    match v {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(n) => Value::from(n),
        SqlValue::Real(f) => js_number_from_f64(f),
        SqlValue::Text(s) => Value::String(s),
        // A REAL/INTEGER column is a JS number; a BLOB is a Node Buffer, which
        // `JSON.stringify` renders as `{"type":"Buffer","data":[...]}`.
        SqlValue::Blob(b) => {
            let data: Vec<Value> = b.into_iter().map(|byte| Value::from(byte as u64)).collect();
            let mut m = Map::new();
            m.insert("type".to_string(), Value::String("Buffer".to_string()));
            m.insert("data".to_string(), Value::Array(data));
            Value::Object(m)
        }
    }
}

/// A JS number: an integer-valued float prints as an integer (`15`, not `15.0`).
pub(crate) fn js_number_from_f64(f: f64) -> Value {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0 {
        Value::from(f as i64)
    } else {
        Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null)
    }
}

// ---------------------------------------------------------------------------
// rawQuery.js: bindNamedParameters + queryAll
// ---------------------------------------------------------------------------

fn utf8_len(b: u8) -> usize {
    if b < 0x80 {
        1
    } else if b >> 5 == 0b110 {
        2
    } else if b >> 4 == 0b1110 {
        3
    } else {
        4
    }
}

/// Bind a scalar replacement value the way better-sqlite3 binds JS values.
fn json_to_bind(v: &Value) -> SqlValue {
    match v {
        Value::Null => SqlValue::Null,
        Value::Bool(b) => SqlValue::Integer(if *b { 1 } else { 0 }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                SqlValue::Integer(i)
            } else if let Some(f) = n.as_f64() {
                SqlValue::Real(f)
            } else {
                SqlValue::Null
            }
        }
        Value::String(s) => SqlValue::Text(s.clone()),
        _ => SqlValue::Null,
    }
}

/// Port of `bindNamedParameters`: `:name` → `?` (array → `?, ?, …`, empty array
/// → `NULL`), a `:name` absent from `replacements` is left literal, params are
/// pushed in left-to-right scan order.
fn bind_named_parameters(sql: &str, replacements: &Map<String, Value>) -> (String, Vec<SqlValue>) {
    let bytes = sql.as_bytes();
    let n = bytes.len();
    let mut text = String::with_capacity(n);
    let mut params: Vec<SqlValue> = Vec::new();
    let mut i = 0;
    while i < n {
        let c = bytes[i];
        if c == b':' && i + 1 < n && (bytes[i + 1].is_ascii_alphabetic() || bytes[i + 1] == b'_') {
            let start = i + 1;
            let mut j = start;
            while j < n && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            let key = &sql[start..j];
            match replacements.get(key) {
                Some(Value::Array(arr)) => {
                    if arr.is_empty() {
                        text.push_str("NULL");
                    } else {
                        for (k, el) in arr.iter().enumerate() {
                            if k > 0 {
                                text.push_str(", ");
                            }
                            text.push('?');
                            params.push(json_to_bind(el));
                        }
                    }
                }
                Some(other) => {
                    text.push('?');
                    params.push(json_to_bind(other));
                }
                None => {
                    // `:name` not in replacements → leave the literal text.
                    text.push_str(&sql[i..j]);
                }
            }
            i = j;
        } else if c < 0x80 {
            text.push(c as char);
            i += 1;
        } else {
            let end = (i + utf8_len(c)).min(n);
            text.push_str(&sql[i..end]);
            i = end;
        }
    }
    (text, params)
}

/// Port of `queryAll` — returns one JSON object per row, keyed by the statement's
/// actual column names (honouring `AS` aliases), with native SQLite types.
pub(crate) fn query_all(
    conn: &Connection,
    sql: &str,
    replacements: &Map<String, Value>,
) -> rusqlite::Result<Vec<Value>> {
    let (text, params) = bind_named_parameters(sql, replacements);
    // Cached per connection: pooled connections live long, and the list SQL
    // (several correlated subqueries) is the same from one page to the next.
    let mut stmt = conn.prepare_cached(&text)?;
    let col_names: Vec<String> = stmt
        .column_names()
        .into_iter()
        .map(|s| s.to_string())
        .collect();
    let ncols = col_names.len();
    let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), |row| {
        let mut obj = Map::new();
        for idx in 0..ncols {
            let v = sql_value_to_json(row.get::<_, SqlValue>(idx)?);
            obj.insert(col_names[idx].clone(), v);
        }
        Ok(Value::Object(obj))
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub(crate) fn map_one(key: &str, value: Value) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert(key.to_string(), value);
    m
}

// ---------------------------------------------------------------------------
// relatedTags.expandWithRelatedTagIds + relatedTagsFilterExpansion.js
// ---------------------------------------------------------------------------

fn expand_with_related_tag_ids(conn: &Connection, tag_ids: &[i64]) -> rusqlite::Result<Vec<i64>> {
    // seedIds = [...new Set(tagIds)]
    let mut seen: HashSet<i64> = HashSet::new();
    let mut seed_ids: Vec<i64> = Vec::new();
    for &id in tag_ids {
        if seen.insert(id) {
            seed_ids.push(id);
        }
    }
    if seed_ids.is_empty() {
        return Ok(seed_ids);
    }
    let seed_arr: Vec<Value> = seed_ids.iter().map(|&i| Value::from(i)).collect();
    let links = query_all(
        conn,
        "SELECT tagIdA, tagIdB FROM relatedTags WHERE tagIdA IN (:seed) OR tagIdB IN (:seed)",
        &map_one("seed", Value::Array(seed_arr)),
    )?;
    // Set(seedIds) then add every tagIdA/tagIdB, preserving insertion order.
    let mut out_seen: HashSet<i64> = HashSet::new();
    let mut expanded: Vec<i64> = Vec::new();
    for &s in &seed_ids {
        if out_seen.insert(s) {
            expanded.push(s);
        }
    }
    for link in &links {
        for key in ["tagIdA", "tagIdB"] {
            if let Some(id) = link.get(key).and_then(number_finite_i64) {
                if out_seen.insert(id) {
                    expanded.push(id);
                }
            }
        }
    }
    Ok(expanded)
}

fn is_expandable_condition(cond: Option<&str>) -> bool {
    matches!(cond, Some("in") | Some("not in"))
}

fn is_tag_array_filter(filter: &Value) -> bool {
    let typ = filter.get("type").and_then(|v| v.as_str());
    (typ == Some("array") || typ == Some("select"))
        && is_expandable_condition(filter.get("cond").and_then(|v| v.as_str()))
        && filter
            .get("val")
            .and_then(|v| v.as_array())
            .map(|a| !a.is_empty())
            .unwrap_or(false)
}

/// Port of `expandRelatedTagFilters` — widen "has any of"/"has none of" tag
/// filters to their same-identity group. Returns the filters unchanged when
/// nothing widened.
fn expand_related_tag_filters(conn: &Connection, filters: &[Value]) -> rusqlite::Result<Vec<Value>> {
    if filters.is_empty() {
        return Ok(filters.to_vec());
    }
    let mut changed = false;
    let mut out: Vec<Value> = Vec::with_capacity(filters.len());
    for filter in filters {
        if !is_tag_array_filter(filter) {
            out.push(filter.clone());
            continue;
        }
        // ids = filter.val.map(Number).filter(Number.isFinite)   (not deduped here)
        let ids: Vec<i64> = filter
            .get("val")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(number_finite_i64).collect())
            .unwrap_or_default();
        if ids.is_empty() {
            out.push(filter.clone());
            continue;
        }
        let expanded = expand_with_related_tag_ids(conn, &ids)?;
        if expanded.len() == ids.len() {
            out.push(filter.clone());
            continue;
        }
        changed = true;
        let mut f = filter.clone();
        if let Value::Object(m) = &mut f {
            m.insert(
                "val".to_string(),
                Value::Array(expanded.into_iter().map(Value::from).collect()),
            );
        }
        out.push(f);
    }
    Ok(if changed { out } else { filters.to_vec() })
}

// ---------------------------------------------------------------------------
// resolveSortMetaType.js
// ---------------------------------------------------------------------------

pub(crate) fn resolve_sort_meta_type(
    conn: &Connection,
    sort_by: &str,
) -> rusqlite::Result<Option<String>> {
    let meta_id = match mfs::resolve_meta_id_param(&Value::String(sort_by.to_string())) {
        Some(m) => m,
        None => return Ok(None),
    };
    let row = crate::repositories::meta::find_by_id(conn, meta_id as i64)?;
    let type_ = row
        .as_ref()
        .and_then(|r| r.get("type"))
        .and_then(|v| v.as_str());
    Ok(match type_ {
        Some(t) if is_sortable_meta_type(t) => Some(t.to_string()),
        _ => None,
    })
}

// ---------------------------------------------------------------------------
// mediaInheritedFolderTags.js
// ---------------------------------------------------------------------------

fn normalize_media_path_separators(p: &str) -> String {
    p.replace('\\', "/")
}

/// `RTRIM(REPLACE(folder, '\\', '/'), '/')`.
fn folder_path_prefix(folder: &str) -> String {
    let normalized = normalize_media_path_separators(folder);
    normalized.trim_end_matches('/').to_string()
}

struct FolderTagEntry {
    tag_id: i64,
    meta_id: i64,
}

/// `loadInheritedFolderTagsForMediaRows` — emit `(mediaId, tagId, metaId)` rows
/// for every media whose path lies under a tagged folder. Order mirrors the JS
/// left-to-right `/`-boundary scan (shallowest ancestor first).
pub(crate) fn load_inherited_folder_tags_for_media_rows(
    conn: &Connection,
    items: &[Value],
) -> rusqlite::Result<Vec<(i64, i64, i64)>> {
    if items.is_empty() {
        return Ok(vec![]);
    }
    let folder_rows = query_all(
        conn,
        "SELECT fp.path AS folderPath, tif.tagId AS tagId, tif.metaId AS metaId \
         FROM folderPaths fp INNER JOIN tagsInFolders tif ON tif.folderId = fp.id",
        &Map::new(),
    )?;
    // Build the lowercased prefix index (insertion order preserved per prefix).
    let mut index: HashMap<String, Vec<FolderTagEntry>> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for row in &folder_rows {
        let folder_path = row
            .get("folderPath")
            .map(js_string_coalesced)
            .unwrap_or_default();
        let tag_id = row.get("tagId").and_then(number_finite_i64);
        let meta_id = row.get("metaId").and_then(number_finite_i64);
        let (tag_id, meta_id) = match (tag_id, meta_id) {
            (Some(t), Some(m)) if !folder_path.is_empty() => (t, m),
            _ => continue,
        };
        let prefix = folder_path_prefix(&folder_path).to_lowercase();
        if prefix.is_empty() {
            continue;
        }
        index
            .entry(prefix.clone())
            .or_insert_with(|| {
                order.push(prefix.clone());
                Vec::new()
            })
            .push(FolderTagEntry { tag_id, meta_id });
    }
    if index.is_empty() {
        return Ok(vec![]);
    }
    let mut rows: Vec<(i64, i64, i64)> = Vec::new();
    for media in items {
        let media_id = match media.get("id").and_then(number_finite_i64) {
            Some(id) => id,
            None => continue,
        };
        let media_path = media.get("path").map(js_string_coalesced).unwrap_or_default();
        if media_path.is_empty() {
            continue;
        }
        let normalized = normalize_media_path_separators(&media_path).to_lowercase();
        // JS: for (i = 1; i < len; i++) if (s[i] === '/') prefix = s.slice(0, i)
        for (bi, ch) in normalized.char_indices() {
            if bi == 0 || ch != '/' {
                continue;
            }
            if let Some(entries) = index.get(&normalized[..bi]) {
                for entry in entries {
                    rows.push((media_id, entry.tag_id, entry.meta_id));
                }
            }
        }
    }
    Ok(rows)
}

// ---------------------------------------------------------------------------
// mediaItemsPresentation.js
// ---------------------------------------------------------------------------

/// `pushUniqueTagLink` — dedup by (tagId, metaId); preserve push order.
fn push_unique_tag_link(
    map: &mut HashMap<i64, Vec<Value>>,
    media_id: i64,
    tag_id: i64,
    meta_id: i64,
    from_folder: bool,
) {
    let list = map.entry(media_id).or_default();
    for existing in list.iter() {
        if existing.get("tagId").and_then(|v| v.as_i64()) == Some(tag_id)
            && existing.get("metaId").and_then(|v| v.as_i64()) == Some(meta_id)
        {
            return;
        }
    }
    let mut obj = Map::new();
    obj.insert("tagId".to_string(), Value::from(tag_id));
    obj.insert("metaId".to_string(), Value::from(meta_id));
    if from_folder {
        obj.insert("fromFolder".to_string(), Value::Bool(true));
    }
    list.push(Value::Object(obj));
}

/// `usesVisualNearDuplicates`.
fn uses_visual_near_duplicates(options: &Value) -> bool {
    if !truthy(options.get("find_duplicates").unwrap_or(&Value::Null)) {
        return false;
    }
    let dup = options
        .get("duplicates_by")
        .map(js_string_coalesced)
        .unwrap_or_default();
    dup == "visualHash" || dup == "visual" || dup == "visualHashNear"
}

const NAVIGATION_KEYS: [&str; 16] = [
    "id", "path", "hasCopies", "name", "basename", "ext", "mediaTypeId", "filesize", "width", "height",
    "duration", "rating", "favorite", "views", "viewedAt", "time",
];

/// `toNavigationItem` — a fixed light projection; a key absent from the row is
/// `undefined` in JS and so omitted from the JSON.
fn to_navigation_item(item: &Value) -> Value {
    let mut m = Map::new();
    for key in NAVIGATION_KEYS {
        if let Some(v) = item.get(key) {
            m.insert(key.to_string(), v.clone());
        }
    }
    Value::Object(m)
}

/// `createItemShell` — `{ ...row, tags: [], values: [], key: String(row.id) }`.
fn create_item_shell(row: Value) -> Value {
    let key = row
        .get("id")
        .map(js_value_to_string)
        .unwrap_or_else(|| "undefined".to_string());
    let mut m = match row {
        Value::Object(m) => m,
        _ => Map::new(),
    };
    m.insert("tags".to_string(), Value::Array(vec![]));
    m.insert("values".to_string(), Value::Array(vec![]));
    m.insert("key".to_string(), Value::String(key));
    Value::Object(m)
}

// ---------------------------------------------------------------------------
// mediaItemsRelations.js: fetchBaseMediaRows + attachMediaRelations
// ---------------------------------------------------------------------------

fn fetch_base_media_rows(
    conn: &Connection,
    media_type_id: &Value,
    ids: &[Value],
) -> rusqlite::Result<Vec<Value>> {
    if !ids.is_empty() {
        return query_all(
            conn,
            &format!("{} WHERE media.id IN (:ids)", *MEDIA_BASE_SELECT),
            &map_one("ids", Value::Array(ids.to_vec())),
        );
    }
    if !truthy(media_type_id) {
        return Ok(vec![]);
    }
    query_all(
        conn,
        &format!("{} WHERE media.mediaTypeId = :mediaTypeId", *MEDIA_BASE_SELECT),
        &map_one("mediaTypeId", media_type_id.clone()),
    )
}

fn attach_media_relations(
    conn: &Connection,
    items: &mut [Value],
    media_type_id: &Value,
    ids: &[Value],
) -> rusqlite::Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let media_ids: Vec<Value> = items
        .iter()
        .map(|it| it.get("id").cloned().unwrap_or(Value::Null))
        .collect();
    let id_set: HashSet<i64> = media_ids.iter().filter_map(number_finite_i64).collect();
    let use_id_filter = !ids.is_empty();

    let (tag_query, value_query, replacements) = if use_id_filter {
        (
            "SELECT mediaId, tagId, metaId FROM tagsInMedia WHERE mediaId IN (:mediaIds)".to_string(),
            "SELECT mediaId, value, metaId FROM valuesInMedia WHERE mediaId IN (:mediaIds)"
                .to_string(),
            map_one("mediaIds", Value::Array(media_ids.clone())),
        )
    } else {
        (
            "SELECT tim.mediaId, tim.tagId, tim.metaId FROM tagsInMedia tim \
             INNER JOIN media m ON m.id = tim.mediaId WHERE m.mediaTypeId = :mediaTypeId"
                .to_string(),
            "SELECT vim.mediaId, vim.value, vim.metaId FROM valuesInMedia vim \
             INNER JOIN media m ON m.id = vim.mediaId WHERE m.mediaTypeId = :mediaTypeId"
                .to_string(),
            map_one("mediaTypeId", media_type_id.clone()),
        )
    };
    let related_query =
        "SELECT mediaIdA, mediaIdB FROM relatedMedia WHERE mediaIdA IN (:mediaIds) OR mediaIdB IN (:mediaIds)";

    let tag_rows = query_all(conn, &tag_query, &replacements)?;
    let value_rows = query_all(conn, &value_query, &replacements)?;
    let inherited = load_inherited_folder_tags_for_media_rows(conn, items)?;
    let related_rows = query_all(
        conn,
        related_query,
        &map_one("mediaIds", Value::Array(media_ids.clone())),
    )?;

    let mut tags_by_media: HashMap<i64, Vec<Value>> = HashMap::new();
    let mut values_by_media: HashMap<i64, Vec<Value>> = HashMap::new();

    for row in &tag_rows {
        let media_id = match row.get("mediaId").and_then(number_finite_i64) {
            Some(id) if id_set.contains(&id) => id,
            _ => continue,
        };
        let tag_id = row.get("tagId").and_then(number_finite_i64);
        let meta_id = row.get("metaId").and_then(number_finite_i64);
        if let (Some(t), Some(m)) = (tag_id, meta_id) {
            push_unique_tag_link(&mut tags_by_media, media_id, t, m, false);
        }
    }
    for row in &value_rows {
        let media_id = match row.get("mediaId").and_then(number_finite_i64) {
            Some(id) if id_set.contains(&id) => id,
            _ => continue,
        };
        let mut entry = Map::new();
        entry.insert(
            "value".to_string(),
            row.get("value").cloned().unwrap_or(Value::Null),
        );
        entry.insert(
            "metaId".to_string(),
            row.get("metaId")
                .and_then(number_finite_i64)
                .map(Value::from)
                .unwrap_or(Value::Null),
        );
        values_by_media
            .entry(media_id)
            .or_default()
            .push(Value::Object(entry));
    }
    for (media_id, tag_id, meta_id) in &inherited {
        if id_set.contains(media_id) {
            push_unique_tag_link(&mut tags_by_media, *media_id, *tag_id, *meta_id, true);
        }
    }

    let mut has_related: HashSet<i64> = HashSet::new();
    for row in &related_rows {
        if let Some(a) = row.get("mediaIdA").and_then(number_finite_i64) {
            if id_set.contains(&a) {
                has_related.insert(a);
            }
        }
        if let Some(b) = row.get("mediaIdB").and_then(number_finite_i64) {
            if id_set.contains(&b) {
                has_related.insert(b);
            }
        }
    }

    for item in items.iter_mut() {
        let id = item.get("id").and_then(number_finite_i64);
        if let Value::Object(m) = item {
            let tags = id
                .and_then(|k| tags_by_media.get(&k).cloned())
                .unwrap_or_default();
            let values = id
                .and_then(|k| values_by_media.get(&k).cloned())
                .unwrap_or_default();
            m.insert("tags".to_string(), Value::Array(tags));
            m.insert("values".to_string(), Value::Array(values));
            m.insert(
                "hasRelated".to_string(),
                Value::Bool(id.map(|k| has_related.contains(&k)).unwrap_or(false)),
            );
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// listPagination.js
// ---------------------------------------------------------------------------

pub(crate) fn resolve_page_limit(limit: Option<f64>) -> Option<i64> {
    match limit {
        Some(l) if l > 0.0 => {
            if l >= 101.0 {
                Some(25)
            } else {
                Some(l as i64)
            }
        }
        _ => None,
    }
}

pub(crate) fn should_paginate(ids: &[Value], limit: Option<f64>) -> bool {
    ids.is_empty() && resolve_page_limit(limit).is_some()
}

pub(crate) fn order_rows_by_ids(rows: Vec<Value>, ids: &[Value]) -> Vec<Value> {
    let mut by_id: HashMap<i64, Value> = HashMap::new();
    for r in rows {
        if let Some(k) = r.get("id").and_then(number_finite_i64) {
            by_id.insert(k, r);
        }
    }
    // Move each row out on its last use; only a repeated id needs a copy.
    let mut uses: HashMap<i64, usize> = HashMap::new();
    for k in ids.iter().filter_map(number_finite_i64) {
        *uses.entry(k).or_default() += 1;
    }
    ids.iter()
        .filter_map(|id| {
            let k = number_finite_i64(id)?;
            let left = uses.get_mut(&k)?;
            *left -= 1;
            if *left == 0 {
                by_id.remove(&k)
            } else {
                by_id.get(&k).cloned()
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// filteredListSql.js + mediaItemsListSql.js
// ---------------------------------------------------------------------------

fn build_media_id_select(needs_distinct: bool) -> String {
    if needs_distinct {
        "SELECT DISTINCT media.id".to_string()
    } else {
        "SELECT media.id".to_string()
    }
}

fn build_filtered_totals_sql(from_clause: &str, where_clause: &str, needs_distinct: bool) -> String {
    if !needs_distinct {
        format!(
            "SELECT COUNT(*) AS totalFiltered,\n      COALESCE(SUM(media.filesize), 0) AS totalFilesize\n      {from_clause}\n      {where_clause}"
        )
    } else {
        format!(
            "SELECT COUNT(*) AS totalFiltered,\n    COALESCE(SUM(filesize), 0) AS totalFilesize\n    FROM (\n      SELECT DISTINCT media.id, media.filesize AS filesize\n      {from_clause}\n      {where_clause}\n    )"
        )
    }
}

struct SqlParts {
    where_clause: String,
    from_for_count: String,
    from_for_sort: String,
    id_select: String,
    sort_dir: String,
}

fn resolve_media_list_sql_parts(
    where_sql: &str,
    join_sql: &str,
    needs_distinct: bool,
    filters: &[Value],
    sort_by: &str,
    direction: &str,
    include_grouping_join: bool,
) -> SqlParts {
    let join_for_filters = mfs::requires_metadata_join_for_filters(filters);
    let join_for_sort = mfs::requires_metadata_join_for_sort(sort_by);
    SqlParts {
        where_clause: format!("WHERE {where_sql}"),
        from_for_count: mfs::get_media_from_clause(join_for_filters, join_sql),
        from_for_sort: mfs::get_media_from_clause(
            join_for_filters || join_for_sort || include_grouping_join,
            join_sql,
        ),
        id_select: build_media_id_select(needs_distinct),
        sort_dir: if direction == "asc" { "ASC" } else { "DESC" }.to_string(),
    }
}

/// `Number(x) || fallback`: `Number(x)` must be finite and non-zero to win.
pub(crate) fn number_or(v: Option<&Value>, fallback: i64) -> Value {
    match v.and_then(js_number_of) {
        Some(f) if f.is_finite() && f != 0.0 => js_number_from_f64(f),
        _ => Value::from(fallback),
    }
}

// ---------------------------------------------------------------------------
// Option accessors
// ---------------------------------------------------------------------------

pub(crate) fn opt<'a>(options: &'a Value, key: &str) -> Option<&'a Value> {
    options.get(key).filter(|v| !v.is_null())
}

pub(crate) fn opt_str<'a>(options: &'a Value, key: &str, default: &'a str) -> &'a str {
    opt(options, key).and_then(|v| v.as_str()).unwrap_or(default)
}

pub(crate) fn opt_array(options: &Value, key: &str) -> Vec<Value> {
    options
        .get(key)
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
}

/// `limit` option (controller already normalised it to a positive number | null).
pub(crate) fn opt_limit(options: &Value) -> Option<f64> {
    opt(options, "limit").and_then(js_number_of)
}

/// `safePage = Math.max(1, Number(page) || 1)` (integer inputs only).
pub(crate) fn safe_page(options: &Value) -> i64 {
    match opt(options, "page").and_then(js_number_of) {
        Some(f) if f.is_finite() && f >= 1.0 => f as i64,
        _ => 1,
    }
}

// ---------------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------------

/// `loadMediaItems`: SQL fast path, falling back to the legacy in-memory
/// filter path for filter shapes SQL cannot express.
pub fn load_media_items(conn: &Connection, options: &Value) -> Result<Value, String> {
    let raw_filters = opt_array(options, "filters");
    let media_type_id = options.get("mediaTypeId").cloned().unwrap_or(Value::Null);
    let find_duplicates = options.get("find_duplicates").cloned().unwrap_or(Value::Null);
    let duplicates_by = options.get("duplicates_by").cloned().unwrap_or(Value::Null);
    let filters_join = options.get("filtersJoin").cloned().unwrap_or(Value::Null);
    let ids = opt_array(options, "ids");

    // fallbackReason is computed on the RAW (pre-expansion) filters.
    let fallback = mfs::get_media_filter_sql_fallback_reason(&json!({
        "mediaTypeId": media_type_id,
        "ids": ids,
        "filters": raw_filters,
        "find_duplicates": find_duplicates,
        "duplicates_by": duplicates_by,
    }));
    if let Some(reason) = fallback {
        return load_media_items_legacy(conn, options, Some(&reason));
    }

    // withExpandedTagFilters
    let filters = expand_related_tag_filters(conn, &raw_filters).map_err(|e| e.to_string())?;

    let fq = if uses_visual_near_duplicates(options) {
        resolve_visual_near_duplicate_filter_query(conn, &media_type_id, &ids, &filters, &filters_join)?
    } else {
        mfs::resolve_media_filter_query(&json!({
            "mediaTypeId": media_type_id,
            "ids": ids,
            "filters": filters,
            "filtersJoin": filters_join,
            "find_duplicates": find_duplicates,
            "duplicates_by": duplicates_by,
        }))
    };
    if fq.get("ok") != Some(&Value::Bool(true)) {
        let reason = fq.get("reason").map(js_value_to_string).unwrap_or_default();
        return load_media_items_legacy(conn, options, Some(&reason));
    }
    let where_sql = fq.get("whereSql").and_then(|v| v.as_str()).unwrap_or("");
    let join_sql = fq.get("joinSql").and_then(|v| v.as_str()).unwrap_or("");
    let needs_distinct = fq.get("needsDistinct") == Some(&Value::Bool(true));
    let replacements: Map<String, Value> = fq
        .get("replacements")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();

    let sort_by = opt_str(options, "sortBy", "id");
    let direction = opt_str(options, "direction", "desc");
    let include_navigation = options.get("includeNavigation") == Some(&Value::Bool(true));
    let skip_totals = options.get("skipTotals") == Some(&Value::Bool(true));

    let sort_meta_type = resolve_sort_meta_type(conn, sort_by).map_err(|e| e.to_string())?;
    let sort_expr = mfs::get_sort_expression(sort_by, sort_meta_type.as_deref());

    let group = igb::resolve_list_group_by(options.get("groupBy").unwrap_or(&Value::Null), "media");
    let grouping_active = group.group_by != "none";

    let parts = resolve_media_list_sql_parts(
        where_sql,
        join_sql,
        needs_distinct,
        &filters,
        sort_by,
        direction,
        (grouping_active && group_slim_needs_metadata_join(&group.group_by)) || include_navigation,
    );

    let limit_opt = opt_limit(options);
    let page_limit = resolve_page_limit(limit_opt);
    let should_pag = should_paginate(&ids, limit_opt);
    let safe_pg = safe_page(options);

    // --- page ids ---------------------------------------------------------
    let mut query_replacements = replacements.clone();
    let mut groups: Option<Vec<Value>> = None;
    let page_ids: Vec<Value> = if grouping_active {
        let (page_ids, summaries) = load_grouped_page_ids(
            conn,
            options,
            &group,
            &media_type_id,
            &parts,
            &sort_expr,
            sort_by,
            direction,
            &replacements,
            &mut query_replacements,
            (should_pag, page_limit, safe_pg, limit_opt),
        )?;
        groups = Some(summaries);
        page_ids
    } else {
        let base_id_query = format!(
            "{}\n      {}\n      {}\n      ORDER BY {} {}",
            parts.id_select, parts.from_for_sort, parts.where_clause, sort_expr, parts.sort_dir
        );
        let id_query = append_limit_offset(base_id_query, &mut query_replacements, should_pag, page_limit, safe_pg);
        let id_rows = query_all(conn, &id_query, &query_replacements).map_err(|e| e.to_string())?;
        id_rows
            .iter()
            .map(|r| r.get("id").cloned().unwrap_or(Value::Null))
            .collect()
    };

    // --- totals -----------------------------------------------------------
    let mut total_unfiltered = Value::Null;
    let mut total_filtered = Value::Null;
    let mut total_filesize = Value::Null;
    // Id-scoped refreshes must not read or write the cache: its key ignores
    // `ids`, so caching COUNT for a selection would poison the full list.
    let db_path = conn.path().unwrap_or("").to_string();
    let totals_cache_key = ltc::build_filtered_totals_cache_key(
        &db_path,
        &media_type_id,
        &filters,
        &filters_join,
        &find_duplicates,
        &duplicates_by,
    );
    let cached_totals = if !skip_totals && ids.is_empty() {
        ltc::get_cached_list_totals(&totals_cache_key, &db_path, &media_type_id)
    } else {
        None
    };
    if let Some(cached) = cached_totals {
        total_unfiltered = cached.total_unfiltered;
        total_filtered = cached.total_filtered;
        total_filesize = cached.total_filesize;
    } else if !skip_totals && ids.is_empty() {
        let totals_rows = query_all(
            conn,
            &build_filtered_totals_sql(&parts.from_for_count, &parts.where_clause, needs_distinct),
            &replacements,
        )
        .map_err(|e| e.to_string())?;
        let unfiltered_rows = if media_type_id.is_null() || media_type_id.as_str() == Some("") {
            query_all(
                conn,
                "SELECT COUNT(*) AS totalUnfiltered FROM media WHERE media.id IN (:ids)",
                &map_one("ids", Value::Array(ids.clone())),
            )
        } else {
            query_all(
                conn,
                "SELECT COUNT(*) AS totalUnfiltered FROM media WHERE media.mediaTypeId = :mediaTypeId",
                &map_one("mediaTypeId", media_type_id.clone()),
            )
        }
        .map_err(|e| e.to_string())?;
        let totals_row = totals_rows.first();
        let unfiltered_row = unfiltered_rows.first();
        total_unfiltered = number_or(
            unfiltered_row.and_then(|r| r.get("totalUnfiltered")),
            0,
        );
        total_filtered = number_or(totals_row.and_then(|r| r.get("totalFiltered")), 0);
        total_filesize = number_or(totals_row.and_then(|r| r.get("totalFilesize")), 0);
        ltc::set_cached_list_totals(
            &totals_cache_key,
            &db_path,
            &media_type_id,
            &ltc::ListTotals {
                total_unfiltered: total_unfiltered.clone(),
                total_filtered: total_filtered.clone(),
                total_filesize: total_filesize.clone(),
            },
        );
    }

    // --- navigation -------------------------------------------------------
    let navigation = if include_navigation {
        let nav_select = if needs_distinct {
            mfs::get_navigation_select().replacen("SELECT", "SELECT DISTINCT", 1)
        } else {
            mfs::get_navigation_select().to_string()
        };
        let nav_sql = format!(
            "{}\n      {}\n      {}\n      ORDER BY {} {}",
            nav_select, parts.from_for_sort, parts.where_clause, sort_expr, parts.sort_dir
        );
        let nav_rows = query_all(conn, &nav_sql, &replacements).map_err(|e| e.to_string())?;
        Some(
            nav_rows
                .iter()
                .map(to_navigation_item)
                .collect::<Vec<_>>(),
        )
    } else {
        None
    };

    // --- hydrate items ----------------------------------------------------
    let rows = if page_ids.is_empty() {
        vec![]
    } else {
        fetch_base_media_rows(conn, &media_type_id, &page_ids).map_err(|e| e.to_string())?
    };
    let ordered = order_rows_by_ids(rows, &page_ids);
    let mut items: Vec<Value> = ordered.into_iter().map(create_item_shell).collect();
    attach_media_relations(conn, &mut items, &media_type_id, &page_ids).map_err(|e| e.to_string())?;

    // --- assemble ---------------------------------------------------------
    let items_len = items.len() as i64;
    let mut result = Map::new();
    result.insert("items".to_string(), Value::Array(items));
    result.insert("total".to_string(), total_unfiltered);
    result.insert("totalFiltered".to_string(), total_filtered.clone());
    result.insert("totalFilesize".to_string(), total_filesize);
    if let Some(nav) = navigation {
        result.insert("navigation".to_string(), Value::Array(nav));
    }
    if let Some(groups) = groups {
        result.insert("groups".to_string(), Value::Array(groups));
    }
    result.insert(
        "page".to_string(),
        Value::from(if should_pag { safe_pg } else { 1 }),
    );
    let limit_value = if should_pag {
        Value::from(page_limit.unwrap_or(0))
    } else {
        // totalFiltered ?? items.length
        match &total_filtered {
            Value::Null => Value::from(items_len),
            other => other.clone(),
        }
    };
    result.insert("limit".to_string(), limit_value);
    if !skip_totals && should_pag {
        if let (Value::Number(tf), Some(pl)) = (&total_filtered, page_limit) {
            if let Some(tf) = tf.as_f64() {
                let pages = ((tf / pl as f64).ceil() as i64).max(1);
                result.insert("pages".to_string(), Value::from(pages));
            }
        }
    }
    Ok(Value::Object(result))
}

/// `loadFilteredMediaIds` (SQL fast path). Deferrals as above.
pub fn load_filtered_media_ids(conn: &Connection, options: &Value) -> Result<Value, String> {
    let media_type_id = options.get("mediaTypeId").cloned().unwrap_or(Value::Null);
    let find_duplicates = options.get("find_duplicates").cloned().unwrap_or(Value::Null);
    let duplicates_by = options.get("duplicates_by").cloned().unwrap_or(Value::Null);
    let filters_join = options.get("filtersJoin").cloned().unwrap_or(Value::Null);
    let include_navigation = options.get("includeNavigation") == Some(&Value::Bool(true));
    let skip_totals = options.get("skipTotals") == Some(&Value::Bool(true));

    // withExpandedTagFilters FIRST, then fallbackReason on the EXPANDED filters.
    let raw_filters = opt_array(options, "filters");
    let filters = expand_related_tag_filters(conn, &raw_filters).map_err(|e| e.to_string())?;

    let fallback = mfs::get_media_filter_sql_fallback_reason(&json!({
        "mediaTypeId": media_type_id,
        "filters": filters,
        "filtersJoin": filters_join,
        "find_duplicates": find_duplicates,
        "duplicates_by": duplicates_by,
    }));
    if let Some(reason) = fallback {
        return load_filtered_ids_legacy(conn, options, &reason);
    }
    let fq = if uses_visual_near_duplicates(options) {
        resolve_visual_near_duplicate_filter_query(conn, &media_type_id, &[], &filters, &filters_join)?
    } else {
        mfs::resolve_media_filter_query(&json!({
            "mediaTypeId": media_type_id,
            "ids": [],
            "filters": filters,
            "filtersJoin": filters_join,
            "find_duplicates": find_duplicates,
            "duplicates_by": duplicates_by,
        }))
    };
    if fq.get("ok") != Some(&Value::Bool(true)) {
        let reason = fq.get("reason").map(js_value_to_string).unwrap_or_default();
        return load_filtered_ids_legacy(conn, options, &reason);
    }
    let where_sql = fq.get("whereSql").and_then(|v| v.as_str()).unwrap_or("");
    let join_sql = fq.get("joinSql").and_then(|v| v.as_str()).unwrap_or("");
    let needs_distinct = fq.get("needsDistinct") == Some(&Value::Bool(true));
    let replacements: Map<String, Value> = fq
        .get("replacements")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();

    let sort_by = opt_str(options, "sortBy", "id");
    let sort_meta_type = resolve_sort_meta_type(conn, sort_by).map_err(|e| e.to_string())?;
    let sort_expr = mfs::get_sort_expression(sort_by, sort_meta_type.as_deref());
    let direction = opt_str(options, "direction", "desc");

    let parts = resolve_media_list_sql_parts(
        where_sql,
        join_sql,
        needs_distinct,
        &filters,
        sort_by,
        direction,
        include_navigation,
    );

    let row_select = if include_navigation {
        if needs_distinct {
            mfs::get_navigation_select().replacen("SELECT", "SELECT DISTINCT", 1)
        } else {
            mfs::get_navigation_select().to_string()
        }
    } else {
        parts.id_select.clone()
    };
    let id_rows_sql = format!(
        "{}\n      {}\n      {}\n      ORDER BY {} {}",
        row_select, parts.from_for_sort, parts.where_clause, sort_expr, parts.sort_dir
    );
    let id_rows = query_all(conn, &id_rows_sql, &replacements).map_err(|e| e.to_string())?;

    let totals_row: Option<Value> = if skip_totals {
        Some(json!({ "totalFiltered": id_rows.len() }))
    } else {
        let count_rows = query_all(
            conn,
            &build_filtered_totals_sql(&parts.from_for_count, &parts.where_clause, needs_distinct),
            &replacements,
        )
        .map_err(|e| e.to_string())?;
        count_rows.into_iter().next()
    };

    Ok(shape_filtered_ids_result(
        &id_rows,
        totals_row.as_ref(),
        include_navigation,
    ))
}

/// `appendIdQueryLimitOffset(sql, replacements, {shouldPaginate, pageLimit, safePage})`.
fn append_limit_offset(
    sql: String,
    replacements: &mut Map<String, Value>,
    should_pag: bool,
    page_limit: Option<i64>,
    safe_pg: i64,
) -> String {
    match (should_pag, page_limit) {
        (true, Some(pl)) => {
            replacements.insert("limit".to_string(), Value::from(pl));
            replacements.insert("offset".to_string(), Value::from((safe_pg - 1) * pl));
            format!("{sql} LIMIT :limit OFFSET :offset")
        }
        _ => sql,
    }
}

/// `groupSlimNeedsMetadataJoin(groupBy, sortBy)` — the sort half is already
/// covered by `requiresMetadataJoinForSort` in `resolveMediaListSqlParts`.
fn group_slim_needs_metadata_join(group_by: &str) -> bool {
    !matches!(
        group_by,
        "firstLetter" | "dateMonth" | "dateYear" | "dateDay" | "rating" | "favorite" | "path" | "diskRoot" | "ext"
            | "filesize" | "views"
    )
}

/// `resolveVisualNearDuplicateFilterQuery(db, options)`.
fn resolve_visual_near_duplicate_filter_query(
    conn: &Connection,
    media_type_id: &Value,
    ids: &[Value],
    filters: &[Value],
    filters_join: &Value,
) -> Result<Value, String> {
    if media_type_id.is_null() || media_type_id.as_str() == Some("") {
        return Ok(json!({ "ok": false, "reason": "Missing mediaTypeId" }));
    }
    let mut candidate_ids: Option<Vec<i64>> = None;
    if !mfs::normalize_active_filters(filters).is_empty() {
        let scope = mfs::build_media_filter_query(filters, Some(media_type_id), &[], filters_join.as_str());
        if scope.get("ok") != Some(&Value::Bool(true)) {
            return Ok(scope);
        }
        let from_clause = mfs::get_media_from_clause(
            mfs::requires_metadata_join_for_filters(filters),
            scope.get("joinSql").and_then(Value::as_str).unwrap_or(""),
        );
        let id_select = build_media_id_select(scope.get("needsDistinct") == Some(&Value::Bool(true)));
        let sql = format!(
            "{id_select}\n      {from_clause}\n      WHERE {}",
            scope.get("whereSql").and_then(Value::as_str).unwrap_or("")
        );
        let repl = scope.get("replacements").and_then(Value::as_object).cloned().unwrap_or_default();
        let rows = query_all(conn, &sql, &repl).map_err(|e| e.to_string())?;
        candidate_ids = Some(
            rows.iter()
                .filter_map(|r| r.get("id").and_then(js_number_of))
                .filter(|f| f.is_finite())
                .map(|f| f as i64)
                .collect(),
        );
    }
    let type_num = js_number_of(media_type_id);
    let near = crate::services::media_duplicate_groups::find_visual_near_duplicate_ids(conn, type_num, candidate_ids.as_deref())
        .map_err(|e| e.to_string())?;
    // buildVisualNearDuplicateFilterSuccess
    let scoped: Vec<i64> = if ids.is_empty() {
        near
    } else {
        ids.iter()
            .filter_map(js_number_of)
            .filter(|f| f.is_finite() && near.contains(&(*f as i64)) && f.fract() == 0.0)
            .map(|f| f as i64)
            .collect()
    };
    let mut replacements = Map::new();
    replacements.insert("mediaTypeId".to_string(), media_type_id.clone());
    let mut clauses = vec!["media.mediaTypeId = :mediaTypeId"];
    if scoped.is_empty() {
        clauses.push("0 = 1");
    } else {
        replacements.insert("visualNearIds".to_string(), Value::Array(scoped.into_iter().map(Value::from).collect()));
        clauses.push("media.id IN (:visualNearIds)");
    }
    Ok(json!({
        "ok": true,
        "whereSql": clauses.join(" AND "),
        "joinSql": "",
        "needsDistinct": false,
        "replacements": replacements,
    }))
}

/// Grouped branch of `loadMediaItemsSql`: group summaries + the page's ids
/// (SQL plan when supported, slim-row aggregation otherwise).
#[allow(clippy::too_many_arguments)]
fn load_grouped_page_ids(
    conn: &Connection,
    options: &Value,
    group: &igb::GroupBySetting,
    media_type_id: &Value,
    parts: &SqlParts,
    sort_expr: &str,
    sort_by: &str,
    direction: &str,
    replacements: &Map<String, Value>,
    query_replacements: &mut Map<String, Value>,
    paging: (bool, Option<i64>, i64, Option<f64>),
) -> Result<(Vec<Value>, Vec<Value>), String> {
    let err = |e: rusqlite::Error| e.to_string();
    let (should_pag, page_limit, safe_pg, limit_opt) = paging;
    mgs::register_media_group_by_functions(conn).map_err(err)?;
    let group_by = group.group_by.as_str();
    let meta_type = resolve_group_meta_type(conn, options, group)?;
    let plan = if mgs::supports_sql_media_group_by(group_by, group.meta_id, meta_type.as_deref(), media_type_id) {
        mgs::build_media_group_by_sql_plan(group_by, sort_by, group.meta_id, meta_type.as_deref(), media_type_id)
    } else {
        None
    };

    if let Some(plan) = plan {
        let from_for_group = if plan.join_sql.is_empty() {
            parts.from_for_sort.clone()
        } else {
            format!("{}\n{}", parts.from_for_sort, plan.join_sql)
        };
        let mut group_replacements = replacements.clone();
        for (k, v) in &plan.replacements {
            group_replacements.insert(k.clone(), v.clone());
            query_replacements.insert(k.clone(), v.clone());
        }
        let summary_sql =
            mgs::build_media_group_summary_sql(&plan.group_key_expr, &from_for_group, &parts.where_clause, plan.label_expr.as_deref());
        let summary_rows = query_all(conn, &summary_sql, &group_replacements).map_err(err)?;
        let effective_meta_type = plan.meta_type.clone().or(meta_type.clone());
        let groups = mgs::build_media_group_summaries_from_rows(
            &summary_rows,
            group_by,
            sort_by,
            direction,
            plan.meta_id.or(group.meta_id),
            effective_meta_type.as_deref(),
        );
        let order_expr = mgs::build_media_group_order_sql_expr(
            &plan.group_key_expr,
            group_by,
            direction,
            plan.label_expr.as_deref(),
            effective_meta_type.as_deref(),
        );
        let base = format!(
            "{}\n    {}\n    {}\n    ORDER BY {}, {} {}",
            parts.id_select, from_for_group, parts.where_clause, order_expr, sort_expr, parts.sort_dir
        );
        let id_query = append_limit_offset(base, query_replacements, should_pag, page_limit, safe_pg);
        let id_rows = query_all(conn, &id_query, query_replacements).map_err(err)?;
        let page_ids = id_rows.iter().map(|r| r.get("id").cloned().unwrap_or(Value::Null)).collect();
        return Ok((page_ids, groups));
    }

    // Slim-row path (pinnedMeta tag grouping without a mediaTypeId).
    let all_rows = query_all(
        conn,
        &format!(
            "{}\n          {}\n          {}\n          ORDER BY {} {}",
            parts.id_select, parts.from_for_sort, parts.where_clause, sort_expr, parts.sort_dir
        ),
        replacements,
    )
    .map_err(err)?;
    let all_ids: Vec<Value> = all_rows.iter().map(|r| r.get("id").cloned().unwrap_or(Value::Null)).collect();
    let mut rows: Vec<Value> = Vec::new();
    for chunk in all_ids.chunks(500) {
        rows.extend(
            query_all(
                conn,
                "SELECT media.id AS id, media.path AS path FROM media WHERE media.id IN (:ids)",
                &map_one("ids", Value::Array(chunk.to_vec())),
            )
            .map_err(err)?,
        );
    }
    let items = order_rows_by_ids(rows, &all_ids);
    let aggregated = aggregate_media_groups(conn, items, group, meta_type, sort_by, direction)?;
    let page_ids = if should_pag {
        igb::slice_page(&aggregated.ordered_ids, safe_pg, limit_opt)
    } else {
        aggregated.ordered_ids
    };
    Ok((page_ids, aggregated.groups))
}

// ---------------------------------------------------------------------------
// Legacy JS filter-worker path (legacyListLoaderGate + loadMediaItemsLegacy)
// ---------------------------------------------------------------------------

/// `enterLegacyListLoader`: the CI kill-switch `MEDIA_CHIPS_DISABLE_LEGACY_LIST_LOADERS=1`
/// turns every fallback into an error.
pub(crate) fn enter_legacy_list_loader(kind: &str, reason: &str) -> Result<(), String> {
    if std::env::var("MEDIA_CHIPS_DISABLE_LEGACY_LIST_LOADERS").as_deref() == Ok("1") {
        return Err(format!("[{kind}ItemsLoader] Legacy list loader disabled (reason: {reason})"));
    }
    Ok(())
}

/// `{...options, limit: null, includeNavigation}`.
fn with_unlimited(options: &Value, include_navigation: bool) -> Value {
    let mut o = options.as_object().cloned().unwrap_or_default();
    o.insert("limit".to_string(), Value::Null);
    o.insert("includeNavigation".to_string(), Value::Bool(include_navigation));
    Value::Object(o)
}

/// Lookup key for `Number(item.id)`.
fn numeric_id_key(v: Option<&Value>) -> String {
    js_value_to_string(&js_number_from_f64(v.and_then(js_number_of).unwrap_or(f64::NAN)))
}

/// `loadMediaItemsLegacy` — hydrate every candidate row, then filter/sort in memory.
fn load_media_items_legacy(conn: &Connection, options: &Value, fallback_reason: Option<&str>) -> Result<Value, String> {
    if let Some(reason) = fallback_reason {
        enter_legacy_list_loader("media", reason)?;
    }
    let err = |e: rusqlite::Error| e.to_string();
    let media_type_id = options.get("mediaTypeId").cloned().unwrap_or(Value::Null);
    let ids = opt_array(options, "ids");
    let filters = opt_array(options, "filters");
    let sort_by = match opt(options, "sortBy") {
        Some(Value::Number(n)) => js_value_to_string(&Value::Number(n.clone())),
        _ => opt_str(options, "sortBy", "id").to_string(),
    };
    let direction = opt_str(options, "direction", "desc");
    let find_duplicates = opt(options, "find_duplicates").is_some_and(truthy);
    let duplicates_by = match opt(options, "duplicates_by") {
        Some(v) => js_value_to_string(v),
        None => "filesize".to_string(),
    };
    let include_navigation = options.get("includeNavigation") == Some(&Value::Bool(true));

    let rows = fetch_base_media_rows(conn, &media_type_id, &ids).map_err(err)?;
    let mut items: Vec<Value> = rows.into_iter().map(create_item_shell).collect();
    attach_media_relations(conn, &mut items, &media_type_id, &ids).map_err(err)?;

    let sort_meta_type = resolve_sort_meta_type(conn, &sort_by).map_err(err)?;
    let total_unfiltered = items.len();
    let filters_join = options.get("filtersJoin").and_then(Value::as_str);
    let filtered = crate::services::filter_items::filter_items(
        &filters,
        items,
        &sort_by,
        direction,
        find_duplicates,
        &duplicates_by,
        sort_meta_type.as_deref(),
        filters_join,
    )?;
    let total_filtered = filtered.len();
    let total_filesize = crate::services::filter_items::total_filesize(&filtered);

    let limit_opt = opt_limit(options);
    let page_limit = resolve_page_limit(limit_opt);
    let should_pag = should_paginate(&ids, limit_opt);
    let safe_pg = safe_page(options);
    let group = igb::resolve_list_group_by(options.get("groupBy").unwrap_or(&Value::Null), "media");

    let mut groups: Option<Vec<Value>> = None;
    let page_items: Vec<Value> = if group.group_by != "none" {
        let meta_type = resolve_group_meta_type(conn, options, &group)?;
        let aggregated = aggregate_media_groups(conn, filtered.clone(), &group, meta_type, &sort_by, direction)?;
        groups = Some(aggregated.groups);
        let page_ids =
            if should_pag { igb::slice_page(&aggregated.ordered_ids, safe_pg, limit_opt) } else { aggregated.ordered_ids };
        let by_id: HashMap<String, &Value> = filtered.iter().map(|i| (numeric_id_key(i.get("id")), i)).collect();
        page_ids.iter().filter_map(|id| by_id.get(&numeric_id_key(Some(id))).map(|v| (*v).clone())).collect()
    } else if should_pag {
        igb::slice_page(&filtered, safe_pg, limit_opt)
    } else {
        filtered.clone()
    };

    let mut result = Map::new();
    result.insert("items".to_string(), Value::Array(page_items));
    result.insert("total".to_string(), Value::from(total_unfiltered));
    result.insert("totalFiltered".to_string(), Value::from(total_filtered));
    result.insert("totalFilesize".to_string(), total_filesize);
    if include_navigation {
        result.insert("navigation".to_string(), Value::Array(filtered.iter().map(to_navigation_item).collect()));
    }
    result.insert("page".to_string(), Value::from(if should_pag { safe_pg } else { 1 }));
    result.insert(
        "limit".to_string(),
        match (should_pag, page_limit) {
            (true, Some(pl)) => Value::from(pl),
            (true, None) => Value::Null,
            (false, _) => Value::from(total_filtered),
        },
    );
    let pages = match (should_pag, page_limit) {
        (true, Some(pl)) if pl > 0 => ((total_filtered as i64 + pl - 1) / pl).max(1),
        _ => 1,
    };
    result.insert("pages".to_string(), Value::from(pages));
    if let Some(groups) = groups {
        result.insert("groups".to_string(), Value::Array(groups));
    }
    Ok(Value::Object(result))
}

/// `loadFilteredIdsLegacy` -> `buildFilteredIdsFromListResult` (+ navigation).
fn load_filtered_ids_legacy(conn: &Connection, options: &Value, reason: &str) -> Result<Value, String> {
    let include_navigation = options.get("includeNavigation") == Some(&Value::Bool(true));
    let result = load_media_items_legacy(conn, &with_unlimited(options, include_navigation), Some(reason))?;
    let items = result.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Map::new();
    out.insert(
        "ids".to_string(),
        Value::Array(items.iter().map(|i| i.get("id").cloned().unwrap_or(Value::Null)).collect()),
    );
    out.insert("totalFiltered".to_string(), result.get("totalFiltered").cloned().unwrap_or(Value::from(0)));
    out.insert("totalFilesize".to_string(), result.get("totalFilesize").cloned().unwrap_or(Value::from(0)));
    if include_navigation {
        let nav = match result.get("navigation") {
            Some(Value::Array(a)) => a.clone(),
            _ => items.iter().map(to_navigation_item).collect(),
        };
        out.insert("navigation".to_string(), Value::Array(nav));
    }
    Ok(Value::Object(out))
}

/// Summary legacy -> `buildMediaSummaryFromListResult(result, previewLimit)`.
fn load_media_summary_legacy(conn: &Connection, options: &Value, reason: &str, preview_limit: i64) -> Result<Value, String> {
    let result = load_media_items_legacy(conn, &with_unlimited(options, false), Some(reason))?;
    let items = result.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    let take = usize::try_from(preview_limit.max(0)).unwrap_or(0);
    let mut out = Map::new();
    out.insert("count".to_string(), result.get("totalFiltered").cloned().unwrap_or(Value::from(0)));
    out.insert(
        "previewIds".to_string(),
        Value::Array(items.iter().take(take).map(|i| i.get("id").cloned().unwrap_or(Value::Null)).collect()),
    );
    Ok(Value::Object(out))
}

/// Group-meta type: `groupByMetaType`, else (pinnedMeta) the meta row's type or 'array'.
fn resolve_group_meta_type(
    conn: &Connection,
    options: &Value,
    group: &igb::GroupBySetting,
) -> Result<Option<String>, String> {
    let mut meta_type: Option<String> =
        opt(options, "groupByMetaType").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    if group.group_by == "pinnedMeta" && meta_type.is_none() {
        if let Some(id) = group.meta_id {
            let rows = query_all(conn, "SELECT type FROM meta WHERE id = :id", &map_one("id", js_number_from_f64(id)))
                .map_err(|e| e.to_string())?;
            let t = rows.first().and_then(|r| r.get("type")).and_then(Value::as_str).filter(|s| !s.is_empty());
            meta_type = Some(t.unwrap_or("array").to_string());
        }
    }
    Ok(meta_type)
}

/// `buildMediaGroupsFromSlimRows`: pinnedMeta re-attaches the grouped meta's
/// tags/values (`attachPinnedMetaForGrouping`), then `aggregateGroupedItems`.
fn aggregate_media_groups(
    conn: &Connection,
    mut items: Vec<Value>,
    group: &igb::GroupBySetting,
    mut meta_type: Option<String>,
    sort_by: &str,
    direction: &str,
) -> Result<igb::Aggregated, String> {
    let err = |e: rusqlite::Error| e.to_string();
    let group_by = group.group_by.as_str();
    let mut tag_names: Option<HashMap<i64, String>> = None;
    let meta_id = group.meta_id.filter(|v| v.is_finite());
    let pinned = if group_by == "pinnedMeta" { meta_id } else { None };
    if let (Some(mid), false) = (pinned, items.is_empty()) {
        let type_ = meta_type.clone().unwrap_or_default();
        let is_tag = type_.is_empty() || type_ == "array" || type_ == "select";
        let mut tags_by: HashMap<i64, Vec<(i64, i64)>> = HashMap::new();
        let mut values_by: HashMap<i64, Vec<Value>> = HashMap::new();
        let media_ids: Vec<Value> = items.iter().filter_map(|i| i.get("id").cloned()).collect();
        let push_tag = |map: &mut HashMap<i64, Vec<(i64, i64)>>, media: i64, tag: i64, meta: i64| {
            let list = map.entry(media).or_default();
            if !list.iter().any(|(t, m)| *t == tag && *m == meta) {
                list.push((tag, meta));
            }
        };
        for chunk in media_ids.chunks(500) {
            let mut params = map_one("mediaIds", Value::Array(chunk.to_vec()));
            params.insert("metaId".to_string(), js_number_from_f64(mid));
            if is_tag {
                let found = query_all(
                    conn,
                    "SELECT mediaId, tagId, metaId FROM tagsInMedia\n         WHERE mediaId IN (:mediaIds) AND metaId = :metaId",
                    &params,
                )
                .map_err(err)?;
                for r in found {
                    if let (Some(m), Some(t), Some(me)) = (
                        r.get("mediaId").and_then(number_finite_i64),
                        r.get("tagId").and_then(number_finite_i64),
                        r.get("metaId").and_then(number_finite_i64),
                    ) {
                        push_tag(&mut tags_by, m, t, me);
                    }
                }
            } else {
                let found = query_all(
                    conn,
                    "SELECT mediaId, value, metaId FROM valuesInMedia\n         WHERE mediaId IN (:mediaIds) AND metaId = :metaId",
                    &params,
                )
                .map_err(err)?;
                for r in found {
                    if let Some(m) = r.get("mediaId").and_then(number_finite_i64) {
                        values_by.entry(m).or_default().push(json!({
                            "metaId": r.get("metaId").cloned().unwrap_or(Value::Null),
                            "value": r.get("value").cloned().unwrap_or(Value::Null),
                        }));
                    }
                }
            }
        }
        if is_tag {
            for (m, t, me) in load_inherited_folder_tags_for_media_rows(conn, &items).map_err(err)? {
                if me == mid as i64 {
                    push_tag(&mut tags_by, m, t, me);
                }
            }
            let tag_ids: Vec<i64> = {
                let mut v: Vec<i64> = tags_by.values().flatten().map(|(t, _)| *t).collect();
                v.sort_unstable();
                v.dedup();
                v
            };
            let mut names = HashMap::new();
            for chunk in tag_ids.chunks(500) {
                let found = query_all(
                    conn,
                    "SELECT id, name FROM tags WHERE id IN (:ids)",
                    &map_one("ids", Value::Array(chunk.iter().map(|i| Value::from(*i)).collect())),
                )
                .map_err(err)?;
                for r in found {
                    if let Some(id) = r.get("id").and_then(number_finite_i64) {
                        names.insert(id, r.get("name").and_then(Value::as_str).unwrap_or("").to_string());
                    }
                }
            }
            tag_names = Some(names);
        }
        for item in &mut items {
            let id = item.get("id").and_then(number_finite_i64).unwrap_or(-1);
            let tags: Vec<Value> = tags_by
                .get(&id)
                .map(|l| l.iter().map(|(t, m)| json!({ "tagId": t, "metaId": m })).collect())
                .unwrap_or_default();
            let values = values_by.remove(&id).unwrap_or_default();
            if let Some(o) = item.as_object_mut() {
                o.insert("tags".to_string(), Value::Array(tags));
                o.insert("values".to_string(), Value::Array(values));
            }
        }
        if meta_type.is_none() {
            meta_type = Some(if is_tag { "array" } else { "string" }.to_string());
        }
    }
    let opts = igb::GroupOptions {
        meta_id,
        meta_type,
        tag_names: tag_names.or_else(|| Some(HashMap::new())),
        direction: direction.to_string(),
    };
    let aggregated = igb::aggregate_grouped_items(&items, group_by, sort_by, &opts);
    Ok(aggregated)
}

/// `buildFilteredCountSql` (count only, no filesize; `media.id` id column).
fn build_filtered_count_sql(from_clause: &str, where_clause: &str, needs_distinct: bool) -> String {
    if !needs_distinct {
        format!("SELECT COUNT(*) AS totalFiltered\n      {from_clause}\n      {where_clause}")
    } else {
        format!(
            "SELECT COUNT(*) AS totalFiltered\n    FROM (\n      SELECT DISTINCT media.id\n      {from_clause}\n      {where_clause}\n    )"
        )
    }
}

/// `loadMediaPlaylistItems(db, ids)` — minimal media projection ordered by the
/// supplied ids, each wrapped by `createItemShell`. Empty ids -> empty.
pub fn load_media_playlist_items(conn: &Connection, ids: &[Value]) -> Result<Vec<Value>, String> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let sql = "SELECT\n      id, path, name, basename, ext, mediaTypeId,\n      filesize, rating, favorite, views, viewedAt\n     FROM media\n     WHERE id IN (:ids)";
    let rows = query_all(conn, sql, &map_one("ids", Value::Array(ids.to_vec())))
        .map_err(|e| e.to_string())?;
    let ordered = order_rows_by_ids(rows, ids);
    Ok(ordered.into_iter().map(create_item_shell).collect())
}

/// `loadFolderMediaCards(db, ids)` from `mediaFolderBrowse.js`: full media cards
/// for the given ids (base rows + relations), ordered by the supplied ids. The
/// JS passes `mediaTypeId = null`, so the id branch of `fetchBaseMediaRows` /
/// `attachMediaRelations` is used. Empty ids -> empty.
pub fn load_folder_media_cards(conn: &Connection, ids: &[Value]) -> Result<Vec<Value>, String> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = fetch_base_media_rows(conn, &Value::Null, ids).map_err(|e| e.to_string())?;
    let ordered = order_rows_by_ids(rows, ids);
    let mut items: Vec<Value> = ordered.into_iter().map(create_item_shell).collect();
    attach_media_relations(conn, &mut items, &Value::Null, ids).map_err(|e| e.to_string())?;
    Ok(items)
}

/// `getFilteredMediaSummary` (SQL fast path) — returns `{ count, previewIds }`.
/// Note: unlike the id loader it does NOT forward `filtersJoin`, so the summary
/// always joins with 'and'. Falls back to an error if the filter isn't
/// SQL-supported (the legacy JS path is deferred).
pub fn get_filtered_media_summary(conn: &Connection, options: &Value) -> Result<Value, String> {
    let media_type_id = options.get("mediaTypeId").cloned().unwrap_or(Value::Null);
    let find_duplicates = options
        .get("find_duplicates")
        .cloned()
        .unwrap_or(Value::Bool(false));
    let duplicates_by = options
        .get("duplicates_by")
        .cloned()
        .unwrap_or_else(|| Value::String("filesize".into()));
    let preview_limit: i64 = match options.get("previewLimit") {
        None | Some(Value::Null) => 4,
        Some(v) => js_number_of(v).map(|f| f as i64).unwrap_or(4),
    };

    let raw_filters = opt_array(options, "filters");
    let filters = expand_related_tag_filters(conn, &raw_filters).map_err(|e| e.to_string())?;

    let fallback = mfs::get_media_filter_sql_fallback_reason(&json!({
        "mediaTypeId": media_type_id,
        "filters": filters,
        "find_duplicates": find_duplicates,
        "duplicates_by": duplicates_by,
    }));
    if let Some(reason) = fallback {
        return load_media_summary_legacy(conn, options, &reason, preview_limit);
    }

    let fq = mfs::resolve_media_filter_query(&json!({
        "mediaTypeId": media_type_id,
        "ids": [],
        "filters": filters,
        "find_duplicates": find_duplicates,
        "duplicates_by": duplicates_by,
    }));
    if fq.get("ok") != Some(&Value::Bool(true)) {
        let reason = fq.get("reason").map(js_value_to_string).unwrap_or_default();
        return load_media_summary_legacy(conn, options, &reason, preview_limit);
    }
    let where_sql = fq.get("whereSql").and_then(|v| v.as_str()).unwrap_or("");
    let join_sql = fq.get("joinSql").and_then(|v| v.as_str()).unwrap_or("");
    let needs_distinct = fq.get("needsDistinct") == Some(&Value::Bool(true));
    let mut replacements: Map<String, Value> = fq
        .get("replacements")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();

    let sort_by = opt_str(options, "sortBy", "id");
    let sort_meta_type = resolve_sort_meta_type(conn, sort_by).map_err(|e| e.to_string())?;
    let sort_expr = mfs::get_sort_expression(sort_by, sort_meta_type.as_deref());
    let direction = opt_str(options, "direction", "desc");

    let parts = resolve_media_list_sql_parts(
        where_sql,
        join_sql,
        needs_distinct,
        &filters,
        sort_by,
        direction,
        false,
    );

    let count_sql = build_filtered_count_sql(&parts.from_for_count, &parts.where_clause, needs_distinct);
    let count_rows = query_all(conn, &count_sql, &replacements).map_err(|e| e.to_string())?;
    let count = number_or(
        count_rows.first().and_then(|r| r.get("totalFiltered")),
        0,
    );

    replacements.insert("previewLimit".to_string(), Value::from(preview_limit));
    let preview_sql = format!(
        "{}\n      {}\n      {}\n      ORDER BY {} {}\n      LIMIT :previewLimit",
        parts.id_select, parts.from_for_sort, parts.where_clause, sort_expr, parts.sort_dir
    );
    let preview_rows = query_all(conn, &preview_sql, &replacements).map_err(|e| e.to_string())?;
    let preview_ids: Vec<Value> = preview_rows
        .iter()
        .map(|r| r.get("id").cloned().unwrap_or(Value::Null))
        .collect();

    let mut out = Map::new();
    out.insert("count".to_string(), count);
    out.insert("previewIds".to_string(), Value::Array(preview_ids));
    Ok(Value::Object(out))
}

fn shape_filtered_ids_result(
    id_rows: &[Value],
    totals: Option<&Value>,
    include_navigation: bool,
) -> Value {
    let ids: Vec<Value> = id_rows
        .iter()
        .map(|r| r.get("id").cloned().unwrap_or(Value::Null))
        .collect();
    let ids_len = ids.len() as i64;
    let mut m = Map::new();
    m.insert("ids".to_string(), Value::Array(ids));
    m.insert(
        "totalFiltered".to_string(),
        number_or(totals.and_then(|t| t.get("totalFiltered")), ids_len),
    );
    m.insert(
        "totalFilesize".to_string(),
        number_or(totals.and_then(|t| t.get("totalFilesize")), 0),
    );
    if include_navigation {
        let nav: Vec<Value> = id_rows.iter().map(to_navigation_item).collect();
        m.insert("navigation".to_string(), Value::Array(nav));
    }
    Value::Object(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db(name: &str) -> (Connection, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("mc-media-loader-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("db.sqlite");
        let migrations = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../api/db/migrations-drizzle");
        crate::migrations::apply(&path, &migrations).unwrap();
        let conn = Connection::open(&path).unwrap();
        crate::schema_repair::repair_all(&conn);
        let ts = "'2024-01-01 00:00:00.000 +00:00'";
        conn.execute_batch(&format!(
            "INSERT OR IGNORE INTO mediaTypes (id, name, type, createdAt, updatedAt) VALUES (1, 'Videos', 'video', {ts}, {ts});
             INSERT INTO media (id, path, name, ext, rating, visualHash, mediaTypeId, createdAt, updatedAt) VALUES
               (1, 'C:/a/alpha.mp4', 'alpha', '.mp4', 3, '0000000000000000', 1, {ts}, {ts}),
               (2, 'C:/a/beta.mkv', 'beta', '.mkv', 5, '0000000000000001', 1, {ts}, {ts}),
               (3, 'C:/b/gamma.mp4', 'gamma', '.mp4', 3, 'ffffffffffffffff', 1, {ts}, {ts}),
               (4, 'C:/b/delta.mp4', 'delta', '.mp4', 0, NULL, 1, {ts}, {ts});"
        ))
        .unwrap();
        (conn, dir)
    }

    fn ids(v: &Value) -> Vec<i64> {
        v["items"].as_array().unwrap().iter().map(|i| i["id"].as_i64().unwrap()).collect()
    }

    #[test]
    fn grouped_and_visual_lists() {
        let (conn, dir) = db("grouped");
        let r = load_media_items(&conn, &json!({"mediaTypeId": 1, "groupBy": "rating", "sortBy": "name", "direction": "asc"})).unwrap();
        assert_eq!(
            r["groups"],
            json!([{"key":"0","label":"No rating","count":1},{"key":"3","label":"\u{2605} 3","count":2},{"key":"5","label":"\u{2605} 5","count":1}])
        );
        assert_eq!(ids(&r), vec![4, 1, 3, 2]);
        let r = load_media_items(&conn, &json!({"mediaTypeId": 1, "groupBy": "ext", "sortBy": "name", "direction": "asc", "limit": 2})).unwrap();
        assert_eq!(r["groups"], json!([{"key":"mkv","label":".mkv","count":1},{"key":"mp4","label":".mp4","count":3}]));
        assert_eq!(ids(&r), vec![2, 1]);
        assert_eq!(r["totalFiltered"], json!(4));
        let r = load_media_items(&conn, &json!({"mediaTypeId": 1, "find_duplicates": true, "duplicates_by": "visual", "sortBy": "id", "direction": "asc"})).unwrap();
        assert_eq!(ids(&r), vec![1, 2]);
        let r = load_filtered_media_ids(&conn, &json!({"mediaTypeId": 1, "find_duplicates": true, "duplicates_by": "visual"})).unwrap();
        assert_eq!(r["totalFiltered"], json!(2));
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn list_totals_are_cached_until_a_write_invalidates_them() {
        let _g = crate::services::media_list_totals_cache::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (conn, dir) = db("totals-cache");
        let ts = "'2024-01-01 00:00:00.000 +00:00'";
        let opts = json!({"mediaTypeId": 1, "sortBy": "id", "direction": "asc", "limit": 2});
        let r = load_media_items(&conn, &opts).unwrap();
        assert_eq!((r["total"].clone(), r["totalFiltered"].clone()), (json!(4), json!(4)));
        conn.execute_batch(&format!(
            "INSERT INTO media (id, path, name, ext, mediaTypeId, createdAt, updatedAt) VALUES (5, 'C:/b/eps.mp4', 'eps', '.mp4', 1, {ts}, {ts});"
        ))
        .unwrap();
        // Id-scoped and skipTotals requests neither read nor write the cache.
        let r = load_media_items(&conn, &json!({"mediaTypeId": 1, "ids": [5]})).unwrap();
        assert_eq!(ids(&r), vec![5]);
        let r = load_media_items(&conn, &json!({"mediaTypeId": 1, "skipTotals": true})).unwrap();
        assert_eq!(r["total"], Value::Null);
        // A list with the same filters reuses the cached totals, like Node.
        let r = load_media_items(&conn, &opts).unwrap();
        assert_eq!((r["total"].clone(), r["totalFiltered"].clone()), (json!(4), json!(4)));
        let filtered = json!({"mediaTypeId": 1, "filters": [{"active": true, "param": "rating", "type": "number", "cond": ">=", "val": 4}]});
        assert_eq!(load_media_items(&conn, &filtered).unwrap()["total"], json!(5));
        crate::services::media_cache_invalidation::invalidate_media_derived_caches();
        let r = load_media_items(&conn, &opts).unwrap();
        assert_eq!((r["total"].clone(), r["totalFiltered"].clone()), (json!(5), json!(5)));
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn legacy_fallback_filters_in_memory() {
        let (conn, dir) = db("legacy");
        // No mediaTypeId -> "Missing mediaTypeId" -> legacy JS path over the ids.
        let r = load_media_items(&conn, &json!({"ids": [1, 2, 3], "sortBy": "name", "direction": "desc"})).unwrap();
        assert_eq!(ids(&r), vec![3, 2, 1]);
        assert_eq!(r["total"], json!(3));
        assert_eq!(r["limit"], json!(3));
        let filters = json!([{"active": true, "param": "rating", "type": "number", "cond": ">=", "val": 4}]);
        let r = load_media_items(&conn, &json!({"ids": [1, 2, 3], "filters": filters})).unwrap();
        assert_eq!(ids(&r), vec![2]);
        assert_eq!(r["totalFiltered"], json!(1));
        let r = load_filtered_media_ids(&conn, &json!({"filters": filters})).unwrap();
        assert_eq!(r, json!({"ids": [], "totalFiltered": 0, "totalFilesize": 0}));
        let r = get_filtered_media_summary(&conn, &json!({})).unwrap();
        assert_eq!(r, json!({"count": 0, "previewIds": []}));
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }
}
