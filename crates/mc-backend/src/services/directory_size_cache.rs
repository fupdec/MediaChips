//! Cache of recursive library-folder sizes.
//!
//! Port of `api/services/directorySizeCache.ts`. Library folders hold large generated
//! trees (thumbnails, previews), so `du` on one can take seconds of disk work. The
//! settings page asks for every library at once and again whenever the list changes;
//! parallel walks compete with thumbnail reads for the same disk. Recent results are
//! reused, identical requests share one walk, and only a few walks run at a time.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::services::directory_size::get_directory_size;

const DEFAULT_TTL: Duration = Duration::from_millis(30_000);
const DEFAULT_CONCURRENCY: usize = 2;

struct Entry {
    /// Shared result of the in-flight or finished walk.
    size: Arc<Mutex<Option<Result<u64, String>>>>,
    cv: Arc<Condvar>,
    measured_at: Option<Instant>,
}

/// `createDirectorySizeCache({ measure, ttlMs, concurrency, now })`.
pub struct DirectorySizeCache {
    measure: Box<dyn Fn(&Path) -> Result<u64, String> + Send + Sync>,
    ttl: Duration,
    concurrency: usize,
    now: Box<dyn Fn() -> Instant + Send + Sync>,
    entries: Mutex<HashMap<PathBuf, Entry>>,
    running: Mutex<usize>,
    slot_cv: Condvar,
}

impl DirectorySizeCache {
    pub fn new() -> Self {
        Self::with_options(
            |dir| Ok(get_directory_size(dir)),
            DEFAULT_TTL,
            DEFAULT_CONCURRENCY,
            Instant::now,
        )
    }

    pub fn with_options(
        measure: impl Fn(&Path) -> Result<u64, String> + Send + Sync + 'static,
        ttl: Duration,
        concurrency: usize,
        now: impl Fn() -> Instant + Send + Sync + 'static,
    ) -> Self {
        Self {
            measure: Box::new(measure),
            ttl,
            concurrency: concurrency.max(1),
            now: Box::new(now),
            entries: Mutex::new(HashMap::new()),
            running: Mutex::new(0),
            slot_cv: Condvar::new(),
        }
    }

    /// `cache.get(directory)` — reuse a fresh or in-flight walk.
    pub fn get(&self, directory: &Path) -> Result<u64, String> {
        let key = directory.to_path_buf();
        let now = (self.now)();

        {
            let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(entry) = entries.get(&key) {
                let fresh = match entry.measured_at {
                    None => true, // still measuring — share it
                    Some(at) => now.duration_since(at) < self.ttl,
                };
                if fresh {
                    let size = entry.size.clone();
                    let cv = entry.cv.clone();
                    drop(entries);
                    return wait_size(&size, &cv);
                }
            }
        }

        let size = Arc::new(Mutex::new(None));
        let cv = Arc::new(Condvar::new());
        {
            let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            // Another caller may have inserted while we dropped the lock.
            if let Some(entry) = entries.get(&key) {
                let fresh = match entry.measured_at {
                    None => true,
                    Some(at) => now.duration_since(at) < self.ttl,
                };
                if fresh {
                    let size = entry.size.clone();
                    let cv = entry.cv.clone();
                    drop(entries);
                    return wait_size(&size, &cv);
                }
            }
            entries.insert(
                key.clone(),
                Entry {
                    size: size.clone(),
                    cv: cv.clone(),
                    measured_at: None,
                },
            );
        }

        self.acquire_slot();
        let measured = (self.measure)(directory);
        self.release_slot();

        match &measured {
            Ok(n) => {
                let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(entry) = entries.get_mut(&key) {
                    // Only stamp completion if this walk is still the current entry.
                    if Arc::ptr_eq(&entry.size, &size) {
                        entry.measured_at = Some((self.now)());
                    }
                }
                *size.lock().unwrap_or_else(|e| e.into_inner()) = Some(Ok(*n));
                cv.notify_all();
                Ok(*n)
            }
            Err(err) => {
                let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(entry) = entries.get(&key) {
                    if Arc::ptr_eq(&entry.size, &size) {
                        entries.remove(&key);
                    }
                }
                *size.lock().unwrap_or_else(|e| e.into_inner()) = Some(Err(err.clone()));
                cv.notify_all();
                Err(err.clone())
            }
        }
    }

    /// Forget one folder (after it was compacted, merged or deleted) or everything.
    pub fn invalidate(&self, directory: Option<&Path>) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        match directory {
            None => entries.clear(),
            Some(dir) => {
                entries.remove(dir);
            }
        }
    }

    fn acquire_slot(&self) {
        let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        while *running >= self.concurrency {
            running = self.slot_cv.wait(running).unwrap_or_else(|e| e.into_inner());
        }
        *running += 1;
    }

    fn release_slot(&self) {
        let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        *running = running.saturating_sub(1);
        self.slot_cv.notify_one();
    }
}

fn wait_size(
    size: &Mutex<Option<Result<u64, String>>>,
    cv: &Condvar,
) -> Result<u64, String> {
    let mut guard = size.lock().unwrap_or_else(|e| e.into_inner());
    while guard.is_none() {
        guard = cv.wait(guard).unwrap_or_else(|e| e.into_inner());
    }
    guard.clone().unwrap_or(Ok(0))
}

/// One cache per API process, shared by every `getDatabaseSizes` request.
pub fn library_sizes() -> &'static DirectorySizeCache {
    static CACHE: OnceLock<DirectorySizeCache> = OnceLock::new();
    CACHE.get_or_init(DirectorySizeCache::new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;
    use std::time::Duration;

    #[test]
    fn shares_one_walk_and_reuses_until_expiry() {
        let clock = Arc::new(AtomicU64::new(0));
        let calls = Arc::new(AtomicU64::new(0));
        let clock_c = clock.clone();
        let calls_c = calls.clone();
        let base = Instant::now();
        let cache = Arc::new(DirectorySizeCache::with_options(
            move |_| {
                calls_c.fetch_add(1, Ordering::SeqCst);
                Ok(42)
            },
            Duration::from_millis(1000),
            2,
            move || base + Duration::from_millis(clock_c.load(Ordering::SeqCst)),
        ));

        let a = thread::spawn({
            let cache = cache.clone();
            move || cache.get(Path::new("/lib")).unwrap()
        });
        let b = thread::spawn({
            let cache = cache.clone();
            move || cache.get(Path::new("/lib")).unwrap()
        });
        assert_eq!(a.join().unwrap(), 42);
        assert_eq!(b.join().unwrap(), 42);
        clock.store(999, Ordering::SeqCst);
        assert_eq!(cache.get(Path::new("/lib")).unwrap(), 42);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        clock.store(1000, Ordering::SeqCst);
        assert_eq!(cache.get(Path::new("/lib")).unwrap(), 42);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn caps_concurrent_walks() {
        let started = Arc::new(Mutex::new(Vec::<String>::new()));
        let release = Arc::new((Mutex::new(HashMap::<String, bool>::new()), Condvar::new()));

        let started_c = started.clone();
        let release_c = release.clone();
        let cache = DirectorySizeCache::with_options(
            move |dir| {
                let key = dir.to_string_lossy().to_string();
                started_c.lock().unwrap().push(key.clone());
                let (lock, cv) = &*release_c;
                let mut map = lock.lock().unwrap();
                while !*map.get(&key).unwrap_or(&false) {
                    map = cv.wait(map).unwrap();
                }
                Ok(key.len() as u64)
            },
            Duration::from_secs(30),
            2,
            Instant::now,
        );

        let cache = Arc::new(cache);
        let mut handles = Vec::new();
        for dir in ["/a", "/b", "/c"] {
            let cache = cache.clone();
            handles.push(thread::spawn(move || cache.get(Path::new(dir)).unwrap()));
        }

        // Wait until the first two walks have entered measure (order is racy).
        for _ in 0..50 {
            if started.lock().unwrap().len() >= 2 {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let first_two = {
            let s = started.lock().unwrap();
            assert_eq!(s.len(), 2);
            s.clone()
        };

        // Release one of the first two so the third can start.
        {
            let (lock, cv) = &*release;
            let mut map = lock.lock().unwrap();
            map.insert(first_two[0].clone(), true);
            cv.notify_all();
        }
        for _ in 0..50 {
            if started.lock().unwrap().len() >= 3 {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(started.lock().unwrap().len(), 3);

        {
            let (lock, cv) = &*release;
            let mut map = lock.lock().unwrap();
            for dir in ["/a", "/b", "/c"] {
                map.insert(dir.into(), true);
            }
            cv.notify_all();
        }
        let mut results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        results.sort();
        assert_eq!(results, vec![2, 2, 2]);
    }

    #[test]
    fn drops_failures_and_remeasures_after_invalidate() {
        let calls = Arc::new(AtomicU64::new(0));
        let calls_c = calls.clone();
        let cache = DirectorySizeCache::with_options(
            move |_| {
                let n = calls_c.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    Err("du failed".into())
                } else {
                    Ok(7)
                }
            },
            Duration::from_secs(30),
            2,
            Instant::now,
        );
        assert!(cache.get(Path::new("/lib")).is_err());
        assert_eq!(cache.get(Path::new("/lib")).unwrap(), 7);
        cache.invalidate(Some(Path::new("/lib")));
        assert_eq!(cache.get(Path::new("/lib")).unwrap(), 7);
        cache.invalidate(None);
        assert_eq!(cache.get(Path::new("/lib")).unwrap(), 7);
        assert_eq!(calls.load(Ordering::SeqCst), 4);
    }
}
