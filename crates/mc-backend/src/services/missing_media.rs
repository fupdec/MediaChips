//! Port of the `missingMediaFinder` family (BD + filesystem, no ffmpeg/sharp/ML):
//!
//!   GET  /api/Task/missingMediaStatus     -> getMissingMediaStatus
//!   POST /api/Task/streamFindMissingMedia -> iterateMissingMediaSearch (NDJSON)
//!   POST /api/Task/relinkMissingMedia     -> relink by { matches }
//!
//! Source: `api/services/missingMediaFinder.ts`, `missingMediaExistScan.ts`,
//! `missingMediaMatch.ts`, `mediaFileWalk.ts`, `api/utils/mediaExtensions.ts`,
//! `shared/mediaPath.ts`, and the `TasksMaintenance.controller.ts` handlers.
//!
//! The migration shim's `shouldStop()` is always false, so the stopped branches
//! never fire. The NDJSON stream is produced as a buffered `Vec<Value>` (every
//! event built up front), matching the backfill streams' convention.

use std::collections::{HashMap, HashSet};

use regex::Regex;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::paths::{win32_basename, win32_resolve};
use crate::repositories::{media, media_types};
use crate::services::oshash_backfill::{compute_oshash, resolve_existing_path};
use crate::services::zip_gallery::{self, Classify};

// ---------------------------------------------------------------------------
// Small JS coercion helpers.
// ---------------------------------------------------------------------------

/// JS truthiness: `false` for `null`, `false`, `0`/`NaN`, and `""`.
fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `String(value)` for the scalar forms that appear here (folder entries and
/// path fields are strings in practice; arrays/objects are coerced to "" since
/// they can never name a real folder/file).
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Array(_) | Value::Object(_) => String::new(),
    }
}

/// `Number(value)` restricted to a finite integer `i64` (the id used in the
/// `WHERE id = ?` update). `None` when no integer row can match.
fn number_to_i64(v: &Value) -> Option<i64> {
    let n = match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::Null => Some(0.0),
        _ => None,
    }?;
    if n.is_finite() && n.fract() == 0.0 && n >= i64::MIN as f64 && n <= i64::MAX as f64 {
        Some(n as i64)
    } else {
        None
    }
}

/// `Number(item.filesize) || 0`, kept only when it is a non-negative integer —
/// the only shape that can equal an on-disk byte length. A fractional/NaN value
/// contributes no usable size key (it can never match a real file), matching the
/// finder's behaviour where such a size simply never gates a walked file in.
fn coerce_size(filesize: Option<f64>) -> Option<u64> {
    let n = filesize.unwrap_or(0.0);
    let n = if n.is_nan() { 0.0 } else { n };
    if n.is_finite() && n >= 0.0 && n.fract() == 0.0 && n <= u64::MAX as f64 {
        Some(n as u64)
    } else {
        None
    }
}

/// `Boolean(item.oshash)` — a non-empty oshash string.
fn has_oshash(row: &media::MissingScanRow) -> bool {
    row.oshash.as_deref().map(|s| !s.is_empty()).unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Existence check (`fileExists` / `collectMissingMediaByPathExist`).
// ---------------------------------------------------------------------------

/// `fileExists(pathToFile)` (api/services/contentHash.ts): a virtual-zip path
/// exists iff its entry exists (`zipEntryExists`); otherwise it exists iff
/// `resolveExistingPath` finds a real path variant.
fn file_exists(path: &str) -> bool {
    if path.contains("!/") && zip_gallery::is_virtual_zip_path(path) {
        return zip_gallery::zip_entry_exists(path);
    }
    resolve_existing_path(path).is_some()
}

/// `collectMissingMediaByPathExist(items)`: library rows whose paths no longer
/// exist on disk, preserving input order. The concurrency in Node has no bearing
/// on the result (independent checks, order-preserving filter), so this is a
/// sequential filter.
fn collect_missing_media_by_path_exist(
    items: Vec<media::MissingScanRow>,
) -> Vec<media::MissingScanRow> {
    items
        .into_iter()
        .filter(|item| {
            // `const filePath = String(item?.path || '')`; empty path → not
            // checked → treated as missing.
            if item.path.is_empty() {
                true
            } else {
                !file_exists(&item.path)
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// GET /api/Task/missingMediaStatus
// ---------------------------------------------------------------------------

/// `getMissingMediaStatus(db, { full })`.
pub fn get_missing_media_status(conn: &Connection, full: bool) -> rusqlite::Result<Value> {
    let total = media::count_all(conn)?;

    if !full {
        return Ok(json!({
            "total": total,
            "missing": Value::Null,
            "withHash": Value::Null,
            "withoutHash": Value::Null,
        }));
    }

    let all = media::find_all_for_missing_scan_ordered_by_id(conn)?;
    let missing = collect_missing_media_by_path_exist(all);
    let with_hash = missing.iter().filter(|i| has_oshash(i)).count();
    let without_hash = missing.len() - with_hash;

    Ok(json!({
        "total": total,
        "missing": missing.len(),
        "withHash": with_hash,
        "withoutHash": without_hash,
    }))
}

// ---------------------------------------------------------------------------
// Match indexes (`buildMissingIndexes` / `pickWeakCandidate`).
// ---------------------------------------------------------------------------

struct MissingIndexes {
    by_oshash: HashMap<String, Vec<usize>>,
    by_size_no_hash: HashMap<u64, Vec<usize>>,
    target_sizes: HashSet<u64>,
}

fn build_missing_indexes(missing: &[media::MissingScanRow]) -> MissingIndexes {
    let mut by_oshash: HashMap<String, Vec<usize>> = HashMap::new();
    let mut by_size_no_hash: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut target_sizes: HashSet<u64> = HashSet::new();

    for (idx, item) in missing.iter().enumerate() {
        if let Some(size) = coerce_size(item.filesize) {
            target_sizes.insert(size);
        }
        if has_oshash(item) {
            let key = item.oshash.clone().unwrap_or_default();
            by_oshash.entry(key).or_default().push(idx);
            continue;
        }
        if let Some(size) = coerce_size(item.filesize) {
            by_size_no_hash.entry(size).or_default().push(idx);
        }
    }

    MissingIndexes {
        by_oshash,
        by_size_no_hash,
        target_sizes,
    }
}

/// `pickWeakCandidate(candidates, foundPath)`: prefer a unique basename match
/// when several weak candidates exist.
fn pick_weak_candidate(
    missing: &[media::MissingScanRow],
    candidates: &[usize],
    found_path: &str,
) -> Option<usize> {
    if candidates.is_empty() {
        return None;
    }
    if candidates.len() == 1 {
        return Some(candidates[0]);
    }
    let found_basename = win32_basename(found_path).to_lowercase();
    let basename_matches: Vec<usize> = candidates
        .iter()
        .copied()
        .filter(|&i| win32_basename(&missing[i].path).to_lowercase() == found_basename)
        .collect();
    if basename_matches.len() == 1 {
        Some(basename_matches[0])
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Extension regex (`buildExtensionRegexFromMediaTypes`).
// ---------------------------------------------------------------------------

fn escape_regex_part(ext: &str) -> String {
    let mut out = String::new();
    for ch in ext.chars() {
        if matches!(
            ch,
            '.' | '*' | '+' | '?' | '^' | '$' | '{' | '}' | '(' | ')' | '|' | '[' | ']' | '\\'
        ) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// `parseMediaExtensions(value)` for a media-type `extensions` string: split on
/// `,`, trim, lowercase, drop one leading dot, filter empties.
pub(crate) fn parse_media_extensions(value: Option<&str>) -> Vec<String> {
    match value {
        Some(s) if !s.trim().is_empty() => s
            .split(',')
            .map(|item| {
                let t = item.trim().to_lowercase();
                t.strip_prefix('.').map(|x| x.to_string()).unwrap_or(t)
            })
            .filter(|x| !x.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

/// `buildExtensionRegexFromParts(parts)` → `/\.(a|b)$/i`, or `/\.[^./\\]+$/i`
/// when there are no parts. Tested against the lowercased path.
pub(crate) fn build_extension_regex_from_parts(parts: &[String]) -> Regex {
    let escaped: Vec<String> = parts
        .iter()
        .map(|p| escape_regex_part(p))
        .filter(|p| !p.is_empty())
        .collect();
    if escaped.is_empty() {
        return Regex::new(r"(?i)\.[^./\\]+$").unwrap();
    }
    Regex::new(&format!(r"(?i)\.({})$", escaped.join("|"))).unwrap()
}

/// `buildExtensionRegexFromMediaTypes(mediaTypes)`.
fn build_extension_regex_from_media_types(media_types: &Value) -> Regex {
    let mut seen: HashSet<String> = HashSet::new();
    let mut parts: Vec<String> = Vec::new();
    if let Some(arr) = media_types.as_array() {
        for mt in arr {
            let ext = mt.get("extensions").and_then(|v| v.as_str());
            for p in parse_media_extensions(ext) {
                if seen.insert(p.clone()) {
                    parts.push(p);
                }
            }
        }
    }
    build_extension_regex_from_parts(&parts)
}

// ---------------------------------------------------------------------------
// POST /api/Task/streamFindMissingMedia
// ---------------------------------------------------------------------------

const FIND_ERROR_MESSAGE: &str = "Some error occurred while searching for missing media.";

fn scanning_progress(
    scanned: i64,
    size_matched: i64,
    missing: usize,
    matched: usize,
    current: &str,
) -> Value {
    json!({
        "type": "progress",
        "phase": "scanning",
        "scanned": scanned,
        "sizeMatched": size_matched,
        "missing": missing,
        "matched": matched,
        "current": current,
    })
}

/// `computeOshashForPath(filePath)`: resolve the real variant then hash it; the
/// finder swallows any throw, so a failure yields `None`.
fn compute_oshash_for_path(file_path: &str) -> Option<String> {
    let resolved = resolve_existing_path(file_path)?;
    compute_oshash(&resolved).ok()
}

/// `iterateMissingMediaSearch(db, { folders })` as a buffered NDJSON event list.
pub fn iterate_missing_media_search(conn: &Connection, folders: &[Value]) -> Vec<Value> {
    let mut events: Vec<Value> = Vec::new();

    // rootDirs = folders.map(f => path.resolve(String(f))).filter(Boolean)
    let root_dirs: Vec<String> = folders
        .iter()
        .map(|f| {
            let s = js_string(f);
            win32_resolve(&[&s])
        })
        .filter(|s| !s.is_empty())
        .collect();

    if root_dirs.is_empty() {
        events.push(json!({ "type": "error", "message": "No folders provided" }));
        return events;
    }

    events.push(json!({ "type": "phase", "phase": "loading_missing" }));

    let all_media = match media::find_all_for_missing_scan_ordered_by_id(conn) {
        Ok(v) => v,
        Err(_) => {
            events.push(json!({ "type": "error", "message": FIND_ERROR_MESSAGE }));
            return events;
        }
    };

    let total = all_media.len();
    let exist_chunk_size = 200usize;
    let mut missing_media: Vec<media::MissingScanRow> = Vec::new();
    let mut processed = 0usize;
    let mut all_iter = all_media.into_iter();

    loop {
        let chunk: Vec<media::MissingScanRow> = all_iter.by_ref().take(exist_chunk_size).collect();
        if chunk.is_empty() {
            break;
        }
        let chunk_len = chunk.len();
        for row in chunk {
            let exists = if row.path.is_empty() {
                false
            } else {
                file_exists(&row.path)
            };
            if !exists {
                missing_media.push(row);
            }
        }
        processed = (processed + chunk_len).min(total);
        events.push(json!({
            "type": "progress",
            "phase": "loading_missing",
            "processed": processed,
            "total": total,
            "missing": missing_media.len(),
            "matched": 0,
        }));
    }

    if missing_media.is_empty() {
        events.push(json!({
            "type": "complete",
            "scanned": 0,
            "matched": 0,
            "matches": [],
            "missing": 0,
        }));
        return events;
    }

    let media_types = media_types::find_all(conn).unwrap_or_else(|_| Value::Array(Vec::new()));
    let indexes = build_missing_indexes(&missing_media);
    let extension_regex = build_extension_regex_from_media_types(&media_types);
    let known_paths: HashSet<String> = media::find_paths(conn)
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.to_lowercase())
        .collect();

    let mut matched_media_ids: HashSet<i64> = HashSet::new();
    let mut matches: Vec<Value> = Vec::new();
    let mut scanned: i64 = 0;
    let mut size_matched: i64 = 0;

    events.push(json!({
        "type": "progress",
        "phase": "scanning",
        "scanned": scanned,
        "missing": missing_media.len(),
        "matched": 0,
        "current": root_dirs[0],
    }));

    // walkMatchedMediaFiles yields matched files in the same DFS order that
    // collectMediaFilesFromRoots pushes them (LIFO dir stack, readdir order),
    // so the collected `files` list is the exact yield sequence.
    let classify = |file_path: &str| -> Classify {
        if extension_regex.is_match(&file_path.to_lowercase()) {
            Classify::Match
        } else {
            Classify::Skip
        }
    };
    let (walked_files, _extras) =
        zip_gallery::collect_media_files_from_roots(root_dirs.clone(), &[], &classify);

    for file_path in walked_files {
        scanned += 1;

        if known_paths.contains(&file_path.to_lowercase()) {
            if scanned % 100 == 0 {
                events.push(scanning_progress(
                    scanned,
                    size_matched,
                    missing_media.len(),
                    matches.len(),
                    &file_path,
                ));
            }
            continue;
        }

        let filesize = match std::fs::metadata(&file_path) {
            Ok(m) => m.len(),
            Err(_) => continue,
        };

        if !indexes.target_sizes.contains(&filesize) {
            if scanned % 100 == 0 {
                events.push(scanning_progress(
                    scanned,
                    size_matched,
                    missing_media.len(),
                    matches.len(),
                    &file_path,
                ));
            }
            continue;
        }

        size_matched += 1;

        let mut oshash: Option<String> = None;
        if !indexes.by_oshash.is_empty() {
            oshash = compute_oshash_for_path(&file_path);
        }

        let mut matched_idx: Option<usize> = None;
        let mut confidence: Option<&str> = None;

        if let Some(ref h) = oshash {
            if let Some(cands) = indexes.by_oshash.get(h) {
                let candidates: Vec<usize> = cands
                    .iter()
                    .copied()
                    .filter(|&i| !matched_media_ids.contains(&missing_media[i].id))
                    .collect();
                if candidates.len() == 1 {
                    matched_idx = Some(candidates[0]);
                    confidence = Some("oshash");
                } else if candidates.len() > 1 {
                    if let Some(w) = pick_weak_candidate(&missing_media, &candidates, &file_path) {
                        matched_idx = Some(w);
                        confidence = Some("oshash");
                    }
                }
            }
        }

        if matched_idx.is_none() {
            if let Some(cands) = indexes.by_size_no_hash.get(&filesize) {
                let candidates: Vec<usize> = cands
                    .iter()
                    .copied()
                    .filter(|&i| !matched_media_ids.contains(&missing_media[i].id))
                    .collect();
                if let Some(w) = pick_weak_candidate(&missing_media, &candidates, &file_path) {
                    matched_idx = Some(w);
                    confidence = Some("size");
                }
            }
        }

        if let Some(mi) = matched_idx {
            let id = missing_media[mi].id;
            if !matched_media_ids.contains(&id) {
                matched_media_ids.insert(id);

                // oshash || match.oshash || null
                let out_oshash = oshash
                    .clone()
                    .filter(|s| !s.is_empty())
                    .or_else(|| missing_media[mi].oshash.clone().filter(|s| !s.is_empty()));

                let match_item = json!({
                    "id": id,
                    "oldPath": missing_media[mi].path,
                    "newPath": file_path,
                    "confidence": confidence,
                    "oshash": out_oshash,
                });

                matches.push(match_item.clone());

                events.push(json!({
                    "type": "match",
                    "match": match_item,
                    "scanned": scanned,
                    "matched": matches.len(),
                }));
            }
        }

        if scanned % 20 == 0 || matched_idx.is_some() {
            events.push(scanning_progress(
                scanned,
                size_matched,
                missing_media.len(),
                matches.len(),
                &file_path,
            ));
        }
    }

    events.push(json!({
        "type": "complete",
        "scanned": scanned,
        "sizeMatched": size_matched,
        "matched": matches.len(),
        "matches": matches,
        "missing": missing_media.len(),
        "stopped": false,
    }));

    events
}

// ---------------------------------------------------------------------------
// POST /api/Task/relinkMissingMedia
// ---------------------------------------------------------------------------

struct ParsedPath {
    path: String,
    basename: String,
    name: String,
    ext: String,
}

/// `parseMediaFilePath(filePath)` (shared/mediaPath.ts). `path` is the raw
/// string; the separator is the last `/` or `\`; the extension keeps its dot and
/// a leading-dot name has none.
fn parse_media_file_path(file_path: &str) -> ParsedPath {
    let sep = match (file_path.rfind('/'), file_path.rfind('\\')) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    let basename = match sep {
        Some(i) => &file_path[i + 1..],
        None => file_path,
    };
    let (name, ext) = match basename.rfind('.') {
        Some(d) if d > 0 => (basename[..d].to_string(), basename[d..].to_string()),
        _ => (basename.to_string(), String::new()),
    };
    ParsedPath {
        path: file_path.to_string(),
        basename: basename.to_string(),
        name,
        ext,
    }
}

/// `item.newPath || item.path` → the first truthy of the two.
fn first_truthy(a: Option<&Value>, b: Option<&Value>) -> Option<Value> {
    if let Some(v) = a {
        if js_truthy(v) {
            return Some(v.clone());
        }
    }
    if let Some(v) = b {
        if js_truthy(v) {
            return Some(v.clone());
        }
    }
    None
}

/// `relinkMissingMedia` controller body: for each `{ matches }` item with a
/// truthy `newPath||path` and a truthy `id`, update the row's path fields
/// (silent) and count it. An unbindable value surfaces as the controller's 500.
pub fn relink_missing_media(conn: &Connection, body: &[u8]) -> Result<i64, String> {
    let parsed: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let matches = parsed
        .get("matches")
        .and_then(|m| m.as_array())
        .cloned()
        .unwrap_or_default();

    let mut updated: i64 = 0;

    for item in &matches {
        // const filePath = item.newPath || item.path
        let file_path_value = match first_truthy(item.get("newPath"), item.get("path")) {
            Some(v) => v,
            None => continue,
        };
        // const mediaId = item.id; if (!filePath || !mediaId) continue
        let media_id_value = item.get("id").cloned().unwrap_or(Value::Null);
        if !js_truthy(&media_id_value) {
            continue;
        }

        let file_path = js_string(&file_path_value);
        let parsed_path = parse_media_file_path(&file_path);

        let mut data: Map<String, Value> = Map::new();
        data.insert("path".into(), Value::String(parsed_path.path));
        data.insert("basename".into(), Value::String(parsed_path.basename));
        data.insert("name".into(), Value::String(parsed_path.name));
        data.insert("ext".into(), Value::String(parsed_path.ext));
        if let Some(osh) = item.get("oshash") {
            if js_truthy(osh) {
                data.insert("oshash".into(), osh.clone());
            }
        }

        // mediaRepo.updateById(Number(mediaId), data, { silent: true })
        if let Some(id) = number_to_i64(&media_id_value) {
            media::update_by_id(conn, id, &data, true)?;
        }
        updated += 1;
    }

    Ok(updated)
}
