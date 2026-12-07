//! Port of the visual-hash backfill half of `api/services/visualHashBackfill.ts`:
//! `getVisualHashBackfillStatus`, `iterateVisualHashBackfill` and
//! `upsertVisualHashForMedia`. The fingerprint itself is
//! `services::visual_hash_compute` (bit-exact sharp/libvips port); the
//! similarity readers of the same Node file already live in
//! `repositories::media` / `services::visual_hash`.
//!
//! `dbPath` is the library folder (`library_folder(sqlite_path)`); grids live at
//! `<dbPath>/media/videos/grids/<id>.jpg`.

use std::collections::HashSet;
use std::path::Path;

use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::paths::win32_join;
use crate::repositories::media;
use crate::services::visual_hash::encode_tiles;
use crate::services::visual_hash_compute::compute_grid_visual_fingerprint;

/// `getGridPath(dbPath, id)`.
pub fn grid_path(db_path: &str, id: i64) -> String {
    win32_join(&[db_path, "media/videos/grids", &format!("{id}.jpg")])
}

/// `countSql(db)`: number of video media.
fn count_videos(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) AS count FROM media m \
         INNER JOIN mediaTypes mt ON m.mediaTypeId = mt.id \
         WHERE mt.type = 'video'",
        [],
        |r| r.get::<_, i64>(0),
    )
}

/// `/^(\d+)\.jpg$/i` → `Number(digits)`, kept when `> 0`.
fn grid_stem_id(name: &str) -> Option<i64> {
    let n = name.len();
    if n < 5 || !name.is_char_boundary(n - 4) || !name[n - 4..].eq_ignore_ascii_case(".jpg") {
        return None;
    }
    let digits = &name[..n - 4];
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v: f64 = digits.parse().ok()?;
    (v > 0.0 && v <= i64::MAX as f64).then_some(v as i64)
}

/// `listVideoIdsWithGrid(db)`: video ids (DB scan order) with a grid on disk.
fn list_video_ids_with_grid(conn: &Connection, db_path: &str) -> rusqlite::Result<Vec<i64>> {
    if db_path.is_empty() {
        return Ok(Vec::new());
    }
    let grids_dir = win32_join(&[db_path, "media/videos/grids"]);
    let Ok(read) = std::fs::read_dir(&grids_dir) else {
        return Ok(Vec::new());
    };
    let on_disk: HashSet<i64> = read
        .flatten()
        .filter_map(|e| grid_stem_id(&e.file_name().to_string_lossy()))
        .collect();
    if on_disk.is_empty() {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare(
        "SELECT m.id AS id FROM media m \
         INNER JOIN mediaTypes mt ON m.mediaTypeId = mt.id \
         WHERE mt.type = 'video'",
    )?;
    let ids = stmt
        .query_map([], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<i64>>>()?;
    Ok(ids.into_iter().filter(|id| on_disk.contains(id)).collect())
}

/// Integer ids → an inline `IN (…)` list (ids are i64, so no injection).
fn in_list(ids: &[i64]) -> String {
    ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",")
}

/// `getVisualHashBackfillStatus(db)` → `{ total, pending, hashed, videosWithoutGrid }`.
pub fn get_status(conn: &Connection, db_path: &str) -> rusqlite::Result<Value> {
    let with_grid = list_video_ids_with_grid(conn, db_path)?;
    let total = with_grid.len() as i64;
    if total == 0 {
        return Ok(json!({
            "total": 0, "pending": 0, "hashed": 0,
            "videosWithoutGrid": count_videos(conn)?,
        }));
    }
    let hashed: i64 = conn.query_row(
        &format!(
            "SELECT COUNT(*) FROM media m \
             INNER JOIN mediaTypes mt ON m.mediaTypeId = mt.id \
             WHERE mt.type = 'video' AND m.visualHash IS NOT NULL \
             AND m.visualHash != '' AND m.id IN ({})",
            in_list(&with_grid)
        ),
        [],
        |r| r.get(0),
    )?;
    let without = count_videos(conn)? - total;
    Ok(json!({
        "total": total,
        "pending": (total - hashed).max(0),
        "hashed": hashed,
        "videosWithoutGrid": without.max(0),
    }))
}

/// `findNextForVisualHashBackfill`.
fn find_next(conn: &Connection, last_id: i64, force: bool, ids: &[i64]) -> rusqlite::Result<Option<i64>> {
    if ids.is_empty() {
        return Ok(None);
    }
    let pending = if force { "" } else { "AND (m.visualHash IS NULL OR m.visualHash = '')" };
    let sql = format!(
        "SELECT m.id FROM media m \
         INNER JOIN mediaTypes mt ON m.mediaTypeId = mt.id \
         WHERE mt.type = 'video' AND m.id > ?1 AND m.id IN ({}) {pending} \
         ORDER BY m.id LIMIT 1",
        in_list(ids)
    );
    match conn.query_row(&sql, [last_id], |r| r.get::<_, i64>(0)) {
        Ok(id) => Ok(Some(id)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The `{ visualHash, visualHashTiles }` patch, written non-silently
/// (`mediaRepo.updateById(id, patch)` bumps `updatedAt`).
fn write_fingerprint(conn: &Connection, id: i64, path: &str) -> Result<String, String> {
    let (hash, tiles) = compute_grid_visual_fingerprint(Path::new(path))?;
    let mut patch = Map::new();
    patch.insert("visualHash".into(), json!(hash));
    patch.insert("visualHashTiles".into(), json!(encode_tiles(&tiles)));
    media::update_by_id(conn, id, &patch, false)?;
    Ok(hash)
}

/// `upsertThumbnailVisualHash(db, mediaId)`: aHash of the video thumbnail
/// into `visualHashThumbnail`; no-op without a db path, id or thumbnail.
pub(crate) fn upsert_thumbnail_visual_hash(conn: &Connection, db_path: &str, media_id: i64) -> Result<(), String> {
    if db_path.is_empty() || media_id == 0 {
        return Ok(());
    }
    let thumbnail = win32_join(&[db_path, "media/videos/thumbs", &format!("{media_id}.jpg")]);
    if !Path::new(&thumbnail).exists() {
        return Ok(());
    }
    let hash = crate::services::visual_hash_compute::compute_ahash_hex(Path::new(&thumbnail))?;
    let mut patch = Map::new();
    patch.insert("visualHashThumbnail".into(), json!(hash));
    media::update_by_id(conn, media_id, &patch, false)?;
    Ok(())
}

/// `upsertVisualHashForMedia(db, mediaId)`: no-op (`Ok(false)`) without a db
/// path, id or grid file; otherwise fingerprint + write (`Ok(true)`).
pub fn upsert_visual_hash_for_media(conn: &Connection, db_path: &str, media_id: i64) -> Result<bool, String> {
    if db_path.is_empty() || media_id == 0 {
        return Ok(false);
    }
    let path = grid_path(db_path, media_id);
    if !Path::new(&path).exists() {
        return Ok(false);
    }
    write_fingerprint(conn, media_id, &path).map(|_| true)
}

/// `createGrid`'s `ensureVisualHash(force)`: without `force`, skip when the
/// media already has a (truthy) `visualHash`. Every error is swallowed.
pub fn ensure_visual_hash(conn: &Connection, db_path: &str, media_id: i64, force: bool) {
    if !force {
        if let Ok(Some(row)) = media::find_by_id(conn, media_id) {
            if row.get("visualHash").and_then(Value::as_str).is_some_and(|s| !s.is_empty()) {
                return;
            }
        }
    }
    let _ = upsert_visual_hash_for_media(conn, db_path, media_id);
}

fn counters(m: &mut Map<String, Value>, c: &[(&str, i64)]) {
    for (k, v) in c {
        m.insert((*k).into(), json!(v));
    }
}

/// `iterateVisualHashBackfill(db, { force })`, buffered into NDJSON events.
pub fn run_backfill(conn: &Connection, db_path: &str, force: bool) -> Vec<Value> {
    let err = |e: rusqlite::Error| vec![json!({ "type": "error", "message": e.to_string() })];
    let with_grid = match list_video_ids_with_grid(conn, db_path) {
        Ok(v) => v,
        Err(e) => return err(e),
    };
    let status = match get_status(conn, db_path) {
        Ok(s) => s,
        Err(e) => return err(e),
    };
    let total = status[if force { "total" } else { "pending" }].as_i64().unwrap_or(0);
    let (mut processed, mut hashed, mut missing, mut failed) = (0i64, 0i64, 0i64, 0i64);
    let skipped = 0i64;
    let mut last_id = 0i64;
    let mut events = Vec::new();

    let mut first = Map::new();
    first.insert("type".into(), json!("progress"));
    counters(&mut first, &[("processed", 0), ("total", total), ("remaining", total),
        ("hashed", 0), ("missing", 0), ("failed", 0), ("skipped", 0)]);
    events.push(Value::Object(first));

    loop {
        let id = match find_next(conn, last_id, force, &with_grid) {
            Ok(Some(id)) => id,
            Ok(None) => break,
            Err(e) => {
                events.push(json!({ "type": "error", "message": e.to_string() }));
                return events;
            }
        };
        last_id = id;
        let path = grid_path(db_path, id);
        let status = if !Path::new(&path).exists() {
            missing += 1;
            "missing"
        } else {
            match write_fingerprint(conn, id, &path) {
                Ok(_) => {
                    hashed += 1;
                    "hashed"
                }
                Err(_) => {
                    failed += 1;
                    "failed"
                }
            }
        };
        processed += 1;
        let mut m = Map::new();
        m.insert("type".into(), json!("progress"));
        counters(&mut m, &[("processed", processed), ("total", total),
            ("remaining", (total - processed).max(0)), ("hashed", hashed),
            ("missing", missing), ("failed", failed), ("skipped", skipped)]);
        m.insert("current".into(), json!(path));
        m.insert("id".into(), json!(id));
        m.insert("status".into(), json!(status));
        events.push(Value::Object(m));
    }

    let mut done = Map::new();
    done.insert("type".into(), json!("complete"));
    counters(&mut done, &[("processed", processed), ("total", total), ("hashed", hashed),
        ("missing", missing), ("failed", failed), ("skipped", skipped)]);
    done.insert("stopped".into(), json!(false));
    events.push(Value::Object(done));
    events
}
