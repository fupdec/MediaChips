//! Port of `api/services/duplicatesOnAdd.ts`.
//!
//! Checks every card added after the feature was enabled against the
//! maintenance similarity policy. New cards are found by an id watermark kept
//! in settings, so every import path is covered. Outcomes are events, progress
//! is a status the UI polls and controls.
//!
//! Auto-merge (Pro `duplicate_automerge`) needs the verified-copy merge
//! (`verifyCopiesForMerge` + similarity re-check), which `media_merge` does not
//! have, so it never runs here (as without Pro): every match becomes a `found`
//! event for review in Maintenance.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::repositories::{media, settings};
use crate::services::duplicate_similarity::{find_similarity_group_for_target, SimilarityTargetCache};
use crate::services::oshash_backfill::{compute_oshash, resolve_existing_path};

pub const DUPLICATES_ON_ADD_SETTING: &str = "duplicatesCheckOnAdd";
pub const DUPLICATES_ON_ADD_CURSOR_SETTING: &str = "duplicatesCheckOnAddCursor";
pub const DUPLICATES_ON_ADD_PAUSED_SETTING: &str = "duplicatesCheckOnAddPaused";

/// Cards per database read; the pass keeps going until nothing is pending.
const BATCH: i64 = 24;
const MAX_EVENTS: usize = 200;

#[derive(Default)]
struct EventLog {
    seq: i64,
    events: Vec<Value>,
}

#[derive(Default, Clone)]
struct RunStats {
    checked: i64,
    found: i64,
    merged: i64,
    current: Option<String>,
}

#[derive(Default)]
struct State {
    logs: HashMap<String, EventLog>,
    runs: HashMap<String, RunStats>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static RUNNING: AtomicBool = AtomicBool::new(false);
/// Bumped by pause/skip: a running pass sees the change and stops (the
/// `AbortController` of the Node worker).
static ABORT_GEN: AtomicU64 = AtomicU64::new(0);

fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(State::default))
}

fn setting_value(conn: &Connection, option: &str) -> Option<String> {
    let row = settings::find_by_option(conn, option).ok()?;
    match row.get("value") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn enabled_in(conn: &Connection) -> bool {
    setting_value(conn, DUPLICATES_ON_ADD_SETTING).as_deref() != Some("0")
}

fn paused_in(conn: &Connection) -> bool {
    setting_value(conn, DUPLICATES_ON_ADD_PAUSED_SETTING).as_deref() == Some("1")
}

/// `cursorOf`: `null` when unset, empty or not a finite number.
fn cursor_of(conn: &Connection) -> Option<i64> {
    let raw = setting_value(conn, DUPLICATES_ON_ADD_CURSOR_SETTING)?;
    let t = raw.trim();
    if raw.is_empty() {
        return None;
    }
    // JS `Number('  ')` is 0.
    let value = if t.is_empty() { 0.0 } else { t.parse::<f64>().ok()? };
    value.is_finite().then_some(value as i64)
}

fn set_cursor(conn: &Connection, id: i64) {
    let _ = settings::upsert_by_option(conn, DUPLICATES_ON_ADD_CURSOR_SETTING, Some(&id.to_string()));
}

fn max_id(conn: &Connection) -> i64 {
    conn.query_row("SELECT COALESCE(MAX(id), 0) FROM media", [], |r| r.get(0)).unwrap_or(0)
}

fn pending_in(conn: &Connection, cursor: i64) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM media WHERE id > ?1 AND COALESCE(deletedAt, '') = ''",
        [cursor],
        |r| r.get(0),
    )
    .unwrap_or(0)
}

/// `worker.status()`.
pub fn status(conn: &Connection, db_path: &str) -> Value {
    let enabled = enabled_in(conn);
    let cursor = cursor_of(conn);
    let pending = match (enabled, cursor) {
        (true, Some(c)) => pending_in(conn, c),
        _ => 0,
    };
    let stats = with_state(|s| s.runs.get(db_path).cloned()).unwrap_or_default();
    let paused = paused_in(conn);
    let state = if !enabled {
        "disabled"
    } else if pending == 0 {
        "idle"
    } else if paused {
        "paused"
    } else {
        "running"
    };
    json!({
        "state": state,
        "pending": pending,
        "checked": stats.checked,
        "found": stats.found,
        "merged": stats.merged,
        "current": if paused { None } else { stats.current },
    })
}

/// `worker.events(after)`.
pub fn events(conn: &Connection, db_path: &str, after: i64) -> Value {
    let (seq, list) = with_state(|s| {
        let log = s.logs.entry(db_path.to_string()).or_default();
        let list: Vec<Value> = log
            .events
            .iter()
            .filter(|e| e.get("seq").and_then(Value::as_i64).unwrap_or(0) > after)
            .cloned()
            .collect();
        (log.seq, list)
    });
    json!({ "seq": seq, "events": list, "status": status(conn, db_path) })
}

pub fn pause(conn: &Connection, db_path: &str) -> Value {
    let _ = settings::upsert_by_option(conn, DUPLICATES_ON_ADD_PAUSED_SETTING, Some("1"));
    ABORT_GEN.fetch_add(1, Ordering::SeqCst);
    status(conn, db_path)
}

/// Resume clears the flag; the periodic tick picks the work up within ~2 s.
pub fn resume(conn: &Connection, db_path: &str) -> Value {
    let _ = settings::upsert_by_option(conn, DUPLICATES_ON_ADD_PAUSED_SETTING, Some("0"));
    status(conn, db_path)
}

/// Marks every pending card as checked; they can still be reviewed from Maintenance.
pub fn skip(conn: &Connection, db_path: &str) -> Value {
    set_cursor(conn, max_id(conn));
    ABORT_GEN.fetch_add(1, Ordering::SeqCst);
    with_state(|s| s.runs.remove(db_path));
    status(conn, db_path)
}

fn push_found(conn: &Connection, db_path: &str, media_id: i64, name: &str, item_ids: &[i64]) {
    let at = crate::timestamps::now_iso(conn).unwrap_or_default();
    with_state(|s| {
        let log = s.logs.entry(db_path.to_string()).or_default();
        log.seq += 1;
        log.events.push(json!({
            "kind": "found",
            "mediaId": media_id,
            "name": name,
            "itemIds": item_ids,
            "seq": log.seq,
            "at": at,
        }));
        if log.events.len() > MAX_EVENTS {
            let drop = log.events.len() - MAX_EVENTS;
            log.events.drain(..drop);
        }
        s.runs.entry(db_path.to_string()).or_default().found += 1;
    });
}

struct NewCard {
    id: i64,
    path: String,
    name: Option<String>,
    filesize: f64,
    oshash: Option<String>,
    media_type: Option<String>,
}

impl NewCard {
    fn label(&self) -> String {
        match self.name.as_deref() {
            Some(n) if !n.is_empty() => n.to_string(),
            _ => self.path.clone(),
        }
    }
}

fn load_batch(conn: &Connection, from: i64) -> rusqlite::Result<Vec<NewCard>> {
    let mut stmt = conn.prepare(
        "SELECT m.id, m.path, m.name, m.filesize, m.oshash, mt.type AS mediaType \
         FROM media m LEFT JOIN mediaTypes mt ON mt.id = m.mediaTypeId \
         WHERE m.id > ?1 AND COALESCE(m.deletedAt, '') = '' ORDER BY m.id LIMIT ?2",
    )?;
    let rows = stmt.query_map(rusqlite::params![from, BATCH], |r| {
        Ok(NewCard {
            id: r.get(0)?,
            path: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            name: r.get(2)?,
            filesize: r.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
            oshash: r.get(4)?,
            media_type: r.get(5)?,
        })
    })?;
    rows.collect()
}

/// `backfillMediaFingerprint` for one new card (local files only: remote
/// sources are not readable by this backend). Errors are swallowed: path, name
/// and visual signals can still match.
fn hash_card(conn: &Connection, card: &NewCard) {
    let Some(resolved) = resolve_existing_path(&card.path) else { return };
    let Ok(value) = compute_oshash(&resolved) else { return };
    // `media_changed`: the card was deleted or moved while hashing.
    let still_same: bool = conn
        .query_row(
            "SELECT 1 FROM media WHERE id = ?1 AND path = ?2 AND deletedAt IS NULL",
            rusqlite::params![card.id, card.path],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if !still_same {
        return;
    }
    let mut patch = Map::new();
    patch.insert("oshash".into(), Value::String(value));
    let _ = media::update_by_id(conn, card.id, &patch, false);
}

fn check_card(conn: &Connection, db_path: &str, card: &NewCard, cache: &mut SimilarityTargetCache) {
    let still_there = conn
        .query_row(
            "SELECT 1 FROM media WHERE id = ?1 AND COALESCE(deletedAt, '') = ''",
            [card.id],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if !still_there {
        return;
    }
    let Ok(Some(group)) = find_similarity_group_for_target(conn, card.id, Some(cache)) else { return };
    if group.item_ids.len() < 2 {
        return;
    }
    push_found(conn, db_path, card.id, &card.label(), &group.item_ids);
}

fn set_current(db_path: &str, current: Option<String>) {
    with_state(|s| {
        if let Some(run) = s.runs.get_mut(db_path) {
            run.current = current;
        }
    });
}

/// `worker.tick()`: one pass over everything pending in the active library.
pub fn tick(db_path: &str) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = run_pass(db_path);
    set_current(db_path, None);
    RUNNING.store(false, Ordering::SeqCst);
}

fn run_pass(db_path: &str) -> rusqlite::Result<()> {
    let conn = crate::db::open_rw(db_path)?;
    let generation = ABORT_GEN.load(Ordering::SeqCst);
    let cursor = cursor_of(&conn);
    // While disabled (or on first run) only move the watermark: an existing library is never re-scanned.
    let Some(cursor) = cursor.filter(|_| enabled_in(&conn)) else {
        set_cursor(&conn, max_id(&conn));
        with_state(|s| s.runs.remove(db_path));
        return Ok(());
    };
    with_state(|s| {
        s.runs.entry(db_path.to_string()).or_default();
    });
    let mut cache = SimilarityTargetCache::default();
    let stop = |conn: &Connection| {
        ABORT_GEN.load(Ordering::SeqCst) != generation
            || crate::services::library_compat::is_library_blocked()
            || crate::runtime::active_db().as_deref() != Some(db_path)
            || !enabled_in(conn)
            || paused_in(conn)
    };
    loop {
        if stop(&conn) {
            return Ok(());
        }
        let from = cursor_of(&conn).unwrap_or(cursor);
        let rows = load_batch(&conn, from)?;
        if rows.is_empty() {
            // A finished run starts its counters over next time.
            with_state(|s| s.runs.remove(db_path));
            return Ok(());
        }
        // Exact copies are matched by oshash; hash new cards first when the import did not.
        for card in rows.iter().filter(|r| {
            r.oshash.as_deref().unwrap_or("").is_empty() && r.filesize > 8.0 && r.media_type.is_some()
        }) {
            if stop(&conn) {
                return Ok(());
            }
            set_current(db_path, Some(card.label()));
            hash_card(&conn, card);
        }
        for card in &rows {
            if stop(&conn) {
                return Ok(());
            }
            // The cursor may have been moved by "skip" while this batch was hashing.
            if cursor_of(&conn).unwrap_or(0) >= card.id {
                continue;
            }
            set_current(db_path, Some(card.label()));
            check_card(&conn, db_path, card, &mut cache);
            set_cursor(&conn, card.id);
            with_state(|s| s.runs.entry(db_path.to_string()).or_default().checked += 1);
        }
    }
}

/// Background driver: first tick after 5 s, then every 2 s, on the active library.
pub fn spawn_worker() {
    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(2));
        loop {
            interval.tick().await;
            if crate::services::library_compat::is_library_blocked() {
                continue;
            }
            let Some(db_path) = crate::runtime::active_db() else { continue };
            if !std::path::Path::new(&db_path).is_file() {
                continue;
            }
            let _ = tokio::task::spawn_blocking(move || tick(&db_path)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db() -> (std::path::PathBuf, String) {
        let dir = std::env::temp_dir().join(format!("mc-dup-on-add-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("db.sqlite").to_string_lossy().to_string();
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE settings (id INTEGER PRIMARY KEY, option TEXT, value TEXT, createdAt TEXT, updatedAt TEXT);
             CREATE TABLE mediaTypes (id INTEGER PRIMARY KEY, type TEXT);
             CREATE TABLE media (id INTEGER PRIMARY KEY, mediaTypeId INTEGER, path TEXT, name TEXT, basename TEXT,
               filesize REAL, oshash TEXT, visualHash TEXT, visualHashTiles TEXT, mediaCreatedAt TEXT,
               createdAt TEXT, deletedAt TEXT);
             CREATE TABLE videoMetadata (mediaId INTEGER, width REAL, height REAL);
             CREATE TABLE imageMetadata (mediaId INTEGER, width REAL, height REAL);
             INSERT INTO mediaTypes VALUES (1, 'video');
             INSERT INTO media (id, mediaTypeId, path, name, filesize, oshash) VALUES
               (1, 1, 'C:/x/a.mp4', 'a', 5000, '00000000000000aa');",
        )
        .unwrap();
        (dir, path)
    }

    #[test]
    fn first_pass_only_sets_watermark_then_reports_copies() {
        let (_dir, path) = temp_db();
        let conn = Connection::open(&path).unwrap();
        assert_eq!(status(&conn, &path)["state"], "idle");
        run_pass(&path).unwrap();
        assert_eq!(cursor_of(&conn), Some(1));
        conn.execute_batch(
            "INSERT INTO media (id, mediaTypeId, path, name, filesize, oshash) VALUES
               (2, 1, 'C:/y/a copy.mp4', 'a copy', 5000, '00000000000000aa'),
               (3, 1, 'C:/y/b.mp4', 'b', 7000, '00000000000000bb');",
        )
        .unwrap();
        assert_eq!(status(&conn, &path)["pending"], 2);
        // `run_pass` stops when the active library differs; drive the loop body directly.
        let mut cache = SimilarityTargetCache::default();
        for card in load_batch(&conn, 1).unwrap() {
            check_card(&conn, &path, &card, &mut cache);
            set_cursor(&conn, card.id);
        }
        let ev = events(&conn, &path, 0);
        assert_eq!(ev["seq"], 1);
        assert_eq!(ev["events"][0]["kind"], "found");
        assert_eq!(ev["events"][0]["mediaId"], 2);
        assert_eq!(ev["events"][0]["itemIds"], json!([1, 2]));
        assert_eq!(events(&conn, &path, 1)["events"], json!([]));
        assert_eq!(ev["status"]["state"], "idle");

        conn.execute("INSERT INTO media (id, mediaTypeId, path, filesize) VALUES (4, 1, 'z', 1)", []).unwrap();
        assert_eq!(pause(&conn, &path)["state"], "paused");
        assert_eq!(resume(&conn, &path)["state"], "running");
        assert_eq!(skip(&conn, &path)["state"], "idle");
        settings::upsert_by_option(&conn, DUPLICATES_ON_ADD_SETTING, Some("0")).unwrap();
        assert_eq!(status(&conn, &path)["state"], "disabled");
    }
}
