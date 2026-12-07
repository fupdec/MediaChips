//! Port of `api/db/legacyUpgrades.ts` (runLegacyUpgrades).
//!
//! One-shot / idempotent data upgrades applied after migrations: backfill media
//! name/ext/basename from path, widen the image media type, copy video meta
//! assignments to images, dedupe default media types, and two flag-guarded
//! settings/marks migrations. Ported faithfully, same order.

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

const IMAGE_EXTENSIONS: &str = "jpg,jpeg,bmp,png,webp,gif,tiff,tif,heic,avif,svg";
const LEGACY_IMAGE_EXTENSIONS: &str = "jpg,jpeg,bmp,png";

#[derive(Debug, Serialize, Default)]
pub struct LegacyReport {
    pub media_names_backfilled: usize,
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

fn setting_exists(conn: &Connection, option: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM settings WHERE option = ?1 LIMIT 1",
        [option],
        |_| Ok(()),
    )
    .optional()
    .ok()
    .flatten()
    .is_some()
}

/// Derive (basename, name, ext) from a path exactly like the JS version.
fn split_path(path: &str) -> (String, String, String) {
    let normalized = path.replace('\\', "/");
    let basename = normalized.rsplit('/').next().unwrap_or("").to_string();
    match basename.rfind('.') {
        Some(i) if i > 0 => {
            let name = basename[..i].to_string();
            let ext = basename[i + 1..].to_lowercase();
            (basename, name, ext)
        }
        _ => {
            let name = basename.clone();
            (basename, name, String::new())
        }
    }
}

fn backfill_media_names(conn: &Connection) -> rusqlite::Result<usize> {
    let rows: Vec<(i64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT id, path FROM media \
             WHERE path IS NOT NULL AND (name IS NULL OR name = '' OR ext IS NULL OR ext = '' \
             OR basename IS NULL OR basename = '')",
        )?;
        let mapped = stmt.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))?;
        mapped.collect::<rusqlite::Result<Vec<_>>>()?
    };

    let mut count = 0;
    for (id, path) in &rows {
        let (basename, name, ext) = split_path(path);
        conn.execute(
            "UPDATE media SET basename = ?1, name = ?2, ext = ?3, updatedAt = CURRENT_TIMESTAMP WHERE id = ?4",
            params![basename, name, ext, id],
        )?;
        count += 1;
    }
    Ok(count)
}

fn upgrade_image_media_type(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE mediaTypes SET hidden = 0, extensions = ?1, updatedAt = CURRENT_TIMESTAMP \
         WHERE type = 'image' AND (hidden = 1 OR extensions = ?2)",
        params![IMAGE_EXTENSIONS, LEGACY_IMAGE_EXTENSIONS],
    )?;
    Ok(())
}

fn first_media_type_id(conn: &Connection, type_: &str) -> Option<i64> {
    conn.query_row(
        "SELECT id FROM mediaTypes WHERE type = ?1 ORDER BY id LIMIT 1",
        [type_],
        |r| r.get(0),
    )
    .optional()
    .ok()
    .flatten()
}

fn copy_video_meta_assignments_to_image(conn: &Connection) -> rusqlite::Result<()> {
    let (Some(video_id), Some(image_id)) =
        (first_media_type_id(conn, "video"), first_media_type_id(conn, "image"))
    else {
        return Ok(());
    };

    // (metaId, order, scraper, show)
    let assignments: Vec<(i64, Option<i64>, Option<String>, Option<i64>)> = {
        let mut stmt = conn.prepare(
            "SELECT metaId, \"order\", scraper, show FROM metaInMediaTypes WHERE mediaTypeId = ?1",
        )?;
        let mapped = stmt.query_map([video_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, Option<i64>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<i64>>(3)?,
            ))
        })?;
        mapped.collect::<rusqlite::Result<Vec<_>>>()?
    };

    for (meta_id, order, scraper, show) in &assignments {
        conn.execute(
            "INSERT INTO metaInMediaTypes (metaId, mediaTypeId, \"order\", scraper, show) \
             SELECT ?1, ?2, ?3, ?4, ?5 \
             WHERE NOT EXISTS (SELECT 1 FROM metaInMediaTypes WHERE metaId = ?1 AND mediaTypeId = ?2)",
            params![meta_id, image_id, order.unwrap_or(1), scraper, show.unwrap_or(1)],
        )?;
    }
    Ok(())
}

fn dedupe_default_media_types(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "DELETE FROM mediaTypes WHERE custom = 0 AND id NOT IN \
         (SELECT MIN(id) FROM mediaTypes WHERE custom = 0 GROUP BY type)",
    )
}

fn hide_default_meta_chips_on_cards(conn: &Connection) -> rusqlite::Result<()> {
    let flag = "migration.hide_card_default_meta_v1";
    if setting_exists(conn, flag) {
        return Ok(());
    }
    for option in [
        "show_default_meta_filesize",
        "show_default_meta_number_media",
        "show_default_meta_number_views",
    ] {
        conn.execute(
            "UPDATE settings SET value = '0', updatedAt = CURRENT_TIMESTAMP WHERE option = ?1",
            [option],
        )?;
    }
    conn.execute(
        "INSERT INTO settings (option, value, createdAt, updatedAt) \
         VALUES (?1, '1', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
        [flag],
    )?;
    Ok(())
}

fn migrate_scene_marks_to_bookmark_icons(conn: &Connection) -> rusqlite::Result<()> {
    let flag = "migration.scene_marks_to_bookmark_icon_v1";
    if setting_exists(conn, flag) {
        return Ok(());
    }
    if !has_column(conn, "marks", "icon") {
        return Ok(());
    }
    conn.execute_batch(
        "UPDATE marks SET type = 'bookmark', icon = 'movie-open-outline' \
         WHERE lower(COALESCE(type, '')) = 'scene';",
    )?;
    conn.execute_batch(
        "UPDATE marks SET icon = 'bookmark' \
         WHERE type = 'bookmark' AND (icon IS NULL OR icon = '');",
    )?;
    conn.execute(
        "INSERT INTO settings (option, value, createdAt, updatedAt) \
         VALUES (?1, '1', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
        [flag],
    )?;
    Ok(())
}

/// runLegacyUpgrades, in order.
pub fn run_legacy_upgrades(conn: &Connection) -> Result<LegacyReport, String> {
    let media_names_backfilled = backfill_media_names(conn).map_err(|e| e.to_string())?;
    upgrade_image_media_type(conn).map_err(|e| e.to_string())?;
    copy_video_meta_assignments_to_image(conn).map_err(|e| e.to_string())?;
    dedupe_default_media_types(conn).map_err(|e| e.to_string())?;
    hide_default_meta_chips_on_cards(conn).map_err(|e| e.to_string())?;
    migrate_scene_marks_to_bookmark_icons(conn).map_err(|e| e.to_string())?;
    Ok(LegacyReport {
        media_names_backfilled,
    })
}

/// Open a database read-write, apply pragmas, and run the legacy upgrades.
pub fn open_and_run(db_path: &Path) -> Result<LegacyReport, String> {
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    conn.execute_batch(
        "PRAGMA foreign_keys=ON;\nPRAGMA journal_mode=WAL;\nPRAGMA synchronous=NORMAL;\nPRAGMA temp_store=MEMORY;\nPRAGMA cache_size=-64000;",
    )
    .map_err(|e| e.to_string())?;
    run_legacy_upgrades(&conn)
}
