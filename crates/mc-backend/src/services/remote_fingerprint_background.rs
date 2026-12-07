//! Port of `api/services/remoteFingerprintBackground.ts`.
//!
//! Hashes remote cards (cloud, Google Drive, NAS) and older local cards that
//! share a size and media type with a remote one, so copy discovery and the
//! duplicate finder can match them. Large same-size pairs go first. Four cards
//! per tick, one read at a time; each is a `remoteFingerprint` run of the Tasks
//! panel. Failed cards are left for a manual retry or the next session.
//!
//! The `remoteOshashBackground` setting set to `'0'` turns it off.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use rusqlite::Connection;
use serde_json::json;

use crate::services::duplicate_similarity::read_duplicate_policy;
use crate::services::nas_media_assets;
use crate::services::oshash_backfill::{backfill_media_fingerprint, MediaRow, Status};

/// `REMOTE_OSHASH_SETTING`.
pub const REMOTE_OSHASH_SETTING: &str = "remoteOshashBackground";
const BATCH: usize = 4;

const HASHABLE_PATH_SQL: &str = "(m.path LIKE 'nas://%' OR m.path LIKE 'gdrive://%'
  OR m.path LIKE 'onedrive://%' OR m.path LIKE 'dropbox://%' OR instr(m.path, '://') = 0)";

/// Large cards without a fingerprint that share an exact byte size with
/// another live card of the same media type, largest first. Size only
/// nominates the pair; oshash still decides the match.
fn size_candidates_sql() -> String {
    format!(
        "SELECT m.id, m.path, m.filesize, mt.type AS mediaType, 1 AS eligible
  FROM media m INDEXED BY media_filesize_copy_discovery_idx
  LEFT JOIN mediaTypes mt ON mt.id = m.mediaTypeId
  WHERE m.filesize >= ?1 AND COALESCE(m.oshash, '') = '' AND COALESCE(m.deletedAt, '') = ''
    AND {HASHABLE_PATH_SQL}
    AND EXISTS (
      SELECT 1 FROM media other INDEXED BY media_filesize_copy_discovery_idx
      WHERE other.filesize = m.filesize AND other.id != m.id AND other.mediaTypeId IS m.mediaTypeId
        AND COALESCE(other.deletedAt, '') = ''
    )
  ORDER BY m.filesize DESC, m.id
  LIMIT 64"
    )
}

/// The next 256 cards after the cursor, each flagged `eligible`.
const PAGE_SQL: &str = "
  WITH page AS MATERIALIZED (
    SELECT id, path, filesize, oshash, contentHash, mediaTypeId, deletedAt
    FROM media WHERE id > ?1 ORDER BY id LIMIT 256
  )
  SELECT m.id, m.path, m.filesize, mt.type AS mediaType,
    (m.filesize > 8 AND COALESCE(m.oshash, '') = '' AND COALESCE(m.deletedAt, '') = ''
    AND (m.path LIKE 'nas://%' OR m.path LIKE 'gdrive://%'
      OR m.path LIKE 'onedrive://%' OR m.path LIKE 'dropbox://%'
      OR (instr(m.path, '://') = 0 AND EXISTS (
        SELECT 1 FROM media remote INDEXED BY media_filesize_copy_discovery_idx
        WHERE remote.filesize = m.filesize AND remote.mediaTypeId = m.mediaTypeId
          AND COALESCE(remote.deletedAt, '') = ''
          AND (remote.path LIKE 'nas://%' OR remote.path LIKE 'gdrive://%'
            OR remote.path LIKE 'onedrive://%' OR remote.path LIKE 'dropbox://%')
      )))) AS eligible
  FROM page m LEFT JOIN mediaTypes mt ON mt.id = m.mediaTypeId
  ORDER BY m.id";

struct Row {
    media: MediaRow,
    media_type: Option<String>,
    eligible: bool,
}

fn query_rows(conn: &Connection, sql: &str, arg: i64) -> Vec<Row> {
    conn.prepare(sql)
        .and_then(|mut stmt| {
            stmt.query_map([arg], |r| {
                Ok(Row {
                    media: MediaRow {
                        id: r.get(0)?,
                        path: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                        filesize: r.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
                    },
                    media_type: r.get(3)?,
                    eligible: r.get::<_, Option<i64>>(4)?.unwrap_or(0) != 0,
                })
            })?
            .collect()
        })
        .unwrap_or_default()
}

fn enabled(conn: &Connection) -> bool {
    let row = crate::repositories::settings::find_by_option(conn, REMOTE_OSHASH_SETTING).unwrap_or_default();
    row.get("value").and_then(|v| v.as_str()) != Some("0")
}

#[derive(Default)]
struct State {
    /// `(db_file, cursor)`.
    cursor: Option<(String, i64)>,
    /// `(db_file, identities)` already tried this session.
    attempted: Vec<(String, HashSet<String>)>,
}

fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    f(&mut STATE.get_or_init(Default::default).lock().unwrap_or_else(|p| p.into_inner()))
}

fn identity(row: &MediaRow) -> String {
    json!([row.id, row.path, row.filesize]).to_string()
}

fn seen(db_file: &str, identity: &str) -> bool {
    with_state(|s| s.attempted.iter().any(|(db, set)| db == db_file && set.contains(identity)))
}

fn remember(db_file: &str, identity: String) {
    with_state(|s| match s.attempted.iter_mut().find(|(db, _)| db == db_file) {
        Some((_, set)) => {
            set.insert(identity);
        }
        None => s.attempted.push((db_file.to_string(), HashSet::from([identity]))),
    })
}

fn set_cursor(db_file: &str, cursor: i64) {
    with_state(|s| s.cursor = Some((db_file.to_string(), cursor)));
}

/// Hashes one card as a `remoteFingerprint` unit; a missing file is not counted.
fn hash(conn: &Connection, db_file: &str, row: &MediaRow) -> Status {
    crate::controllers::background_tasks::track_background_work(
        "remoteFingerprint",
        || {
            if row.path.starts_with("nas://") {
                nas_media_assets::wait_for_foreground_idle();
            }
            let check = || -> Result<(), String> {
                if crate::runtime::active_db().as_deref() != Some(db_file) {
                    return Err("library_changed".into());
                }
                if !enabled(conn) {
                    return Err("Background fingerprinting disabled".into());
                }
                Ok(())
            };
            backfill_media_fingerprint(conn, row, &check)
        },
        |status| *status != Status::Missing,
    )
}

fn running_flag() -> &'static AtomicBool {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    &RUNNING
}

/// `tick()` of `createRemoteFingerprintBackground`.
fn tick() {
    if nas_media_assets::is_foreground_busy() || running_flag().swap(true, Ordering::SeqCst) {
        return;
    }
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            running_flag().store(false, Ordering::SeqCst);
        }
    }
    let _reset = Reset;
    let Some(db_file) = crate::runtime::active_db() else { return };
    let Ok(conn) = crate::db::open_rw(&db_file) else { return };
    run_tick(&conn, &db_file, &|| crate::runtime::active_db().as_deref() == Some(db_file.as_str()), &mut |row| {
        hash(&conn, &db_file, row)
    });
}

/// One pass: size candidates, then a page from the cursor; at most `BATCH` hashes.
fn run_tick(conn: &Connection, db_file: &str, current: &dyn Fn() -> bool, hash: &mut dyn FnMut(&MediaRow) -> Status) {
    if !enabled(conn) {
        return;
    }
    let mut processed = 0;
    let min_bytes = read_duplicate_policy(conn).size_candidate_min_bytes;
    if min_bytes > 0 {
        for row in query_rows(conn, &size_candidates_sql(), min_bytes) {
            if !current() || !enabled(conn) {
                return;
            }
            let id = identity(&row.media);
            if row.media_type.is_none() || seen(db_file, &id) {
                continue;
            }
            hash(&row.media);
            remember(db_file, id);
            processed += 1;
            if processed == BATCH {
                return;
            }
        }
    }
    let cursor = with_state(|s| match &s.cursor {
        Some((db, c)) if db == db_file => *c,
        _ => 0,
    });
    let rows = query_rows(conn, PAGE_SQL, cursor);
    if rows.is_empty() {
        set_cursor(db_file, 0);
    }
    for row in rows {
        if !current() || !enabled(conn) {
            return;
        }
        let id = identity(&row.media);
        if !row.eligible || row.media_type.is_none() || seen(db_file, &id) {
            set_cursor(db_file, row.media.id);
            continue;
        }
        hash(&row.media);
        remember(db_file, id);
        set_cursor(db_file, row.media.id);
        processed += 1;
        if processed == BATCH {
            break;
        }
    }
}

/// Background driver: first tick 5 s after launch, then every 10 s.
pub fn spawn_worker() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(5));
        loop {
            if !crate::services::library_compat::is_library_blocked() {
                tick();
            }
            std::thread::sleep(Duration::from_secs(10));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE mediaTypes (id INTEGER PRIMARY KEY, type TEXT);
             CREATE TABLE media (id INTEGER PRIMARY KEY, path TEXT, filesize INTEGER, oshash TEXT, contentHash TEXT,
               mediaTypeId INTEGER, deletedAt TEXT);
             CREATE INDEX media_filesize_copy_discovery_idx ON media (filesize);
             CREATE TABLE settings (id INTEGER PRIMARY KEY, option TEXT, value TEXT);
             INSERT INTO mediaTypes VALUES (1, 'video');
             INSERT INTO media VALUES (1, 'C:/lonely.mp4', 100, NULL, NULL, 1, NULL);
             INSERT INTO media VALUES (2, 'C:/twin.mp4', 200, NULL, NULL, 1, NULL);
             INSERT INTO media VALUES (3, 'gdrive://twin', 200, NULL, NULL, 1, NULL);
             INSERT INTO media VALUES (4, 'nas://c/hashed', 300, 'abc', NULL, 1, NULL);
             INSERT INTO media VALUES (5, 'onedrive://c/k', 400, NULL, NULL, 1, NULL);
             INSERT INTO media VALUES (6, 'dropbox://c/gone', 500, NULL, NULL, 1, '2026-01-01');",
        )
        .unwrap();
        conn
    }

    #[test]
    fn page_hashes_remote_cards_and_local_twins_of_remote_ones() {
        let conn = library();
        // Size candidates off, so only the page walk runs.
        conn.execute(
            "INSERT INTO settings (option, value) VALUES ('duplicateSimilarityPolicy', '{\"sizeCandidateMinBytes\":0}')",
            [],
        )
        .unwrap();
        let db = "test-page-db";
        let mut hashed = Vec::new();
        run_tick(&conn, db, &|| true, &mut |row| {
            hashed.push(row.id);
            Status::Hashed
        });
        assert_eq!(hashed, vec![2, 3, 5]);
        // Every card was tried once; the next pass hashes nothing new.
        let mut again = Vec::new();
        run_tick(&conn, db, &|| true, &mut |row| {
            again.push(row.id);
            Status::Hashed
        });
        assert!(again.is_empty());
        // Turned off by the setting.
        conn.execute("INSERT INTO settings (option, value) VALUES ('remoteOshashBackground', '0')", []).unwrap();
        assert!(!enabled(&conn));
    }

    #[test]
    fn same_size_pairs_go_first_largest_first() {
        let conn = library();
        conn.execute_batch(
            "INSERT INTO media VALUES (7, 'C:/big-a.mp4', 9000, NULL, NULL, 1, NULL);
             INSERT INTO media VALUES (8, 'C:/big-b.mp4', 9000, NULL, NULL, 1, NULL);
             INSERT INTO settings (option, value) VALUES ('duplicateSimilarityPolicy', '{\"sizeCandidateMinBytes\":150}');",
        )
        .unwrap();
        let mut hashed = Vec::new();
        run_tick(&conn, "test-size-db", &|| true, &mut |row| {
            hashed.push(row.id);
            Status::Hashed
        });
        assert_eq!(hashed, vec![7, 8, 2, 3]);
    }
}
