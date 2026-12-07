//! Port of `api/services/libraryCompaction.ts` (manual compaction half).
//!
//! `VACUUM` rewrites the database file with only its live pages, in one
//! transaction: a crash leaves the old file as it was. Rows are not changed.
//! `compactOnOpen` (startup auto-compaction) is not ported.

use std::path::Path;

use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};

/// Kept free on top of the space compacting needs, so the disk is never filled.
pub const COMPACT_FREE_SPACE_MARGIN: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatabaseSpace {
    /// Size of the database file (`page_size * page_count`).
    pub bytes: u64,
    /// Unused pages inside it (`page_size * freelist_count`).
    pub free_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompactionResult {
    pub before: DatabaseSpace,
    pub after: DatabaseSpace,
}

impl CompactionResult {
    /// `CompactDatabaseResponse = {before: bytes, after: bytes}`.
    pub fn to_json(self) -> Value {
        json!({ "before": self.before.bytes, "after": self.after.bytes })
    }
}

fn pragma_u64(conn: &Connection, name: &str) -> rusqlite::Result<u64> {
    conn.query_row(&format!("PRAGMA {name}"), [], |r| r.get::<_, i64>(0)).map(|v| v.max(0) as u64)
}

/// `measureDatabase(file)`: `None` when the file does not exist.
pub fn measure_database(file: &Path) -> Result<Option<DatabaseSpace>, String> {
    if !file.exists() {
        return Ok(None);
    }
    let conn = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(|e| e.to_string())?;
    let read = || -> rusqlite::Result<DatabaseSpace> {
        let page_size = pragma_u64(&conn, "page_size")?;
        let pages = pragma_u64(&conn, "page_count")?;
        let free = pragma_u64(&conn, "freelist_count")?;
        Ok(DatabaseSpace { bytes: page_size * pages, free_bytes: page_size * free })
    };
    read().map(Some).map_err(|e| e.to_string())
}

/// `reclaimableBytes(file)`: free pages, 0 when the library cannot be read.
pub fn reclaimable_bytes(file: &Path) -> u64 {
    measure_database(file).ok().flatten().map_or(0, |s| s.free_bytes)
}

/// `hasRoomToCompact(file, space, freeBytes)`: the library folder and the temp
/// folder both need room for the live data plus the margin. A folder whose
/// free space cannot be read does not block.
pub fn has_room_to_compact(file: &Path, space: DatabaseSpace, free_bytes: impl Fn(&Path) -> Option<u64>) -> bool {
    let needed = space.bytes.saturating_sub(space.free_bytes) + COMPACT_FREE_SPACE_MARGIN;
    let mut dirs = vec![file.parent().map(Path::to_path_buf).unwrap_or_default()];
    let tmp = std::env::temp_dir();
    if !dirs.contains(&tmp) {
        dirs.push(tmp);
    }
    dirs.iter().all(|d| free_bytes(d).is_none_or(|free| free >= needed))
}

/// `compactDatabaseFile(file)`: VACUUM with its own connection, then fold the
/// WAL back (`wal_checkpoint(TRUNCATE)`).
pub fn compact_database_file(file: &Path) -> Result<CompactionResult, String> {
    let before = measure_database(file)?.ok_or_else(|| format!("Database not found: {}", file.display()))?;
    {
        let conn = Connection::open_with_flags(
            file,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| e.to_string())?;
        conn.busy_timeout(std::time::Duration::from_millis(10_000)).map_err(|e| e.to_string())?;
        conn.execute_batch("VACUUM").map_err(|e| e.to_string())?;
        conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(())).map_err(|e| e.to_string())?;
    }
    let after = measure_database(file)?.ok_or_else(|| format!("Database not found: {}", file.display()))?;
    Ok(CompactionResult { before, after })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vacuum_gives_back_free_pages() {
        let dir = std::env::temp_dir().join(format!("mc-compact-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("db.sqlite");
        {
            let c = Connection::open(&file).unwrap();
            c.execute_batch(
                "PRAGMA journal_mode=WAL; CREATE TABLE t(x BLOB);
                 WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<400)
                 INSERT INTO t SELECT zeroblob(4096) FROM n; DELETE FROM t;",
            )
            .unwrap();
        }
        assert_eq!(measure_database(&dir.join("missing.sqlite")).unwrap(), None);
        let before = measure_database(&file).unwrap().unwrap();
        assert!(before.free_bytes > 0);
        assert_eq!(reclaimable_bytes(&file), before.free_bytes);
        let r = compact_database_file(&file).unwrap();
        assert_eq!(r.before, before);
        assert!(r.after.bytes < r.before.bytes);
        assert_eq!(r.after.free_bytes, 0);
        assert_eq!(r.to_json(), json!({"before": r.before.bytes, "after": r.after.bytes}));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn room_check_needs_live_data_plus_margin_everywhere() {
        let space = DatabaseSpace { bytes: 1000, free_bytes: 400 };
        let file = Path::new("C:/libs/a/db.sqlite");
        let needed = 600 + COMPACT_FREE_SPACE_MARGIN;
        assert!(has_room_to_compact(file, space, |_| Some(needed)));
        assert!(!has_room_to_compact(file, space, |_| Some(needed - 1)));
        assert!(has_room_to_compact(file, space, |_| None));
    }
}
