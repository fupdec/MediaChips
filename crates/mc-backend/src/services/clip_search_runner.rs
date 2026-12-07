//! Process-wide CLIP search runner (`clipSearchWorkerRunner.ts`), in-process
//! instead of a worker thread.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use rusqlite::Connection;

use crate::services::clip_index_revision::{clear_clip_index_tracking, forget_clip_index_tracking, read_clip_index_revision, ClipIndexRevision};
use crate::services::clip_search_index::{ClipSearchIndex, ClipSearchOperation, ClipSearchResult};
use crate::services::library_maintenance;

const DEFAULT_IDLE_MS: u64 = 300_000;
const DEFAULT_TIMEOUT_MS: u64 = 300_000;
const DEFAULT_MAX_PENDING: usize = 8;
const DELTA_LIMIT: usize = 4097;
const FULL_DELTA_THRESHOLD: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipSearchError {
    LibraryChanged,
    Busy,
    Timeout,
    Cancelled,
    Failed(String),
}

impl std::fmt::Display for ClipSearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClipSearchError::LibraryChanged => {
                write!(f, "The library changed during CLIP search. Retry the search.")
            }
            ClipSearchError::Busy => write!(f, "CLIP search is busy. Try again shortly."),
            ClipSearchError::Timeout => write!(f, "CLIP search worker timed out"),
            ClipSearchError::Cancelled => write!(f, "CLIP search cancelled"),
            ClipSearchError::Failed(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for ClipSearchError {}

struct Synced {
    revision: ClipIndexRevision,
    library: String,
}

struct Job {
    id: u64,
    sqlite_path: String,
    model: String,
    operation: ClipSearchOperation,
    cancel: Option<Arc<AtomicBool>>,
}

struct RunnerState {
    queue: VecDeque<Job>,
    active: bool,
    index: ClipSearchIndex,
    synced: Option<Synced>,
    tracked_sqlite: Option<String>,
    next_library: u64,
    library_ids: HashMap<String, u64>,
    idle_deadline: Option<Instant>,
    next_job: AtomicU64,
    results: HashMap<u64, Result<ClipSearchResult, ClipSearchError>>,
}

struct ClipSearchRunner {
    idle_ms: u64,
    timeout_ms: u64,
    max_pending: usize,
    state: Mutex<RunnerState>,
}

impl ClipSearchRunner {
    fn new(idle_ms: u64, timeout_ms: u64, max_pending: usize) -> Self {
        Self {
            idle_ms,
            timeout_ms,
            max_pending,
            state: Mutex::new(RunnerState {
                queue: VecDeque::new(),
                active: false,
                index: ClipSearchIndex::new(),
                synced: None,
                tracked_sqlite: None,
                next_library: 0,
                library_ids: HashMap::new(),
                idle_deadline: None,
                next_job: AtomicU64::new(1),
                results: HashMap::new(),
            }),
        }
    }

    fn expire_idle(state: &mut RunnerState) {
        state.index.clear();
        state.synced = None;
        if let Some(path) = state.tracked_sqlite.take() {
            if let Ok(conn) = crate::db::open_rw(&path) {
                let _ = clear_clip_index_tracking(&conn);
            }
            forget_clip_index_tracking(&path);
        }
    }

    fn maybe_idle(&self, state: &mut RunnerState) {
        if state.active || !state.queue.is_empty() {
            state.idle_deadline = None;
            return;
        }
        let Some(deadline) = state.idle_deadline else {
            state.idle_deadline = Some(Instant::now() + Duration::from_millis(self.idle_ms));
            return;
        };
        if Instant::now() >= deadline {
            Self::expire_idle(state);
            state.idle_deadline = None;
        }
    }

    fn library_key(state: &mut RunnerState, sqlite_path: &str, model: &str) -> String {
        let id = state
            .library_ids
            .entry(sqlite_path.to_string())
            .or_insert_with(|| {
                state.next_library += 1;
                state.next_library
            });
        format!("{id}:{model}")
    }

    fn normalize_media_type(operation: &mut ClipSearchOperation) {
        match operation {
            ClipSearchOperation::Stats { media_type_id }
            | ClipSearchOperation::Text { media_type_id, .. }
            | ClipSearchOperation::Pairwise { media_type_id, .. } => {
                *media_type_id = media_type_id.filter(|n| *n > 0);
            }
        }
    }

    fn run_job(state: &mut RunnerState, job: &Job, timeout_ms: u64) -> Result<ClipSearchResult, ClipSearchError> {
        if job.cancel.as_ref().is_some_and(|f| f.load(Ordering::Relaxed)) {
            return Err(ClipSearchError::Cancelled);
        }
        let conn = crate::db::open_rw(&job.sqlite_path).map_err(|_| ClipSearchError::LibraryChanged)?;
        if !conn.is_autocommit() {
            return Err(ClipSearchError::LibraryChanged);
        }
        if state.tracked_sqlite.as_deref() != Some(job.sqlite_path.as_str()) {
            if let Some(path) = state.tracked_sqlite.take() {
                if let Ok(c) = crate::db::open_rw(&path) {
                    let _ = clear_clip_index_tracking(&c);
                }
            }
            state.tracked_sqlite = Some(job.sqlite_path.clone());
        }
        let library = Self::library_key(state, &job.sqlite_path, &job.model);
        let snapshot = read_clip_index_revision(&conn).map_err(|e| ClipSearchError::Failed(e.to_string()))?;
        let mut full = state
            .synced
            .as_ref()
            .map(|s| {
                s.library != library
                    || s.revision.schema != snapshot.schema
                    || s.revision.external != snapshot.external
                    || snapshot.value < s.revision.value
            })
            .unwrap_or(true);
        let mut changed_ids: Vec<i64> = Vec::new();
        if !full {
            if let Some(synced) = &state.synced {
                let mut stmt = conn
                    .prepare("SELECT id FROM temp.mc_clip_changes WHERE revision > ?1 ORDER BY id LIMIT ?2")
                    .map_err(|e| ClipSearchError::Failed(e.to_string()))?;
                changed_ids = stmt
                    .query_map((synced.revision.value, DELTA_LIMIT as i64), |r| r.get(0))
                    .map_err(|e| ClipSearchError::Failed(e.to_string()))?
                    .collect::<rusqlite::Result<_>>()
                    .map_err(|e| ClipSearchError::Failed(e.to_string()))?;
            }
            if changed_ids.len() > FULL_DELTA_THRESHOLD {
                full = true;
                changed_ids.clear();
            }
        }
        let started = Instant::now();
        let mut operation = job.operation.clone();
        Self::normalize_media_type(&mut operation);
        let result = state
            .index
            .run(
                &library,
                &job.sqlite_path,
                &job.model,
                full,
                &changed_ids,
                &operation,
            )
            .map_err(|e| ClipSearchError::Failed(e.to_string()))?;
        if started.elapsed() > Duration::from_millis(timeout_ms) {
            return Err(ClipSearchError::Timeout);
        }
        if job.cancel.as_ref().is_some_and(|f| f.load(Ordering::Relaxed)) {
            return Err(ClipSearchError::Cancelled);
        }
        let now = read_clip_index_revision(&conn).map_err(|e| ClipSearchError::Failed(e.to_string()))?;
        if now.schema != snapshot.schema || now.external != snapshot.external || now.value != snapshot.value {
            return Err(ClipSearchError::LibraryChanged);
        }
        state.synced = Some(Synced {
            revision: snapshot,
            library,
        });
        conn.execute(
            "DELETE FROM temp.mc_clip_changes WHERE revision <= ?1",
            [now.value],
        )
        .map_err(|e| ClipSearchError::Failed(e.to_string()))?;
        Ok(result)
    }

    fn pump(&self, state: &mut RunnerState) {
        self.maybe_idle(state);
        while !state.active {
            let Some(job) = state.queue.pop_front() else {
                break;
            };
            state.active = true;
            let result = Self::run_job(state, &job, self.timeout_ms);
            state.results.insert(job.id, result);
            state.active = false;
        }
    }

    pub fn search(
        &self,
        conn: &Connection,
        sqlite_path: &str,
        _library_folder: &str,
        model: &str,
        operation: ClipSearchOperation,
        cancel: Option<Arc<AtomicBool>>,
    ) -> Result<ClipSearchResult, ClipSearchError> {
        let _lease = library_maintenance::begin_library_operation().map_err(|_| ClipSearchError::LibraryChanged)?;
        if cancel.as_ref().is_some_and(|f| f.load(Ordering::Relaxed)) {
            return Err(ClipSearchError::Cancelled);
        }
        if sqlite_path.is_empty() {
            return Err(ClipSearchError::LibraryChanged);
        }
        if conn.path().is_some_and(|p| p != sqlite_path) {
            return Err(ClipSearchError::LibraryChanged);
        }
        let job_id = {
            let mut state = self.state.lock().unwrap();
            if state.queue.len() >= self.max_pending {
                return Err(ClipSearchError::Busy);
            }
            let id = state.next_job.fetch_add(1, Ordering::Relaxed);
            state.queue.push_back(Job {
                id,
                sqlite_path: sqlite_path.to_string(),
                model: model.to_string(),
                operation,
                cancel,
            });
            id
        };
        loop {
            let mut state = self.state.lock().unwrap();
            if let Some(result) = state.results.remove(&job_id) {
                state.idle_deadline = None;
                return result;
            }
            self.pump(&mut state);
            if let Some(result) = state.results.remove(&job_id) {
                state.idle_deadline = None;
                return result;
            }
            if !state.queue.iter().any(|j| j.id == job_id) && !state.active {
                return Err(ClipSearchError::Failed("CLIP search job lost".into()));
            }
            drop(state);
            std::thread::yield_now();
        }
    }

    pub fn terminate(&self) {
        let mut state = self.state.lock().unwrap();
        state.queue.clear();
        state.results.clear();
        Self::expire_idle(&mut state);
    }
}

fn runner() -> &'static ClipSearchRunner {
    static RUNNER: OnceLock<ClipSearchRunner> = OnceLock::new();
    RUNNER.get_or_init(|| {
        let idle_ms = std::env::var("MEDIA_CHIPS_CLIP_CACHE_IDLE_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_IDLE_MS);
        ClipSearchRunner::new(idle_ms, DEFAULT_TIMEOUT_MS, DEFAULT_MAX_PENDING)
    })
}

pub fn search_clip_index(
    conn: &Connection,
    sqlite_path: &str,
    library_folder: &str,
    model: &str,
    operation: ClipSearchOperation,
) -> Result<ClipSearchResult, ClipSearchError> {
    runner().search(conn, sqlite_path, library_folder, model, operation, None)
}

pub fn terminate_clip_search_runner() {
    runner().terminate();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::clip_runtime::pack_float32_embeddings;
    use crate::services::clip_search_index::ClipSearchOperation;

    fn fixture() -> (std::path::PathBuf, Connection, String) {
        let dir = std::env::temp_dir().join(format!("mc-clip-runner-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sqlite = dir.join("db.sqlite");
        let conn = Connection::open(&sqlite).unwrap();
        conn.execute_batch(
            "CREATE TABLE media (id INTEGER PRIMARY KEY, mediaTypeId INTEGER);
             CREATE TABLE mediaClipEmbeddings (mediaId INTEGER PRIMARY KEY, embedding BLOB, dims INTEGER, model TEXT, updatedAt TEXT);",
        )
        .unwrap();
        conn.execute("INSERT INTO media VALUES (1, 1)", []).unwrap();
        let packed = pack_float32_embeddings(&[vec![1.0, 0.0]]);
        conn.execute(
            "INSERT INTO mediaClipEmbeddings VALUES (1, ?, 2, 'test-model', 'now')",
            [packed],
        )
        .unwrap();
        let folder = dir.to_string_lossy().into_owned();
        (dir, conn, folder)
    }

    #[test]
    fn runner_returns_text_hit_and_warms_cache() {
        terminate_clip_search_runner();
        let (_dir, conn, folder) = fixture();
        let sqlite = conn.path().unwrap().to_string();
        let first = search_clip_index(
            &conn,
            &sqlite,
            &folder,
            "test-model",
            ClipSearchOperation::Text {
                query: vec![1.0, 0.0],
                limit: 3,
                media_type_id: None,
            },
        )
        .unwrap();
        assert_eq!(first.hits.len(), 1);
        assert_eq!(first.diagnostics.full_loads, 1);
        let second = search_clip_index(
            &conn,
            &sqlite,
            &folder,
            "test-model",
            ClipSearchOperation::Text {
                query: vec![1.0, 0.0],
                limit: 3,
                media_type_id: None,
            },
        )
        .unwrap();
        assert_eq!(second.diagnostics.full_loads, 1);
        assert_eq!(second.diagnostics.delta_loads, 0);
    }
}