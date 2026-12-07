//! Port of `api/services/libraryPathCheck.ts`: "does this local path belong to
//! the library?" for `/api/get-file`. A media row (or its pre-trash path), a
//! verified copy, or anything under a watched folder (pending files there are
//! previewed before they are added). In Docker the mounted media roots count
//! too. Fails closed: a lookup error means "no".
//!
//! The Node version re-prepares when the live connection is swapped; here the
//! caller passes the connection plus a key naming the library it belongs to
//! (the active `db.sqlite` path), and the watched-roots cache is keyed by it.

use std::path::Path;
use std::sync::{Mutex, OnceLock};

use rusqlite::Connection;

use crate::services::file_serve_policy::is_path_inside;
use crate::services::fs_browse;

const WATCHED_ROOTS_TTL_MS: u64 = 10_000;

struct WatchedCache {
    at: u64,
    key: String,
    roots: Vec<String>,
}

/// `createLibraryPathCheck(db, options)`.
pub struct LibraryPathCheck {
    now: Box<dyn Fn() -> u64 + Send + Sync>,
    include_media_roots: bool,
    watched: Mutex<Option<WatchedCache>>,
}

fn epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl LibraryPathCheck {
    pub fn new(now: Box<dyn Fn() -> u64 + Send + Sync>, include_media_roots: bool) -> Self {
        Self { now, include_media_roots, watched: Mutex::new(None) }
    }

    /// The process-wide check used by `get-file` (media roots count only in
    /// the Docker data runtime, like the Node default).
    pub fn shared() -> &'static LibraryPathCheck {
        static SHARED: OnceLock<LibraryPathCheck> = OnceLock::new();
        SHARED.get_or_init(|| LibraryPathCheck::new(Box::new(epoch_ms), fs_browse::is_docker_data_runtime()))
    }

    fn watched_roots(&self, conn: &Connection, db_key: &str) -> rusqlite::Result<Vec<String>> {
        let current = (self.now)();
        let mut guard = self.watched.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(cache) = guard.as_ref() {
            if cache.key == db_key && current.saturating_sub(cache.at) < WATCHED_ROOTS_TTL_MS {
                return Ok(cache.roots.clone());
            }
        }
        let mut stmt = conn.prepare_cached("SELECT path FROM watchedFolders")?;
        let roots: Vec<String> = stmt
            .query_map([], |row| row.get::<_, Option<String>>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .map(|p| p.unwrap_or_default().trim().to_string())
            .filter(|p| !p.is_empty())
            .collect();
        *guard = Some(WatchedCache { at: current, key: db_key.to_string(), roots: roots.clone() });
        Ok(roots)
    }

    fn lookup(&self, conn: &Connection, db_key: &str, file_path: &str) -> rusqlite::Result<bool> {
        let mut stmt = conn.prepare_cached(
            "SELECT 1 FROM media WHERE path = ?1 OR trashOriginalPath = ?1 \
             UNION ALL \
             SELECT 1 FROM verifiedMediaCopies WHERE path = ?1 \
             LIMIT 1",
        )?;
        if stmt.exists([file_path])? {
            return Ok(true);
        }
        if self
            .watched_roots(conn, db_key)?
            .iter()
            .any(|root| is_path_inside(root, file_path))
        {
            return Ok(true);
        }
        Ok(self.include_media_roots && fs_browse::is_path_inside_media_roots(Path::new(file_path), None))
    }

    /// `isLibraryPath(filePath)` against `conn` (the library named `db_key`).
    pub fn is_library_path(&self, conn: &Connection, db_key: &str, file_path: &str) -> bool {
        if file_path.is_empty() {
            return false;
        }
        match self.lookup(conn, db_key, file_path) {
            Ok(found) => found,
            Err(e) => {
                tracing::warn!("[get-file] library path lookup failed: {e}");
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    fn root() -> std::path::PathBuf {
        // `path.resolve('/library')`.
        std::path::PathBuf::from(crate::services::fs_browse::resolve_abs("/library"))
    }

    fn p(parts: &[&str]) -> String {
        let mut out = root();
        for part in parts {
            out.push(part);
        }
        out.to_string_lossy().into_owned()
    }

    fn create_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE media (id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, trashOriginalPath TEXT);
             CREATE TABLE verifiedMediaCopies (id INTEGER PRIMARY KEY, mediaId INTEGER, path TEXT NOT NULL);
             CREATE TABLE watchedFolders (id INTEGER PRIMARY KEY, path TEXT);",
        )
        .unwrap();
        conn
    }

    fn seeded() -> Connection {
        let conn = create_db();
        conn.execute("INSERT INTO media (path, trashOriginalPath) VALUES (?, NULL)", [p(&["books", "novel.pdf"])])
            .unwrap();
        conn.execute(
            "INSERT INTO media (path, trashOriginalPath) VALUES (?, ?)",
            [p(&[".trash", "1-notes.txt"]), p(&["notes.txt"])],
        )
        .unwrap();
        conn.execute("INSERT INTO verifiedMediaCopies (mediaId, path) VALUES (1, ?)", [p(&["backup", "novel.pdf"])])
            .unwrap();
        conn.execute("INSERT INTO watchedFolders (path) VALUES (?)", [p(&["inbox"])]).unwrap();
        conn
    }

    fn check(clock: &Arc<AtomicU64>) -> LibraryPathCheck {
        let c = clock.clone();
        LibraryPathCheck::new(Box::new(move || c.load(Ordering::SeqCst)), false)
    }

    #[test]
    fn knows_media_rows_pre_trash_paths_and_verified_copies() {
        let conn = seeded();
        let check = check(&Arc::new(AtomicU64::new(0)));
        assert!(check.is_library_path(&conn, "a", &p(&["books", "novel.pdf"])));
        assert!(check.is_library_path(&conn, "a", &p(&["notes.txt"])));
        assert!(check.is_library_path(&conn, "a", &p(&["backup", "novel.pdf"])));
    }

    #[test]
    fn accepts_pending_files_under_a_watched_folder() {
        let conn = seeded();
        let check = check(&Arc::new(AtomicU64::new(0)));
        assert!(check.is_library_path(&conn, "a", &p(&["inbox", "sub", "draft.md"])));
    }

    #[test]
    fn refuses_files_outside_the_library_including_look_alikes() {
        let conn = seeded();
        let check = check(&Arc::new(AtomicU64::new(0)));
        let outside = crate::services::fs_browse::resolve_abs("/home/me/passwords.txt");
        assert!(!check.is_library_path(&conn, "a", &outside.to_string_lossy()));
        assert!(!check.is_library_path(&conn, "a", &p(&["inbox-other", "x.txt"])));
        let sep = std::path::MAIN_SEPARATOR;
        let dotdot = format!("{}{sep}..{sep}secret.txt", p(&["inbox"]));
        assert!(!check.is_library_path(&conn, "a", &dotdot));
        assert!(!check.is_library_path(&conn, "a", ""));
    }

    #[test]
    fn picks_up_a_new_watched_folder_after_the_cache_expires() {
        let conn = seeded();
        let clock = Arc::new(AtomicU64::new(0));
        let check = check(&clock);
        let target = p(&["new", "a.txt"]);
        assert!(!check.is_library_path(&conn, "a", &target));
        conn.execute("INSERT INTO watchedFolders (path) VALUES (?)", [p(&["new"])]).unwrap();
        assert!(!check.is_library_path(&conn, "a", &target));
        clock.fetch_add(11_000, Ordering::SeqCst);
        assert!(check.is_library_path(&conn, "a", &target));
    }

    #[test]
    fn follows_a_library_switch_to_a_new_connection() {
        let conn = seeded();
        let check = check(&Arc::new(AtomicU64::new(0)));
        assert!(check.is_library_path(&conn, "a", &p(&["books", "novel.pdf"])));
        let next = create_db();
        assert!(!check.is_library_path(&next, "b", &p(&["books", "novel.pdf"])));
        // The watched-roots cache of the old library is not reused for the new one.
        assert!(!check.is_library_path(&next, "b", &p(&["inbox", "draft.md"])));
    }

    #[test]
    fn fails_closed_when_the_lookup_breaks() {
        let conn = seeded();
        conn.execute_batch("DROP TABLE verifiedMediaCopies").unwrap();
        let check = LibraryPathCheck::new(Box::new(|| 0), false);
        assert!(!check.is_library_path(&conn, "a", &p(&["books", "novel.pdf"])));
    }
}
