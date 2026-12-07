//! Port of the image-embedding half of `api/services/mediaClipEmbeddings.ts`:
//! `resolvePreviewImagePath`, `needsClipEmbeddingUpgrade`,
//! `getClipEmbeddingBackfillStatus`, `upsertClipEmbeddingForMedia` and
//! `iterateClipEmbeddingBackfill`. The model itself is `services::clip_runtime`
//! (onnxruntime) + `services::clip_preprocess` (bit-exact sharp preprocessing).
//!
//! `db_path` is the library folder (`library_folder(sqlite_path)`, Node's
//! `db.path`); `databases_root` its parent (`db.path_databases`), whose
//! `models/` folder is the model cache.

use std::collections::HashSet;
use std::path::Path;

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Map, Value};

use crate::paths::win32_join;
use crate::services::clip_backfill_counts::{get_backfill_counts, ClipBackfillError};
use crate::services::clip_runtime::{self, CLIP_EMBEDDING_INDEX_KEY};

/// `VIDEO_GRID_SPRITE` (3 × 3) / `VIDEO_GRID_TILE_COUNT`.
pub const VIDEO_GRID_COLS: u32 = 3;
pub const VIDEO_GRID_ROWS: u32 = 3;
pub const VIDEO_GRID_TILE_COUNT: i64 = 9;

pub(crate) fn video_grid_path(db_path: &str, id: i64) -> String {
    win32_join(&[db_path, "media/videos/grids", &format!("{id}.jpg")])
}
fn video_thumb_path(db_path: &str, id: i64) -> String {
    win32_join(&[db_path, "media/videos/thumbs", &format!("{id}.jpg")])
}
fn image_thumb_path(db_path: &str, id: i64) -> String {
    win32_join(&[db_path, "media/images/thumbs", &format!("{id}.jpg")])
}

/// `isVideoGridPreviewPath(previewPath)`.
pub fn is_video_grid_preview_path(p: &str) -> bool {
    p.replace('\\', "/").contains("/media/videos/grids/")
}

/// `resolvePreviewImagePath(db, mediaId, mediaType)`.
pub fn resolve_preview_image_path(db_path: &str, media_id: i64, media_type: Option<&str>) -> Option<String> {
    if db_path.is_empty() || media_id == 0 {
        return None;
    }
    let ty = media_type.unwrap_or("").to_lowercase();
    let exists = |p: &String| Path::new(p).exists();
    if ty == "image" {
        let t = image_thumb_path(db_path, media_id);
        return exists(&t).then_some(t);
    }
    if ty == "video" || ty.is_empty() {
        let g = video_grid_path(db_path, media_id);
        if exists(&g) {
            return Some(g);
        }
        let t = video_thumb_path(db_path, media_id);
        if exists(&t) {
            return Some(t);
        }
    }
    if ty.is_empty() {
        let t = image_thumb_path(db_path, media_id);
        if exists(&t) {
            return Some(t);
        }
    }
    None
}

/// `loadMediaPreviewRow(db, id)` → `Some(mediaType)` when the media row exists
/// (`mediaType` is NULL for a dangling `mediaTypeId`: LEFT JOIN).
fn load_media_preview_type(conn: &Connection, media_id: i64) -> rusqlite::Result<Option<Option<String>>> {
    conn.query_row(
        "SELECT m.id AS id, m.mediaTypeId AS mediaTypeId, mt.type AS mediaType \
         FROM media m LEFT JOIN mediaTypes mt ON mt.id = m.mediaTypeId \
         WHERE m.id = ?1 LIMIT 1",
        [media_id],
        |r| r.get::<_, Option<String>>(2),
    )
    .optional()
}

/// `/^(\d+)\.jpg$/i` stems of a folder (`Number(digits)`).
fn collect_jpg_ids(dir: &str, out: &mut HashSet<i64>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let n = name.len();
        if n < 5 || !name.is_char_boundary(n - 4) || !name[n - 4..].eq_ignore_ascii_case(".jpg") {
            continue;
        }
        let digits = &name[..n - 4];
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Ok(v) = digits.parse::<f64>() {
            if v <= i64::MAX as f64 {
                out.insert(v as i64);
            }
        }
    }
}

/// `listPreviewCandidateIds(db)`: video/image ids (DB scan order) with a grid,
/// video thumb or image thumb on disk.
pub fn list_preview_candidate_ids(conn: &Connection, db_path: &str) -> rusqlite::Result<Vec<i64>> {
    if db_path.is_empty() {
        return Ok(Vec::new());
    }
    let mut on_disk = HashSet::new();
    collect_jpg_ids(&win32_join(&[db_path, "media/videos/grids"]), &mut on_disk);
    collect_jpg_ids(&win32_join(&[db_path, "media/videos/thumbs"]), &mut on_disk);
    collect_jpg_ids(&win32_join(&[db_path, "media/images/thumbs"]), &mut on_disk);
    if on_disk.is_empty() {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare(
        "SELECT m.id AS id FROM media m \
         INNER JOIN mediaTypes mt ON m.mediaTypeId = mt.id \
         WHERE mt.type IN ('video', 'image')",
    )?;
    let ids = stmt
        .query_map([], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<i64>>>()?;
    Ok(ids.into_iter().filter(|id| on_disk.contains(id)).collect())
}

/// `needsClipEmbeddingUpgrade(db, mediaId)`.
pub fn needs_clip_embedding_upgrade(conn: &Connection, db_path: &str, media_id: i64) -> rusqlite::Result<bool> {
    if media_id == 0 {
        return Ok(false);
    }
    let Some(media_type) = load_media_preview_type(conn, media_id)? else {
        return Ok(false);
    };
    // expectedClipTileCountForPreview(resolvePreviewImagePath(...))
    let expected = match resolve_preview_image_path(db_path, media_id, media_type.as_deref()) {
        None => 0,
        Some(p) if is_video_grid_preview_path(&p) => VIDEO_GRID_TILE_COUNT,
        Some(_) => 1,
    };
    if expected == 0 {
        return Ok(false);
    }
    let stored: Option<(i64, f64)> = conn
        .query_row(
            "SELECT mediaId, embedding, dims, model FROM mediaClipEmbeddings \
             WHERE mediaId = ?1 AND model = ?2 LIMIT 1",
            rusqlite::params![media_id, CLIP_EMBEDDING_INDEX_KEY],
            |r| {
                // `embedding?.byteLength || 0`: only a Buffer (BLOB) has a byteLength.
                let bytes = match r.get_ref(1)? {
                    ValueRef::Blob(b) => b.len() as i64,
                    _ => 0,
                };
                // `Number(stored.dims)`
                let dims = match r.get_ref(2)? {
                    ValueRef::Integer(i) => i as f64,
                    ValueRef::Real(f) => f,
                    ValueRef::Null => 0.0,
                    ValueRef::Text(t) => crate::validation::js_string_to_number(&String::from_utf8_lossy(t))
                        .unwrap_or(f64::NAN),
                    ValueRef::Blob(_) => f64::NAN,
                };
                Ok((bytes, dims))
            },
        )
        .optional()?;
    let Some((bytes, dims)) = stored else {
        return Ok(true);
    };
    // packedClipTileCount
    let per_vector = dims.floor() * 4.0;
    let tiles = if bytes == 0 || !per_vector.is_finite() || per_vector <= 0.0 {
        0.0
    } else {
        (bytes as f64 / per_vector).floor()
    };
    Ok(tiles < expected as f64)
}

/// `getClipEmbeddingBackfillStatus(db)` → `{ total, hashed, pending, modelStatus, model }`.
pub fn get_backfill_status(conn: &Connection, db_path: &str, databases_root: &Path) -> rusqlite::Result<Value> {
    get_backfill_status_fresh(conn, db_path, databases_root, false)
}

pub fn get_backfill_status_fresh(
    conn: &Connection,
    db_path: &str,
    databases_root: &Path,
    fresh: bool,
) -> rusqlite::Result<Value> {
    let model = clip_runtime::get_status(databases_root);
    let counts = match get_backfill_counts(conn, db_path, CLIP_EMBEDDING_INDEX_KEY, fresh) {
        Ok(c) => c,
        Err(ClipBackfillError::LibraryChanged) => {
            return Err(rusqlite::Error::InvalidQuery);
        }
        Err(ClipBackfillError::Database) => return Err(rusqlite::Error::InvalidQuery),
    };
    Ok(json!({
        "total": counts.total,
        "hashed": counts.hashed,
        "pending": counts.pending,
        "modelStatus": model["status"],
        "model": model["model"],
    }))
}

/// `persistEmbeddings(db, mediaId, embeddings)`.
fn persist_embeddings(conn: &Connection, media_id: i64, embeddings: &[Vec<f64>]) -> Result<(), String> {
    if embeddings.is_empty() {
        return Ok(());
    }
    let dims = embeddings[0].len();
    if dims == 0 || embeddings.iter().any(|v| v.len() != dims) {
        return Err("CLIP embedding pack requires equal non-empty dims".into());
    }
    let packed = clip_runtime::pack_float32_embeddings(embeddings);
    let now = crate::timestamps::now_iso(conn).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO mediaClipEmbeddings (mediaId, embedding, dims, model, updatedAt) \
         VALUES (?1, ?2, ?3, ?4, ?5) \
         ON CONFLICT(mediaId) DO UPDATE SET \
           embedding = excluded.embedding, \
           dims = excluded.dims, \
           model = excluded.model, \
           updatedAt = excluded.updatedAt",
        rusqlite::params![media_id, packed, dims as i64, CLIP_EMBEDDING_INDEX_KEY, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// `embedPreviewPath(db, previewPath)`.
fn embed_preview_path(databases_root: &Path, preview: &str) -> Result<Vec<Vec<f64>>, String> {
    if is_video_grid_preview_path(preview) {
        return clip_runtime::embed_image_tiles(databases_root, preview, VIDEO_GRID_COLS, VIDEO_GRID_ROWS);
    }
    let v = clip_runtime::embed_image_file(databases_root, preview)?;
    Ok(if v.is_empty() { Vec::new() } else { vec![v] })
}

/// Result of `upsertClipEmbeddingForMedia`: `{ mediaId, dims, tileCount, path }`.
#[allow(dead_code)]
pub struct UpsertResult {
    pub media_id: i64,
    pub dims: usize,
    pub tile_count: usize,
    pub path: String,
}

/// `upsertClipEmbeddingForMedia(db, mediaId)`: `Ok(None)` when there is no row,
/// preview or embedding; `Err` on a model / decode / DB failure.
pub fn upsert_clip_embedding_for_media(
    conn: &Connection,
    db_path: &str,
    databases_root: &Path,
    media_id: i64,
) -> Result<Option<UpsertResult>, String> {
    if media_id <= 0 {
        return Ok(None);
    }
    let Some(media_type) = load_media_preview_type(conn, media_id).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let Some(preview) = resolve_preview_image_path(db_path, media_id, media_type.as_deref()) else {
        return Ok(None);
    };
    let embeddings = embed_preview_path(databases_root, &preview)?;
    if embeddings.is_empty() {
        return Ok(None);
    }
    persist_embeddings(conn, media_id, &embeddings)?;
    Ok(Some(UpsertResult {
        media_id,
        dims: embeddings[0].len(),
        tile_count: embeddings.len(),
        path: preview,
    }))
}

/// Fire-and-forget hook (`upsertClipEmbeddingForMedia(...).catch(() => {})`):
/// opens its own connection on a background thread; every error is swallowed.
pub fn spawn_upsert_clip_embedding(sqlite_path: String, db_path: String, media_id: i64) {
    std::thread::spawn(move || {
        let Ok(conn) = crate::db::open_rw(&sqlite_path) else { return };
        let root = Path::new(&db_path).parent().map(Path::to_path_buf).unwrap_or_default();
        let _ = upsert_clip_embedding_for_media(&conn, &db_path, &root, media_id);
    });
}

fn counters(m: &mut Map<String, Value>, c: &[(&str, i64)]) {
    for (k, v) in c {
        m.insert((*k).into(), json!(v));
    }
}

/// `iterateClipEmbeddingBackfill(db, { force, mediaIds })`, buffered into NDJSON
/// events. `media_ids` is the already `Number()`-converted `mediaIds` array
/// (`None` when the body field is not an array).
pub fn run_backfill(
    conn: &Connection,
    db_path: &str,
    databases_root: &Path,
    force: bool,
    media_ids: Option<Vec<f64>>,
) -> Vec<Value> {
    let err = |e: rusqlite::Error| vec![json!({ "type": "error", "message": e.to_string() })];
    let all = match list_preview_candidate_ids(conn, db_path) {
        Ok(v) => v,
        Err(e) => return err(e),
    };
    // `[...new Set(mediaIds.map(Number).filter(finite && > 0))]`; a non-empty
    // `requested` restricts the candidates (`requested.includes(id)`), even when
    // none of its values is an integral candidate id.
    let requested: Option<Vec<f64>> = media_ids.map(|ids| {
        let mut out: Vec<f64> = Vec::new();
        for v in ids {
            if v.is_finite() && v > 0.0 && !out.contains(&v) {
                out.push(v);
            }
        }
        out
    });
    let has_requested = requested.as_ref().is_some_and(|r| !r.is_empty());
    let candidates: Vec<i64> = match &requested {
        Some(r) if !r.is_empty() => all.iter().copied().filter(|&id| r.contains(&(id as f64))).collect(),
        _ => all.clone(),
    };
    let total = if has_requested {
        if force {
            candidates.len() as i64
        } else {
            let mut n = 0i64;
            for id in &candidates {
                match needs_clip_embedding_upgrade(conn, db_path, *id) {
                    Ok(true) => n += 1,
                    Ok(false) => {}
                    Err(e) => return err(e),
                }
            }
            n
        }
    } else {
        match get_backfill_status_fresh(conn, db_path, databases_root, true) {
            Ok(s) => s[if force { "total" } else { "pending" }].as_i64().unwrap_or(0),
            Err(e) => return err(e),
        }
    };

    let (mut processed, mut hashed, mut missing, mut failed) = (0i64, 0i64, 0i64, 0i64);
    let skipped = 0i64;
    let mut last_id = 0i64;
    let mut events = Vec::new();

    let mut first = Map::new();
    first.insert("type".into(), json!("progress"));
    counters(&mut first, &[("processed", 0), ("total", total), ("remaining", total),
        ("hashed", 0), ("missing", 0), ("failed", 0), ("skipped", 0)]);
    events.push(Value::Object(first));

    let mut sorted = candidates.clone();
    sorted.sort_unstable();
    loop {
        // findNextClipBackfillId
        let mut next = None;
        for &id in sorted.iter().filter(|&&id| id > last_id) {
            let needs = if force {
                true
            } else {
                match needs_clip_embedding_upgrade(conn, db_path, id) {
                    Ok(b) => b,
                    Err(e) => {
                        events.push(json!({ "type": "error", "message": e.to_string() }));
                        return events;
                    }
                }
            };
            if needs {
                next = Some(id);
                break;
            }
        }
        let Some(id) = next else { break };
        last_id = id;
        processed += 1;
        let result = upsert_clip_embedding_for_media(conn, db_path, databases_root, id);
        let mut m = Map::new();
        m.insert("type".into(), json!("progress"));
        let (status, current, message) = match result {
            Ok(Some(r)) => {
                hashed += 1;
                ("hashed", Some(r.path), None)
            }
            Ok(None) => {
                missing += 1;
                ("missing", None, None)
            }
            Err(e) => {
                failed += 1;
                ("failed", None, Some(e))
            }
        };
        counters(&mut m, &[("processed", processed), ("total", total),
            ("remaining", (total - processed).max(0)), ("hashed", hashed),
            ("missing", missing), ("failed", failed), ("skipped", skipped)]);
        if let Some(c) = current {
            m.insert("current".into(), json!(c));
        }
        m.insert("id".into(), json!(id));
        m.insert("status".into(), json!(status));
        if let Some(msg) = message {
            m.insert("message".into(), json!(msg));
        }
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
