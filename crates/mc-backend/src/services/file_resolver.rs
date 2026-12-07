//! Media file resolver — a functional port of `app/server/fileResolver.ts`
//! (`resolveFilePath` + `getStreamContentType`) for the live ("cableado") model.
//!
//! The Node resolver turns a media row's *stored* `path` into an on-disk absolute
//! path. It tries, in order:
//!   1. the `pathVariants` (NFC/NFD) of the `normalizeMediaPath`d value, each
//!      tested with `existsSync`;
//!   2. the normalized path itself, if it is absolute and exists;
//!   3. library-relative candidates (`<db>/media/…`, `<db>/…`, `<db>/meta/…`)
//!      for the *active* database, then for every other configured database.
//!
//! The cableado backend tracks a single active library (see `runtime`), so the
//! multi-database fallback loop collapses to the active library's folder — the
//! branch Node checks first anyway. The per-process resolve cache is a pure
//! optimization and is omitted (the result is identical without it).

use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Value};

use crate::paths::{normalize_media_path, path_variants, win32_is_absolute, win32_join};
use crate::runtime;
use crate::validation::js_extname;

/// `STREAM_MIME_TYPES[extname(filePath).toLowerCase()] || 'application/octet-stream'`.
pub fn stream_content_type(file_path: &str) -> &'static str {
    let ext = js_extname(file_path).to_lowercase();
    match ext.as_str() {
        ".mp4" | ".m4v" => "video/mp4",
        ".webm" => "video/webm",
        ".ogv" => "video/ogg",
        ".ogg" => "audio/ogg",
        ".mkv" => "video/x-matroska",
        ".avi" => "video/x-msvideo",
        ".mov" => "video/quicktime",
        ".mp3" => "audio/mpeg",
        ".wav" => "audio/wav",
        ".flac" => "audio/flac",
        ".m4a" => "audio/mp4",
        ".aac" => "audio/aac",
        ".opus" => "audio/opus",
        ".wma" => "audio/x-ms-wma",
        _ => "application/octet-stream",
    }
}

/// First candidate that exists on disk (`resolveExistingPath`).
fn resolve_existing_path(candidates: &[String]) -> Option<String> {
    candidates
        .iter()
        .find(|c| Path::new(c.as_str()).exists())
        .cloned()
}

/// `cleanPath = normalizedPath.replace(/^\/+/, '').replace(/^.*(?:databases|
/// app_storage)[\\/]+[a-f0-9]{12}[\\/]+/i, '')` from `buildDbRelativeCandidates`:
/// drop any leading forward slashes, then strip everything up to and including a
/// `databases/<12-hex-id>/` or `app_storage/<12-hex-id>/` prefix (first match).
fn clean_db_relative(normalized_path: &str) -> String {
    let no_lead = normalized_path.trim_start_matches('/');
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)^.*(?:databases|app_storage)[\\/]+[a-f0-9]{12}[\\/]+").unwrap()
    });
    // JS `.replace(regex, '')` without the global flag replaces the first match
    // only; the pattern is `^`-anchored, so there is at most one.
    re.replace(no_lead, "").into_owned()
}

/// `buildDbRelativeCandidates(databasesPath, dbId, normalizedPath)` for the
/// active library. `path.join(databasesPath, dbId, …)` equals
/// `path.join(<library folder>, …)` because the folder *is* `databasesPath/dbId`.
fn build_db_relative_candidates(folder: &str, normalized_path: &str) -> Vec<String> {
    let clean = clean_db_relative(normalized_path);
    vec![
        win32_join(&[folder, "media", &clean]),
        win32_join(&[folder, &clean]),
        win32_join(&[folder, "meta", &clean]),
    ]
}

/// `resolveFilePath(filePath)` — resolve a stored media path to an existing
/// on-disk absolute path, or `None` if nothing matches.
pub fn resolve_file_path(file_path: &str) -> Option<String> {
    if file_path.is_empty() {
        return None;
    }
    let normalized = normalize_media_path(file_path);

    // 1. Direct NFC/NFD variants.
    if let Some(m) = resolve_existing_path(&path_variants(&normalized)) {
        return Some(m);
    }

    // 2. The absolute normalized path itself.
    if win32_is_absolute(&normalized) && Path::new(&normalized).exists() {
        return Some(normalized);
    }

    // 3. Library-relative candidates for the active database.
    if let Some((_id, folder)) = runtime::active_db_identity() {
        let cands = build_db_relative_candidates(&folder, &normalized);
        if let Some(m) = resolve_existing_path(&cands) {
            return Some(m);
        }
    }

    None
}

/// Variant-aware `resolveExistingPath(candidates)` from
/// `api/services/activeDbFileResolver.ts`: for each candidate, try every
/// `pathVariants(candidate)` (NFC/NFD) and return the first that exists.
fn resolve_existing_path_variants(candidates: &[String]) -> Option<String> {
    for candidate in candidates {
        for variant in path_variants(candidate) {
            if Path::new(&variant).exists() {
                return Some(variant);
            }
        }
    }
    None
}

/// `resolveActiveDbFilePath(filePath, dbPath)` — the controller-side resolver
/// used by the ffmpeg thumbnail endpoints. It takes an explicit library folder
/// (`dbPath`) rather than the runtime active library, and applies NFC/NFD
/// variants at every candidate. The per-process resolve cache is a pure
/// optimization and is omitted (identical result).
pub fn resolve_active_db_file_path(file_path: &str, db_path: Option<&str>) -> Option<String> {
    if file_path.is_empty() {
        return None;
    }
    let normalized = normalize_media_path(file_path);

    // directMatch = resolveExistingPath(pathVariants(normalizedPath))
    if let Some(m) = resolve_existing_path_variants(&path_variants(&normalized)) {
        return Some(m);
    }

    if win32_is_absolute(&normalized) && Path::new(&normalized).exists() {
        return Some(normalized);
    }

    let db_path = match db_path {
        Some(p) if !p.is_empty() => p,
        _ => return None,
    };

    let clean = clean_db_relative(&normalized);
    let candidates = vec![
        win32_join(&[db_path, "media", &clean]),
        win32_join(&[db_path, &clean]),
        win32_join(&[db_path, "meta", &clean]),
        win32_join(&[db_path, "media", &normalized]),
        win32_join(&[db_path, &normalized]),
    ];
    resolve_existing_path_variants(&candidates)
}

/// `/api/resolve-path` per-database existence results. The Node route loops over
/// `config.databases` and, for each library whose `media/…`, `…`, or `meta/…`
/// candidate exists, pushes `{ databaseId, databaseName, active, exists:true }`
/// (one entry per existing candidate). The cableado backend tracks a single
/// active library, so the loop collapses to it; `databaseName` falls back to the
/// library id (its folder name), the only name available without the Node
/// `config` file.
pub fn resolve_path_results(file_path: &str) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    if file_path.is_empty() {
        return out;
    }
    let normalized = normalize_media_path(file_path);
    if let Some((id, folder)) = runtime::active_db_identity() {
        for cand in build_db_relative_candidates(&folder, &normalized) {
            if Path::new(&cand).exists() {
                out.push(json!({
                    "databaseId": id,
                    "databaseName": id,
                    "active": true,
                    "exists": true,
                }));
            }
        }
    }
    out
}
