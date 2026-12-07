//! Connection-local AI index status journal (`clipBackfillRevision.ts`).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use rusqlite::Connection;

const TRIGGER_NAMES: &[&str] = &[
    "embedding_insert",
    "embedding_delete",
    "embedding_update",
    "media_insert",
    "media_delete",
    "media_update",
    "type_insert",
    "type_delete",
    "type_update",
    "conflict_insert",
    "conflict_update",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipBackfillRevision {
    pub schema: i64,
    pub external: i64,
    pub epoch: u64,
    pub value: i64,
    pub reset: i64,
    pub floor: i64,
}

#[derive(Clone)]
struct Installed {
    schema: i64,
    temp: i64,
    epoch: u64,
}

static EPOCH: AtomicU64 = AtomicU64::new(0);

fn installed_map() -> std::sync::MutexGuard<'static, HashMap<String, Installed>> {
    static MAP: LazyLock<Mutex<HashMap<String, Installed>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
    MAP.lock().unwrap_or_else(|e| e.into_inner())
}

fn conn_key(conn: &Connection) -> Option<String> {
    conn.path().map(|p| p.to_string())
}

fn schema_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA schema_version", [], |r| r.get(0))
}

fn temp_schema_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA temp.schema_version", [], |r| r.get(0))
}

fn data_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA data_version", [], |r| r.get(0))
}

fn table_columns(conn: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
    rows.collect()
}

fn own_object_count(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT count(*) AS n FROM sqlite_temp_master WHERE name GLOB 'mc_clip_status_*'",
        [],
        |r| r.get(0),
    )
}

fn install(conn: &Connection) -> rusqlite::Result<u64> {
    for name in TRIGGER_NAMES {
        conn.execute_batch(&format!("DROP TRIGGER IF EXISTS temp.mc_clip_status_{name}"))?;
    }
    conn.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS mc_clip_status_revision (value INTEGER NOT NULL, reset INTEGER NOT NULL, floor INTEGER NOT NULL);
         INSERT INTO mc_clip_status_revision SELECT 0,0,0 WHERE NOT EXISTS (SELECT 1 FROM mc_clip_status_revision);
         CREATE TEMP TABLE IF NOT EXISTS mc_clip_status_changes (id INTEGER PRIMARY KEY, revision INTEGER NOT NULL);",
    )?;
    let record = |id: &str| {
        format!(
            "INSERT INTO mc_clip_status_changes VALUES ({id},(SELECT value FROM mc_clip_status_revision))
             ON CONFLICT(id) DO UPDATE SET revision = excluded.revision;"
        )
    };
    let trigger = |name: &str, event: &str, body: &str, when: &str| {
        let when_clause = if when.is_empty() { String::new() } else { format!(" {when}") };
        conn.execute_batch(&format!(
            "CREATE TEMP TRIGGER mc_clip_status_{name} {event}{when_clause}
             BEGIN UPDATE mc_clip_status_revision SET value = value + 1; {body} END"
        ))
    };
    trigger(
        "embedding_insert",
        "AFTER INSERT ON main.mediaClipEmbeddings",
        &record("NEW.mediaId"),
        "",
    )?;
    trigger(
        "embedding_delete",
        "AFTER DELETE ON main.mediaClipEmbeddings",
        &record("OLD.mediaId"),
        "",
    )?;
    trigger(
        "embedding_update",
        "AFTER UPDATE OF mediaId,embedding,dims,model ON main.mediaClipEmbeddings",
        &(record("OLD.mediaId") + &record("NEW.mediaId")),
        "WHEN NEW.mediaId IS NOT OLD.mediaId OR NEW.embedding IS NOT OLD.embedding OR NEW.dims IS NOT OLD.dims OR NEW.model IS NOT OLD.model",
    )?;
    trigger("media_insert", "AFTER INSERT ON main.media", &record("NEW.id"), "")?;
    trigger("media_delete", "AFTER DELETE ON main.media", &record("OLD.id"), "")?;
    trigger(
        "media_update",
        "AFTER UPDATE OF id,mediaTypeId ON main.media",
        &(record("OLD.id") + &record("NEW.id")),
        "WHEN NEW.id IS NOT OLD.id OR NEW.mediaTypeId IS NOT OLD.mediaTypeId",
    )?;
    let reset = "UPDATE mc_clip_status_revision SET reset = value;";
    trigger("type_insert", "AFTER INSERT ON main.mediaTypes", reset, "")?;
    trigger("type_delete", "AFTER DELETE ON main.mediaTypes", reset, "")?;
    trigger(
        "type_update",
        "AFTER UPDATE OF id,type ON main.mediaTypes",
        reset,
        "WHEN NEW.id IS NOT OLD.id OR NEW.type IS NOT OLD.type",
    )?;
    let columns = table_columns(conn, "media").unwrap_or_default();
    let unique: Vec<&str> = ["path", "oldId"]
        .iter()
        .copied()
        .filter(|name| columns.iter().any(|c| c == name))
        .collect();
    let where_clause = if unique.is_empty() {
        "0".to_string()
    } else {
        let conflict = unique
            .iter()
            .map(|name| format!("media.{name} = NEW.{name}"))
            .collect::<Vec<_>>()
            .join(" OR ");
        format!("id IS NOT NEW.id AND ({conflict})")
    };
    let conflicts = format!(
        "INSERT INTO mc_clip_status_changes SELECT id,(SELECT value FROM mc_clip_status_revision) FROM media WHERE {where_clause}
         ON CONFLICT(id) DO UPDATE SET revision = excluded.revision;"
    );
    trigger(
        "conflict_insert",
        "BEFORE INSERT ON main.media",
        &conflicts,
        &format!("WHEN EXISTS(SELECT 1 FROM media WHERE {where_clause})"),
    )?;
    let update_cols = if unique.is_empty() { "id" } else { &unique.join(",") };
    trigger(
        "conflict_update",
        &format!("BEFORE UPDATE OF {update_cols} ON main.media"),
        &conflicts,
        &format!("WHEN EXISTS(SELECT 1 FROM media WHERE {where_clause})"),
    )?;
    Ok(EPOCH.fetch_add(1, Ordering::SeqCst) + 1)
}

pub fn read_clip_backfill_revision(conn: &Connection) -> rusqlite::Result<ClipBackfillRevision> {
    let schema = schema_version(conn)?;
    let temp = temp_schema_version(conn)?;
    let key = conn_key(conn);
    let mut map = installed_map();
    let previous = key.as_ref().and_then(|k| map.get(k).cloned());
    let mut current = previous.clone();
    let temp_changed = previous
        .as_ref()
        .is_none_or(|p| p.schema != schema || p.temp != temp);
    if temp_changed {
        let own = own_object_count(conn).unwrap_or(0);
        let reinstall = previous.as_ref().is_none()
            || previous.as_ref().is_some_and(|p| p.schema != schema)
            || own != (TRIGGER_NAMES.len() + 2) as i64;
        if reinstall {
            let epoch = install(conn)?;
            current = Some(Installed {
                schema,
                temp: 0,
                epoch,
            });
        }
        if let Some(mut entry) = current.clone() {
            entry.temp = temp_schema_version(conn)?;
            current = Some(entry.clone());
            if let Some(k) = &key {
                map.insert(k.clone(), entry);
            }
        }
    }
    let row: (i64, i64, i64) =
        conn.query_row("SELECT value,reset,floor FROM temp.mc_clip_status_revision", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?;
    Ok(ClipBackfillRevision {
        schema,
        external: data_version(conn)?,
        epoch: current.as_ref().map(|c| c.epoch).unwrap_or(0),
        value: row.0,
        reset: row.1,
        floor: row.2,
    })
}

pub fn acknowledge_clip_backfill_revision(conn: &Connection, value: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM temp.mc_clip_status_changes WHERE revision <= ?1", [value])?;
    conn.execute(
        "UPDATE temp.mc_clip_status_revision SET floor = max(floor, ?1)",
        [value],
    )?;
    Ok(())
}