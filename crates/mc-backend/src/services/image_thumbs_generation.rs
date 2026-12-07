//! Port of `api/services/imageThumbsGeneration.ts` — the engine behind
//! `GET /api/Task/imageThumbsGenerationStatus` and the NDJSON
//! `POST /api/Task/streamImageThumbsGeneration`.
//!
//! Both endpoints walk the library's `image` media and (re)generate the JPEG
//! thumbnail `<dbPath>/media/images/thumbs/<mediaId>.jpg`. For each generated
//! item Node also reads the image's stored dimensions + EXIF orientation
//! (`getImageMetadata`) and upserts them into `imageMetadata`, then writes the
//! thumb with `sharp` (`imageMedia.createImageThumb`).
//!
//! Reuses already-ported pieces: `image_dims::get_image_metadata` (the exact
//! functional stand-in for Node's `getImageMetadata`: header-only dims +
//! `kamadak-exif` orientation + `getDisplayDimensions` swap), `image_metadata`
//! upsert, `resolve_existing_path`, and the paso-98 media repo sweep
//! (`count_by_media_type` / `count_by_ids_and_media_type` /
//! `find_next_by_media_type_after_id`).
//!
//! Parity notes:
//!  * The NDJSON event stream is byte-identical (counts, statuses, order,
//!    `current` path) — fully deterministic. The failed-item message is NOT part
//!    of any yielded event, so a decode failure yields the same `lastStatus:
//!    "failed"` + `current` on both sides regardless of the error text.
//!  * The `imageMetadata` row (display width/height/orientation) is
//!    source-derived (never resized), so it is deterministic and compared
//!    exactly.
//!  * The thumb JPEG itself is NOT byte- or pixel-identical: Node encodes with
//!    libvips(sharp) Lanczos3 + mozjpeg q85, here with the pure-Rust `image`
//!    crate Lanczos3 + its JPEG encoder q85. Parity for the thumb is structural
//!    (valid JPEG, EXIF-oriented, longest-fit height 320 withoutEnlargement).
//!  * After a `created` item Node awaits `upsertClipEmbeddingForMedia` in a
//!    swallowing try/catch; ported inline (no event, no counter change). The
//!    `shouldStop` abort wiring is irrelevant to a complete run (`stopped:
//!    false`).

use std::io::Cursor;

use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::paths::win32_join;
use crate::repositories::{image_metadata, media, media_types};
use crate::services::image_dims;
use crate::services::oshash_backfill::resolve_existing_path;
use crate::services::zip_gallery;

const THUMB_HEIGHT: u32 = 320;
const THUMB_JPEG_QUALITY: u8 = 85;

/// `getImageMediaTypeId(db)` → `mediaTypesRepo.findByType('image')?.id || null`.
fn get_image_media_type_id(conn: &Connection) -> rusqlite::Result<Option<i64>> {
    let row = media_types::find_by_type(conn, "image")?;
    Ok(row.get("id").and_then(|v| v.as_i64()).filter(|&id| id != 0))
}

fn thumbs_dir(db_path: &str) -> String {
    win32_join(&[db_path, "media/images/thumbs"])
}
fn thumb_path(db_path: &str, id: i64) -> String {
    win32_join(&[&thumbs_dir(db_path), &format!("{id}.jpg")])
}

/// `hasImageThumb(dbPath, id)` — `fs.existsSync` of the thumb target.
fn has_image_thumb(db_path: &str, id: i64) -> bool {
    std::path::Path::new(&thumb_path(db_path, id)).exists()
}

/// A JSON string value as `Some(s)` (empty included), anything else `None`.
fn as_string_value(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) => Some(s.clone()),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GenStatus {
    Created,
    Skipped,
    Missing,
    Failed,
}

impl GenStatus {
    fn as_str(self) -> &'static str {
        match self {
            GenStatus::Created => "created",
            GenStatus::Skipped => "skipped",
            GenStatus::Missing => "missing",
            GenStatus::Failed => "failed",
        }
    }
}

// ---------------------------------------------------------------------------
// Thumb writer: imageMedia.createImageThumb (sharp pipeline, functional port)
// ---------------------------------------------------------------------------

/// `assertNonEmptyImageSource` + the virtual-zip branch of `createImageThumb` /
/// `getImageMetadata`: return the source bytes, or an error for a
/// missing/empty/unreadable source.
fn read_source_bytes(path: &str) -> Result<Vec<u8>, String> {
    if zip_gallery::is_virtual_zip_path(path) {
        let entry = zip_gallery::read_zip_entry_buffer(path)
            .ok_or_else(|| format!("ZIP entry not found: {path}"))?;
        if entry.buffer.is_empty() {
            return Err("Empty image buffer".to_string());
        }
        return Ok(entry.buffer);
    }
    let meta = std::fs::metadata(path).map_err(|e| format!("Missing image file: {e}"))?;
    if !meta.is_file() || meta.len() == 0 {
        return Err(format!("Empty image file: {path}"));
    }
    std::fs::read(path).map_err(|e| e.to_string())
}

/// Apply the standard EXIF orientation transform (what `sharp.rotate()` bakes
/// into the pixels), so the thumb — like Node's — is display-oriented.
pub(crate) fn apply_orientation(img: image::DynamicImage, orientation: i64) -> image::DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

/// `imageMedia.createImageThumb(path, id, dbPath)`: decode, auto-orient, resize
/// to height 320 (withoutEnlargement), encode JPEG q85, write atomically.
pub(crate) fn create_image_thumb(src_path: &str, id: i64, db_path: &str) -> Result<(), String> {
    let bytes = read_source_bytes(src_path)?;
    if bytes.is_empty() {
        return Err("Empty image".to_string());
    }

    let dir = thumbs_dir(db_path);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = thumb_path(db_path, id);

    let decoded = image::ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;
    let orientation = image_dims::read_exif_orientation(&bytes);
    let oriented = apply_orientation(decoded, orientation);

    let (w, h) = (oriented.width(), oriented.height());
    if w == 0 || h == 0 {
        return Err("Oriented image missing dimensions".to_string());
    }
    // sharp .resize({ height: 320, withoutEnlargement: true }): only downscale,
    // width scales proportionally from the height.
    let resized = if h > THUMB_HEIGHT {
        let target_w = (((w as f64) * (THUMB_HEIGHT as f64) / (h as f64)).round() as u32).max(1);
        oriented.resize_exact(target_w, THUMB_HEIGHT, image::imageops::FilterType::Lanczos3)
    } else {
        oriented
    };

    let rgb = resized.to_rgb8();
    let (rw, rh) = (rgb.width(), rgb.height());

    // writeFileAtomically: encode into a temp sibling, then rename over the target.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = format!("{out}.{nanos:x}.part");
    {
        let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut enc =
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, THUMB_JPEG_QUALITY);
        if let Err(e) = enc.encode(rgb.as_raw(), rw, rh, image::ExtendedColorType::Rgb8) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.to_string());
        }
    }
    if let Err(e) = std::fs::rename(&tmp, &out) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(())
}

/// `generateImageThumb(db, dbPath, item, imageMedia, { force })` → `(status,
/// current)`. `current` is the `path` field of the internal result object (what
/// the yielded event's `current` carries): the RAW `item.path` for `missing`,
/// the RESOLVED path otherwise. Side effects: on a decodable source it upserts
/// `imageMetadata` (display dims + orientation), then writes the thumb.
fn generate_image_thumb(
    conn: &Connection,
    db_path: &str,
    item: &Value,
    force: bool,
) -> (GenStatus, Option<String>) {
    let id = item.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
    let raw_path = as_string_value(item.get("path")).unwrap_or_default();

    // imagePath = resolveExistingPath(String(item.path || ''))
    let resolved = match resolve_existing_path(&raw_path) {
        Some(p) => p,
        // missing → result.path = item.path (the raw value).
        None => return (GenStatus::Missing, as_string_value(item.get("path"))),
    };

    if !force && has_image_thumb(db_path, id) {
        return (GenStatus::Skipped, Some(resolved));
    }

    // try { metadata = getImageMetadata(imagePath); if (metadata) upsert(...);
    //       createImageThumb(imagePath, id, dbPath); created } catch { failed }
    if let Some(meta) = image_dims::get_image_metadata(&resolved) {
        let mut data = Map::new();
        data.insert("mediaId".to_string(), Value::from(id));
        data.insert("width".to_string(), Value::from(meta.width));
        data.insert("height".to_string(), Value::from(meta.height));
        data.insert("orientation".to_string(), Value::from(meta.orientation));
        let _ = image_metadata::upsert(conn, &data);
    }

    match create_image_thumb(&resolved, id, db_path) {
        Ok(()) => (GenStatus::Created, Some(resolved)),
        Err(_) => (GenStatus::Failed, Some(resolved)),
    }
}

// ---------------------------------------------------------------------------
// Status: getImageThumbsGenerationStatus
// ---------------------------------------------------------------------------

/// `collectJpgStemIds(readdir(thumbs))` + `parsePositiveStemIds(...)` → the
/// positive integer ids of `<n>.jpg` files directly under the thumbs dir. A
/// missing directory yields an empty list.
fn load_generated_thumb_ids(db_path: &str) -> Vec<i64> {
    let dir = thumbs_dir(db_path);
    let read = match std::fs::read_dir(&dir) {
        Ok(r) => r,
        Err(_) => return Vec::new(),
    };
    let mut seen = std::collections::HashSet::new();
    let mut stems: Vec<String> = Vec::new();
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".jpg") {
            let stem = name[..name.len() - 4].to_string();
            if seen.insert(stem.clone()) {
                stems.push(stem);
            }
        }
    }
    let mut ids = Vec::new();
    for stem in stems {
        if !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(n) = stem.parse::<i64>() {
                if n > 0 && n <= 9_007_199_254_740_991 {
                    ids.push(n);
                }
            }
        }
    }
    ids
}

fn build_status(total: i64, generated: i64) -> Value {
    let pending = (total - generated).max(0);
    let mut m = Map::new();
    m.insert("total".to_string(), Value::from(total));
    m.insert("generated".to_string(), Value::from(generated));
    m.insert("pending".to_string(), Value::from(pending));
    Value::Object(m)
}

/// `getImageThumbsGenerationStatus(db, dbPath)` → `{ total, generated, pending }`.
pub fn get_image_thumbs_generation_status(
    conn: &Connection,
    db_path: &str,
) -> rusqlite::Result<Value> {
    let image_type_id = get_image_media_type_id(conn)?;
    let thumb_ids = load_generated_thumb_ids(db_path);

    let image_total = match image_type_id {
        Some(tid) => media::count_by_media_type(conn, tid)?,
        None => 0,
    };
    let generated = match image_type_id {
        Some(tid) => media::count_by_ids_and_media_type(conn, tid, &thumb_ids)?,
        None => 0,
    };
    Ok(build_status(image_total, generated))
}

// ---------------------------------------------------------------------------
// Stream: iterateImageThumbsGeneration
// ---------------------------------------------------------------------------

/// Build a `progress` event in Node's exact key order. `current`/`lastStatus`
/// are omitted when `None`.
#[allow(clippy::too_many_arguments)]
fn progress_event(
    processed: i64,
    total: i64,
    remaining: i64,
    created: i64,
    skipped: i64,
    missing: i64,
    failed: i64,
    current: Option<&str>,
    last_status: Option<&str>,
) -> Value {
    let mut m = Map::new();
    m.insert("type".to_string(), Value::from("progress"));
    m.insert("processed".to_string(), Value::from(processed));
    m.insert("total".to_string(), Value::from(total));
    m.insert("remaining".to_string(), Value::from(remaining));
    m.insert("created".to_string(), Value::from(created));
    m.insert("skipped".to_string(), Value::from(skipped));
    m.insert("missing".to_string(), Value::from(missing));
    m.insert("failed".to_string(), Value::from(failed));
    if let Some(c) = current {
        m.insert("current".to_string(), Value::from(c));
    }
    if let Some(ls) = last_status {
        m.insert("lastStatus".to_string(), Value::from(ls));
    }
    Value::Object(m)
}

/// `iterateImageThumbsGeneration(db, dbPath, imageMedia, { force })` as the full
/// NDJSON event vector (no mid-stream abort; `stopped` is always `false`).
pub fn iterate_image_thumbs_generation(
    conn: &Connection,
    db_path: &str,
    force: bool,
) -> Vec<Value> {
    let mut events: Vec<Value> = Vec::new();

    let image_type_id = match get_image_media_type_id(conn).ok().flatten() {
        Some(tid) => tid,
        None => {
            // Early complete (NO `stopped` field).
            let mut m = Map::new();
            m.insert("type".to_string(), Value::from("complete"));
            m.insert("processed".to_string(), Value::from(0));
            m.insert("total".to_string(), Value::from(0));
            m.insert("created".to_string(), Value::from(0));
            m.insert("skipped".to_string(), Value::from(0));
            m.insert("missing".to_string(), Value::from(0));
            m.insert("failed".to_string(), Value::from(0));
            events.push(Value::Object(m));
            return events;
        }
    };

    let total = media::count_by_media_type(conn, image_type_id).unwrap_or(0);
    let mut processed: i64 = 0;
    let mut created: i64 = 0;
    let mut skipped: i64 = 0;
    let mut missing: i64 = 0;
    let mut failed: i64 = 0;
    let mut last_id: i64 = 0;

    // Initial progress (no current / lastStatus).
    events.push(progress_event(
        processed, total, total, created, skipped, missing, failed, None, None,
    ));

    loop {
        let item = match media::find_next_by_media_type_after_id(conn, image_type_id, last_id)
            .ok()
            .flatten()
        {
            Some(row) => row,
            None => break,
        };
        last_id = item.get("id").and_then(|v| v.as_i64()).unwrap_or(0);

        let (status, current) = generate_image_thumb(conn, db_path, &item, force);
        processed += 1;
        match status {
            GenStatus::Created => {
                created += 1;
                // upsertClipEmbeddingForMedia awaited-but-swallowed.
                if let Some(id) = item.get("id").and_then(Value::as_i64) {
                    let root = std::path::Path::new(db_path)
                        .parent()
                        .map(|p| p.to_path_buf())
                        .unwrap_or_default();
                    let _ = crate::services::clip_embeddings::upsert_clip_embedding_for_media(
                        conn, db_path, &root, id,
                    );
                }
            }
            GenStatus::Skipped => skipped += 1,
            GenStatus::Missing => missing += 1,
            GenStatus::Failed => failed += 1,
        }
        let remaining = (total - processed).max(0);
        events.push(progress_event(
            processed,
            total,
            remaining,
            created,
            skipped,
            missing,
            failed,
            current.as_deref(),
            Some(status.as_str()),
        ));
    }

    // Final complete (WITH `stopped`, always false for a non-aborted run).
    let mut m = Map::new();
    m.insert("type".to_string(), Value::from("complete"));
    m.insert("processed".to_string(), Value::from(processed));
    m.insert("total".to_string(), Value::from(total));
    m.insert("created".to_string(), Value::from(created));
    m.insert("skipped".to_string(), Value::from(skipped));
    m.insert("missing".to_string(), Value::from(missing));
    m.insert("failed".to_string(), Value::from(failed));
    m.insert("stopped".to_string(), Value::from(false));
    events.push(Value::Object(m));

    events
}
