//! Connection-local CLIP search change journal (`clipIndexRevision.ts`).
//! TEMP tables/triggers only; nothing is written to the library schema.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use rusqlite::Connection;

const TRIGGER_NAMES: &[&str] = &[
    "clip_insert",
    "clip_update",
    "clip_delete",
    "clip_media_insert",
    "clip_media_update",
    "clip_media_delete",
    "clip_media_conflict_insert",
    "clip_media_conflict_update",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipIndexRevision {
    pub schema: i64,
    pub external: i64,
    pub value: i64,
}

fn installed() -> std::sync::MutexGuard<'static, HashMap<String, i64>> {
    static MAP: LazyLock<Mutex<HashMap<String, i64>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
    MAP.lock().unwrap_or_else(|e| e.into_inner())
}

fn conn_key(conn: &Connection) -> Option<String> {
    conn.path().map(|p| p.to_string())
}

fn schema_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA schema_version", [], |r| r.get(0))
}

fn data_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA data_version", [], |r| r.get(0))
}

fn table_columns(conn: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
    rows.collect()
}

fn install(conn: &Connection) -> rusqlite::Result<()> {
    for name in TRIGGER_NAMES {
        conn.execute_batch(&format!("DROP TRIGGER IF EXISTS temp.mc_{name}"))?;
    }
    conn.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS mc_clip_revision (value INTEGER NOT NULL);
         INSERT INTO mc_clip_revision SELECT 0 WHERE NOT EXISTS (SELECT 1 FROM mc_clip_revision);
         CREATE TEMP TABLE IF NOT EXISTS mc_clip_changes (id INTEGER PRIMARY KEY, revision INTEGER NOT NULL);",
    )?;
    let record = |id: &str| {
        format!(
            "INSERT INTO mc_clip_changes VALUES ({id}, (SELECT value FROM mc_clip_revision))
             ON CONFLICT(id) DO UPDATE SET revision = excluded.revision;"
        )
    };
    let trigger = |name: &str, event: &str, body: &str, when: &str| {
        let when_clause = if when.is_empty() { String::new() } else { format!(" {when}") };
        conn.execute_batch(&format!(
            "CREATE TEMP TRIGGER mc_{name} {event}{when_clause}
             BEGIN UPDATE mc_clip_revision SET value = value + 1; {body} END"
        ))
    };
    trigger(
        "clip_insert",
        "AFTER INSERT ON main.mediaClipEmbeddings",
        &record("NEW.mediaId"),
        "",
    )?;
    trigger(
        "clip_delete",
        "AFTER DELETE ON main.mediaClipEmbeddings",
        &record("OLD.mediaId"),
        "",
    )?;
    trigger(
        "clip_update",
        "AFTER UPDATE OF mediaId, embedding, dims, model ON main.mediaClipEmbeddings",
        &(record("OLD.mediaId") + &record("NEW.mediaId")),
        "WHEN NEW.mediaId IS NOT OLD.mediaId OR NEW.embedding IS NOT OLD.embedding OR NEW.dims IS NOT OLD.dims OR NEW.model IS NOT OLD.model",
    )?;
    trigger(
        "clip_media_insert",
        "AFTER INSERT ON main.media",
        &record("NEW.id"),
        "WHEN EXISTS(SELECT 1 FROM mediaClipEmbeddings WHERE mediaId = NEW.id)",
    )?;
    trigger(
        "clip_media_delete",
        "AFTER DELETE ON main.media",
        &record("OLD.id"),
        "WHEN EXISTS(SELECT 1 FROM mediaClipEmbeddings WHERE mediaId = OLD.id)",
    )?;
    trigger(
        "clip_media_update",
        "AFTER UPDATE OF id, mediaTypeId ON main.media",
        &(record("OLD.id") + &record("NEW.id")),
        "WHEN (NEW.id IS NOT OLD.id OR NEW.mediaTypeId IS NOT OLD.mediaTypeId) AND EXISTS(SELECT 1 FROM mediaClipEmbeddings WHERE mediaId IN (OLD.id, NEW.id))",
    )?;
    let columns = table_columns(conn, "media").unwrap_or_default();
    let unique: Vec<&str> = ["path", "oldId"]
        .iter()
        .copied()
        .filter(|name| columns.iter().any(|c| c == name))
        .collect();
    if !unique.is_empty() {
        let conflict = unique
            .iter()
            .map(|name| format!("media.{name} = NEW.{name}"))
            .collect::<Vec<_>>()
            .join(" OR ");
        let where_clause = format!("id IS NOT NEW.id AND ({conflict})");
        let conflicts = format!(
            "INSERT INTO mc_clip_changes SELECT id, (SELECT value FROM mc_clip_revision) FROM media WHERE {where_clause}
             ON CONFLICT(id) DO UPDATE SET revision = excluded.revision;"
        );
        trigger(
            "clip_media_conflict_insert",
            "BEFORE INSERT ON main.media",
            &conflicts,
            &format!("WHEN EXISTS(SELECT 1 FROM media WHERE {where_clause})"),
        )?;
        trigger(
            "clip_media_conflict_update",
            &format!("BEFORE UPDATE OF {} ON main.media", unique.join(",")),
            &conflicts,
            &format!("WHEN EXISTS(SELECT 1 FROM media WHERE {where_clause})"),
        )?;
    }
    Ok(())
}

/// Install tracking when needed and return the current revision snapshot.
pub fn read_clip_index_revision(conn: &Connection) -> rusqlite::Result<ClipIndexRevision> {
    let schema = schema_version(conn)?;
    let key = conn_key(conn);
    let reinstall = match key.as_ref() {
        Some(k) => installed().get(k).copied() != Some(schema),
        None => true,
    };
    if reinstall {
        install(conn)?;
        if let Some(k) = key {
            installed().insert(k, schema);
        }
    }
    let value: i64 = conn.query_row("SELECT value FROM temp.mc_clip_revision", [], |r| r.get(0))?;
    Ok(ClipIndexRevision {
        schema,
        external: data_version(conn)?,
        value,
    })
}

/// Drop TEMP journal objects for this connection (idle shutdown).
pub fn clear_clip_index_tracking(conn: &Connection) -> rusqlite::Result<()> {
    if !conn.is_autocommit() {
        return Ok(());
    }
    for name in TRIGGER_NAMES {
        conn.execute_batch(&format!("DROP TRIGGER IF EXISTS temp.mc_{name}"))?;
    }
    conn.execute_batch("DROP TABLE IF EXISTS temp.mc_clip_changes; DROP TABLE IF EXISTS temp.mc_clip_revision")?;
    if let Some(k) = conn_key(conn) {
        installed().remove(&k);
    }
    Ok(())
}

/// Remove install marker when the database file path is known but the connection is gone.
pub fn forget_clip_index_tracking(sqlite_path: &str) {
    let key = Path::new(sqlite_path).to_string_lossy().into_owned();
    installed().remove(&key);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib() -> (std::path::PathBuf, Connection) {
        let dir = std::env::temp_dir().join(format!("mc-clip-rev-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("db.sqlite");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE media (id INTEGER PRIMARY KEY, mediaTypeId INTEGER);
             CREATE TABLE mediaClipEmbeddings (mediaId INTEGER PRIMARY KEY, embedding BLOB, dims INTEGER, model TEXT);",
        )
        .unwrap();
        (dir, conn)
    }

    #[test]
    fn revision_bumps_on_embedding_write() {
        let (_dir, conn) = lib();
        let first = read_clip_index_revision(&conn).unwrap();
        conn.execute(
            "INSERT INTO mediaClipEmbeddings VALUES (1, x'00000000', 1, 'm')",
            [],
        )
        .unwrap();
        let second = read_clip_index_revision(&conn).unwrap();
        assert!(second.value > first.value);
        let changed: i64 = conn
            .query_row("SELECT COUNT(*) FROM temp.mc_clip_changes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(changed, 1);
    }
}