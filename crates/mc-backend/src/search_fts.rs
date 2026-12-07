//! Port of `api/db/searchFts.ts` (ensureSearchFtsIndex).
//!
//! Creates the FTS5 search index tables (`media_fts`, `tags_fts`) with their
//! insert/delete/update triggers and backfills them from `media` / `tags`.
//! Idempotent: if the modern (contentless_delete=1) tables already exist it does
//! nothing; a legacy FTS table is dropped and recreated. Requires the bundled
//! SQLite to have FTS5 (the rusqlite `bundled` build does).

use std::path::Path;

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

const MEDIA_FTS_TRIGGERS: &[&str] = &["media_fts_insert", "media_fts_delete", "media_fts_update"];
const TAGS_FTS_TRIGGERS: &[&str] = &["tags_fts_insert", "tags_fts_delete", "tags_fts_update"];
/// Marker that identifies a modern FTS table (its CREATE SQL contains it).
const MODERN_FTS_MARKER: &str = "contentless_delete=1";

#[derive(Debug, Serialize)]
pub struct FtsReport {
    pub installed: Vec<String>,
}

fn has_table(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1 LIMIT 1",
        [name],
        |_| Ok(()),
    )
    .optional()
    .ok()
    .flatten()
    .is_some()
}

fn fts_table_sql(conn: &Connection, name: &str) -> String {
    conn.query_row(
        "SELECT sql FROM sqlite_master WHERE type='table' AND name=?1 LIMIT 1",
        [name],
        |row| row.get::<_, Option<String>>(0),
    )
    .optional()
    .ok()
    .flatten()
    .flatten()
    .unwrap_or_default()
}

fn is_modern_fts_table(conn: &Connection, name: &str) -> bool {
    has_table(conn, name) && fts_table_sql(conn, name).contains(MODERN_FTS_MARKER)
}

fn drop_fts_triggers(conn: &Connection, triggers: &[&str]) -> rusqlite::Result<()> {
    for trigger in triggers {
        conn.execute_batch(&format!("DROP TRIGGER IF EXISTS {trigger}"))?;
    }
    Ok(())
}

fn drop_search_fts_tables(conn: &Connection) -> rusqlite::Result<()> {
    drop_fts_triggers(conn, MEDIA_FTS_TRIGGERS)?;
    drop_fts_triggers(conn, TAGS_FTS_TRIGGERS)?;
    conn.execute_batch("DROP TABLE IF EXISTS media_fts;\nDROP TABLE IF EXISTS tags_fts;")
}

fn create_media_fts(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE VIRTUAL TABLE media_fts USING fts5(\n\
             name,\n\
             content='',\n\
             contentless_delete=1,\n\
             tokenize='unicode61 remove_diacritics 2'\n\
         );\n\
         CREATE TRIGGER media_fts_insert AFTER INSERT ON media BEGIN\n\
             INSERT INTO media_fts(rowid, name) VALUES (new.id, COALESCE(new.name, ''));\n\
         END;\n\
         CREATE TRIGGER media_fts_delete AFTER DELETE ON media BEGIN\n\
             DELETE FROM media_fts WHERE rowid = old.id;\n\
         END;\n\
         CREATE TRIGGER media_fts_update AFTER UPDATE OF name ON media BEGIN\n\
             DELETE FROM media_fts WHERE rowid = old.id;\n\
             INSERT INTO media_fts(rowid, name) VALUES (new.id, COALESCE(new.name, ''));\n\
         END;",
    )?;
    // Backfill (equivalent to the batched inserts, same end state).
    conn.execute_batch(
        "INSERT INTO media_fts(rowid, name) \
         SELECT id, COALESCE(name, '') FROM media ORDER BY id",
    )
}

fn create_tags_fts(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE VIRTUAL TABLE tags_fts USING fts5(\n\
             name,\n\
             synonyms,\n\
             content='',\n\
             contentless_delete=1,\n\
             tokenize='unicode61 remove_diacritics 2'\n\
         );\n\
         CREATE TRIGGER tags_fts_insert AFTER INSERT ON tags BEGIN\n\
             INSERT INTO tags_fts(rowid, name, synonyms)\n\
             VALUES (new.id, COALESCE(new.name, ''), COALESCE(new.synonyms, ''));\n\
         END;\n\
         CREATE TRIGGER tags_fts_delete AFTER DELETE ON tags BEGIN\n\
             DELETE FROM tags_fts WHERE rowid = old.id;\n\
         END;\n\
         CREATE TRIGGER tags_fts_update AFTER UPDATE OF name, synonyms ON tags BEGIN\n\
             DELETE FROM tags_fts WHERE rowid = old.id;\n\
             INSERT INTO tags_fts(rowid, name, synonyms)\n\
             VALUES (new.id, COALESCE(new.name, ''), COALESCE(new.synonyms, ''));\n\
         END;",
    )?;
    conn.execute_batch(
        "INSERT INTO tags_fts(rowid, name, synonyms) \
         SELECT id, COALESCE(name, ''), COALESCE(synonyms, '') FROM tags ORDER BY id",
    )
}

fn recreate_search_fts_index(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    drop_search_fts_tables(conn)?;
    create_media_fts(conn)?;
    create_tags_fts(conn)?;
    Ok(vec!["media_fts".to_string(), "tags_fts".to_string()])
}

/// ensureSearchFtsIndex: install the FTS index when missing or legacy.
pub fn ensure_search_fts_index(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    let has_media = has_table(conn, "media_fts");
    let has_tags = has_table(conn, "tags_fts");

    if !has_media && !has_tags {
        return recreate_search_fts_index(conn);
    }

    let needs_migration = (has_media && !is_modern_fts_table(conn, "media_fts"))
        || (has_tags && !is_modern_fts_table(conn, "tags_fts"));

    if needs_migration {
        return recreate_search_fts_index(conn);
    }

    Ok(Vec::new())
}

/// Open a database read-write, apply pragmas, and ensure the FTS index.
pub fn open_and_ensure(db_path: &Path) -> Result<FtsReport, String> {
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    conn.execute_batch(
        "PRAGMA foreign_keys=ON;\nPRAGMA journal_mode=WAL;\nPRAGMA synchronous=NORMAL;\nPRAGMA temp_store=MEMORY;\nPRAGMA cache_size=-64000;",
    )
    .map_err(|e| e.to_string())?;
    let installed = ensure_search_fts_index(&conn).map_err(|e| e.to_string())?;
    Ok(FtsReport { installed })
}
