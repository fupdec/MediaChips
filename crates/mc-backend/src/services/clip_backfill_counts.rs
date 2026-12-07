//! Incremental CLIP backfill counters (`clipBackfillCounts.ts`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, SystemTime};

use rusqlite::Connection;

use crate::services::clip_backfill_revision::{
    acknowledge_clip_backfill_revision, read_clip_backfill_revision, ClipBackfillRevision,
};
use crate::paths::win32_join;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipBackfillCounts {
    pub total: i64,
    pub hashed: i64,
    pub pending: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ClipBackfillError {
    LibraryChanged,
    Database,
}

impl From<rusqlite::Error> for ClipBackfillError {
    fn from(_e: rusqlite::Error) -> Self {
        ClipBackfillError::Database
    }
}

struct Directory {
    name: &'static str,
    stamp: Option<String>,
    names: HashSet<String>,
    ids: HashSet<i64>,
}

struct State {
    path: String,
    model: String,
    ready: bool,
    directories: Vec<Directory>,
    revision: Option<ClipBackfillRevision>,
    contributions: HashMap<i64, bool>,
    hashed: i64,
    reconciled_at: SystemTime,
}

const DIRECTORIES: &[&str] = &["media/videos/grids", "media/videos/thumbs", "media/images/thumbs"];
const RECONCILE_MS: u64 = 300_000;

static GENERATION: AtomicU64 = AtomicU64::new(0);

fn states() -> std::sync::MutexGuard<'static, HashMap<String, Arc<Mutex<State>>>> {
    static MAP: LazyLock<Mutex<HashMap<String, Arc<Mutex<State>>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    MAP.lock().unwrap_or_else(|e| e.into_inner())
}

fn state_key(db_path: &str, model: &str) -> String {
    format!("{db_path}\0{model}")
}

fn changed() -> ClipBackfillError {
    ClipBackfillError::LibraryChanged
}

fn file_id(name: &str) -> Option<i64> {
    let lower = name.to_ascii_lowercase();
    if !lower.ends_with(".jpg") {
        return None;
    }
    let digits = lower.strip_suffix(".jpg")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<f64>().ok().filter(|v| *v > 0.0 && *v <= i64::MAX as f64).map(|v| v as i64)
}

fn stamp(directory: &Path) -> Result<String, std::io::Error> {
    match std::fs::metadata(directory) {
        Ok(m) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                Ok(format!(
                    "{}:{}:{}:{}",
                    m.dev(),
                    m.ino(),
                    m.mtime_nsec(),
                    m.ctime_nsec()
                ))
            }
            #[cfg(not(unix))]
            {
                Ok(format!(
                    "{}:{}",
                    m.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_nanos()),
                    m.len()
                ))
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok("missing".into()),
        Err(e) => Err(e),
    }
}

fn refresh_directory(root: &str, directory: &mut Directory, force: bool) -> Result<HashSet<i64>, ClipBackfillError> {
    let location = PathBuf::from(win32_join(&[root, directory.name]));
    let before = stamp(&location).map_err(ClipBackfillError::from)?;
    if !force && directory.stamp.as_deref() == Some(before.as_str()) {
        return Ok(HashSet::new());
    }
    let mut names: Vec<String> = match std::fs::read_dir(&location) {
        Ok(entries) => entries
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(ClipBackfillError::from(rusqlite::Error::ToSqlConversionFailure(Box::new(e)))),
    };
    names.sort_unstable();
    let after = stamp(&location).map_err(ClipBackfillError::from)?;
    if after != before {
        return Err(changed());
    }
    let next: HashSet<String> = names.into_iter().collect();
    let mut affected = HashSet::new();
    for name in &directory.names {
        if let Some(id) = file_id(name) {
            if !next.contains(name) {
                affected.insert(id);
            }
        }
    }
    let mut ids = HashSet::new();
    for name in &next {
        if let Some(id) = file_id(name) {
            ids.insert(id);
            if !directory.names.contains(name) {
                affected.insert(id);
            }
        }
    }
    directory.names = next;
    directory.ids = ids;
    directory.stamp = Some(before);
    Ok(affected)
}

struct Row {
    id: i64,
    ty: String,
    bytes: i64,
    dims: Option<i64>,
}

fn hashed(row: &Row, inventory: &[Directory]) -> bool {
    let name = format!("{}.jpg", row.id);
    let expected = if row.ty == "image" {
        i64::from(inventory[2].names.contains(&name))
    } else if inventory[0].names.contains(&name) {
        9
    } else {
        i64::from(inventory[1].names.contains(&name))
    };
    let per_vector = row.dims.unwrap_or(0) * 4;
    let vectors = if row.bytes == 0 || per_vector <= 0 {
        0
    } else {
        row.bytes / per_vector
    };
    vectors >= expected
}

fn apply(state: &mut State, id: i64, row: Option<&Row>) {
    if state.contributions.get(&id).copied().unwrap_or(false) {
        state.hashed -= 1;
    }
    state.contributions.remove(&id);
    if let Some(row) = row {
        if state.directories.iter().any(|d| d.ids.contains(&id)) {
            let ready = hashed(row, &state.directories);
            state.contributions.insert(id, ready);
            if ready {
                state.hashed += 1;
            }
        }
    }
}

fn load(conn: &Connection, model: &str, ids: Option<&[i64]>) -> rusqlite::Result<Vec<Row>> {
    let (sql, params): (String, Vec<rusqlite::types::Value>) = if let Some(list) = ids {
        let placeholders = vec!["?"; list.len()].join(",");
        let mut params = vec![model.to_string().into()];
        params.extend(list.iter().map(|id| (*id).into()));
        (
            format!(
                "SELECT m.id, mt.type, length(e.embedding) AS bytes, e.dims
                 FROM media m INNER JOIN mediaTypes mt ON mt.id = m.mediaTypeId
                 LEFT JOIN mediaClipEmbeddings e ON e.mediaId = m.id AND e.model = ?1
                 WHERE mt.type IN ('video','image') AND m.id IN ({placeholders})"
            ),
            params,
        )
    } else {
        (
            "SELECT m.id, mt.type, length(e.embedding) AS bytes, e.dims
             FROM media m INNER JOIN mediaTypes mt ON mt.id = m.mediaTypeId
             LEFT JOIN mediaClipEmbeddings e ON e.mediaId = m.id AND e.model = ?1
             WHERE mt.type IN ('video','image')"
                .into(),
            vec![model.to_string().into()],
        )
    };
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(params), |r| {
        Ok(Row {
            id: r.get(0)?,
            ty: r.get(1)?,
            bytes: r.get::<_, Option<i64>>(2)?.unwrap_or(0),
            dims: r.get(3)?,
        })
    })?;
    rows.collect()
}

fn transaction_counts(conn: &Connection, db_path: &str, model: &str) -> Result<ClipBackfillCounts, ClipBackfillError> {
    let mut inventory: Vec<Directory> = DIRECTORIES
        .iter()
        .map(|name| Directory {
            name,
            stamp: None,
            names: HashSet::new(),
            ids: HashSet::new(),
        })
        .collect();
    for directory in &mut inventory {
        refresh_directory(db_path, directory, true)?;
    }
    if !inventory.iter().any(|d| !d.ids.is_empty()) {
        return Ok(ClipBackfillCounts {
            total: 0,
            hashed: 0,
            pending: 0,
        });
    }
    let mut total = 0i64;
    let mut ready = 0i64;
    for row in load(conn, model, None)? {
        if !inventory.iter().any(|d| d.ids.contains(&row.id)) {
            continue;
        }
        total += 1;
        if hashed(&row, &inventory) {
            ready += 1;
        }
    }
    Ok(ClipBackfillCounts {
        total,
        hashed: ready,
        pending: total - ready,
    })
}

fn refresh(
    conn: &Connection,
    state: &mut State,
    force: bool,
    expected_generation: u64,
) -> Result<ClipBackfillCounts, ClipBackfillError> {
    let assert_current = || {
        if GENERATION.load(Ordering::SeqCst) != expected_generation {
            Err(changed())
        } else {
            Ok(())
        }
    };
    for _attempt in 0..3 {
        assert_current()?;
        let previous = state.revision;
        let full = force
            || !state.ready
            || state
                .reconciled_at
                .elapsed()
                .unwrap_or(Duration::MAX)
                >= Duration::from_millis(RECONCILE_MS);
        read_clip_backfill_revision(conn)?;
        let mut affected = HashSet::new();
        for directory in &mut state.directories {
            for id in refresh_directory(&state.path, directory, full)? {
                affected.insert(id);
            }
        }
        assert_current()?;
        if !conn.is_autocommit() {
            state.ready = false;
            return transaction_counts(conn, &state.path, &state.model);
        }
        let revision = read_clip_backfill_revision(conn)?;
        let reload = full
            || previous.is_none()
            || previous.is_some_and(|p| {
                p.schema != revision.schema
                    || p.epoch != revision.epoch
                    || p.external != revision.external
                    || p.value < revision.floor
                    || p.value < revision.reset
                    || p.value > revision.value
            });
        if reload {
            state.contributions.clear();
            state.hashed = 0;
            if state.directories.iter().any(|d| !d.ids.is_empty()) {
                for row in load(conn, &state.model, None)? {
                    apply(state, row.id, Some(&row));
                }
            }
        } else if let Some(prev) = previous {
            let mut stmt =
                conn.prepare("SELECT id FROM temp.mc_clip_status_changes WHERE revision > ?1")?;
            let changed: Vec<i64> = stmt
                .query_map([prev.value], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for id in changed {
                affected.insert(id);
            }
            for chunk in affected.iter().copied().collect::<Vec<_>>().chunks(200) {
                let rows: HashMap<i64, Row> = load(conn, &state.model, Some(chunk))?
                    .into_iter()
                    .map(|r| (r.id, r))
                    .collect();
                for id in chunk {
                    apply(state, *id, rows.get(id));
                }
            }
        }
        state.revision = Some(revision);
        state.ready = true;
        let final_stamps: Vec<String> = state
            .directories
            .iter()
            .map(|d| stamp(&PathBuf::from(win32_join(&[state.path.as_str(), d.name]))).unwrap_or_else(|_| "missing".into()))
            .collect();
        assert_current()?;
        if !conn.is_autocommit() {
            state.ready = false;
            return transaction_counts(conn, &state.path, &state.model);
        }
        let end = read_clip_backfill_revision(conn)?;
        if final_stamps
            .iter()
            .enumerate()
            .any(|(i, value)| state.directories[i].stamp.as_deref() != Some(value.as_str()))
            || end.value != revision.value
            || end.external != revision.external
            || end.schema != revision.schema
            || end.epoch != revision.epoch
        {
            continue;
        }
        acknowledge_clip_backfill_revision(conn, revision.value)?;
        if full {
            state.reconciled_at = SystemTime::now();
        }
        let total = state.contributions.len() as i64;
        return Ok(ClipBackfillCounts {
            total,
            hashed: state.hashed,
            pending: total - state.hashed,
        });
    }
    state.ready = false;
    Err(changed())
}

pub fn clear_clip_backfill_counts() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    states().clear();
}

pub fn get_backfill_counts(
    conn: &Connection,
    db_path: &str,
    model: &str,
    fresh: bool,
) -> Result<ClipBackfillCounts, ClipBackfillError> {
    if db_path.is_empty() {
        return Ok(ClipBackfillCounts {
            total: 0,
            hashed: 0,
            pending: 0,
        });
    }
    if !conn.is_autocommit() {
        return transaction_counts(conn, db_path, model);
    }
    let key = state_key(db_path, model);
    let mut map = states();
    if !map.contains_key(&key) {
        map.insert(
            key.clone(),
            Arc::new(Mutex::new(State {
                path: db_path.to_string(),
                model: model.to_string(),
                ready: false,
                directories: DIRECTORIES
                    .iter()
                    .map(|name| Directory {
                        name,
                        stamp: None,
                        names: HashSet::new(),
                        ids: HashSet::new(),
                    })
                    .collect(),
                revision: None,
                contributions: HashMap::new(),
                hashed: 0,
                reconciled_at: SystemTime::UNIX_EPOCH,
            })),
        );
    }
    let state_mutex = Arc::clone(map.get(&key).unwrap());
    drop(map);
    let mut state = state_mutex.lock().unwrap();
    if state.path != db_path || state.model != model {
        *state = State {
            path: db_path.to_string(),
            model: model.to_string(),
            ready: false,
            directories: DIRECTORIES
                .iter()
                .map(|name| Directory {
                    name,
                    stamp: None,
                    names: HashSet::new(),
                    ids: HashSet::new(),
                })
                .collect(),
            revision: None,
            contributions: HashMap::new(),
            hashed: 0,
            reconciled_at: SystemTime::UNIX_EPOCH,
        };
    }
    let expected = GENERATION.load(Ordering::SeqCst);
    refresh(conn, &mut state, fresh, expected)
}

impl From<std::io::Error> for ClipBackfillError {
    fn from(_e: std::io::Error) -> ClipBackfillError {
        ClipBackfillError::Database
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::win32_join;

    #[test]
    fn counts_preview_and_embedding_rows() {
        let dir = std::env::temp_dir().join(format!("mc-clip-counts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(win32_join(&[dir.to_str().unwrap(), "media/images/thumbs"])).unwrap();
        let db = dir.join("db.sqlite");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE mediaTypes (id INTEGER PRIMARY KEY, type TEXT);
             CREATE TABLE media (id INTEGER PRIMARY KEY, mediaTypeId INTEGER);
             CREATE TABLE mediaClipEmbeddings (mediaId INTEGER PRIMARY KEY, embedding BLOB, dims INTEGER, model TEXT);",
        )
        .unwrap();
        conn.execute("INSERT INTO mediaTypes VALUES (1, 'image')", []).unwrap();
        conn.execute("INSERT INTO media VALUES (1, 1)", []).unwrap();
        std::fs::write(win32_join(&[dir.to_str().unwrap(), "media/images/thumbs/1.jpg"]), b"x").unwrap();
        let model = "test-model";
        let counts = get_backfill_counts(&conn, dir.to_str().unwrap(), model, false).unwrap();
        assert_eq!(counts.total, 1);
        assert_eq!(counts.pending, 1);
        conn.execute(
            "INSERT INTO mediaClipEmbeddings VALUES (1, zeroblob(12), 3, ?1)",
            [model],
        )
        .unwrap();
        let after = get_backfill_counts(&conn, dir.to_str().unwrap(), model, false).unwrap();
        assert_eq!(after.hashed, 1);
        assert_eq!(after.pending, 0);
    }
}
