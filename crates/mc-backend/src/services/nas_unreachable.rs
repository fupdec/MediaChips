//! Remembers NAS connections that just failed to connect with a network error
//! (`api/services/nas/unreachableConnections.ts`).
//!
//! Opening such a connection waits for the network to give up (about 5 s for a DNS
//! lookup, up to 15 s for a timeout) every time, so a batch of merges, copy checks
//! or poster jobs over files of an offline NAS spent most of its time waiting.
//! After `threshold` failures in a row, opens fail at once for `ttl_ms`; then one
//! real attempt is made again. A single failure is still retried for real, so a
//! brief network blip is not cached. `key` carries the settings fingerprint, so
//! editing the connection gives it a fresh start.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::services::nas_transport::NasError;

const DEFAULT_TTL: Duration = Duration::from_millis(30_000);
const DEFAULT_THRESHOLD: u32 = 2;
const MAX_ENTRIES: usize = 64;

#[derive(Clone)]
struct Entry {
    key: String,
    count: u32,
    at: Instant,
    error: NasError,
}

/// `createUnreachableConnections({ ttlMs, threshold, now })`.
pub(crate) struct UnreachableConnections {
    ttl: Duration,
    threshold: u32,
    /// Injectable clock for tests (`now` in Node).
    now: Box<dyn Fn() -> Instant + Send + Sync>,
    failures: Mutex<HashMap<String, Entry>>,
}

impl UnreachableConnections {
    pub(crate) fn new(ttl: Duration, threshold: u32) -> Self {
        Self::with_clock(ttl, threshold, || Instant::now())
    }

    pub(crate) fn with_clock(ttl: Duration, threshold: u32, now: impl Fn() -> Instant + Send + Sync + 'static) -> Self {
        Self { ttl, threshold, now: Box::new(now), failures: Mutex::new(HashMap::new()) }
    }

    fn clock(&self) -> Instant {
        (self.now)()
    }

    /// Throws a copy of the last network error when the connection failed
    /// `threshold` times in a row within `ttl`.
    pub(crate) fn assert_reachable(&self, id: &str, key: &str) -> Result<(), NasError> {
        let mut failures = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entry) = failures.get(id) else { return Ok(()) };
        if entry.key != key {
            failures.remove(id);
            return Ok(());
        }
        if entry.count >= self.threshold && self.clock().duration_since(entry.at) < self.ttl {
            return Err(NasError::new(&entry.error.code, &entry.error.message, entry.error.status));
        }
        Ok(())
    }

    /// Records a failed connect. Only network errors count; cancellations and
    /// other errors are not remembered. `cancelled` mirrors an aborted signal.
    pub(crate) fn note_failure(&self, id: &str, key: &str, error: &NasError, cancelled: bool) {
        if cancelled {
            return;
        }
        if error.code != "network_error" {
            return;
        }
        let mut failures = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        let count = failures.get(id).filter(|e| e.key == key).map(|e| e.count + 1).unwrap_or(1);
        failures.insert(
            id.to_string(),
            Entry { key: key.to_string(), count, at: self.clock(), error: error.clone() },
        );
        while failures.len() > MAX_ENTRIES {
            if let Some(oldest) = failures.keys().next().cloned() {
                failures.remove(&oldest);
            } else {
                break;
            }
        }
    }

    pub(crate) fn note_success(&self, id: &str) {
        self.failures.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
    }

    pub(crate) fn forget(&self, id: &str) {
        self.failures.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn clear(&self) {
        self.failures.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

/// One per API process, shared by every caller of `openSource` / pooled open.
pub(crate) fn shared_unreachable() -> &'static UnreachableConnections {
    static MEMO: OnceLock<UnreachableConnections> = OnceLock::new();
    MEMO.get_or_init(|| UnreachableConnections::new(DEFAULT_TTL, DEFAULT_THRESHOLD))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    fn offline() -> NasError {
        NasError::network()
    }

    fn setup() -> (UnreachableConnections, Arc<AtomicU64>) {
        let clock = Arc::new(AtomicU64::new(1_000));
        let tick = clock.clone();
        let base = Instant::now();
        let memo = UnreachableConnections::with_clock(DEFAULT_TTL, DEFAULT_THRESHOLD, move || {
            base + Duration::from_millis(tick.load(Ordering::SeqCst))
        });
        (memo, clock)
    }

    #[test]
    fn still_tries_after_one_network_failure() {
        let (memo, _) = setup();
        memo.note_failure("nas-1", "fp", &offline(), false);
        assert!(memo.assert_reachable("nas-1", "fp").is_ok());
    }

    #[test]
    fn fails_at_once_after_repeated_failures_until_window_ends() {
        let (memo, clock) = setup();
        memo.note_failure("nas-1", "fp", &offline(), false);
        memo.note_failure("nas-1", "fp", &offline(), false);
        let err = memo.assert_reachable("nas-1", "fp").unwrap_err();
        assert_eq!(err.code, "network_error");
        assert!(memo.assert_reachable("nas-2", "fp").is_ok());

        clock.store(1_000 + 30_000, Ordering::SeqCst);
        assert!(memo.assert_reachable("nas-1", "fp").is_ok());
        // The next real attempt fails again: the connection is skipped for another window.
        memo.note_failure("nas-1", "fp", &offline(), false);
        assert!(memo.assert_reachable("nas-1", "fp").is_err());
    }

    #[test]
    fn forgets_after_success_or_settings_change() {
        let (memo, _) = setup();
        memo.note_failure("nas-1", "fp", &offline(), false);
        memo.note_failure("nas-1", "fp", &offline(), false);
        assert!(memo.assert_reachable("nas-1", "new-settings").is_ok());
        assert!(memo.assert_reachable("nas-1", "fp").is_ok());

        memo.note_failure("nas-1", "fp", &offline(), false);
        memo.note_failure("nas-1", "fp", &offline(), false);
        memo.note_success("nas-1");
        assert!(memo.assert_reachable("nas-1", "fp").is_ok());
    }

    #[test]
    fn ignores_cancellations_and_non_network_errors() {
        let (memo, _) = setup();
        memo.note_failure("nas-1", "fp", &offline(), true);
        memo.note_failure("nas-1", "fp", &offline(), true);
        memo.note_failure("nas-1", "fp", &NasError::new("auth_required", "Sign in.", 409), false);
        memo.note_failure("nas-1", "fp", &NasError::new("not_found", "Missing.", 404), false);
        assert!(memo.assert_reachable("nas-1", "fp").is_ok());
    }
}
