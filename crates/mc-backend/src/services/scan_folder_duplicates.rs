//! Port of `scanFolderDuplicates` (BD + filesystem, no ffmpeg/sharp/ML):
//!
//!   POST /api/Task/streamScanFolderDuplicates -> iterateScanFolderDuplicates (NDJSON)
//!
//! Source: `api/services/scanFolderDuplicates.ts`,
//! `api/services/scanFolderDuplicateMatch.ts`,
//! `api/services/scanFolderDuplicateIndex.ts`, `api/services/mediaFingerprint.ts`,
//! `api/services/orderedAsyncBatches.ts`, `api/services/mediaFileWalk.ts`,
//! `api/utils/mediaExtensions.ts`, `api/utils/normalizeUserPath.ts`, and the
//! `TasksMaintenance.controller.ts` `streamScanFolderDuplicates` handler.
//!
//! The migration shim's `shouldStop()` is always false, so the stopped branches
//! never fire. `mapInOrderedBatches` catches each mapper's throw -> `undefined`;
//! here a fingerprint that cannot be computed is simply `None`. The stat and
//! fingerprint concurrency only bound parallelism (independent, order-preserving
//! work), so both loops run sequentially with identical results. The NDJSON
//! stream is produced as a buffered `Vec<Value>`, matching the other streams.

use std::collections::{HashMap, HashSet};

use regex::Regex;
use rusqlite::Connection;
use serde_json::{json, Value};

use crate::paths::{paths_equivalent, win32_basename, win32_resolve};
use crate::repositories::{media, media_types};
use crate::services::missing_media::{build_extension_regex_from_parts, parse_media_extensions};
use crate::services::oshash_backfill::{compute_oshash, resolve_existing_path};
use crate::validation::{js_number_to_string, js_to_number};

// ---------------------------------------------------------------------------
// Small helpers.
// ---------------------------------------------------------------------------

/// `String(value)` for the scalar folder/path entries (arrays/objects can never
/// name a real folder/file, so they coerce to "" and get filtered out).
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Array(_) | Value::Object(_) => String::new(),
    }
}

/// `buildExtensionRegex(extensions)` — `buildExtensionRegexFromParts(parseMediaExtensions(...))`.
fn build_extension_regex(extensions: Option<&str>) -> Regex {
    build_extension_regex_from_parts(&parse_media_extensions(extensions))
}

/// `sizeBasenameKey(filesize, basename)` = `${Number(filesize)||0}::${basename.toLowerCase()}`.
fn size_basename_key(filesize: f64, basename: &str) -> String {
    let n = if filesize.is_nan() { 0.0 } else { filesize };
    format!("{}::{}", js_number_to_string(n), basename.to_lowercase())
}

/// A scanned file after `stat` (`{ path, basename, filesize }`).
struct ScannedFile {
    path: String,
    basename: String,
    filesize: i64,
}

/// A library row's useful fields for the lookup (`{ id, path }` is all that is
/// consumed downstream).
#[derive(Clone)]
struct LibHit {
    id: i64,
    path: String,
}

/// An insertion-ordered multimap keyed by `i64` (mirrors a JS `Map<number, …>`).
struct OrderedI64Map<V> {
    order: Vec<i64>,
    map: HashMap<i64, Vec<V>>,
}

impl<V> OrderedI64Map<V> {
    fn new() -> Self {
        Self {
            order: Vec::new(),
            map: HashMap::new(),
        }
    }

    fn push(&mut self, key: i64, value: V) {
        match self.map.get_mut(&key) {
            Some(bucket) => bucket.push(value),
            None => {
                self.order.push(key);
                self.map.insert(key, vec![value]);
            }
        }
    }

    fn entries(&self) -> impl Iterator<Item = (i64, &Vec<V>)> {
        self.order.iter().map(move |k| (*k, &self.map[k]))
    }
}

/// An insertion-ordered multimap keyed by `String` (mirrors a JS `Map<string, …>`).
struct OrderedStrMap<V> {
    order: Vec<String>,
    map: HashMap<String, Vec<V>>,
}

impl<V> OrderedStrMap<V> {
    fn new() -> Self {
        Self {
            order: Vec::new(),
            map: HashMap::new(),
        }
    }

    fn push(&mut self, key: String, value: V) {
        match self.map.get_mut(&key) {
            Some(bucket) => bucket.push(value),
            None => {
                self.order.push(key.clone());
                self.map.insert(key, vec![value]);
            }
        }
    }

    fn get(&self, key: &str) -> Option<&Vec<V>> {
        self.map.get(key)
    }

    fn entries(&self) -> impl Iterator<Item = (&String, &Vec<V>)> {
        self.order.iter().map(move |k| (k, &self.map[k]))
    }
}

// ---------------------------------------------------------------------------
// Fingerprint (`computeFingerprint`).
// ---------------------------------------------------------------------------

/// `computeFingerprint({ path, filesize })`: `null` when `Number(filesize)||0 <= 8`;
/// otherwise `{ kind: 'oshash', value }` where `value = computeOshashForPath(path)`.
/// The Node mapper's throw is caught -> `undefined`, so a hash failure is `None`.
fn compute_fingerprint(path: &str, filesize: i64) -> Option<(&'static str, String)> {
    if filesize <= 8 {
        return None;
    }
    let resolved = resolve_existing_path(path)?;
    let value = compute_oshash(&resolved).ok()?;
    Some(("oshash", value))
}

// ---------------------------------------------------------------------------
// POST /api/Task/streamScanFolderDuplicates
// ---------------------------------------------------------------------------

/// `iterateScanFolderDuplicates(db, { folders, paths, excluded, mediaTypeId })`
/// as a buffered NDJSON event list.
pub fn iterate_scan_folder_duplicates(
    conn: &Connection,
    folders: &[Value],
    direct_paths: &[Value],
    excluded: &[Value],
    media_type_id: &Value,
) -> Vec<Value> {
    let mut events: Vec<Value> = Vec::new();

    // const typeId = mediaTypeId == null || mediaTypeId === '' ? null : Number(mediaTypeId)
    let type_present = !matches!(media_type_id, Value::Null)
        && !matches!(media_type_id, Value::String(s) if s.is_empty());
    let type_id_num: Option<f64> = if type_present {
        Some(js_to_number(media_type_id))
    } else {
        None
    };
    // `findById` / the library query bind this; a non-integral / NaN value binds
    // a value that matches no row (`typeId != null` stays true regardless).
    let type_id_i64: Option<i64> = type_id_num.and_then(|n| {
        if n.is_finite() && n.fract() == 0.0 && n >= i64::MIN as f64 && n <= i64::MAX as f64 {
            Some(n as i64)
        } else {
            None
        }
    });

    // mediaType = typeId != null ? repo.findById(typeId) : null
    let media_type: Value = match (type_present, type_id_i64) {
        (true, Some(id)) => media_types::find_by_id(conn, id).unwrap_or(Value::Null),
        _ => Value::Null,
    };
    // `mediaTypeName` only ever feeds `computeFingerprint`'s ignored `_mediaType`
    // argument, so it is not materialized here.
    let extension_regex =
        build_extension_regex(media_type.get("extensions").and_then(|v| v.as_str()));

    // roots = folders.map(path.resolve).filter(Boolean)
    let roots: Vec<String> = folders
        .iter()
        .map(|f| win32_resolve(&[&js_string(f)]))
        .filter(|s| !s.is_empty())
        .collect();
    // seedPaths = paths.map(path.resolve).filter(Boolean)
    let seed_paths: Vec<String> = direct_paths
        .iter()
        .map(|p| win32_resolve(&[&js_string(p)]))
        .filter(|s| !s.is_empty())
        .collect();

    if roots.is_empty() && seed_paths.is_empty() {
        events.push(json!({ "type": "error", "message": "No folders or paths provided" }));
        return events;
    }

    events.push(json!({ "type": "phase", "phase": "listing" }));

    let excluded_strings: Vec<String> = excluded.iter().map(js_string).collect();

    // listed = seedPaths? filter(regex) : listMediaFilesFromRoots(roots, {...})
    let listed: Vec<String> = if !seed_paths.is_empty() {
        seed_paths
            .iter()
            .filter(|fp| extension_regex.is_match(&fp.to_lowercase()))
            .cloned()
            .collect()
    } else {
        let classify = |file_path: &str| -> crate::services::zip_gallery::Classify {
            if extension_regex.is_match(&file_path.to_lowercase()) {
                crate::services::zip_gallery::Classify::Match
            } else {
                crate::services::zip_gallery::Classify::Skip
            }
        };
        let (files, _extras) = crate::services::zip_gallery::collect_media_files_from_roots(
            roots.clone(),
            &excluded_strings,
            &classify,
        );
        files
    };

    events.push(json!({
        "type": "progress",
        "phase": "statting",
        "processed": 0,
        "total": listed.len(),
    }));

    // Stat each listed path; a stat failure drops the file but still advances
    // the per-index progress cadence (index % 100 === 0 || last).
    let mut files: Vec<ScannedFile> = Vec::new();
    for (index, file_path) in listed.iter().enumerate() {
        if let Ok(meta) = std::fs::metadata(file_path) {
            files.push(ScannedFile {
                path: file_path.clone(),
                basename: win32_basename(file_path),
                filesize: meta.len() as i64,
            });
        }
        if index % 100 == 0 || index == listed.len().saturating_sub(1) {
            events.push(json!({
                "type": "progress",
                "phase": "statting",
                "processed": index + 1,
                "total": listed.len(),
                "current": file_path,
            }));
        }
    }

    // bySize (insertion-ordered) over the surviving files.
    let mut by_size: OrderedI64Map<usize> = OrderedI64Map::new();
    for (idx, file) in files.iter().enumerate() {
        by_size.push(file.filesize, idx);
    }

    // withinFolderSizeGroups = size groups with >1 member -> { filesize, paths }.
    let within_folder_size_groups: Vec<Value> = by_size
        .entries()
        .filter(|(_, group)| group.len() > 1)
        .map(|(filesize, group)| {
            let paths: Vec<Value> = group
                .iter()
                .map(|&i| Value::String(files[i].path.clone()))
                .collect();
            json!({ "filesize": filesize, "paths": paths })
        })
        .collect();

    events.push(json!({
        "type": "progress",
        "phase": "library_lookup",
        "processed": 0,
        "total": files.len(),
        "withinFolderGroups": within_folder_size_groups.len(),
    }));

    // Library indexes (only when a media type is selected).
    let mut library_by_size_basename: OrderedStrMap<LibHit> = OrderedStrMap::new();
    let mut library_by_oshash: OrderedStrMap<LibHit> = OrderedStrMap::new();

    if type_present {
        if let Some(id) = type_id_i64 {
            let rows = media::find_for_duplicate_scan_by_type(conn, id).unwrap_or_default();
            for row in rows {
                let row_path = row.path.clone().unwrap_or_default();
                // String(row.basename || path.basename(String(row.path || '')))
                let basename = match row.basename.as_deref() {
                    Some(b) if !b.is_empty() => b.to_string(),
                    _ => win32_basename(&row_path),
                };
                let filesize = row.filesize.unwrap_or(0.0);
                let key = size_basename_key(filesize, &basename);
                let hit = LibHit {
                    id: row.id,
                    path: row_path,
                };
                library_by_size_basename.push(key, hit.clone());

                let oshash = row.oshash.as_deref().unwrap_or("").trim().to_string();
                if !oshash.is_empty() {
                    library_by_oshash.push(oshash, hit);
                }
            }
        }
    }

    // candidateSet = selectDuplicateCandidatePaths(files, bySize, libraryBySizeBasename)
    let mut candidate_set: HashSet<String> = HashSet::new();
    for (_, group) in by_size.entries() {
        if group.len() > 1 {
            for &i in group {
                candidate_set.insert(files[i].path.clone());
            }
        }
    }
    for file in &files {
        let key = size_basename_key(file.filesize as f64, &file.basename);
        if let Some(hits) = library_by_size_basename.get(&key) {
            if hits.iter().any(|hit| !paths_equivalent(&hit.path, &file.path)) {
                candidate_set.insert(file.path.clone());
            }
        }
    }
    // candidates = files.filter(in candidateSet), preserving files order.
    let candidate_indices: Vec<usize> = files
        .iter()
        .enumerate()
        .filter(|(_, f)| candidate_set.contains(&f.path))
        .map(|(i, _)| i)
        .collect();
    let candidates_len = candidate_indices.len();

    events.push(json!({
        "type": "progress",
        "phase": "hashing",
        "processed": 0,
        "total": candidates_len,
        "candidates": candidates_len,
    }));

    let mut fingerprint_by_path: HashMap<String, (&'static str, String)> = HashMap::new();
    let mut in_library: Vec<Value> = Vec::new();

    for (index, &file_idx) in candidate_indices.iter().enumerate() {
        let path = files[file_idx].path.clone();
        let filesize = files[file_idx].filesize;
        let basename = files[file_idx].basename.clone();

        let fingerprint = compute_fingerprint(&path, filesize);

        if let Some((kind, value)) = &fingerprint {
            fingerprint_by_path.insert(path.clone(), (kind, value.clone()));

            if let Some(hits) = library_by_oshash.get(value) {
                for hit in hits {
                    if paths_equivalent(&hit.path, &path) {
                        continue;
                    }
                    in_library.push(json!({
                        "path": path,
                        "libraryPath": hit.path,
                        "libraryId": hit.id,
                        "parameter": "oshash",
                    }));
                }
            }
        }

        if !fingerprint_by_path.contains_key(&path) {
            let key = size_basename_key(filesize as f64, &basename);
            if let Some(hits) = library_by_size_basename.get(&key) {
                for hit in hits {
                    if paths_equivalent(&hit.path, &path) {
                        continue;
                    }
                    in_library.push(json!({
                        "path": path,
                        "libraryPath": hit.path,
                        "libraryId": hit.id,
                        "parameter": "basename_filesize",
                    }));
                }
            }
        }

        if index % 10 == 0 || index == candidates_len.saturating_sub(1) {
            events.push(json!({
                "type": "progress",
                "phase": "hashing",
                "processed": index + 1,
                "total": candidates_len,
                "current": path,
                "candidates": candidates_len,
                "inLibrary": in_library.len(),
            }));
        }
    }

    // withinFolderConfirmed = confirmWithinFolderByFingerprint(bySize, fingerprintByPath)
    let within_folder_confirmed = confirm_within_folder_by_fingerprint(&by_size, &files, &fingerprint_by_path);

    // uniqueInLibrary = dedupeInLibraryHits(inLibrary)
    let unique_in_library = dedupe_in_library_hits(in_library);

    events.push(json!({
        "type": "complete",
        "stopped": false,
        "total": files.len(),
        "candidates": candidates_len,
        "withinFolder": within_folder_confirmed,
        "withinFolderSizeGroups": within_folder_size_groups,
        "inLibrary": unique_in_library,
    }));

    events
}

/// `confirmWithinFolderByFingerprint(bySize, fingerprintByPath)`.
fn confirm_within_folder_by_fingerprint(
    by_size: &OrderedI64Map<usize>,
    files: &[ScannedFile],
    fingerprint_by_path: &HashMap<String, (&'static str, String)>,
) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();

    for (filesize, group) in by_size.entries() {
        if group.len() < 2 {
            continue;
        }

        let mut by_value: OrderedStrMap<String> = OrderedStrMap::new();
        let mut any_fingerprint = false;

        for &i in group {
            let path = &files[i].path;
            let fp = match fingerprint_by_path.get(path) {
                Some(fp) => fp,
                None => continue,
            };
            any_fingerprint = true;
            let map_key = format!("{}:{}", fp.0, fp.1);
            by_value.push(map_key, path.clone());
        }

        if any_fingerprint {
            for (map_key, paths) in by_value.entries() {
                if paths.len() < 2 {
                    continue;
                }
                // `${kind}:${value}`.split(':') -> [kind, value]
                let mut parts = map_key.splitn(2, ':');
                let kind = parts.next().unwrap_or("");
                let value = parts.next().unwrap_or("");
                let paths_json: Vec<Value> =
                    paths.iter().map(|p| Value::String(p.clone())).collect();
                out.push(json!({
                    "filesize": filesize,
                    "paths": paths_json,
                    "kind": kind,
                    "value": value,
                }));
            }
        } else {
            let paths_json: Vec<Value> = group
                .iter()
                .map(|&i| Value::String(files[i].path.clone()))
                .collect();
            out.push(json!({
                "filesize": filesize,
                "paths": paths_json,
            }));
        }
    }

    out
}

/// `dedupeInLibraryHits(inLibrary)` — keep the first hit per `${path}::${libraryId}`.
fn dedupe_in_library_hits(in_library: Vec<Value>) -> Vec<Value> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<Value> = Vec::new();
    for item in in_library {
        let path = item.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let library_id = item
            .get("libraryId")
            .and_then(|v| v.as_i64())
            .map(|n| n.to_string())
            .unwrap_or_default();
        let key = format!("{path}::{library_id}");
        if seen.insert(key) {
            out.push(item);
        }
    }
    out
}
