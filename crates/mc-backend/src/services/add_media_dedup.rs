//! Port of `api/services/addMediaDedup.ts` — the process-lifetime "fast
//! duplicate" registry that `addMediaToDb` consults so a freshly-created media
//! row is recognized as a duplicate when the same basename+filesize+mediaType is
//! added again under a different path, before the DB row is even visible to a
//! concurrent request.
//!
//! The Node module keeps two module-level `Map`s: `registeredDuplicates`
//! (key → `{id, path}`) and `inFlightByKey` (the `withDuplicateLookupLock`
//! promise map). The registry is ported here as a single
//! `OnceLock<Mutex<HashMap>>`, giving the same process-lifetime, cross-request
//! persistence the Node `Map` has inside one server process.
//!
//! `withDuplicateLookupLock` — the in-flight lock that serializes concurrent
//! adds of the *same key* — is ported as [`lock_duplicate_key`]: a per-key RAII
//! guard over a `Mutex<HashSet>` + `Condvar`. Node's version awaits the
//! in-flight promise for the key and loops until the key is free, so same-key
//! `processAdd`s never interleave across their awaits; Rust's `addMediaToDb` is
//! synchronous but runs concurrently on several runtime worker threads, so the
//! guard blocks the thread until the key is released (the guarded section is
//! synchronous, holds no other lock, and can't deadlock). Different keys never
//! wait on each other, exactly as in Node.
//!
//! The duplicate key is computed with JS `Number()`/`toLowerCase()` semantics
//! but is only ever compared against keys this same module produced, so its
//! exact string form need not match Node's byte-for-byte — only the equivalence
//! relation (equal `(mediaTypeId, filesize, basename.toLowerCase())` → equal
//! key) matters, which it preserves.

use std::collections::{HashMap, HashSet};
use std::sync::{Condvar, Mutex, OnceLock};

/// A registered fast-duplicate entry (`{id, path}`).
#[derive(Clone)]
pub struct RegisteredDuplicate {
    pub id: i64,
    pub path: String,
}

fn registry() -> &'static Mutex<HashMap<String, RegisteredDuplicate>> {
    static REGISTRY: OnceLock<Mutex<HashMap<String, RegisteredDuplicate>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `Number(x)` formatted the way V8 renders it inside a template literal, for
/// the `mediaTypeId` segment of the key. Integral finite values render without a
/// decimal point; `NaN` → `"NaN"`; other finite values fall back to Rust's
/// shortest float form (adequate because the string is only ever matched against
/// other keys from this module).
fn number_segment(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_string();
    }
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 9.007_199_254_740_992e15 {
        return (n as i64).to_string();
    }
    n.to_string()
}

/// `buildMediaDuplicateKey(mediaTypeId, filesize, basename)` =
/// `` `${Number(mediaTypeId)}:${filesize}:${basename.toLowerCase()}` ``. The
/// caller passes `Number(mediaTypeId)` as `media_type_id` (NaN when absent) and
/// the raw numeric `filesize`.
pub fn build_media_duplicate_key(media_type_id: f64, filesize: f64, basename: &str) -> String {
    format!(
        "{}:{}:{}",
        number_segment(media_type_id),
        number_segment(filesize),
        basename.to_lowercase()
    )
}

/// `findRegisteredDuplicate(key)`.
pub fn find_registered_duplicate(key: &str) -> Option<RegisteredDuplicate> {
    registry().lock().unwrap().get(key).cloned()
}

/// `registerDuplicateMedia(key, {id, path})`.
pub fn register_duplicate_media(key: &str, id: i64, path: &str) {
    registry().lock().unwrap().insert(
        key.to_string(),
        RegisteredDuplicate {
            id,
            path: path.to_string(),
        },
    );
}

fn in_flight() -> &'static (Mutex<HashSet<String>>, Condvar) {
    static IN_FLIGHT: OnceLock<(Mutex<HashSet<String>>, Condvar)> = OnceLock::new();
    IN_FLIGHT.get_or_init(|| (Mutex::new(HashSet::new()), Condvar::new()))
}

/// Holds the in-flight slot for one duplicate key; releasing it (on drop, i.e.
/// Node's `finally { inFlightByKey.delete(key) }`) wakes the waiters.
pub struct DuplicateLookupGuard {
    key: String,
}

impl Drop for DuplicateLookupGuard {
    fn drop(&mut self) {
        let (set, cv) = in_flight();
        let mut keys = set.lock().unwrap_or_else(|e| e.into_inner());
        keys.remove(&self.key);
        cv.notify_all();
    }
}

/// `withDuplicateLookupLock(key, fn)`: wait while `key` is in flight, then
/// claim it. Hold the returned guard for the whole `processAdd` body.
pub fn lock_duplicate_key(key: &str) -> DuplicateLookupGuard {
    let (set, cv) = in_flight();
    let mut keys = set.lock().unwrap_or_else(|e| e.into_inner());
    while keys.contains(key) {
        keys = cv.wait(keys).unwrap_or_else(|e| e.into_inner());
    }
    keys.insert(key.to_string());
    DuplicateLookupGuard { key: key.to_string() }
}

/// `resetAddMediaDedupState()` — clears the registry (used only by tests).
#[allow(dead_code)]
pub fn reset_state() {
    registry().lock().unwrap().clear();
    in_flight().0.lock().unwrap_or_else(|e| e.into_inner()).clear();
}
