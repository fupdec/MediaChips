//! Read-only SQLite access for MediaChips databases.
//!
//! During the migration this layer ONLY reads. Every connection is opened with
//! `SQLITE_OPEN_READ_ONLY`, so it can inspect an existing library without any
//! risk of running a migration or otherwise modifying the user's data. Write
//! support and the migration/`schemaRepair` logic come in a later step, behind
//! an explicit opt-in.
//!
//! Database layout mirrors the Node backend (see `app/server/database.ts` and
//! `app/server/databaseDiscovery.ts`): each library lives at
//! `<app_storage>/<id>/db.sqlite`, where `<id>` is a 12-hex-char folder name.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use serde::Serialize;

/// One discovered database folder.
#[derive(Debug, Serialize)]
pub struct DbEntry {
    pub id: String,
    pub path: String,
}

/// A read-only snapshot of a database's shape.
#[derive(Debug, Serialize)]
pub struct DbInfo {
    pub path: String,
    pub tables: Vec<String>,
    /// Row count of the `media` table when present (active + trashed rows).
    pub media_count: Option<i64>,
}

/// Open a SQLite file strictly read-only. The URI flag lets callers pass
/// `file:...?immutable=1` later if we want to avoid touching -wal/-shm at all.
pub fn open_readonly<P: AsRef<Path>>(path: P) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )?;
    crate::services::text_functions::register_text_functions(&conn)?;
    Ok(conn)
}

/// List user tables (excludes SQLite's internal `sqlite_*` tables).
pub fn list_tables(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT name FROM sqlite_master \
         WHERE type = 'table' AND name NOT LIKE 'sqlite_%' \
         ORDER BY name",
    )?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    rows.collect()
}

/// Count rows of a known table. The name is validated against the DB's own
/// table list (never interpolated from untrusted input) before use.
pub fn count_rows(conn: &Connection, table: &str) -> rusqlite::Result<i64> {
    let known = list_tables(conn)?;
    if !known.iter().any(|t| t == table) {
        return Err(rusqlite::Error::InvalidQuery);
    }
    conn.query_row(&format!("SELECT COUNT(*) FROM \"{table}\""), [], |row| row.get(0))
}

/// Open read-only and return a shape snapshot.
pub fn inspect<P: AsRef<Path>>(path: P) -> rusqlite::Result<DbInfo> {
    let path_str = path.as_ref().to_string_lossy().to_string();
    let conn = open_readonly(&path)?;
    let tables = list_tables(&conn)?;
    let media_count = if tables.iter().any(|t| t == "media") {
        count_rows(&conn, "media").ok()
    } else {
        None
    };
    Ok(DbInfo {
        path: path_str,
        tables,
        media_count,
    })
}

/// Discover library databases under an `app_storage` directory: immediate child
/// folders that contain a `db.sqlite` file. Mirrors `databaseDiscovery.ts`.
pub fn discover(app_storage: &Path) -> Vec<DbEntry> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(app_storage) else {
        return out;
    };
    for entry in entries.flatten() {
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let db_file: PathBuf = entry.path().join("db.sqlite");
        if db_file.is_file() {
            out.push(DbEntry {
                id: entry.file_name().to_string_lossy().to_string(),
                path: db_file.to_string_lossy().to_string(),
            });
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// Open a database read/write for the data API, applying the same connection
/// pragmas the Node backend sets at runtime (`api/db/pragmas.ts` via
/// `applySqlitePragmas`): foreign keys on, WAL, NORMAL sync, in-memory temp
/// store, 64 MiB page cache. `foreign_keys` in particular is per-connection and
/// defaults off, so it must be set here to match Node's behavior.
///
/// Connections are pooled per database path: Node keeps one long-lived
/// connection, while opening a fresh one per request costs the pragmas, the
/// change-history triggers and a cold page cache on every call. A connection
/// goes back to the pool when the returned [`DbConn`] drops, unless it is still
/// inside a transaction, was marked with [`DbConn::no_reuse`], or the pool was
/// flushed meanwhile ([`close_idle_connections`]).
pub fn open_rw<P: AsRef<Path>>(path: P) -> rusqlite::Result<DbConn> {
    let key = path.as_ref().to_string_lossy().to_string();
    let generation = pool_generation();
    while let Some(idle) = take_idle(&key) {
        // Another connection (migration, schema repair, reset) may have changed
        // the schema: the TEMP change-history triggers were built for the old
        // columns, so such a connection is closed instead of reused.
        match schema_version(&idle.conn) {
            Ok(v) if v == idle.schema_version => {
                return Ok(DbConn { conn: Some(idle.conn), key, generation, schema_version: v, reuse: true });
            }
            _ => drop(idle),
        }
    }
    let conn = Connection::open(path)?;
    // better-sqlite3 waits up to 5 s for a lock by default; without this every
    // concurrent writer fails at once with "database is locked".
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.execute_batch(
        "PRAGMA foreign_keys=ON;
         PRAGMA journal_mode=WAL;
         PRAGMA synchronous=NORMAL;
         PRAGMA temp_store=MEMORY;
         PRAGMA cache_size=-64000;",
    )?;
    apply_desktop_mmap(&conn);
    optimize_on_open(&conn);
    // installChangeHistory: per-connection TEMP audit triggers (no-op before the
    // library schema exists).
    crate::services::change_history::install_change_history_at(&conn, Some(&key))?;
    // registerTextFunctions: mc_lower / regexp / mc_country_* used by filters.
    crate::services::text_functions::register_text_functions(&conn)?;
    let schema_version = schema_version(&conn)?;
    Ok(DbConn { conn: Some(conn), key, generation, schema_version, reuse: true })
}

/// 256 MiB mapped reads — same as Node `SQLITE_MMAP_SIZE`. Desktop only: Docker
/// / NAS libraries often sit on network or FUSE volumes where mmap is unreliable.
const SQLITE_MMAP_SIZE: i64 = 256 * 1024 * 1024;
/// Rows sampled per index by ANALYZE inside PRAGMA optimize (`SQLITE_ANALYSIS_LIMIT`).
const SQLITE_ANALYSIS_LIMIT: i64 = 400;

fn is_desktop_child() -> bool {
    std::env::var("ELECTRON_RUN_AS_NODE").ok().as_deref() == Some("1")
        || std::env::var("MEDIA_CHIPS_DESKTOP").ok().as_deref() == Some("1")
}

fn apply_desktop_mmap(conn: &Connection) {
    if !is_desktop_child() {
        return;
    }
    let _ = conn.pragma_update(None, "mmap_size", SQLITE_MMAP_SIZE);
}

/// `optimizeSqliteOnOpen`: refresh planner stats so tag/meta filters keep using
/// the right indexes. 0x10002 is SQLite's recommended mask for a fresh long-lived
/// connection; analysis_limit keeps it cheap on huge libraries.
fn optimize_on_open(conn: &Connection) {
    let _ = conn.pragma_update(None, "analysis_limit", SQLITE_ANALYSIS_LIMIT);
    let _ = conn.execute_batch("PRAGMA optimize=0x10002;");
}

/// Idle connections kept per database path. Requests beyond this still get a
/// connection; it is just closed instead of pooled when they finish.
const MAX_IDLE_PER_DB: usize = 8;

struct IdleConn {
    conn: Connection,
    schema_version: i64,
}

#[derive(Default)]
struct Pool {
    generation: u64,
    idle: std::collections::HashMap<String, Vec<IdleConn>>,
}

fn pool() -> std::sync::MutexGuard<'static, Pool> {
    static POOL: std::sync::OnceLock<std::sync::Mutex<Pool>> = std::sync::OnceLock::new();
    POOL.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

fn pool_generation() -> u64 {
    pool().generation
}

fn take_idle(key: &str) -> Option<IdleConn> {
    pool().idle.get_mut(key).and_then(Vec::pop)
}

fn schema_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA schema_version", [], |r| r.get(0))
}

/// Close every pooled idle connection and keep connections that are in use now
/// from returning to the pool. Call before a library file is removed, replaced
/// or switched away from (restore, merge, compaction, reset), so no stale
/// handle keeps the old file open or points at a deleted one.
pub fn close_idle_connections() {
    crate::services::clip_search_runner::terminate_clip_search_runner();
    crate::services::clip_backfill_counts::clear_clip_backfill_counts();
    let idle = {
        let mut p = pool();
        p.generation += 1;
        std::mem::take(&mut p.idle)
    };
    drop(idle);
}

/// A pooled read/write connection from [`open_rw`]. Derefs to
/// [`rusqlite::Connection`].
pub struct DbConn {
    conn: Option<Connection>,
    key: String,
    generation: u64,
    schema_version: i64,
    reuse: bool,
}

impl DbConn {
    /// Close this connection when it drops instead of pooling it: for callers
    /// that leave per-connection state behind (an ATTACHed database, custom
    /// TEMP triggers).
    pub fn no_reuse(&mut self) {
        self.reuse = false;
    }
}

impl std::ops::Deref for DbConn {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.conn.as_ref().expect("connection present until drop")
    }
}

impl std::ops::DerefMut for DbConn {
    fn deref_mut(&mut self) -> &mut Connection {
        self.conn.as_mut().expect("connection present until drop")
    }
}

impl Drop for DbConn {
    fn drop(&mut self) {
        let Some(conn) = self.conn.take() else { return };
        // A connection left inside a transaction (an early return between BEGIN
        // and COMMIT) would hand that transaction to the next request.
        if !self.reuse || !conn.is_autocommit() {
            return;
        }
        let mut p = pool();
        if p.generation != self.generation {
            return;
        }
        let list = p.idle.entry(std::mem::take(&mut self.key)).or_default();
        if list.len() < MAX_IDLE_PER_DB {
            list.push(IdleConn { conn, schema_version: self.schema_version });
        }
    }
}

#[cfg(test)]
mod pool_tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mc-pool-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("db.sqlite");
        Connection::open(&db).unwrap().execute_batch("CREATE TABLE t (x INTEGER)").unwrap();
        db
    }

    /// Tag a connection with a TEMP marker (per-connection state); a reused
    /// connection still has it, a fresh one does not. Pointer comparisons are
    /// unreliable since a freed handle's address can be reused.
    fn mark(c: &Connection) {
        c.execute_batch("CREATE TEMP TABLE pool_marker (x INTEGER)").unwrap();
    }

    fn marked(c: &Connection) -> bool {
        c.query_row("SELECT COUNT(*) FROM temp.sqlite_master WHERE name = 'pool_marker'", [], |r| r.get::<_, i64>(0))
            .unwrap()
            == 1
    }

    /// The pool and its flush are process-wide: run these tests one at a time.
    fn serial() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn reuses_connections_and_keeps_their_pragmas() {
        let _g = serial();
        let db = scratch("reuse");
        mark(&open_rw(&db).unwrap());
        let again = open_rw(&db).unwrap();
        assert!(marked(&again));
        let fk: i64 = again.query_row("PRAGMA foreign_keys", [], |r| r.get(0)).unwrap();
        assert_eq!(fk, 1);
        // Two at once are two different connections.
        let other = open_rw(&db).unwrap();
        assert!(!marked(&other));
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn open_transaction_is_never_handed_on() {
        let _g = serial();
        let db = scratch("tx");
        let c = open_rw(&db).unwrap();
        mark(&c);
        c.execute_batch("BEGIN; INSERT INTO t VALUES (1);").unwrap();
        drop(c);
        let next = open_rw(&db).unwrap();
        assert!(!marked(&next));
        assert!(next.is_autocommit());
        let n: i64 = next.query_row("SELECT COUNT(*) FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn no_reuse_schema_change_and_flush_close_connections() {
        let _g = serial();
        let db = scratch("evict");
        let mut c = open_rw(&db).unwrap();
        mark(&c);
        c.no_reuse();
        drop(c);
        let c = open_rw(&db).unwrap();
        assert!(!marked(&c));
        mark(&c);
        drop(c);
        // Schema changed by another connection: the idle one is replaced.
        Connection::open(&db).unwrap().execute_batch("ALTER TABLE t ADD COLUMN y TEXT").unwrap();
        let c = open_rw(&db).unwrap();
        assert!(!marked(&c));
        // A flush while a connection is in use keeps it out of the pool too.
        mark(&c);
        close_idle_connections();
        drop(c);
        let c = open_rw(&db).unwrap();
        assert!(!marked(&c));
        drop(c);
        close_idle_connections();
        // Nothing holds the file any more: it can be removed (Windows refuses
        // while a handle is open).
        std::fs::remove_file(&db).unwrap();
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }
}
