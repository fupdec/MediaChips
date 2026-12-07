//! Port of `api/db/schemaRepair.ts`.
//!
//! The idempotent safety net the Node backend runs after migrations: add any
//! missing columns, create any missing tables, create any missing indexes, and
//! drop orphaned watched-folder links. Every operation is guarded by an
//! existence check, so running it twice is a no-op. Ported faithfully (same
//! specs, same order) so a database repaired by Rust matches one repaired by
//! Node.

use std::path::Path;

use rusqlite::Connection;
use serde::Serialize;

/// (table, column, column-definition) — mirrors SCHEMA_REPAIRS.
const SCHEMA_REPAIRS: &[(&str, &str, &str)] = &[
    ("meta", "icon", "text"),
    ("meta", "hint", "text"),
    ("meta", "order", "integer"),
    ("meta", "views", "integer DEFAULT 0"),
    ("meta", "oldId", "text"),
    ("meta", "synonyms", "integer DEFAULT 0"),
    ("meta", "hidden", "integer DEFAULT 0"),
    ("meta", "nested", "integer DEFAULT 0"),
    ("meta", "marks", "integer DEFAULT 0"),
    ("meta", "bookmark", "integer DEFAULT 0"),
    ("meta", "parser", "integer DEFAULT 1"),
    ("meta", "pathRegex", "text"),
    ("meta", "pathRegexReplace", "text DEFAULT '$1'"),
    ("meta", "pathRegexCreateTags", "integer DEFAULT 1"),
    ("meta", "pathRegexEnabled", "integer DEFAULT 0"),
    ("meta", "country", "integer DEFAULT 0"),
    ("meta", "career", "integer DEFAULT 0"),
    ("meta", "scraper", "integer DEFAULT 0"),
    ("meta", "rating", "integer DEFAULT 0"),
    ("meta", "favorite", "integer DEFAULT 1"),
    ("meta", "chipVariant", "text DEFAULT 'flat'"),
    ("meta", "chipLabel", "integer DEFAULT 0"),
    ("meta", "color", "integer DEFAULT 0"),
    ("meta", "autoColorFromImage", "integer DEFAULT 0"),
    ("meta", "imageAspectRatio", "real DEFAULT 1"),
    ("meta", "tagPageDesign", "text DEFAULT 'profile'"),
    ("meta", "measurementUnit", "text"),
    ("meta", "isLink", "integer DEFAULT 0"),
    ("meta", "ratingIcon", "text DEFAULT 'star'"),
    ("meta", "ratingIconEmpty", "text DEFAULT 'star-outline'"),
    ("meta", "ratingIconHalf", "text DEFAULT 'star-half-full'"),
    ("meta", "ratingMax", "integer DEFAULT 5"),
    ("meta", "ratingColor", "text DEFAULT '#ffab00'"),
    ("meta", "ratingHalf", "integer DEFAULT 0"),
    ("meta", "sortBy", "text DEFAULT 'createdAt'"),
    ("meta", "sortDir", "text DEFAULT 'asc'"),
    ("marks", "icon", "text"),
    ("media", "basename", "text"),
    ("media", "name", "text"),
    ("media", "ext", "text"),
    ("media", "filesize", "integer DEFAULT 0"),
    ("media", "contentHash", "text"),
    ("media", "oshash", "text"),
    ("media", "visualHash", "text"),
    ("media", "visualHashTiles", "text"),
    ("media", "rating", "integer DEFAULT 0"),
    ("media", "favorite", "integer DEFAULT 0"),
    ("media", "bookmark", "text"),
    ("media", "views", "integer DEFAULT 0"),
    ("media", "oldId", "text"),
    ("media", "viewedAt", "text"),
    ("media", "mediaCreatedAt", "text"),
    ("media", "deletedAt", "text"),
    ("media", "trashOriginalPath", "text"),
    ("media", "trashPurgeFile", "integer DEFAULT 0"),
    ("media", "mediaTypeId", "integer"),
    ("tags", "oldId", "text"),
    ("tags", "synonyms", "text"),
    ("tags", "rating", "integer DEFAULT 0"),
    ("tags", "favorite", "integer DEFAULT 0"),
    ("tags", "bookmark", "text"),
    ("tags", "country", "text"),
    ("tags", "color", "text"),
    ("tags", "views", "integer DEFAULT 0"),
    ("tags", "viewedAt", "text"),
    ("tags", "metaId", "integer"),
    ("tags", "parentTagId", "integer"),
    ("meta", "parentMetaId", "integer"),
    ("tags", "deletedAt", "text"),
    ("tags", "trashOriginalName", "text"),
    ("marks", "deletedAt", "text"),
    ("playlists", "deletedAt", "text"),
    ("savedFilters", "deletedAt", "text"),
    ("filterRows", "order", "integer DEFAULT 0"),
    ("faces", "tagId", "integer"),
    ("faces", "matchScore", "real"),
    ("faces", "matchStatus", "text"),
    ("faces", "embedding", "text"),
    ("videoMetadata", "title", "text"),
    ("videoMetadata", "artist", "text"),
    ("videoMetadata", "album", "text"),
    ("watchedFolders", "icon", "text"),
    ("watchedFolders", "excludedPaths", "text"),
    ("savedFilters", "sortBy", "text"),
    ("savedFilters", "sortDir", "text"),
    ("savedFilters", "size", "integer"),
    ("savedFilters", "view", "integer"),
    ("savedFilters", "groupBy", "text"),
    ("savedFilters", "filtersJoin", "text DEFAULT 'and'"),
    ("savedFilters", "icon", "text"),
];

/// (table-name, CREATE TABLE DDL) in insertion order — mirrors MISSING_TABLE_DDL.
const MISSING_TABLE_DDL: &[(&str, &str)] = &[
    (
        "imageMetadata",
        "CREATE TABLE \"imageMetadata\" (\n\"mediaId\" integer PRIMARY KEY NOT NULL,\n\"width\" integer DEFAULT 0,\n\"height\" integer DEFAULT 0,\n\"orientation\" integer DEFAULT 1\n)",
    ),
    (
        "pinnedMetas",
        "CREATE TABLE \"pinnedMetas\" (\n\"metaId\" integer NOT NULL,\n\"pinnedMetaId\" integer NOT NULL,\n\"scraper\" text,\n\"show\" integer DEFAULT true,\n\"order\" integer,\nPRIMARY KEY(\"metaId\", \"pinnedMetaId\")\n)",
    ),
    (
        "folderPaths",
        "CREATE TABLE \"folderPaths\" (\n\"id\" integer PRIMARY KEY AUTOINCREMENT NOT NULL,\n\"path\" text NOT NULL,\n\"createdAt\" text NOT NULL,\n\"updatedAt\" text NOT NULL\n)",
    ),
    (
        "tagsInFolders",
        "CREATE TABLE \"tagsInFolders\" (\n\"folderId\" integer NOT NULL,\n\"tagId\" integer NOT NULL,\n\"metaId\" integer NOT NULL,\nPRIMARY KEY(\"folderId\", \"tagId\", \"metaId\")\n)",
    ),
    (
        "faces",
        "CREATE TABLE \"faces\" (\n\"id\" integer PRIMARY KEY AUTOINCREMENT NOT NULL,\n\"mediaId\" integer NOT NULL,\n\"timestamp\" text,\n\"score\" real DEFAULT 0 NOT NULL,\n\"x\" real DEFAULT 0 NOT NULL,\n\"y\" real DEFAULT 0 NOT NULL,\n\"width\" real DEFAULT 0 NOT NULL,\n\"height\" real DEFAULT 0 NOT NULL,\n\"cropPath\" text,\n\"embedding\" text,\n\"tagId\" integer,\n\"matchScore\" real,\n\"matchStatus\" text,\n\"createdAt\" text NOT NULL\n)",
    ),
    (
        "faceEnrollments",
        "CREATE TABLE \"faceEnrollments\" (\n\"id\" integer PRIMARY KEY AUTOINCREMENT NOT NULL,\n\"tagId\" integer NOT NULL,\n\"metaId\" integer NOT NULL,\n\"source\" text NOT NULL,\n\"sourcePath\" text,\n\"embedding\" text NOT NULL,\n\"createdAt\" text NOT NULL\n)",
    ),
    (
        "textContent",
        "CREATE TABLE \"textContent\" (\n\"mediaId\" integer PRIMARY KEY NOT NULL,\n\"content\" text DEFAULT '',\n\"excerpt\" text DEFAULT '',\n\"truncated\" integer DEFAULT 0\n)",
    ),
    (
        "mediaClipEmbeddings",
        "CREATE TABLE \"mediaClipEmbeddings\" (\n\"mediaId\" integer PRIMARY KEY NOT NULL,\n\"embedding\" blob NOT NULL,\n\"dims\" integer NOT NULL,\n\"model\" text NOT NULL,\n\"updatedAt\" text NOT NULL\n)",
    ),
    (
        "relatedMedia",
        "CREATE TABLE \"relatedMedia\" (\n\"mediaIdA\" integer NOT NULL,\n\"mediaIdB\" integer NOT NULL,\n\"createdAt\" text NOT NULL,\nPRIMARY KEY(\"mediaIdA\", \"mediaIdB\")\n)",
    ),
    (
        "relatedTags",
        "CREATE TABLE \"relatedTags\" (\n\"tagIdA\" integer NOT NULL,\n\"tagIdB\" integer NOT NULL,\n\"createdAt\" text NOT NULL,\nPRIMARY KEY(\"tagIdA\", \"tagIdB\")\n)",
    ),
    (
        "automaticTagAssignments",
        "CREATE TABLE \"automaticTagAssignments\" (\n\"mediaId\" integer NOT NULL,\n\"tagId\" integer NOT NULL,\n\"metaId\" integer NOT NULL,\n\"neighborIds\" text NOT NULL,\n\"createdAt\" text NOT NULL,\nPRIMARY KEY(\"mediaId\", \"tagId\", \"metaId\")\n)",
    ),
    (
        "automaticTagScans",
        "CREATE TABLE \"automaticTagScans\" (\n\"mediaId\" integer PRIMARY KEY NOT NULL,\n\"signature\" text NOT NULL,\n\"embeddingUpdatedAt\" text NOT NULL,\n\"retryAfter\" integer DEFAULT 0 NOT NULL\n)",
    ),
];

/// (index-name, table, columns) for the join tables deduped + uniquely indexed.
const JOIN_UNIQUE_INDEXES: &[(&str, &str, &[&str])] = &[
    ("tags_in_tags_unique_idx", "tagsInTags", &["parentTagId", "tagId", "metaId"]),
    ("tags_in_media_unique_idx", "tagsInMedia", &["mediaId", "tagId", "metaId"]),
    ("tags_in_folders_unique_idx", "tagsInFolders", &["folderId", "tagId", "metaId"]),
    ("tags_in_filter_rows_unique_idx", "tagsInFilterRows", &["tagId", "rowId", "metaId"]),
    ("values_in_tags_unique_idx", "valuesInTags", &["tagId", "metaId"]),
    ("values_in_media_unique_idx", "valuesInMedia", &["mediaId", "metaId"]),
    ("meta_in_media_types_unique_idx", "metaInMediaTypes", &["metaId", "mediaTypeId"]),
];

#[derive(Debug, Serialize)]
pub struct RepairReport {
    pub columns: Vec<String>,
    pub tables: Vec<String>,
    pub indexes: Vec<String>,
    pub orphaned_watched_folder_links: i64,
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

fn has_index(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type='index' AND name=?1 LIMIT 1",
        [name],
        |_| Ok(()),
    )
    .optional()
    .ok()
    .flatten()
    .is_some()
}

fn has_column(conn: &Connection, table: &str, column: &str) -> bool {
    let Ok(mut stmt) = conn.prepare(&format!("PRAGMA table_info(\"{table}\")")) else {
        return false;
    };
    let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(1)) else {
        return false;
    };
    let found = rows.flatten().any(|name| name == column);
    found
}

fn add_column_if_missing(conn: &Connection, table: &str, column: &str, definition: &str) -> bool {
    if !has_table(conn, table) || has_column(conn, table, column) {
        return false;
    }
    conn.execute_batch(&format!(
        "ALTER TABLE \"{table}\" ADD COLUMN \"{column}\" {definition}"
    ))
    .is_ok()
}

/// repairSchemaColumns
pub fn repair_schema_columns(conn: &Connection) -> Vec<String> {
    let mut repaired = Vec::new();
    for (table, column, definition) in SCHEMA_REPAIRS {
        if add_column_if_missing(conn, table, column, definition) {
            repaired.push(format!("{table}.{column}"));
        }
    }

    if repaired.iter().any(|r| r == "meta.pathRegexEnabled") && has_table(conn, "meta") {
        let _ = conn.execute_batch(
            "UPDATE \"meta\" SET \"pathRegexEnabled\" = 1 \
             WHERE \"pathRegex\" IS NOT NULL AND TRIM(\"pathRegex\") != ''",
        );
    }
    repaired
}

fn migrate_legacy_pinned_meta_table(conn: &Connection) -> bool {
    if !has_table(conn, "pinnedMeta") || !has_table(conn, "pinnedMetas") {
        return false;
    }
    conn.execute(
        "INSERT OR IGNORE INTO pinnedMetas (metaId, pinnedMetaId, scraper, show, \"order\") \
         SELECT metaId, pinnedMetaId, scraper, show, \"order\" FROM pinnedMeta \
         WHERE metaId IS NOT NULL AND pinnedMetaId IS NOT NULL",
        [],
    )
    .map(|changes| changes > 0)
    .unwrap_or(false)
}

/// repairMissingTables
pub fn repair_missing_tables(conn: &Connection) -> Vec<String> {
    let mut repaired = Vec::new();
    for (table, ddl) in MISSING_TABLE_DDL {
        if !has_table(conn, table) && conn.execute_batch(ddl).is_ok() {
            repaired.push(table.to_string());
        }
    }
    if migrate_legacy_pinned_meta_table(conn) {
        repaired.push("pinnedMeta→pinnedMetas".to_string());
    }
    repaired
}

fn dedupe_join_table_rows(conn: &Connection, table: &str, columns: &[&str]) -> i64 {
    if !has_table(conn, table) {
        return 0;
    }
    let quoted: Vec<String> = columns.iter().map(|c| format!("\"{c}\"")).collect();
    conn.execute(
        &format!(
            "DELETE FROM \"{table}\" WHERE rowid NOT IN \
             (SELECT MIN(rowid) FROM \"{table}\" GROUP BY {})",
            quoted.join(", ")
        ),
        [],
    )
    .map(|c| c as i64)
    .unwrap_or(0)
}

/// Create a conditional index when its table exists and the index is missing.
fn ensure_index(conn: &Connection, table: &str, index: &str, ddl: &str, out: &mut Vec<String>) {
    if has_table(conn, table) && !has_index(conn, index) {
        if conn.execute_batch(ddl).is_ok() {
            out.push(index.to_string());
        }
    }
}

/// repairMissingIndexes
pub fn repair_missing_indexes(conn: &Connection) -> Vec<String> {
    let mut repaired = Vec::new();

    ensure_index(conn, "videoMetadata", "video_metadata_media_id_idx",
        "CREATE UNIQUE INDEX IF NOT EXISTS \"video_metadata_media_id_idx\" ON \"videoMetadata\" (\"mediaId\")", &mut repaired);
    ensure_index(conn, "folderPaths", "folder_paths_path_unique_idx",
        "CREATE UNIQUE INDEX IF NOT EXISTS \"folder_paths_path_unique_idx\" ON \"folderPaths\" (\"path\")", &mut repaired);
    ensure_index(conn, "faces", "faces_media_id_idx",
        "CREATE INDEX IF NOT EXISTS \"faces_media_id_idx\" ON \"faces\" (\"mediaId\")", &mut repaired);
    ensure_index(conn, "faces", "faces_tag_id_idx",
        "CREATE INDEX IF NOT EXISTS \"faces_tag_id_idx\" ON \"faces\" (\"tagId\")", &mut repaired);
    ensure_index(conn, "faceEnrollments", "face_enrollments_tag_id_idx",
        "CREATE INDEX IF NOT EXISTS \"face_enrollments_tag_id_idx\" ON \"faceEnrollments\" (\"tagId\")", &mut repaired);
    ensure_index(conn, "faceEnrollments", "face_enrollments_meta_id_idx",
        "CREATE INDEX IF NOT EXISTS \"face_enrollments_meta_id_idx\" ON \"faceEnrollments\" (\"metaId\")", &mut repaired);
    ensure_index(conn, "media", "media_media_type_id_visual_hash_idx",
        "CREATE INDEX IF NOT EXISTS \"media_media_type_id_visual_hash_idx\" ON \"media\" (\"mediaTypeId\", \"visualHash\")", &mut repaired);
    ensure_index(conn, "media", "media_favorite_id_idx",
        "CREATE INDEX IF NOT EXISTS \"media_favorite_id_idx\" ON \"media\" (\"favorite\", \"id\")", &mut repaired);
    ensure_index(conn, "tagsInFolders", "tags_in_folders_meta_tag_idx",
        "CREATE INDEX IF NOT EXISTS \"tags_in_folders_meta_tag_idx\" ON \"tagsInFolders\" (\"metaId\", \"tagId\")", &mut repaired);
    ensure_index(conn, "tagsInMedia", "tags_in_media_meta_media_idx",
        "CREATE INDEX IF NOT EXISTS \"tags_in_media_meta_media_idx\" ON \"tagsInMedia\" (\"metaId\", \"mediaId\")", &mut repaired);
    ensure_index(conn, "tagsInMedia", "tags_in_media_tag_meta_idx",
        "CREATE INDEX IF NOT EXISTS \"tags_in_media_tag_meta_idx\" ON \"tagsInMedia\" (\"tagId\", \"metaId\")", &mut repaired);
    ensure_index(conn, "tagsInMedia", "tags_in_media_media_id_idx",
        "CREATE INDEX IF NOT EXISTS \"tags_in_media_media_id_idx\" ON \"tagsInMedia\" (\"mediaId\")", &mut repaired);
    ensure_index(conn, "tagsInTags", "tags_in_tags_tag_id_idx",
        "CREATE INDEX IF NOT EXISTS \"tags_in_tags_tag_id_idx\" ON \"tagsInTags\" (\"tagId\")", &mut repaired);
    ensure_index(conn, "relatedMedia", "related_media_media_id_b_idx",
        "CREATE INDEX IF NOT EXISTS \"related_media_media_id_b_idx\" ON \"relatedMedia\" (\"mediaIdB\")", &mut repaired);
    ensure_index(conn, "relatedTags", "related_tags_tag_id_b_idx",
        "CREATE INDEX IF NOT EXISTS \"related_tags_tag_id_b_idx\" ON \"relatedTags\" (\"tagIdB\")", &mut repaired);
    // Marks of one video in time order (player, chapters, media delete/merge).
    if has_table(conn, "marks") && has_column(conn, "marks", "time") && !has_index(conn, "marks_media_id_time_idx") {
        if conn
            .execute_batch(
                "CREATE INDEX IF NOT EXISTS \"marks_media_id_time_idx\" ON \"marks\" (\"mediaId\", \"time\")",
            )
            .is_ok()
        {
            repaired.push("marks_media_id_time_idx".to_string());
        }
    }
    if has_table(conn, "marks") && !has_index(conn, "marks_tag_id_idx") {
        if conn
            .execute_batch("CREATE INDEX IF NOT EXISTS \"marks_tag_id_idx\" ON \"marks\" (\"tagId\")")
            .is_ok()
        {
            repaired.push("marks_tag_id_idx".to_string());
        }
    }

    if has_table(conn, "tags") && has_column(conn, "tags", "parentTagId") && !has_index(conn, "tags_parent_tag_id_idx") {
        if conn.execute_batch("CREATE INDEX IF NOT EXISTS \"tags_parent_tag_id_idx\" ON \"tags\" (\"parentTagId\")").is_ok() {
            repaired.push("tags_parent_tag_id_idx".to_string());
        }
    }
    if has_table(conn, "meta") && has_column(conn, "meta", "parentMetaId") && !has_index(conn, "meta_parent_meta_id_idx") {
        if conn.execute_batch("CREATE INDEX IF NOT EXISTS \"meta_parent_meta_id_idx\" ON \"meta\" (\"parentMetaId\")").is_ok() {
            repaired.push("meta_parent_meta_id_idx".to_string());
        }
    }

    for (index_name, table, columns) in JOIN_UNIQUE_INDEXES {
        if !has_table(conn, table) || has_index(conn, index_name) {
            continue;
        }
        let removed = dedupe_join_table_rows(conn, table, columns);
        let quoted: Vec<String> = columns.iter().map(|c| format!("\"{c}\"")).collect();
        if conn
            .execute_batch(&format!(
                "CREATE UNIQUE INDEX IF NOT EXISTS \"{index_name}\" ON \"{table}\" ({})",
                quoted.join(", ")
            ))
            .is_ok()
        {
            repaired.push(if removed > 0 {
                format!("{index_name} (deduped {removed})")
            } else {
                index_name.to_string()
            });
        }
    }

    repaired
}

/// repairOrphanedWatchedFolderLinks
pub fn repair_orphaned_watched_folder_links(conn: &Connection) -> i64 {
    if !has_table(conn, "mediaTypesInWatchedFolders") {
        return 0;
    }
    let mut conditions = Vec::new();
    if has_table(conn, "watchedFolders") {
        conditions.push("\"folderId\" NOT IN (SELECT \"id\" FROM \"watchedFolders\")");
    }
    if has_table(conn, "mediaTypes") {
        conditions.push("\"mediaTypeId\" NOT IN (SELECT \"id\" FROM \"mediaTypes\")");
    }
    if conditions.is_empty() {
        return 0;
    }
    conn.execute(
        &format!(
            "DELETE FROM \"mediaTypesInWatchedFolders\" WHERE {}",
            conditions.join(" OR ")
        ),
        [],
    )
    .map(|c| c as i64)
    .unwrap_or(0)
}

/// Open a database read-write, apply the standard pragmas, and run every repair.
pub fn open_and_repair(db_path: &Path) -> Result<RepairReport, String> {
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    // Same pragmas as api/db/pragmas.ts.
    conn.execute_batch(
        "PRAGMA foreign_keys=ON;\nPRAGMA journal_mode=WAL;\nPRAGMA synchronous=NORMAL;\nPRAGMA temp_store=MEMORY;\nPRAGMA cache_size=-64000;",
    )
    .map_err(|e| e.to_string())?;
    Ok(repair_all(&conn))
}

/// Run every repair in the same order postMigrations does (schemaRepair subset).
pub fn repair_all(conn: &Connection) -> RepairReport {
    let columns = repair_schema_columns(conn);
    let tables = repair_missing_tables(conn);
    let indexes = repair_missing_indexes(conn);
    let orphaned_watched_folder_links = repair_orphaned_watched_folder_links(conn);
    RepairReport {
        columns,
        tables,
        indexes,
        orphaned_watched_folder_links,
    }
}

use rusqlite::OptionalExtension;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repair_missing_indexes_adds_marks_lookup_indexes() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE marks (
                id INTEGER PRIMARY KEY,
                mediaId INTEGER,
                tagId INTEGER,
                time REAL
             );",
        )
        .unwrap();
        let repaired = repair_missing_indexes(&conn);
        assert!(repaired.iter().any(|n| n == "marks_media_id_time_idx"));
        assert!(repaired.iter().any(|n| n == "marks_tag_id_idx"));
        assert!(has_index(&conn, "marks_media_id_time_idx"));
        assert!(has_index(&conn, "marks_tag_id_idx"));
        // Idempotent.
        assert!(repair_missing_indexes(&conn).is_empty());
    }
}
