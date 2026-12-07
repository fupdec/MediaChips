//! Port of `app/tasks/watcherSync.ts` (`WatcherSyncEngine`), plus the small
//! helpers the `/watcher` socket uses from `wsHelpers.ts`,
//! `watcherScanSummary.ts` and `watcherOptions.ts`.
//!
//! Folder and media-type objects are kept as the raw JSON the client sent: the
//! `files` reports echo them back verbatim.

use std::collections::{HashMap, HashSet};
use std::fs;

use rusqlite::Connection;
use serde_json::{json, Map, Value};
use unicode_normalization::UnicodeNormalization;

use crate::paths::{is_path_inside_folder, js_trim, normalize_media_path, paths_equivalent, win32_join};
use crate::repositories::watched_folders::is_path_under_excluded;
use crate::services::locale_collate::locale_compare;

/// `MAX_WATCHER_REPORT_PATHS`.
pub const MAX_WATCHER_REPORT_PATHS: usize = 500;

// --- JS value helpers -------------------------------------------------------

fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `String(value)`.
pub fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        Value::Array(a) => a
            .iter()
            .map(|x| if x.is_null() { String::new() } else { js_string(x) })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// `Number(value)` (NaN when not convertible).
fn js_number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => {
            let t = js_trim(s);
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        Some(_) => f64::NAN,
    }
}

fn str_field<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// `folder.excludedPaths || []` (string entries).
pub(crate) fn excluded_paths(folder: &Value) -> Vec<String> {
    match folder.get("excludedPaths") {
        Some(Value::Array(a)) => a.iter().map(|x| match x {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => js_string(other),
        }).collect(),
        _ => Vec::new(),
    }
}

/// `folder.types || []`.
fn folder_types(folder: &Value) -> Vec<Value> {
    match folder.get("types") {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    }
}

/// `parseMediaExtensions(value)` (string or array form).
pub fn parse_extensions(value: Option<&Value>) -> Vec<String> {
    let norm = |raw: &str| -> String {
        let t = js_trim(raw).to_lowercase();
        t.strip_prefix('.').map(|x| x.to_string()).unwrap_or(t)
    };
    match value {
        Some(Value::Array(arr)) => arr
            .iter()
            .map(|item| norm(&js_string(item)))
            .filter(|x| !x.is_empty())
            .collect(),
        Some(Value::String(s)) if !js_trim(s).is_empty() => {
            s.split(',').map(norm).filter(|x| !x.is_empty()).collect()
        }
        _ => Vec::new(),
    }
}

/// `fileMatchesExtensions(filePath, extensions)`.
pub fn file_matches_extensions(file_path: &str, extensions: &[String]) -> bool {
    if extensions.is_empty() {
        return true;
    }
    let base = file_path.rsplit(['/', '\\']).next().unwrap_or("");
    let ext = match base.rfind('.') {
        Some(i) => base[i + 1..].to_lowercase(),
        None => String::new(),
    };
    extensions.iter().any(|e| *e == ext)
}

/// `pathSyncKey(value)`.
fn path_sync_key(value: &str) -> String {
    normalize_media_path(value).replace('\\', "/").to_lowercase()
}

/// `pathMatchKeys(rawPath)`.
fn path_match_keys(raw: &str) -> Vec<String> {
    if raw.is_empty() {
        return Vec::new();
    }
    let canonical = normalize_media_path(raw);
    if canonical.is_empty() {
        return Vec::new();
    }
    let a = canonical.to_lowercase();
    let b = canonical.nfd().collect::<String>().to_lowercase();
    if a == b {
        vec![a]
    } else {
        vec![a, b]
    }
}

fn index_path<T: Clone>(index: &mut HashMap<String, T>, raw: &str, value: T) {
    for key in path_match_keys(raw) {
        index.insert(key, value.clone());
    }
}

fn unindex_path<T>(index: &mut HashMap<String, T>, raw: &str) {
    for key in path_match_keys(raw) {
        index.remove(&key);
    }
}

fn lookup_path<'a, T>(index: &'a HashMap<String, T>, raw: &str) -> Option<&'a T> {
    for key in path_match_keys(raw) {
        if let Some(v) = index.get(&key) {
            return Some(v);
        }
    }
    None
}

// --- state ------------------------------------------------------------------

/// `WatcherFileEntry` `{ path, id }`.
#[derive(Clone)]
pub struct DbEntry {
    pub path: String,
    pub id: Value,
}

#[derive(Clone)]
pub struct TypeState {
    pub type_value: Value,
    pub extensions: Vec<String>,
    pub fs_paths: Vec<String>,
    pub db_entries: Vec<DbEntry>,
    pub new_paths: Vec<String>,
    pub lost_entries: Vec<DbEntry>,
    fs_index: HashMap<String, String>,
    db_index: HashMap<String, DbEntry>,
    new_index: HashMap<String, String>,
    lost_index: HashMap<String, DbEntry>,
}

impl TypeState {
    fn new(type_value: Value) -> Self {
        let extensions = parse_extensions(type_value.get("extensions"));
        TypeState {
            type_value,
            extensions,
            fs_paths: Vec::new(),
            db_entries: Vec::new(),
            new_paths: Vec::new(),
            lost_entries: Vec::new(),
            fs_index: HashMap::new(),
            db_index: HashMap::new(),
            new_index: HashMap::new(),
            lost_index: HashMap::new(),
        }
    }
}

#[derive(Clone)]
pub struct FolderState {
    pub folder: Value,
    pub types: Vec<TypeState>,
}

/// `recomputeDiff(state)`.
fn recompute_diff(s: &mut TypeState) {
    s.db_index = HashMap::new();
    for e in &s.db_entries {
        index_path(&mut s.db_index, &e.path, e.clone());
    }
    s.fs_index = HashMap::new();
    for p in &s.fs_paths {
        index_path(&mut s.fs_index, p, p.clone());
    }
    s.new_paths = s
        .fs_paths
        .iter()
        .filter(|p| lookup_path(&s.db_index, p).is_none())
        .cloned()
        .collect();
    s.lost_entries = s
        .db_entries
        .iter()
        .filter(|e| lookup_path(&s.fs_index, &e.path).is_none())
        .cloned()
        .collect();
    s.new_index = HashMap::new();
    for p in &s.new_paths {
        index_path(&mut s.new_index, p, p.clone());
    }
    s.lost_index = HashMap::new();
    for e in &s.lost_entries {
        index_path(&mut s.lost_index, &e.path, e.clone());
    }
}

/// `buildReport(folderState)`.
fn build_report(fs_state: &FolderState) -> Value {
    let files: Vec<Value> = fs_state
        .types
        .iter()
        .map(|t| {
            let mut new_sorted = t.new_paths.clone();
            new_sorted.sort_by(|a, b| locale_compare(a, b));
            let mut lost_sorted = t.lost_entries.clone();
            lost_sorted.sort_by(|a, b| locale_compare(&a.path, &b.path));
            let new_total = new_sorted.len();
            let lost_total = lost_sorted.len();
            new_sorted.truncate(MAX_WATCHER_REPORT_PATHS);
            lost_sorted.truncate(MAX_WATCHER_REPORT_PATHS);
            json!({
                "type": t.type_value,
                "new": new_sorted,
                "lost": lost_sorted.iter().map(|e| json!({"path": e.path, "id": e.id})).collect::<Vec<_>>(),
                "newTotal": new_total,
                "lostTotal": lost_total,
            })
        })
        .collect();
    json!({ "folder": fs_state.folder, "files": files })
}

/// A media row `{ id, path, mediaTypeId }`.
pub struct MediaPathRow {
    id: Value,
    path: Option<String>,
    media_type_id: Option<f64>,
}

/// `mapMediaRowsToDbEntries(mediaRows, folderPath, mediaTypeId)`.
fn map_media_rows_to_db_entries(rows: &[MediaPathRow], folder_path: &str, type_id: f64) -> Vec<DbEntry> {
    let folder_key = path_sync_key(folder_path).trim_end_matches('/').to_string();
    let prefix = format!("{folder_key}/");
    rows.iter()
        .filter(|r| r.media_type_id.unwrap_or(0.0) == type_id)
        .filter(|r| match r.path.as_deref() {
            Some(p) if !p.is_empty() => {
                let key = path_sync_key(p);
                key == folder_key || key.starts_with(&prefix)
            }
            _ => false,
        })
        .map(|r| DbEntry {
            path: normalize_media_path(r.path.as_deref().unwrap_or("")),
            id: r.id.clone(),
        })
        .collect()
}

/// `loadMediaForFolder(db, folderPath, typeIds)` →
/// `findPathEntriesByMediaTypeIdsUnderFolder`.
fn load_media_for_folder(conn: &Connection, folder_path: &str, type_ids: &[f64]) -> rusqlite::Result<Vec<MediaPathRow>> {
    let mut unique: Vec<f64> = Vec::new();
    for id in type_ids {
        if id.is_finite() && !unique.contains(id) {
            unique.push(*id);
        }
    }
    if unique.is_empty() {
        return Ok(Vec::new());
    }
    let patterns = crate::paths::build_folder_path_like_patterns(folder_path);
    let in_list = unique.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
    let mut params: Vec<rusqlite::types::Value> = unique
        .iter()
        .map(|f| {
            if f.fract() == 0.0 && f.abs() < 9.0e15 {
                rusqlite::types::Value::Integer(*f as i64)
            } else {
                rusqlite::types::Value::Real(*f)
            }
        })
        .collect();
    let sql = if patterns.is_empty() {
        format!("SELECT id, path, mediaTypeId FROM media WHERE mediaTypeId IN ({in_list})")
    } else {
        let likes = patterns.iter().map(|_| "path LIKE ? ESCAPE '\\'").collect::<Vec<_>>().join(" OR ");
        for p in &patterns {
            params.push(rusqlite::types::Value::Text(p.clone()));
        }
        format!("SELECT id, path, mediaTypeId FROM media WHERE mediaTypeId IN ({in_list}) AND ({likes})")
    };
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), |row| {
        let id: rusqlite::types::Value = row.get(0)?;
        let path: Option<String> = row.get(1)?;
        let mt: rusqlite::types::Value = row.get(2)?;
        Ok(MediaPathRow {
            id: match id {
                rusqlite::types::Value::Integer(i) => json!(i),
                rusqlite::types::Value::Real(f) => json!(f),
                rusqlite::types::Value::Text(t) => json!(t),
                _ => Value::Null,
            },
            path,
            media_type_id: match mt {
                rusqlite::types::Value::Integer(i) => Some(i as f64),
                rusqlite::types::Value::Real(f) => Some(f),
                _ => None,
            },
        })
    })?;
    rows.collect()
}

/// `findFilesRecursive(dir, extensions, excludedPaths)` (max depth 10).
fn find_files_recursive(dir: &str, extensions: &[String], excluded: &[String], depth: u32, out: &mut Vec<String>) {
    if depth > 10 {
        return;
    }
    if is_path_under_excluded(dir, excluded) {
        return;
    }
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let file_path = win32_join(&[dir, &name]);
        if is_path_under_excluded(&file_path, excluded) {
            continue;
        }
        let ft = match entry.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        if ft.is_dir() {
            find_files_recursive(&file_path, extensions, excluded, depth + 1, out);
            continue;
        }
        if ft.is_file() && file_matches_extensions(&file_path, extensions) {
            out.push(normalize_media_path(&file_path));
        }
    }
}

/// `getUnionExtensions(types)`.
fn union_extensions(types: &[Value]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in types {
        for e in parse_extensions(t.get("extensions")) {
            if !out.contains(&e) {
                out.push(e);
            }
        }
    }
    out
}

fn type_ids(fs_state: &FolderState) -> Vec<f64> {
    fs_state.types.iter().map(|t| js_number(t.type_value.get("id"))).collect()
}

/// `setFolders(folders)`.
pub fn build_folder_states(folders: &[Value]) -> Vec<FolderState> {
    folders
        .iter()
        .map(|folder| FolderState {
            folder: folder.clone(),
            types: folder_types(folder).into_iter().map(TypeState::new).collect(),
        })
        .collect()
}

/// The `fullSync` work over already-primed folder states.
pub fn full_sync(conn: &Connection, states: &mut [FolderState]) -> rusqlite::Result<()> {
    for fs_state in states.iter_mut() {
        let folder_path = str_field(&fs_state.folder, "path").to_string();
        let ids = type_ids(fs_state);
        let t0 = std::time::Instant::now();
        let rows = load_media_for_folder(conn, &folder_path, &ids)?;
        let union = union_extensions(&folder_types(&fs_state.folder));
        let excluded = excluded_paths(&fs_state.folder);
        let mut files = Vec::new();
        if !union.is_empty() {
            find_files_recursive(&folder_path, &union, &excluded, 0, &mut files);
        }
        for t in fs_state.types.iter_mut() {
            t.fs_paths = files
                .iter()
                .filter(|p| file_matches_extensions(p, &t.extensions))
                .cloned()
                .collect();
            let tid = js_number(t.type_value.get("id"));
            t.db_entries = map_media_rows_to_db_entries(&rows, &folder_path, tid)
                .into_iter()
                .filter(|e| !is_path_under_excluded(&e.path, &excluded))
                .collect();
            recompute_diff(t);
        }
        tracing::info!(
            "[watcher] fullSync {folder_path}: db={} fs={} totalMs={}",
            rows.len(),
            files.len(),
            t0.elapsed().as_millis()
        );
    }
    Ok(())
}

/// `refreshDbPaths()`.
pub fn refresh_db_paths(conn: &Connection, states: &mut [FolderState]) -> rusqlite::Result<()> {
    for fs_state in states.iter_mut() {
        let folder_path = str_field(&fs_state.folder, "path").to_string();
        let ids = type_ids(fs_state);
        let rows = load_media_for_folder(conn, &folder_path, &ids)?;
        let excluded = excluded_paths(&fs_state.folder);
        for t in fs_state.types.iter_mut() {
            let tid = js_number(t.type_value.get("id"));
            t.db_entries = map_media_rows_to_db_entries(&rows, &folder_path, tid)
                .into_iter()
                .filter(|e| !is_path_under_excluded(&e.path, &excluded))
                .collect();
            reconcile_fs_paths_with_db(t);
            recompute_diff(t);
        }
    }
    Ok(())
}

/// `reconcileFsPathsWithDb(typeState)`.
fn reconcile_fs_paths_with_db(t: &mut TypeState) {
    let mut fs_keys: HashSet<String> = t.fs_paths.iter().filter(|p| !p.is_empty()).map(|p| path_sync_key(p)).collect();
    let entries = t.db_entries.clone();
    for e in entries {
        if fs_keys.contains(&path_sync_key(&e.path)) {
            continue;
        }
        if fs::metadata(&e.path).is_ok() {
            let normalized = normalize_media_path(&e.path);
            fs_keys.insert(path_sync_key(&normalized));
            t.fs_paths.push(normalized);
        }
    }
}

/// `getReports()`.
pub fn get_reports(states: &[FolderState]) -> Vec<Value> {
    states
        .iter()
        .map(build_report)
        .filter(|r| r["files"].as_array().map(|a| !a.is_empty()).unwrap_or(false))
        .collect()
}

/// `syncFolderMetadata(folders)`.
pub fn sync_folder_metadata(states: &mut [FolderState], folders: &[Value]) {
    for folder in folders {
        let Some(fs_state) = states
            .iter_mut()
            .find(|s| s.folder.get("path") == folder.get("path"))
        else {
            continue;
        };
        fs_state.folder = folder.clone();
        for t in folder_types(folder) {
            let id = js_number(t.get("id"));
            if let Some(ts) = fs_state
                .types
                .iter_mut()
                .find(|e| js_number(e.type_value.get("id")) == id)
            {
                ts.extensions = parse_extensions(t.get("extensions"));
                ts.type_value = t;
            }
        }
    }
}

/// `applyFileEvent(event, rawPath)`.
pub fn apply_file_event(states: &mut [FolderState], add: bool, raw_path: &str) -> bool {
    let file_path = normalize_media_path(raw_path);
    if file_path.is_empty() {
        return false;
    }
    let mut changed = false;
    for fs_state in states.iter_mut() {
        if !is_path_inside_folder(&file_path, str_field(&fs_state.folder, "path")) {
            continue;
        }
        if is_path_under_excluded(&file_path, &excluded_paths(&fs_state.folder)) {
            continue;
        }
        for t in fs_state.types.iter_mut() {
            if !file_matches_extensions(&file_path, &t.extensions) {
                continue;
            }
            let c = if add {
                apply_file_added(t, &file_path)
            } else {
                apply_file_removed(t, &file_path)
            };
            changed = c || changed;
        }
    }
    changed
}

fn apply_file_added(t: &mut TypeState, file_path: &str) -> bool {
    let existing = lookup_path(&t.fs_index, file_path).cloned();
    if existing.as_deref().map(|s| s.is_empty()).unwrap_or(true) {
        t.fs_paths.push(file_path.to_string());
        index_path(&mut t.fs_index, file_path, file_path.to_string());
    }
    if lookup_path(&t.db_index, file_path).is_some() {
        t.lost_entries.retain(|e| !paths_equivalent(&e.path, file_path));
        unindex_path(&mut t.lost_index, file_path);
        t.new_paths.retain(|p| !paths_equivalent(p, file_path));
        unindex_path(&mut t.new_index, file_path);
        return true;
    }
    if lookup_path(&t.new_index, file_path).map(|s| s.is_empty()).unwrap_or(true) {
        t.new_paths.push(file_path.to_string());
        index_path(&mut t.new_index, file_path, file_path.to_string());
        return true;
    }
    existing.map(|s| !s.is_empty()).unwrap_or(false)
}

fn apply_file_removed(t: &mut TypeState, file_path: &str) -> bool {
    let fs_path = lookup_path(&t.fs_index, file_path).cloned().filter(|s| !s.is_empty());
    if fs_path.is_some() {
        t.fs_paths.retain(|p| !paths_equivalent(p, file_path));
        unindex_path(&mut t.fs_index, file_path);
    }
    t.new_paths.retain(|p| !paths_equivalent(p, file_path));
    unindex_path(&mut t.new_index, file_path);
    let db_entry = lookup_path(&t.db_index, file_path).cloned();
    if let Some(entry) = &db_entry {
        if lookup_path(&t.lost_index, file_path).is_none() {
            t.lost_entries.push(entry.clone());
            index_path(&mut t.lost_index, file_path, entry.clone());
            return true;
        }
    }
    fs_path.is_some() || db_entry.is_some()
}

// --- wsHelpers / scan summary / options --------------------------------------

/// UTF-16 code-unit order (`Array.prototype.sort()` default comparator).
fn utf16_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `getWatcherFoldersConfigKey(folders)`.
pub fn folders_config_key(folders: &[Value]) -> String {
    let list: Vec<Value> = folders
        .iter()
        .map(|folder| {
            let mut o = Map::new();
            if let Some(p) = folder.get("path") {
                o.insert("path".into(), p.clone());
            }
            let icon = folder.get("icon").filter(|v| js_truthy(v)).cloned().unwrap_or(Value::Null);
            o.insert("icon".into(), icon);
            let mut ex: Vec<Value> = match folder.get("excludedPaths") {
                Some(Value::Array(a)) => a.clone(),
                _ => Vec::new(),
            };
            ex.sort_by(|a, b| {
                let sa = if a.is_null() { String::new() } else { js_string(a) };
                let sb = if b.is_null() { String::new() } else { js_string(b) };
                utf16_cmp(&sa, &sb)
            });
            o.insert("excludedPaths".into(), Value::Array(ex));
            let types: Vec<Value> = folder_types(folder)
                .iter()
                .map(|t| {
                    let mut to = Map::new();
                    if let Some(id) = t.get("id") {
                        to.insert("id".into(), id.clone());
                    }
                    if let Some(e) = t.get("extensions") {
                        to.insert("extensions".into(), e.clone());
                    }
                    Value::Object(to)
                })
                .collect();
            o.insert("types".into(), Value::Array(types));
            Value::Object(o)
        })
        .collect();
    serde_json::to_string(&list).unwrap_or_default()
}

/// `foldersConfigUnchanged(currentKey, nextFolders)`.
pub fn folders_config_unchanged(current_key: &str, next: &[Value]) -> bool {
    !current_key.is_empty() && current_key == folders_config_key(next)
}

/// `folder.name` trimmed when it is a non-blank string.
fn folder_display_name(folder: &Value) -> Option<String> {
    match folder.get("name") {
        Some(Value::String(s)) if !js_trim(s).is_empty() => Some(js_trim(s).to_string()),
        _ => None,
    }
}

/// The `scanStart` `folderNames` entry for one folder.
pub fn scan_start_folder_name(folder: &Value) -> String {
    if let Some(n) = folder_display_name(folder) {
        return n;
    }
    let path = str_field(folder, "path");
    let normalized = path.replace('\\', "/");
    let normalized = normalized.trim_end_matches('/');
    let last = normalized.rsplit('/').next().unwrap_or("");
    if last.is_empty() {
        path.to_string()
    } else {
        last.to_string()
    }
}

/// `buildWatcherScanSummary(reports)` — keys `folderCount, newCount,
/// lostCount, folders`.
pub fn build_scan_summary(reports: &[Value]) -> Map<String, Value> {
    let mut total_new = 0u64;
    let mut total_lost = 0u64;
    let folders: Vec<Value> = reports
        .iter()
        .map(|r| {
            let mut new_count = 0u64;
            let mut lost_count = 0u64;
            for g in r["files"].as_array().into_iter().flatten() {
                new_count += g["newTotal"].as_u64().unwrap_or(0);
                lost_count += g["lostTotal"].as_u64().unwrap_or(0);
            }
            total_new += new_count;
            total_lost += lost_count;
            let mut o = Map::new();
            if let Some(n) = folder_display_name(&r["folder"]) {
                o.insert("name".into(), Value::String(n));
            }
            match r["folder"].get("path") {
                Some(p) => {
                    o.insert("path".into(), p.clone());
                }
                None => {}
            }
            o.insert("newCount".into(), json!(new_count));
            o.insert("lostCount".into(), json!(lost_count));
            Value::Object(o)
        })
        .collect();
    let mut out = Map::new();
    out.insert("folderCount".into(), json!(folders.len()));
    out.insert("newCount".into(), json!(total_new));
    out.insert("lostCount".into(), json!(total_lost));
    out.insert("folders".into(), Value::Array(folders));
    out
}

/// `collectExcludedWatchPaths(folders)`.
pub fn collect_excluded_watch_paths(folders: &[Value]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for folder in folders {
        for raw in excluded_paths(folder) {
            let normalized = normalize_media_path(&raw);
            if normalized.is_empty() {
                continue;
            }
            if seen.insert(normalized.to_lowercase()) {
                out.push(normalized);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_and_names() {
        assert!(file_matches_extensions("C:\\a\\b.MP4", &["mp4".into()]));
        assert!(!file_matches_extensions("C:\\a\\b", &["mp4".into()]));
        assert!(file_matches_extensions("C:\\a\\b", &[]));
        assert_eq!(scan_start_folder_name(&json!({"path": "C:\\Videos\\Movies\\"})), "Movies");
        assert_eq!(scan_start_folder_name(&json!({"path": "C:\\x", "name": "  Hi "})), "Hi");
        assert_eq!(parse_extensions(Some(&json!(" .MP4, mkv ,"))), vec!["mp4", "mkv"]);
    }
}
