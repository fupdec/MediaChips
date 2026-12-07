//! Port of `api/services/cloudAccounts/metadataBackfill.ts`.
//!
//! `refresh_cloud_media_metadata` fills the gaps of a Google Drive / OneDrive /
//! Dropbox card (filesize, dimensions, duration…) from the provider's metadata
//! API. It never streams or downloads the original. NAS cards delegate to the
//! NAS media-assets worker. Each unit runs as a `cloudMetadata` run of the
//! Tasks panel.
//!
//! The background driver walks the cards that still miss metadata, 16 per tick
//! in pairs, and rescans from the start 15 minutes after a short page.
//!
//! State is process-wide; identities carry the library path, so libraries do
//! not share retries (Node keeps one map per open library).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension};
use serde_json::json;

use crate::controllers::source_catalog::{resolve_location, ResolvedLocation};
use crate::services::nas_media_assets;
use crate::services::remote_source::{self, RemoteErr};

/// `CLOUD_METADATA_RETRY_MS`: 15 minutes.
pub const CLOUD_METADATA_RETRY_MS: u64 = 15 * 60_000;
const CONCURRENCY: usize = 2;
const MAX_PENDING: usize = 128;
const MAX_ATTEMPTED: usize = 5000;
const STAT_TIMEOUT: Duration = Duration::from_secs(30);
const BATCH_SIZE: usize = 16;

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// A unit in flight that later callers for the same identity wait on.
#[derive(Default)]
struct Pending {
    result: Mutex<Option<Result<bool, String>>>,
    done: Condvar,
}

#[derive(Default)]
struct State {
    pending: HashMap<String, Arc<Pending>>,
    /// Insertion-ordered `(identity, attemptedAt)`, capped at `MAX_ATTEMPTED`.
    attempted: Vec<(String, u64)>,
    waiting: usize,
    running: usize,
    /// `(db_file, cursor, nextScan)` of the background driver.
    cursor: Option<(String, i64, u64)>,
}

fn state() -> &'static (Mutex<State>, Condvar) {
    static STATE: OnceLock<(Mutex<State>, Condvar)> = OnceLock::new();
    STATE.get_or_init(Default::default)
}

fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    f(&mut state().0.lock().unwrap_or_else(|p| p.into_inner()))
}

fn remote_code(e: RemoteErr) -> String {
    match e {
        RemoteErr::Code(c) => c,
        RemoteErr::Stop => "aborted".into(),
    }
}

/// What a unit pins: the card's location and its connection.
#[derive(PartialEq)]
struct Pin {
    path: String,
    location_id: String,
    connection_id: String,
    resource_key: String,
    version: String,
    config: Option<String>,
    credential_ref: Option<String>,
}

fn pin_of(conn: &Connection, resolved: &ResolvedLocation) -> Option<Pin> {
    let location = resolved.location.as_ref()?;
    let (config, credential_ref) = conn
        .query_row("SELECT config, credentialRef FROM sourceConnections WHERE id = ?1", [&location.connection_id], |r| {
            Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?))
        })
        .optional()
        .ok()
        .flatten()
        .unwrap_or((None, None));
    Some(Pin {
        path: resolved.path.clone(),
        location_id: location.id.clone(),
        connection_id: location.connection_id.clone(),
        resource_key: location.resource_key.clone(),
        version: location.version.clone(),
        config,
        credential_ref,
    })
}

/// `assertCurrent()`: the active library and the card's location are unchanged.
fn assert_current(db_file: &str, id: i64, pin: &Pin) -> Result<(), String> {
    if crate::runtime::active_db().as_deref() != Some(db_file) {
        return Err("library_changed".into());
    }
    let conn = crate::db::open_readonly(db_file).map_err(|e| e.to_string())?;
    let latest = resolve_location(&conn, id)?;
    if latest.provider == "local" || pin_of(&conn, &latest).as_ref() != Some(pin) {
        return Err("source_changed".into());
    }
    Ok(())
}

/// The card's media kind (`video`, `audio`, `image`, …) or "".
fn media_kind(conn: &Connection, id: i64) -> String {
    conn.query_row(
        "SELECT t.type FROM media m JOIN mediaTypes t ON t.id = m.mediaTypeId WHERE m.id = ?1",
        [id],
        |r| r.get::<_, Option<String>>(0),
    )
    .optional()
    .ok()
    .flatten()
    .flatten()
    .unwrap_or_default()
}

fn run_unit(db_file: &str, id: i64, pin: &Pin) -> Result<bool, String> {
    assert_current(db_file, id, pin)?;
    let conn = crate::db::open_rw(db_file).map_err(|e| e.to_string())?;
    let source = remote_source::open(&conn, &pin.connection_id).map_err(remote_code)?;
    let file = remote_source::block_on(async {
        tokio::time::timeout(STAT_TIMEOUT, source.stat(&pin.resource_key))
            .await
            .unwrap_or_else(|_| Err(RemoteErr::Code("timeout".into())))
    })
    .map_err(remote_code)?;
    assert_current(db_file, id, pin)?;
    if file.is_dir || file.key != pin.resource_key || (!pin.version.is_empty() && file.version != pin.version) {
        return Err("source_changed".into());
    }
    let kind = media_kind(&conn, id);
    if !file.content_type.starts_with(&format!("{kind}/")) {
        return Err("unsupported_media".into());
    }
    let before = nas_media_assets::read_metadata(&conn, id);
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    crate::controllers::cloud_accounts::fill_cloud_media_metadata(&tx, id, &kind, &file.raw)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(nas_media_assets::read_metadata(&conn, id) != before)
}

/// Holds one of the `CONCURRENCY` queue slots until dropped.
struct SlotGuard;

impl SlotGuard {
    fn acquire() -> Self {
        let (lock, cv) = state();
        let mut s = lock.lock().unwrap_or_else(|p| p.into_inner());
        while s.running >= CONCURRENCY {
            s = cv.wait(s).unwrap_or_else(|p| p.into_inner());
        }
        s.running += 1;
        s.waiting -= 1;
        SlotGuard
    }
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        let (lock, cv) = state();
        lock.lock().unwrap_or_else(|p| p.into_inner()).running -= 1;
        cv.notify_all();
    }
}

/// `refreshCloudMediaMetadata(db, mediaId, {background})` on `db_file`.
/// `Ok(true)` when metadata changed.
pub(crate) fn refresh_cloud_media_metadata(db_file: &str, id: i64, background: bool) -> Result<bool, String> {
    if background {
        nas_media_assets::wait_for_foreground_idle();
    }
    let conn = crate::db::open_readonly(db_file).map_err(|e| e.to_string())?;
    let card: Option<String> =
        conn.query_row("SELECT path FROM media WHERE id = ?1", [id], |r| r.get(0)).optional().map_err(|e| e.to_string())?;
    if card.as_deref().is_some_and(|p| crate::controllers::media_relink::parse_nas_media_path(p).is_some()) {
        drop(conn);
        return nas_media_assets::ensure(id, false);
    }
    let resolved = resolve_location(&conn, id)?;
    if !crate::controllers::cloud_accounts::is_cloud_metadata_path(&resolved.path)
        || resolved.provider == "local"
        || resolved.provider == "nas"
    {
        return Ok(false);
    }
    let Some(pin) = pin_of(&conn, &resolved) else { return Ok(false) };
    drop(conn);
    let lib = std::path::Path::new(db_file).parent().map(|p| p.display().to_string()).unwrap_or_default();
    let identity = json!([lib, id, pin.path, pin.location_id, pin.resource_key, pin.version]).to_string();
    let now = now_ms();

    enum Admit {
        Wait(Arc<Pending>),
        Skip,
        Full,
        Run(Arc<Pending>),
    }
    let admit = with_state(|s| {
        if let Some(previous) = s.pending.get(&identity) {
            return Admit::Wait(previous.clone());
        }
        let attempted = s.attempted.iter().find(|(k, _)| k == &identity).map(|(_, at)| *at);
        if attempted.is_some_and(|at| at + CLOUD_METADATA_RETRY_MS > now) {
            return Admit::Skip;
        }
        if s.waiting >= MAX_PENDING {
            return Admit::Full;
        }
        s.waiting += 1;
        let pending = Arc::new(Pending::default());
        s.pending.insert(identity.clone(), pending.clone());
        Admit::Run(pending)
    });
    let pending = match admit {
        Admit::Skip => return Ok(false),
        Admit::Full => return Err("queue_full".into()),
        Admit::Wait(previous) => {
            let mut result = previous.result.lock().unwrap_or_else(|p| p.into_inner());
            while result.is_none() {
                result = previous.done.wait(result).unwrap_or_else(|p| p.into_inner());
            }
            let changed = result.clone().unwrap_or(Ok(false))?;
            drop(result);
            assert_current(db_file, id, &pin)?;
            return Ok(changed);
        }
        Admit::Run(pending) => pending,
    };
    let result = {
        let _slot = SlotGuard::acquire();
        crate::controllers::background_tasks::track_background_work(
            "cloudMetadata",
            || run_unit(db_file, id, &pin),
            |_| true,
        )
    };
    with_state(|s| {
        s.pending.remove(&identity);
        s.attempted.retain(|(k, _)| k != &identity);
        if s.attempted.len() >= MAX_ATTEMPTED {
            s.attempted.remove(0);
        }
        s.attempted.push((identity, now_ms()));
    });
    *pending.result.lock().unwrap_or_else(|p| p.into_inner()) = Some(result.clone());
    pending.done.notify_all();
    result
}

/// Cards that still miss metadata the provider can fill (`pendingSql`).
/// Only fields the provider supports are requested, so Google Drive / Dropbox
/// files without codec or bitrate do not loop forever.
const PENDING_SQL: &str = "
  SELECT m.id FROM media m JOIN mediaTypes t ON t.id = m.mediaTypeId
  LEFT JOIN videoMetadata v ON v.mediaId = m.id LEFT JOIN imageMetadata i ON i.mediaId = m.id
  WHERE m.id > ?1 AND (m.deletedAt IS NULL OR m.deletedAt = '')
    AND (m.path LIKE 'gdrive://%' OR m.path LIKE 'onedrive://%' OR m.path LIKE 'dropbox://%')
    AND t.type IN ('video','audio','image') AND (
      COALESCE(m.filesize,0) <= 0
      OR (t.type = 'image' AND (COALESCE(i.width,0) <= 0 OR COALESCE(i.height,0) <= 0))
      OR (t.type = 'video' AND (COALESCE(v.duration,0) <= 0 OR COALESCE(v.width,0) <= 0 OR COALESCE(v.height,0) <= 0))
      OR (m.path LIKE 'onedrive://%' AND t.type IN ('video','audio') AND (
        COALESCE(v.duration,0) <= 0 OR COALESCE(v.bitrate,0) <= 0
        OR (t.type = 'video' AND (COALESCE(v.fps,0) <= 0 OR COALESCE(TRIM(v.codec),'') = '')))))
  ORDER BY m.id LIMIT ?2";

fn pending_ids(conn: &Connection, after: i64, limit: usize) -> Vec<i64> {
    conn.prepare(PENDING_SQL)
        .and_then(|mut stmt| stmt.query_map(rusqlite::params![after, limit as i64], |r| r.get(0))?.collect())
        .unwrap_or_default()
}

fn running_flag() -> &'static AtomicBool {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    &RUNNING
}

/// `tick()` of `createCloudMetadataBackfill`.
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
    let (cursor, next_scan) = with_state(|s| match &s.cursor {
        Some((db, cursor, next)) if db == &db_file => (*cursor, *next),
        _ => (0, 0),
    });
    if next_scan > now_ms() {
        return;
    }
    let rows = match crate::db::open_readonly(&db_file) {
        Ok(conn) => pending_ids(&conn, cursor, BATCH_SIZE),
        Err(_) => return,
    };
    let current = || crate::runtime::active_db().as_deref() == Some(db_file.as_str());
    for pair in rows.chunks(2) {
        if !current() {
            return;
        }
        std::thread::scope(|scope| {
            for id in pair {
                let db = db_file.as_str();
                // Offline / pending provider metadata is retried on the next pass.
                scope.spawn(move || {
                    let _ = refresh_cloud_media_metadata(db, *id, true);
                });
            }
        });
        if !current() {
            return;
        }
    }
    let next = if rows.len() < BATCH_SIZE {
        (0, now_ms() + CLOUD_METADATA_RETRY_MS)
    } else {
        (*rows.last().unwrap_or(&cursor), 0)
    };
    with_state(|s| s.cursor = Some((db_file, next.0, next.1)));
}

/// Background driver: first tick 8.5 s after launch, then every 10 s.
pub fn spawn_worker() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(8_500));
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

    #[test]
    fn pending_sql_asks_only_for_fields_the_provider_has() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE mediaTypes (id INTEGER PRIMARY KEY, type TEXT);
             CREATE TABLE media (id INTEGER PRIMARY KEY, path TEXT, mediaTypeId INTEGER, filesize INTEGER, deletedAt TEXT);
             CREATE TABLE videoMetadata (mediaId INTEGER, duration REAL, width INTEGER, height INTEGER, bitrate INTEGER, fps REAL, codec TEXT);
             CREATE TABLE imageMetadata (mediaId INTEGER, width INTEGER, height INTEGER);
             INSERT INTO mediaTypes VALUES (1, 'video'), (2, 'image'), (3, 'audio'), (4, 'text');
             -- complete Drive video without codec/bitrate: not pending
             INSERT INTO media VALUES (1, 'gdrive://a', 1, 10, NULL);
             INSERT INTO videoMetadata VALUES (1, 5, 640, 480, 0, 0, '');
             -- same on OneDrive: pending (bitrate/fps/codec are known there)
             INSERT INTO media VALUES (2, 'onedrive://c/a', 1, 10, NULL);
             INSERT INTO videoMetadata VALUES (2, 5, 640, 480, 0, 0, '');
             -- image without dimensions: pending
             INSERT INTO media VALUES (3, 'dropbox://c/a', 2, 10, NULL);
             -- local, deleted and text cards: never
             INSERT INTO media VALUES (4, 'C:/a.mp4', 1, 0, NULL);
             INSERT INTO media VALUES (5, 'gdrive://b', 1, 0, '2026-01-01');
             INSERT INTO media VALUES (6, 'gdrive://t', 4, 0, NULL);
             -- audio without size: pending
             INSERT INTO media VALUES (7, 'gdrive://s', 3, 0, NULL);",
        )
        .unwrap();
        assert_eq!(pending_ids(&conn, 0, 16), vec![2, 3, 7]);
        assert_eq!(pending_ids(&conn, 2, 1), vec![3]);
    }
}
