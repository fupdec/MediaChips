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
//!
//! Post-3.3.0: drive / share roots are probed once (TTL cache) so an unplugged
//! volume marks every card missing without one FS call per file, and quiet
//! metadata backfill can skip a hung share via [`is_media_volume_responsive`].

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use crate::controllers::media_ops::is_remote_media_path;
use crate::services::plugin_install::{ext_name, normalize_media_path, read_zip_entries};
use crate::services::volume_root::get_volume_root;
use crate::validation::order_like_js_object;

const ZIP_VIRTUAL_SEP: &str = "!/";

/// Cap parallel FS work conceptually (Node uses 4 against the libuv pool). Rust
/// checks still run sequentially on the request thread after one probe per root;
/// the constant is kept for parity with `CHECK_FILES_EXIST_CONCURRENCY` in Node.
#[allow(dead_code)]
pub const CHECK_FILES_EXIST_CONCURRENCY: usize = 4;

/// How long a drive / share answer is reused across grid batches.
pub const VOLUME_ROOT_CACHE_TTL: Duration = Duration::from_millis(10_000);

type VolumeProbe = Arc<dyn Fn(&str) -> bool + Send + Sync>;

struct VolumeCached {
    available: bool,
    expires_at: Instant,
}

struct VolumeInFlight {
    done: Mutex<Option<bool>>,
    cv: Condvar,
}

struct VolumeState {
    cache: HashMap<String, VolumeCached>,
    in_flight: HashMap<String, Arc<VolumeInFlight>>,
    probe: VolumeProbe,
}

fn default_volume_probe() -> VolumeProbe {
    Arc::new(|root: &str| std::fs::metadata(root).is_ok())
}

fn volume_state() -> &'static Mutex<VolumeState> {
    static STATE: OnceLock<Mutex<VolumeState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(VolumeState {
            cache: HashMap::new(),
            in_flight: HashMap::new(),
            probe: default_volume_probe(),
        })
    })
}

/// Tests only: swap the drive probe and forget cached answers.
#[cfg(test)]
pub fn set_volume_access_for_tests(probe: Option<VolumeProbe>) {
    let mut state = volume_state().lock().unwrap_or_else(|e| e.into_inner());
    state.probe = probe.unwrap_or_else(default_volume_probe);
    state.cache.clear();
    state.in_flight.clear();
}

/// Forget cached drive / share answers (and drop in-flight waiters' shared slots).
#[cfg(test)]
pub fn clear_volume_root_cache() {
    let mut state = volume_state().lock().unwrap_or_else(|e| e.into_inner());
    state.cache.clear();
    state.in_flight.clear();
}

/// Start or join the single probe for `root`. The probe runs on a background
/// thread so a hung share can time out in [`is_media_volume_responsive`] while
/// still caching the late answer for the next caller.
fn ensure_volume_probe(root: &str) -> Arc<VolumeInFlight> {
    let now = Instant::now();
    {
        let mut state = volume_state().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cached) = state.cache.get(root) {
            if cached.expires_at > now {
                let flight = Arc::new(VolumeInFlight {
                    done: Mutex::new(Some(cached.available)),
                    cv: Condvar::new(),
                });
                return flight;
            }
        }
        if let Some(flight) = state.in_flight.get(root) {
            return flight.clone();
        }
        let flight = Arc::new(VolumeInFlight {
            done: Mutex::new(None),
            cv: Condvar::new(),
        });
        state.in_flight.insert(root.to_string(), flight.clone());
        let probe = state.probe.clone();
        let root_owned = root.to_string();
        let flight_bg = flight.clone();
        std::thread::spawn(move || {
            let available = (probe)(&root_owned);
            {
                let mut state = volume_state().lock().unwrap_or_else(|e| e.into_inner());
                state.cache.insert(
                    root_owned.clone(),
                    VolumeCached {
                        available,
                        expires_at: Instant::now() + VOLUME_ROOT_CACHE_TTL,
                    },
                );
                state.in_flight.remove(&root_owned);
            }
            *flight_bg.done.lock().unwrap_or_else(|e| e.into_inner()) = Some(available);
            flight_bg.cv.notify_all();
        });
        flight
    }
}

fn wait_volume(flight: &VolumeInFlight) -> bool {
    let mut done = flight.done.lock().unwrap_or_else(|e| e.into_inner());
    while done.is_none() {
        done = flight.cv.wait(done).unwrap_or_else(|e| e.into_inner());
    }
    done.unwrap_or(false)
}

/// One probe per drive / share, shared by concurrent batches.
fn is_volume_available(root: &str) -> bool {
    wait_volume(&ensure_volume_probe(root))
}

/// Whether the drive / share holding `path` answers within `timeout`. For quiet
/// background work (metadata backfill) that should skip a hung or unplugged share
/// instead of waiting on every file of it. A slow answer counts as unavailable
/// now; the probe keeps running and its real answer is cached for the next caller.
/// Paths without a drive root (the system disk, relative paths) are treated as available.
pub fn is_media_volume_responsive(path: &str, timeout: Duration) -> bool {
    let normalized = normalize_media_path(path);
    let Some(root) = get_volume_root(&normalized) else {
        return true;
    };
    let flight = ensure_volume_probe(&root);
    let done = flight.done.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(available) = *done {
        return available;
    }
    let (guard, _wait_result) = flight
        .cv
        .wait_timeout(done, timeout)
        .unwrap_or_else(|e| e.into_inner());
    if let Some(available) = *guard {
        return available;
    }
    // Timed out — probe still running; cache will fill when it finishes.
    false
}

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
///
/// Drive / share roots are probed once before per-file checks so an unplugged
/// volume answers with one FS call for the whole batch.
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

    struct FileCheck<'a> {
        path: &'a String,
        normalized: String,
        root: Option<String>,
    }

    let mut results = Map::new();
    let mut file_checks: Vec<FileCheck<'_>> = Vec::new();
    for p in unique {
        if is_remote_media_path(p) {
            results.insert(p.clone(), Value::Bool(true));
            continue;
        }
        let normalized = normalize_media_path(p);
        // A ZIP entry's root is its archive's drive; the entry check reads the archive anyway.
        let root = get_volume_root(&normalized);
        file_checks.push(FileCheck {
            path: p,
            normalized,
            root,
        });
    }

    let mut roots: Vec<String> = Vec::new();
    let mut root_seen: HashSet<String> = HashSet::new();
    for entry in &file_checks {
        if let Some(root) = &entry.root {
            if root_seen.insert(root.clone()) {
                roots.push(root.clone());
            }
        }
    }
    let mut root_available: HashMap<String, bool> = HashMap::new();
    for root in roots {
        root_available.insert(root.clone(), is_volume_available(&root));
    }

    for entry in file_checks {
        if let Some(root) = &entry.root {
            if root_available.get(root) == Some(&false) {
                results.insert(entry.path.clone(), Value::Bool(false));
                continue;
            }
        }
        let exists = if is_virtual_zip_path(&entry.normalized) {
            zip_entry_exists(&entry.normalized)
        } else if entry.normalized.is_empty() {
            false
        } else {
            resolve_existing_path(&entry.normalized).is_some()
        };
        results.insert(entry.path.clone(), Value::Bool(exists));
    }
    order_like_js_object(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;
    use std::time::Duration;

    /// Process-wide volume cache/probe — serialize tests that swap it.
    fn volume_test_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn marks_unavailable_drive_with_one_probe() {
        let _guard = volume_test_lock();
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_c = calls.clone();
        set_volume_access_for_tests(Some(Arc::new(move |_| {
            calls_c.fetch_add(1, Ordering::SeqCst);
            false
        })));
        let paths: Vec<String> = (0..30)
            .map(|i| format!("/Volumes/Gone/media/{i}.jpg"))
            .collect();
        let results = check_files_exist(&paths);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(paths.iter().all(|p| results.get(p) == Some(&Value::Bool(false))));
        clear_volume_root_cache();
        set_volume_access_for_tests(None);
    }

    #[test]
    fn reuses_drive_answer_across_batches() {
        let _guard = volume_test_lock();
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_c = calls.clone();
        set_volume_access_for_tests(Some(Arc::new(move |root: &str| {
            calls_c.fetch_add(1, Ordering::SeqCst);
            root == "/Volumes/Here"
        })));
        let first = check_files_exist(&[
            "/Volumes/Here/missing-a.jpg".into(),
            "/Volumes/Gone/a.jpg".into(),
        ]);
        let _ = check_files_exist(&[
            "/Volumes/Here/missing-b.jpg".into(),
            "/Volumes/Gone/b.jpg".into(),
        ]);
        assert_eq!(first.get("/Volumes/Here/missing-a.jpg"), Some(&Value::Bool(false)));
        assert_eq!(first.get("/Volumes/Gone/a.jpg"), Some(&Value::Bool(false)));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        clear_volume_root_cache();
        set_volume_access_for_tests(None);
    }

    #[test]
    fn does_not_probe_system_disk() {
        let _guard = volume_test_lock();
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_c = calls.clone();
        set_volume_access_for_tests(Some(Arc::new(move |_| {
            calls_c.fetch_add(1, Ordering::SeqCst);
            false
        })));
        // Absolute system-disk shape → no volume root.
        let path = "/Users/test/pictures/a.jpg".to_string();
        let _ = check_files_exist(&[path]);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        clear_volume_root_cache();
        set_volume_access_for_tests(None);
    }

    #[test]
    fn timed_out_drive_reuses_late_answer() {
        let _guard = volume_test_lock();
        let gate = Arc::new((Mutex::new(None::<bool>), Condvar::new()));
        let gate_c = gate.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_c = calls.clone();
        set_volume_access_for_tests(Some(Arc::new(move |_| {
            calls_c.fetch_add(1, Ordering::SeqCst);
            let (lock, cv) = &*gate_c;
            let mut guard = lock.lock().unwrap();
            while guard.is_none() {
                guard = cv.wait(guard).unwrap();
            }
            guard.unwrap()
        })));

        assert!(!is_media_volume_responsive(
            "/Volumes/Sleepy/a.mp4",
            Duration::from_millis(20)
        ));
        assert!(!is_media_volume_responsive(
            "/Volumes/Sleepy/b.mp4",
            Duration::from_millis(20)
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        {
            let (lock, cv) = &*gate;
            *lock.lock().unwrap() = Some(true);
            cv.notify_all();
        }
        // Wait until the late answer is cached.
        for _ in 0..50 {
            if is_media_volume_responsive("/Volumes/Sleepy/c.mp4", Duration::from_millis(20)) {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(is_media_volume_responsive(
            "/Volumes/Sleepy/c.mp4",
            Duration::from_millis(20)
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(is_media_volume_responsive(
            "/Users/anna/a.jpg",
            Duration::from_millis(20)
        ));
        clear_volume_root_cache();
        set_volume_access_for_tests(None);
    }

    #[test]
    fn concurrency_constant_matches_node() {
        assert_eq!(CHECK_FILES_EXIST_CONCURRENCY, 4);
    }
}
