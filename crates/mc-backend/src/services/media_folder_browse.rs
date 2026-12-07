//! Port of `api/services/mediaFolderBrowse.js` — the Finder-style browse of
//! indexed media paths (DB only, not the filesystem). Groups the `media.path`
//! column by disk root / path prefix with SQL, reusing the list-loader's media
//! card hydration for the direct-file view.
//!
//! Depends on:
//!   * `shared/itemsGroupBy.js`       — getItemDiskRoot / getItemParentPath
//!     (registered as the `mc_group_disk_root` scalar fn, mirroring
//!     `api/db/mediaGroupByFunctions.js`)
//!   * `shared/libraryFolderBrowse.js` — normalizeLibraryFolderPath /
//!     libraryFolderDisplayName / libraryFolderParentPath /
//!     buildLibraryFolderBreadcrumbs
//!   * `shared/libraryFolderBrowseUi.js` — mergeCoverMediaIds / canonicalize
//!   * `mediaItemsLoader` — loadFolderMediaCards (reused from media_items_loader)
//!
//! Output is produced to match the compiled Node byte-for-byte (serde_json is
//! built with `preserve_order`).

use std::cmp::Ordering;
use std::collections::HashSet;
use std::sync::OnceLock;

use regex::Regex;
use rusqlite::functions::FunctionFlags;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::services::media_items_loader::{
    js_number_from_f64, js_number_of, js_value_to_string, load_folder_media_cards,
    number_finite_i64, query_all,
};

// ---------------------------------------------------------------------------
// shared/itemsGroupBy.js — getItemParentPath / getItemDiskRoot
// ---------------------------------------------------------------------------

/// `getItemParentPath(path)`: parent dir of a path by the last `/` or `\`.
fn get_item_parent_path(path: &str) -> String {
    let normalized = path.trim();
    if normalized.is_empty() {
        return "#".to_string();
    }
    match normalized.rfind(['/', '\\']) {
        Some(index) if index > 0 => {
            let slice = &normalized[..index];
            if slice.is_empty() {
                "#".to_string()
            } else {
                slice.to_string()
            }
        }
        _ => "#".to_string(),
    }
}

fn file_scheme_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^file:").unwrap())
}

fn drive_root_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^([a-zA-Z]:)([\\/]|$)").unwrap())
}

fn unc_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\\\\([^\\/]+)[\\/]([^\\/]+)").unwrap())
}

fn leading_drive_slash_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^/[a-zA-Z]:").unwrap())
}

/// Minimal `decodeURIComponent` for the file: fallback branch (percent-decodes
/// `%XX` byte sequences; leaves other characters as-is).
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `getItemDiskRoot(path)`: the disk-root grouping key. The file: URL branch is
/// a best-effort port of the JS catch-path (no WHATWG URL parser); the plain
/// drive / UNC / POSIX branches are exact.
fn get_item_disk_root(path: &str) -> String {
    let mut normalized = path.trim().to_string();
    if normalized.is_empty() {
        return "#".to_string();
    }
    if file_scheme_re().is_match(&normalized) {
        // best-effort: strip the scheme, percent-decode, drop a leading `/D:`.
        let stripped = Regex::new(r"(?i)^file://")
            .unwrap()
            .replace(&normalized, "")
            .into_owned();
        normalized = percent_decode(&stripped);
        if leading_drive_slash_re().is_match(&normalized) {
            normalized = normalized[1..].to_string();
        }
        normalized = normalized.trim().to_string();
        if normalized.is_empty() {
            return "#".to_string();
        }
    }
    if let Some(c) = drive_root_re().captures(&normalized) {
        return format!("{}\\", c.get(1).unwrap().as_str().to_uppercase());
    }
    if let Some(c) = unc_re().captures(&normalized) {
        return format!(
            "\\\\{}\\{}",
            c.get(1).unwrap().as_str(),
            c.get(2).unwrap().as_str()
        );
    }
    if normalized.starts_with('/') {
        let parts: Vec<&str> = normalized.split('/').filter(|s| !s.is_empty()).collect();
        if parts.is_empty() {
            return "/".to_string();
        }
        if parts[0] == "Volumes" && parts.len() > 1 && !parts[1].is_empty() {
            return format!("/Volumes/{}", parts[1]);
        }
        return format!("/{}", parts[0]);
    }
    "#".to_string()
}

// ---------------------------------------------------------------------------
// shared/libraryFolderBrowse.js
// ---------------------------------------------------------------------------

fn drive_root_norm_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^([a-zA-Z]:)/?$").unwrap())
}

fn drive_display_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^([a-zA-Z]:)/$").unwrap())
}

fn unc_display_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^//([^/]+)/([^/]+)$").unwrap())
}

fn trim_trailing_slashes(s: &str) -> &str {
    s.trim_end_matches('/')
}

/// `normalizeLibraryFolderPath(value)` — forward slashes, no trailing slash,
/// Windows drive root kept as `C:/`, UNC keeps the leading `//`.
fn normalize_library_folder_path(value: &str) -> String {
    let normalized = value.trim().replace('\\', "/");
    if normalized.is_empty() {
        return String::new();
    }
    if let Some(c) = drive_root_norm_re().captures(&normalized) {
        return format!("{}/", c.get(1).unwrap().as_str().to_uppercase());
    }
    if let Some(rest) = normalized.strip_prefix("//") {
        return format!("//{}", trim_trailing_slashes(rest));
    }
    if normalized != "/" {
        return trim_trailing_slashes(&normalized).to_string();
    }
    normalized
}

/// `libraryFolderDisplayName(folderPath)`.
fn library_folder_display_name(folder_path: &str) -> String {
    let normalized = normalize_library_folder_path(folder_path);
    if normalized.is_empty() {
        return String::new();
    }
    if let Some(c) = drive_display_re().captures(&normalized) {
        return c.get(1).unwrap().as_str().to_uppercase();
    }
    if normalized == "/" {
        return "/".to_string();
    }
    if let Some(c) = unc_display_re().captures(&normalized) {
        return format!(
            "\\\\{}\\{}",
            c.get(1).unwrap().as_str(),
            c.get(2).unwrap().as_str()
        );
    }
    match normalized.rfind('/') {
        None => normalized,
        Some(0) => {
            let rest = &normalized[1..];
            if rest.is_empty() {
                "/".to_string()
            } else {
                rest.to_string()
            }
        }
        Some(index) => normalized[index + 1..].to_string(),
    }
}

/// `libraryFolderParentPath(folderPath)` — None mirrors JS `null`.
fn library_folder_parent_path(folder_path: &str) -> Option<String> {
    let normalized = normalize_library_folder_path(folder_path);
    if normalized.is_empty() || normalized == "/" {
        return None;
    }
    let disk_root = normalize_library_folder_path(&get_item_disk_root(&normalized));
    if !disk_root.is_empty() && disk_root != "#" && normalized == disk_root {
        return None;
    }
    let parent = get_item_parent_path(&normalized);
    if parent.is_empty() || parent == "#" {
        return None;
    }
    Some(normalize_library_folder_path(&parent))
}

/// `buildLibraryFolderBreadcrumbs(folderPath)` — [{ path, name }] root→folder.
fn build_library_folder_breadcrumbs(folder_path: &str) -> Vec<Value> {
    let normalized = normalize_library_folder_path(folder_path);
    if normalized.is_empty() {
        return Vec::new();
    }
    let mut crumbs: Vec<Value> = Vec::new();
    let mut current = Some(normalized);
    let mut guard: HashSet<String> = HashSet::new();
    while let Some(cur) = current {
        if cur.is_empty() || guard.contains(&cur) {
            break;
        }
        guard.insert(cur.clone());
        crumbs.push(json!({
            "path": cur,
            "name": library_folder_display_name(&cur),
        }));
        current = library_folder_parent_path(&cur);
    }
    crumbs.reverse();
    crumbs
}

// ---------------------------------------------------------------------------
// shared/libraryFolderBrowseUi.js — mergeCoverMediaIds
// ---------------------------------------------------------------------------

fn canonicalize_folder_tag_path(folder_path: &str) -> String {
    normalize_library_folder_path(folder_path)
}

/// A folder descriptor built during the browse (`{ path, name, mediaCount }`).
struct FolderEntry {
    path: String,
    name: String,
    media_count: Value,
}

/// A raw cover row: (folderKey, id).
struct CoverEntry {
    folder_key: String,
    id: Value,
}

/// `mergeCoverMediaIds(folders, covers)` — attach up to 4 cover ids per folder,
/// keyed by canonicalized path, preserving cover insertion order.
fn merge_cover_media_ids(folders: &[FolderEntry], covers: &[CoverEntry]) -> Vec<Value> {
    // IndexMap-like behaviour via serde Map preserve_order is not needed here;
    // we only read back by key, so a plain HashMap of ordered Vecs is fine.
    let mut by_key: std::collections::HashMap<String, Vec<Value>> = std::collections::HashMap::new();
    for row in covers {
        let key = canonicalize_folder_tag_path(&row.folder_key);
        let id_num = js_number_of(&row.id);
        let finite = id_num.map(|f| f.is_finite()).unwrap_or(false);
        if key.is_empty() || !finite {
            continue;
        }
        let list = by_key.entry(key).or_default();
        if list.len() >= 4 {
            continue;
        }
        list.push(js_number_from_f64(id_num.unwrap()));
    }
    folders
        .iter()
        .map(|folder| {
            let ids = by_key
                .get(&canonicalize_folder_tag_path(&folder.path))
                .cloned()
                .unwrap_or_default();
            json!({
                "path": folder.path,
                "name": folder.name,
                "mediaCount": folder.media_count,
                "coverMediaIds": ids,
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// mediaFolderBrowse.js
// ---------------------------------------------------------------------------

const ACTIVE_MEDIA_SQL: &str = "(media.deletedAt IS NULL OR media.deletedAt = '')";
const NON_ZIP_SQL: &str = "INSTR(REPLACE(media.path, '\\', '/'), '.zip!/') = 0";
const PATH_SQL: &str = "REPLACE(media.path, '\\', '/')";

/// A canonical array-index key per the V8/ES spec: the decimal form of a u32 in
/// `[0, 2^32 - 2]` with no leading zeros. Such keys sort ahead of (and
/// independently of) ordinary string keys when a JS object is serialized.
fn as_array_index(s: &str) -> Option<u32> {
    if s.is_empty() {
        return None;
    }
    if s.len() > 1 && s.starts_with('0') {
        return None;
    }
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    match s.parse::<u64>() {
        Ok(n) if n < u32::MAX as u64 => Some(n as u32),
        _ => None,
    }
}

/// `coverTypeMap(rows)` — `{ String(id): mediaTypeId }` for valid id>0 & type>0.
/// Reproduces V8 own-property ordering for the serialized object: integer
/// array-index keys first in ascending numeric order, then any remaining string
/// keys in first-seen insertion order. Duplicate ids keep the last value (JS
/// reassignment) while holding their original key position.
fn cover_type_map(rows: &[Value]) -> Value {
    let mut order: Vec<String> = Vec::new();
    let mut values: std::collections::HashMap<String, Value> = std::collections::HashMap::new();
    for row in rows {
        let id = row.get("id").and_then(js_number_of);
        let mtid = row.get("mediaTypeId").and_then(js_number_of);
        match (id, mtid) {
            (Some(i), Some(m)) if i.is_finite() && i > 0.0 && m.is_finite() && m > 0.0 => {
                let key = js_value_to_string(&js_number_from_f64(i));
                if !values.contains_key(&key) {
                    order.push(key.clone());
                }
                values.insert(key, js_number_from_f64(m));
            }
            _ => {}
        }
    }

    let mut index_keys: Vec<(u32, String)> = Vec::new();
    let mut string_keys: Vec<String> = Vec::new();
    for key in order {
        match as_array_index(&key) {
            Some(n) => index_keys.push((n, key)),
            None => string_keys.push(key),
        }
    }
    index_keys.sort_by_key(|(n, _)| *n);

    let mut out = Map::new();
    for (_, key) in index_keys {
        let v = values.remove(&key).unwrap();
        out.insert(key, v);
    }
    for key in string_keys {
        let v = values.remove(&key).unwrap();
        out.insert(key, v);
    }
    Value::Object(out)
}

/// `mediaTypeClause(mediaTypeId)` — SQL fragment + optional `:mediaTypeId` bind.
fn media_type_clause(media_type_id: Option<f64>) -> (String, Option<Value>) {
    match media_type_id {
        Some(m) if m.is_finite() && m > 0.0 => (
            " AND media.mediaTypeId = :mediaTypeId".to_string(),
            Some(js_number_from_f64(m)),
        ),
        _ => (String::new(), None),
    }
}

/// `localeCompare(b, undefined, { sensitivity: 'base' })` for the Latin/ASCII
/// folder names the library browse produces: case- and (basic) accent-folded.
fn locale_base_cmp(a: &str, b: &str) -> Ordering {
    let fold = |s: &str| -> String { s.chars().flat_map(|c| c.to_lowercase()).collect() };
    fold(a).cmp(&fold(b))
}

/// `browseRoots(db, mediaTypeId)` — disk roots that contain media.
fn browse_roots(conn: &Connection, media_type_id: Option<f64>) -> Result<Value, String> {
    let (type_sql, type_bind) = media_type_clause(media_type_id);
    let mut replacements = Map::new();
    if let Some(v) = &type_bind {
        replacements.insert("mediaTypeId".to_string(), v.clone());
    }

    let roots_sql = format!(
        "\n    SELECT mc_group_disk_root(media.path) AS rootPath, COUNT(*) AS mediaCount\n    FROM media\n    WHERE {ACTIVE_MEDIA_SQL}\n      AND {NON_ZIP_SQL}\n      AND mc_group_disk_root(media.path) != '#'\n      {type_sql}\n    GROUP BY rootPath\n    ORDER BY rootPath COLLATE NOCASE ASC\n  "
    );
    let rows = query_all(conn, &roots_sql, &replacements).map_err(|e| e.to_string())?;

    let mut folders: Vec<FolderEntry> = rows
        .iter()
        .filter_map(|row| {
            let raw = row
                .get("rootPath")
                .map(|v| js_value_to_string_or_empty(v))
                .unwrap_or_default();
            let path = normalize_library_folder_path(&raw);
            if path.is_empty() {
                return None;
            }
            let name = library_folder_display_name(&path);
            let media_count = media_count_value(row.get("mediaCount"));
            Some(FolderEntry {
                path,
                name,
                media_count,
            })
        })
        .collect();
    folders.sort_by(|a, b| locale_base_cmp(&a.name, &b.name));

    let cover_sql = format!(
        "\n    SELECT rootPath, id, mediaTypeId FROM (\n      SELECT\n        mc_group_disk_root(media.path) AS rootPath,\n        media.id AS id,\n        media.mediaTypeId AS mediaTypeId,\n        ROW_NUMBER() OVER (\n          PARTITION BY mc_group_disk_root(media.path)\n          ORDER BY media.name COLLATE NOCASE ASC, media.id ASC\n        ) AS rn\n      FROM media\n      WHERE {ACTIVE_MEDIA_SQL}\n        AND {NON_ZIP_SQL}\n        AND mc_group_disk_root(media.path) != '#'\n        {type_sql}\n    ) AS ranked\n    WHERE rn <= 4\n  "
    );
    let cover_rows = query_all(conn, &cover_sql, &replacements).map_err(|e| e.to_string())?;
    let covers: Vec<CoverEntry> = cover_rows
        .iter()
        .map(|row| CoverEntry {
            folder_key: row
                .get("rootPath")
                .map(|v| js_value_to_string_or_empty(v))
                .unwrap_or_default(),
            id: row.get("id").cloned().unwrap_or(Value::Null),
        })
        .collect();

    let mut result = Map::new();
    result.insert("currentPath".to_string(), Value::Null);
    result.insert("parentPath".to_string(), Value::Null);
    result.insert("breadcrumbs".to_string(), Value::Array(vec![]));
    result.insert(
        "folders".to_string(),
        Value::Array(merge_cover_media_ids(&folders, &covers)),
    );
    result.insert("media".to_string(), Value::Array(vec![]));
    result.insert("coverMediaTypeById".to_string(), cover_type_map(&cover_rows));
    Ok(Value::Object(result))
}

/// `browseFolder(db, folderPath, mediaTypeId)`.
fn browse_folder(
    conn: &Connection,
    folder_path: &str,
    media_type_id: Option<f64>,
) -> Result<Value, String> {
    let folder = normalize_library_folder_path(folder_path);
    let (type_sql, type_bind) = media_type_clause(media_type_id);
    let prefix = if folder.ends_with('/') {
        folder.clone()
    } else {
        format!("{folder}/")
    };
    let prefix_start = (prefix.len() + 1) as i64;
    let like_prefix = format!("{prefix}%");

    let mut replacements = Map::new();
    replacements.insert("likePrefix".to_string(), Value::String(like_prefix));
    replacements.insert("prefixStart".to_string(), Value::from(prefix_start));
    if let Some(v) = &type_bind {
        replacements.insert("mediaTypeId".to_string(), v.clone());
    }

    let folder_sql = format!(
        "\n      SELECT\n        SUBSTR(rel, 1, INSTR(rel, '/') - 1) AS childName,\n        COUNT(*) AS mediaCount\n      FROM (\n        SELECT SUBSTR({PATH_SQL}, :prefixStart) AS rel\n        FROM media\n        WHERE {ACTIVE_MEDIA_SQL}\n          AND {NON_ZIP_SQL}\n          AND {PATH_SQL} LIKE :likePrefix\n          AND INSTR(SUBSTR({PATH_SQL}, :prefixStart), '/') > 0\n          {type_sql}\n      ) AS nested\n      GROUP BY childName\n    "
    );
    let id_sql = format!(
        "\n      SELECT media.id\n      FROM media\n      WHERE {ACTIVE_MEDIA_SQL}\n        AND {NON_ZIP_SQL}\n        AND {PATH_SQL} LIKE :likePrefix\n        AND INSTR(SUBSTR({PATH_SQL}, :prefixStart), '/') = 0\n        {type_sql}\n      ORDER BY media.name COLLATE NOCASE ASC, media.id ASC\n    "
    );
    let cover_sql = format!(
        "\n      SELECT childName, id, mediaTypeId FROM (\n        SELECT\n          SUBSTR(rel, 1, INSTR(rel, '/') - 1) AS childName,\n          nested.id AS id,\n          nested.mediaTypeId AS mediaTypeId,\n          ROW_NUMBER() OVER (\n            PARTITION BY SUBSTR(rel, 1, INSTR(rel, '/') - 1)\n            ORDER BY nested.name COLLATE NOCASE ASC, nested.id ASC\n          ) AS rn\n        FROM (\n          SELECT media.id, media.name, media.mediaTypeId, SUBSTR({PATH_SQL}, :prefixStart) AS rel\n          FROM media\n          WHERE {ACTIVE_MEDIA_SQL}\n            AND {NON_ZIP_SQL}\n            AND {PATH_SQL} LIKE :likePrefix\n            AND INSTR(SUBSTR({PATH_SQL}, :prefixStart), '/') > 0\n            {type_sql}\n        ) AS nested\n      ) AS ranked\n      WHERE rn <= 4\n    "
    );

    let folder_rows = query_all(conn, &folder_sql, &replacements).map_err(|e| e.to_string())?;
    let id_rows = query_all(conn, &id_sql, &replacements).map_err(|e| e.to_string())?;
    let cover_rows = query_all(conn, &cover_sql, &replacements).map_err(|e| e.to_string())?;

    let mut folders: Vec<FolderEntry> = folder_rows
        .iter()
        .filter_map(|row| {
            let child_name = row
                .get("childName")
                .map(|v| js_value_to_string_or_empty(v))
                .unwrap_or_default();
            if child_name.is_empty() {
                return None;
            }
            let path = normalize_library_folder_path(&format!("{folder}/{child_name}"));
            if path.is_empty() {
                return None;
            }
            let name = library_folder_display_name(&path);
            let media_count = media_count_value(row.get("mediaCount"));
            Some(FolderEntry {
                path,
                name,
                media_count,
            })
        })
        .collect();
    folders.sort_by(|a, b| locale_base_cmp(&a.name, &b.name));

    let covers: Vec<CoverEntry> = cover_rows
        .iter()
        .map(|row| {
            let child_name = row
                .get("childName")
                .map(|v| js_value_to_string_or_empty(v))
                .unwrap_or_default();
            CoverEntry {
                folder_key: format!("{folder}/{child_name}"),
                id: row.get("id").cloned().unwrap_or(Value::Null),
            }
        })
        .collect();
    let folders_with_covers = merge_cover_media_ids(&folders, &covers);

    let direct_ids: Vec<Value> = id_rows
        .iter()
        .filter_map(|row| {
            let n = row.get("id").and_then(|v| js_number_of(v))?;
            if n.is_finite() && n > 0.0 {
                number_finite_i64(row.get("id").unwrap()).map(Value::from)
            } else {
                None
            }
        })
        .collect();
    let media = load_folder_media_cards(conn, &direct_ids)?;

    let mut result = Map::new();
    result.insert("currentPath".to_string(), Value::String(folder.clone()));
    result.insert(
        "parentPath".to_string(),
        library_folder_parent_path(&folder)
            .map(Value::String)
            .unwrap_or(Value::Null),
    );
    result.insert(
        "breadcrumbs".to_string(),
        Value::Array(build_library_folder_breadcrumbs(&folder)),
    );
    result.insert("folders".to_string(), Value::Array(folders_with_covers));
    result.insert("media".to_string(), Value::Array(media));
    result.insert("coverMediaTypeById".to_string(), cover_type_map(&cover_rows));
    Ok(Value::Object(result))
}

/// `browseLibraryFolders(db, { path, mediaTypeId })`.
pub fn browse_library_folders(
    conn: &Connection,
    path: Option<&str>,
    media_type_id: Option<f64>,
) -> Result<Value, String> {
    // `options.path == null ? '' : String(options.path).trim()`
    let raw_path = path.map(|s| s.trim().to_string()).unwrap_or_default();
    if raw_path.is_empty() {
        return browse_roots(conn, media_type_id);
    }
    let folder = normalize_library_folder_path(&raw_path);
    if folder.is_empty() {
        return browse_roots(conn, media_type_id);
    }
    if folder.contains(".zip!/") {
        let mut result = Map::new();
        result.insert("currentPath".to_string(), Value::String(folder.clone()));
        result.insert(
            "parentPath".to_string(),
            library_folder_parent_path(&folder)
                .map(Value::String)
                .unwrap_or(Value::Null),
        );
        result.insert(
            "breadcrumbs".to_string(),
            Value::Array(build_library_folder_breadcrumbs(&folder)),
        );
        result.insert("folders".to_string(), Value::Array(vec![]));
        result.insert("media".to_string(), Value::Array(vec![]));
        return Ok(Value::Object(result));
    }
    browse_folder(conn, &folder, media_type_id)
}

// ---------------------------------------------------------------------------
// mc_group_disk_root scalar fn registration
// ---------------------------------------------------------------------------

/// Register `mc_group_disk_root` (api/db/mediaGroupByFunctions.js): the arg is
/// `value == null ? '' : String(value)`, i.e. NULL → "".
pub fn register_group_disk_root(conn: &Connection) -> rusqlite::Result<()> {
    conn.create_scalar_function(
        "mc_group_disk_root",
        1,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let arg: Option<String> = ctx.get::<Option<String>>(0)?;
            Ok(get_item_disk_root(arg.as_deref().unwrap_or("")))
        },
    )
}

// ---------------------------------------------------------------------------
// local helpers
// ---------------------------------------------------------------------------

/// `String(row.col || '')`-style read: a SQL text/number becomes its JS string,
/// NULL/absent becomes "".
fn js_value_to_string_or_empty(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        other => js_value_to_string(other),
    }
}

/// `Number(row.mediaCount) || 0` as a JS integer number.
fn media_count_value(v: Option<&Value>) -> Value {
    match v.and_then(js_number_of) {
        Some(f) if f.is_finite() && f != 0.0 => js_number_from_f64(f),
        _ => Value::from(0),
    }
}
