//! Risk assessment for adding a watched folder — a faithful port of
//! `api/services/watchFolderRisk.ts` (+ `api/utils/watchPathHints.ts`). Grades
//! the file count under a folder against a per-platform soft limit.
//!
//! Float parity: the response `ratio` is a raw `f64` (`fileCount / safeLimit`).
//! It is serialized with `ryu-js` (ECMAScript `Number::toString`) as a
//! `RawValue`, so the bytes match V8's `JSON.stringify` (e.g. `0` for an integral
//! ratio, V8-shortest for a fraction). The controller emits the string via
//! `http::send_ok_raw`.
//!
//! Traversal faithfulness:
//!  * DFS over a stack (`Vec::pop`, LIFO like Node's `queue.pop()`); traversal
//!    order does not affect the file/dir totals.
//!  * Entries whose name starts with `.` are skipped; excluded subtrees are
//!    pruned via `isPathUnderExcluded`.
//!  * Directory read errors are swallowed (fail-soft per directory), matching the
//!    Node `try { readdir } catch { continue }`.
//!  * Child paths are joined with `path.win32.join` (`paths::win32_join`), which
//!    does NOT apply Unicode NFC — so the scan keys the exact on-disk names and
//!    never under-counts an NFD-stored entry.
//!  * `DirEntry::file_type()` reports the entry's own type without following a
//!    symlink, exactly like Node's `Dirent.isDirectory()/isFile()`; symlinks are
//!    counted as neither.
//!
//! Divergence (documented, excluded from parity):
//!  * `detectDiskKind` already returns `'unknown'` on win32 / linux in Node (only
//!    darwin shells out to `diskutil`). The darwin `diskutil` probe is NOT ported;
//!    on the Windows target the kind is always `'unknown'`, so `hddFactorApplied`
//!    is always false and the HDD half-limit branch of `resolveWatchLimit` is
//!    unreachable. `detect_disk_kind` therefore returns `"unknown"`
//!    unconditionally.
//!  * The controller-level fail-open catch (`limit: 1`, `usePolling: false`) is
//!    unreachable: `assessWatchFolderRisk` wraps every path in its own try/catch
//!    and never throws, and `normalizeMediaPath` / `normalizeExcludedPaths` do not
//!    throw for string input. It is not reproduced.

use serde::Serialize;
use serde_json::value::RawValue;

use crate::paths::{normalize_media_path, win32_join};
use crate::repositories::watched_folders::is_path_under_excluded;

/// `PLATFORM_LIMIT_NATIVE` — per-platform soft file-count ceiling.
const LIMIT_NATIVE_DARWIN: i64 = 40000;
const LIMIT_NATIVE_WIN32: i64 = 20000;
const LIMIT_NATIVE_LINUX: i64 = 8192;
/// `PLATFORM_LIMIT_POLLING`.
const LIMIT_POLLING: i64 = 5000;
/// `DARWIN_YELLOW_FLOOR`: on darwin a count ≥ this can never grade green.
const DARWIN_YELLOW_FLOOR: i64 = 4096;
/// Grade ratio thresholds.
const GRADE_GREEN_MAX: f64 = 0.25;
const GRADE_YELLOW_MAX: f64 = 0.75;

/// `process.platform`, mapped from Rust's `std::env::consts::OS`.
fn current_platform() -> &'static str {
    match std::env::consts::OS {
        "windows" => "win32",
        "macos" => "darwin",
        "linux" => "linux",
        other => other,
    }
}

/// `platformNativeLimit(platform)` — `PLATFORM_LIMIT_NATIVE[platform] ?? linux`.
fn platform_native_limit(platform: &str) -> i64 {
    match platform {
        "darwin" => LIMIT_NATIVE_DARWIN,
        "win32" => LIMIT_NATIVE_WIN32,
        "linux" => LIMIT_NATIVE_LINUX,
        _ => LIMIT_NATIVE_LINUX,
    }
}

/// `resolveWatchLimit({ usePolling, diskKind })` for the given platform.
fn resolve_watch_limit(use_polling: bool, disk_kind: &str, platform: &str) -> i64 {
    let mut limit = if use_polling {
        LIMIT_POLLING
    } else {
        platform_native_limit(platform)
    };
    if disk_kind == "hdd" {
        // `Math.max(1, Math.floor(limit * 0.5))`.
        limit = ((limit as f64) * 0.5).floor().max(1.0) as i64;
    }
    limit
}

/// `gradeWatchFolderRisk(fileCount, limit, platform)` -> (ratio, grade).
fn grade_watch_folder_risk(file_count: i64, limit: i64, platform: &str) -> (f64, &'static str) {
    let safe_limit = limit.max(1);
    let ratio = file_count as f64 / safe_limit as f64;
    if platform == "darwin" && file_count >= DARWIN_YELLOW_FLOOR && ratio < GRADE_GREEN_MAX {
        return (ratio, "yellow");
    }
    if ratio < GRADE_GREEN_MAX {
        return (ratio, "green");
    }
    if ratio < GRADE_YELLOW_MAX {
        return (ratio, "yellow");
    }
    (ratio, "red")
}

/// `isMountedVolumePath(folderPath)`: `/^\/Volumes\//i` on the slash-normalized
/// path.
fn is_mounted_volume_path(folder_path: &str) -> bool {
    let normalized = folder_path.replace('\\', "/");
    let b = normalized.as_bytes();
    b.len() >= 9 && b[0] == b'/' && b[1..9].eq_ignore_ascii_case(b"Volumes/")
}

/// `isUncPath(folderPath)`: `\\server\share` (`/^\\\\[^\\]+\\/`) or `//server/share`
/// (`/^\/\/[^/]+\//` on the slash-normalized form). `\` and `/` are ASCII, so the
/// byte indices below always land on char boundaries.
fn is_unc_path(folder_path: &str) -> bool {
    fn unc_with(bytes: &[u8], sep: u8) -> bool {
        if bytes.len() < 3 || bytes[0] != sep || bytes[1] != sep {
            return false;
        }
        let mut i = 2usize;
        while i < bytes.len() && bytes[i] != sep {
            i += 1;
        }
        // one+ non-sep chars (i > 2) then a separator.
        i > 2 && i < bytes.len() && bytes[i] == sep
    }
    if unc_with(folder_path.as_bytes(), b'\\') {
        return true;
    }
    let slashed = folder_path.replace('\\', "/");
    unc_with(slashed.as_bytes(), b'/')
}

/// `needsPollingForPath(folderPath)`.
fn needs_polling_for_path(folder_path: &str, platform: &str) -> bool {
    if is_unc_path(folder_path) {
        return true;
    }
    if platform == "darwin" && is_mounted_volume_path(folder_path) {
        return true;
    }
    false
}

/// `detectDiskKind(folderPath)` — see the module divergence note: always
/// `"unknown"` on the Windows target (the darwin `diskutil` probe is not ported).
fn detect_disk_kind(_folder_path: &str) -> &'static str {
    "unknown"
}

/// `countFilesUnderFolder(rootPath, excludedPaths)`: a stack DFS skipping dotfiles
/// and excluded subtrees, re-normalizing the root and excludes (idempotent).
fn count_files_under_folder(root_path: &str, excluded_paths: &[String]) -> (i64, i64) {
    let root = {
        let n = normalize_media_path(root_path);
        if n.is_empty() {
            root_path.to_string()
        } else {
            n
        }
    };
    let excluded: Vec<String> = excluded_paths
        .iter()
        .map(|s| normalize_media_path(s))
        .filter(|s| !s.is_empty())
        .collect();

    let mut file_count: i64 = 0;
    let mut dir_count: i64 = 0;
    let mut queue: Vec<String> = vec![root.clone()];
    while let Some(current) = queue.pop() {
        if is_path_under_excluded(&current, &excluded) && current != root {
            continue;
        }
        let entries = match std::fs::read_dir(&current) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') {
                continue;
            }
            let full = win32_join(&[current.as_str(), name.as_ref()]);
            if is_path_under_excluded(&full, &excluded) {
                continue;
            }
            match entry.file_type() {
                Ok(ft) if ft.is_dir() => {
                    dir_count += 1;
                    queue.push(full);
                }
                Ok(ft) if ft.is_file() => {
                    file_count += 1;
                }
                _ => {}
            }
        }
    }
    (file_count, dir_count)
}

/// ECMAScript `Number::toString` via ryu-js. `ratio` is always finite.
fn ecma_f64(x: f64) -> String {
    let mut buf = ryu_js::Buffer::new();
    buf.format_finite(x).to_string()
}

fn raw_ratio(x: f64) -> Box<RawValue> {
    RawValue::from_string(ecma_f64(x)).expect("ryu-js produces a valid JSON number")
}

/// The assess response body. `rename_all = "camelCase"` reproduces the Node key
/// names; `serde_json`'s `preserve_order` keeps this declaration order on the
/// wire (`path, fileCount, dirCount, limit, ratio, grade, usePolling, diskKind,
/// hddFactorApplied, failedOpen[, error]`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AssessBody {
    path: String,
    file_count: i64,
    dir_count: i64,
    limit: i64,
    ratio: Box<RawValue>,
    grade: &'static str,
    use_polling: bool,
    disk_kind: &'static str,
    hdd_factor_applied: bool,
    failed_open: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<&'static str>,
}

/// `assessWatchFolderRisk({ path, excludedPaths })` serialized to the response
/// JSON string (so `ratio` matches V8). Fail-open on a missing/empty or
/// non-existent path; otherwise scan and grade.
pub fn assess(path_in: &str, excluded_in: &[String]) -> String {
    serde_json::to_string(&assess_body(path_in, excluded_in)).expect("serializable")
}

fn assess_body(path_in: &str, excluded_in: &[String]) -> AssessBody {
    let platform = current_platform();
    let folder_path = {
        let n = normalize_media_path(path_in);
        if n.is_empty() {
            path_in.to_string()
        } else {
            n
        }
    };
    let excluded: Vec<String> = excluded_in
        .iter()
        .map(|s| normalize_media_path(s))
        .filter(|s| !s.is_empty())
        .collect();

    if folder_path.is_empty() {
        return AssessBody {
            path: folder_path,
            file_count: 0,
            dir_count: 0,
            limit: platform_native_limit(platform),
            ratio: raw_ratio(0.0),
            grade: "green",
            use_polling: false,
            disk_kind: "unknown",
            hdd_factor_applied: false,
            failed_open: true,
            error: Some("empty path"),
        };
    }

    if !std::path::Path::new(&folder_path).exists() {
        let use_polling = needs_polling_for_path(&folder_path, platform);
        return AssessBody {
            path: folder_path,
            file_count: 0,
            dir_count: 0,
            limit: platform_native_limit(platform),
            ratio: raw_ratio(0.0),
            grade: "green",
            use_polling,
            disk_kind: "unknown",
            hdd_factor_applied: false,
            failed_open: true,
            error: Some("path does not exist"),
        };
    }

    let use_polling = needs_polling_for_path(&folder_path, platform);
    let disk_kind = detect_disk_kind(&folder_path);
    let limit = resolve_watch_limit(use_polling, disk_kind, platform);
    let (file_count, dir_count) = count_files_under_folder(&folder_path, &excluded);
    let (ratio, grade) = grade_watch_folder_risk(file_count, limit, platform);
    AssessBody {
        path: folder_path,
        file_count,
        dir_count,
        limit,
        ratio: raw_ratio(ratio),
        grade,
        use_polling,
        disk_kind,
        hdd_factor_applied: disk_kind == "hdd",
        failed_open: false,
        error: None,
    }
}
