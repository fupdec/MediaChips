//! Port of the filesystem-existence checks behind the Task endpoints:
//!
//!   POST /api/Task/checkFileExists   -> { exists: bool }
//!   POST /api/Task/checkFilesExists  -> { results: { <originalPath>: bool } }
//!
//! Mirrors `api/controllers/tasks/TasksFile.controller.js` +
//! `api/services/checkFilesExist.js` + `resolveExistingPath`
//! (`api/services/contentHash.js`) + the zip-virtual helpers in
//! `api/services/zipVirtualPath.js` / `zipGallery.js`.
//!
//! Read-only (no `confirm=1` gate). Path normalization and the central-directory
//! zip reader are reused from `services::plugin_install`.

use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::services::plugin_install::{ext_name, normalize_media_path, read_zip_entries};
use crate::validation::order_like_js_object;

const ZIP_VIRTUAL_SEP: &str = "!/";

// ---------------------------------------------------------------------------
// Unicode helpers (`String.prototype.normalize`).
// ---------------------------------------------------------------------------

fn nfc(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    s.nfc().collect()
}

fn nfd(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    s.nfd().collect()
}

// ---------------------------------------------------------------------------
// Zip-virtual path helpers (`zipVirtualPath.js`).
// ---------------------------------------------------------------------------

/// `isZipFilePath(fp)` = `path.win32.extname(String(fp||'')).toLowerCase() === '.zip'`.
fn is_zip_file_path(fp: &str) -> bool {
    ext_name(fp).to_lowercase() == ".zip"
}

/// `isVirtualZipPath(fp)`: an `…!/…` path whose part before `!/` ends in `.zip`
/// (case-insensitive). The caller always passes a string.
fn is_virtual_zip_path(fp: &str) -> bool {
    let idx = match fp.find(ZIP_VIRTUAL_SEP) {
        Some(i) => i,
        None => return false,
    };
    // `idx <= 0` — `indexOf` is never negative here; 0 means a leading `!/`.
    if idx == 0 {
        return false;
    }
    let zip_part = fp[..idx].replace('\\', "/");
    // `/\.zip$/i.test(zipPart)` — JS `$` (no `m`) is the true end of string.
    zip_part.to_lowercase().ends_with(".zip")
}

/// `normalizeZipEntryName(n)` — forward slashes, no leading/trailing slash.
fn normalize_zip_entry_name(n: &str) -> String {
    n.replace('\\', "/")
        .trim_start_matches('/')
        .trim_end_matches('/')
        .to_string()
}

/// `path.win32.isAbsolute(raw)` for a `\`→`/`-converted input.
fn win32_is_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    if b.is_empty() {
        return false;
    }
    if b[0] == b'/' || b[0] == b'\\' {
        return true;
    }
    b[0].is_ascii_alphabetic() && b.len() > 2 && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\')
}

/// `isSafeZipEntryName(n)`.
fn is_safe_zip_entry_name(n: &str) -> bool {
    let raw = n.replace('\\', "/");
    if raw.is_empty() || raw.contains('\0') {
        return false;
    }
    if raw.starts_with('/') || win32_is_absolute(&raw) {
        return false;
    }
    // `/^[a-zA-Z]:/.test(raw)`
    let b = raw.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return false;
    }
    let normalized = normalize_zip_entry_name(n);
    if normalized.is_empty() {
        return false;
    }
    normalized
        .split('/')
        .all(|part| !part.is_empty() && part != "." && part != "..")
}

struct ParsedZip {
    zip_path: String,
    entry_name: String,
}

/// `parseVirtualZipPath(fp)` → `{ zipPath, entryName }` or `None`.
fn parse_virtual_zip_path(fp: &str) -> Option<ParsedZip> {
    if !is_virtual_zip_path(fp) {
        return None;
    }
    let idx = fp.find(ZIP_VIRTUAL_SEP)?;
    if idx == 0 {
        return None;
    }
    let zip_path = normalize_media_path(&fp[..idx]);
    let entry_name = normalize_zip_entry_name(&fp[idx + ZIP_VIRTUAL_SEP.len()..]);
    if zip_path.is_empty()
        || !is_zip_file_path(&zip_path)
        || entry_name.is_empty()
        || !is_safe_zip_entry_name(&entry_name)
    {
        return None;
    }
    Some(ParsedZip {
        zip_path,
        entry_name,
    })
}

// ---------------------------------------------------------------------------
// Existence checks.
// ---------------------------------------------------------------------------

/// `zipEntryExists(virtualPath)` — true when the entry resolves to a real,
/// non-directory, non-encrypted member of an existing `.zip`.
fn zip_entry_exists(virtual_path: &str) -> bool {
    let parsed = match parse_virtual_zip_path(virtual_path) {
        Some(p) => p,
        None => return false,
    };
    // `access(zipPath, F_OK)` — existence (follows symlinks, like `access`).
    if std::fs::metadata(&parsed.zip_path).is_err() {
        return false;
    }
    let bytes = match std::fs::read(&parsed.zip_path) {
        Ok(b) => b,
        Err(_) => return false,
    };
    // A central-directory read failure (incl. a malicious entry name) maps to the
    // JS try/catch that ultimately yields `false`.
    let entries = match read_zip_entries(&bytes) {
        Ok(e) => e,
        Err(_) => return false,
    };
    // `zip.entry(entryName)` — exact match against the raw stored name.
    match entries.iter().find(|e| e.name() == parsed.entry_name) {
        Some(e) => !e.is_directory() && !e.encrypted(),
        None => false,
    }
}

/// `pathVariants(p)` = unique of `[p, NFC(p), NFD(p)]` (empty for `""`).
fn path_variants(p: &str) -> Vec<String> {
    if p.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    for v in [p.to_string(), nfc(p), nfd(p)] {
        if !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

/// `isVirtualZipPath(fp)` on the raw controller path (used by `deleteFile`, which
/// checks the un-normalized `req.body.path`).
pub fn is_virtual_zip_path_raw(fp: &str) -> bool {
    is_virtual_zip_path(fp)
}

/// Outcome of `unlinkResolvedPath` (`api/services/localAssetCleanup.js`).
pub enum UnlinkOutcome {
    /// `resolveExistingPath` found a path and `unlink` succeeded → `true`.
    Deleted,
    /// `resolveExistingPath` returned null → `false`.
    NotFound,
    /// `unlink` threw (e.g. target is a directory); the message is `err.message`.
    Error(String),
}

/// `unlinkResolvedPath(filePath)` (`api/services/localAssetCleanup.js`):
///
/// ```js
/// const resolvedPath = await resolveExistingPath(filePath);
/// if (!resolvedPath) return false;
/// await fs.promises.unlink(resolvedPath);
/// return true;
/// ```
///
/// The caller passes the RAW (un-normalized) `req.body.path`, matching the
/// controller. An `unlink` failure surfaces as `Error` so the controller can map
/// it through `sendAsClientError`.
pub fn unlink_resolved_path(raw_path: &str) -> UnlinkOutcome {
    let resolved = match resolve_existing_path(raw_path) {
        Some(p) => p,
        None => return UnlinkOutcome::NotFound,
    };
    match std::fs::remove_file(&resolved) {
        Ok(()) => UnlinkOutcome::Deleted,
        Err(e) => UnlinkOutcome::Error(e.to_string()),
    }
}

/// `resolveExistingPath(pathToFile)` → the first existing variant, or `None`.
fn resolve_existing_path(path_to_file: &str) -> Option<String> {
    // Virtual ZIP paths are never real filesystem paths.
    if path_to_file.contains("!/") && is_virtual_zip_path(path_to_file) {
        return None;
    }
    for variant in path_variants(path_to_file) {
        if std::fs::metadata(&variant).is_ok() {
            return Some(variant);
        }
    }
    None
}

/// `checkFileExists` controller body: `exists` for one path.
pub fn check_file_exists(raw_path: &str) -> bool {
    let file_path = normalize_media_path(raw_path);
    if is_virtual_zip_path(&file_path) {
        return zip_entry_exists(&file_path);
    }
    if file_path.is_empty() {
        return false;
    }
    resolve_existing_path(&file_path).is_some()
}

/// `checkFilesExist(paths)` — dedup (first-occurrence), then `{ original: bool }`.
///
/// The input is already validated to 1..=100 non-empty strings, so the service's
/// `filter(string && len>0).slice(0,100)` is a no-op beyond the dedup. The result
/// object's key order follows V8's rule (array-index keys first, ascending; the
/// rest in insertion order) — the Node object is built in concurrent-completion
/// order, so a caller comparing to it must compare as a map, not byte-for-byte.
pub fn check_files_exist(paths: &[String]) -> Map<String, Value> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut unique: Vec<&String> = Vec::new();
    for p in paths.iter().take(100) {
        if p.is_empty() {
            continue;
        }
        if seen.insert(p.as_str()) {
            unique.push(p);
        }
    }
    let mut results = Map::new();
    for p in unique {
        let normalized = normalize_media_path(p);
        let exists = if is_virtual_zip_path(&normalized) {
            zip_entry_exists(&normalized)
        } else if normalized.is_empty() {
            false
        } else {
            resolve_existing_path(&normalized).is_some()
        };
        results.insert(p.clone(), Value::Bool(exists));
    }
    order_like_js_object(results)
}
