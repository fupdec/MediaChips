//! Tag image slots (main image, avatar, header made from one of the tag's
//! photos): port of `shared/tagCover.ts`, `api/services/tagCovers.ts`,
//! `api/db/repositories/tagImageSlots.ts`, `cropAndSaveImage` and the per-tag
//! part of `api/services/tagSlotMigration.ts` (v3.2).
//!
//! Not ported: the one-time whole-library `runTagSlotMigration` at startup; the
//! per-tag migration runs when a tag's photos or slots are listed, as in Node.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::{json, Value};

use crate::repositories::tags;
use crate::services::image_dims::{metadata_from_bytes, read_exif_orientation};
use crate::services::image_thumbs_generation::apply_orientation;
use crate::services::tag_photos::{self as photos, PhotoError};
use crate::timestamps::now_iso;

pub const TAG_IMAGE_SLOTS: [&str; 3] = ["main", "avatar", "header"];
const TAG_HEADER_ASPECT: f64 = 2.3;
const TAG_CROP_MIN_SIDE: f64 = 0.05;
const TAG_CROP_DEFAULT_FOCUS_Y: f64 = 0.3;
const TAG_IMAGE_SAVE_WIDTH: f64 = 600.0;
const TAG_AVATAR_SAVE_WIDTH: f64 = 320.0;
const TAG_HEADER_SAVE_WIDTH: f64 = 1400.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crop {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

pub fn is_tag_image_slot(value: &str) -> bool {
    TAG_IMAGE_SLOTS.contains(&value)
}

/// `normalizeTagCrop(value)`: shares of the photo, clamped; `None` = automatic.
pub fn normalize_tag_crop(value: Option<&Value>) -> Option<Crop> {
    let obj = value?.as_object()?;
    let num = |k: &str| obj.get(k).and_then(|v| if v.is_number() { v.as_f64() } else { None }).filter(|n| n.is_finite());
    let (cx, cy, cw, ch) = (num("x")?, num("y")?, num("w")?, num("h")?);
    crop_from_numbers(cx, cy, cw, ch)
}

fn crop_from_numbers(cx: f64, cy: f64, cw: f64, ch: f64) -> Option<Crop> {
    if !(cx.is_finite() && cy.is_finite() && cw.is_finite() && ch.is_finite()) {
        return None;
    }
    if cw < TAG_CROP_MIN_SIDE || ch < TAG_CROP_MIN_SIDE {
        return None;
    }
    let left = cx.max(0.0).min(1.0 - TAG_CROP_MIN_SIDE);
    let top = cy.max(0.0).min(1.0 - TAG_CROP_MIN_SIDE);
    Some(Crop { x: left, y: top, w: cw.min(1.0 - left), h: ch.min(1.0 - top) })
}

/// `slotAspectRatio(slot, cardAspectRatio)`.
pub fn slot_aspect_ratio(slot: &str, card_ratio: Option<f64>) -> f64 {
    match slot {
        "avatar" => 1.0,
        "header" => TAG_HEADER_ASPECT,
        _ => card_ratio.filter(|r| *r > 0.0 && r.is_finite()).unwrap_or(1.0),
    }
}

/// `slotOutputSize(slot, aspectRatio)`.
pub fn slot_output_size(slot: &str, ratio: f64) -> (u32, u32) {
    let width = match slot {
        "avatar" => TAG_AVATAR_SAVE_WIDTH,
        "header" => TAG_HEADER_SAVE_WIDTH,
        _ => TAG_IMAGE_SAVE_WIDTH,
    };
    (width as u32, js_round(width / ratio).max(1.0) as u32)
}

fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// `resolveCropRect(photoWidth, photoHeight, aspectRatio, crop)` -> (x, y, w, h).
pub fn resolve_crop_rect(photo_w: f64, photo_h: f64, aspect: f64, crop: Option<&Crop>) -> (i64, i64, i64, i64) {
    let width = photo_w.floor().max(1.0);
    let height = photo_h.floor().max(1.0);
    let ratio = if aspect > 0.0 && aspect.is_finite() { aspect } else { 1.0 };
    let (bx, by, bw, bh) = match crop {
        Some(c) => (c.x * width, c.y * height, c.w * width, c.h * height),
        None => (0.0, 0.0, width, height),
    };
    let (mut w, mut h) = (bw, bh);
    if w / h > ratio {
        w = h * ratio;
    } else {
        h = w / ratio;
    }
    let x = if crop.is_some() { bx + bw / 2.0 - w / 2.0 } else { bx + (bw - w) / 2.0 };
    let y = if crop.is_some() { by + (bh - h) / 2.0 } else { by + (bh - h) * TAG_CROP_DEFAULT_FOCUS_Y };
    let x = x.floor().max(0.0).min(width - 1.0);
    let y = y.floor().max(0.0).min(height - 1.0);
    let w = w.floor().min(width - x).max(1.0);
    let h = h.floor().min(height - y).max(1.0);
    (x as i64, y as i64, w as i64, h as i64)
}

/// `tagImageSlotFilePath(dbPath, metaId, tagId, slot)`.
pub fn slot_file_path(db_path: &str, meta_id: i64, tag_id: i64, slot: &str) -> PathBuf {
    Path::new(db_path).join("meta").join(meta_id.to_string()).join(format!("{tag_id}_{slot}.jpg"))
}

// ---------------------------------------------------------------- repository

pub struct SlotInfo {
    pub slot: String,
    pub photo_id: Option<i64>,
    pub crop: Option<Crop>,
    pub updated_at: String,
}

impl SlotInfo {
    pub fn to_json(&self) -> Value {
        json!({
            "slot": self.slot,
            "photoId": self.photo_id,
            "crop": self.crop.map(|c| json!({ "x": c.x, "y": c.y, "w": c.w, "h": c.h })),
            "updatedAt": self.updated_at,
        })
    }
}

/// `toTagImageSlotInfo(row)`.
fn slot_row(row: &Row) -> rusqlite::Result<SlotInfo> {
    let c: [Option<f64>; 4] = [row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?];
    let crop = match c {
        [Some(x), Some(y), Some(w), Some(h)] => crop_from_numbers(x, y, w, h),
        _ => None,
    };
    Ok(SlotInfo { slot: row.get(0)?, photo_id: row.get(1)?, crop, updated_at: row.get(6)? })
}

const SLOT_COLS: &str = "slot, photoId, cropX, cropY, cropW, cropH, updatedAt";

pub fn list_slots(conn: &Connection, tag_id: i64) -> rusqlite::Result<Vec<SlotInfo>> {
    let mut stmt = conn.prepare(&format!("SELECT {SLOT_COLS} FROM tagImageSlots WHERE tagId = ?1"))?;
    let rows = stmt.query_map([tag_id], slot_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn find_slot(conn: &Connection, tag_id: i64, slot: &str) -> rusqlite::Result<Option<SlotInfo>> {
    conn.query_row(
        &format!("SELECT {SLOT_COLS} FROM tagImageSlots WHERE tagId = ?1 AND slot = ?2"),
        params![tag_id, slot],
        slot_row,
    )
    .optional()
}

pub fn upsert_slot(conn: &Connection, tag_id: i64, slot: &str, photo_id: Option<i64>, crop: Option<&Crop>) -> rusqlite::Result<SlotInfo> {
    let now = now_iso(conn)?;
    conn.execute(
        "INSERT INTO tagImageSlots (tagId, slot, photoId, cropX, cropY, cropW, cropH, updatedAt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT (tagId, slot) DO UPDATE SET photoId = excluded.photoId, cropX = excluded.cropX,
           cropY = excluded.cropY, cropW = excluded.cropW, cropH = excluded.cropH, updatedAt = excluded.updatedAt",
        params![tag_id, slot, photo_id, crop.map(|c| c.x), crop.map(|c| c.y), crop.map(|c| c.w), crop.map(|c| c.h), now],
    )?;
    Ok(find_slot(conn, tag_id, slot)?.unwrap_or(SlotInfo { slot: slot.into(), photo_id, crop: crop.copied(), updated_at: now }))
}

// ------------------------------------------------------------------- service

/// `readTagLayout(db, tagId)` -> (metaId, cardAspectRatio).
fn read_tag_layout(conn: &Connection, tag_id: i64) -> Result<(i64, Option<f64>), PhotoError> {
    let Some(tag) = tags::find_by_id(conn, tag_id)? else {
        return Err(PhotoError::new("Tag not found.", 404));
    };
    let meta_id = match &tag["metaId"] {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => crate::validation::js_string_to_number(s).unwrap_or(f64::NAN),
        _ => f64::NAN,
    };
    if !(meta_id.is_finite() && meta_id.fract() == 0.0 && meta_id > 0.0) {
        return Err(PhotoError::new("The tag has no category.", 400));
    }
    let meta_id = meta_id as i64;
    let ratio: Option<f64> = conn
        .query_row("SELECT imageAspectRatio FROM meta WHERE id = ?1", [meta_id], |r| r.get(0))
        .optional()?
        .flatten();
    Ok((meta_id, ratio))
}

/// `cropAndSaveImage({buffer, outputPath, rect, size})`: auto-orient, cut the
/// rectangle, shrink (never enlarge) to `size`, JPEG q85, atomic write.
pub fn crop_and_save(buffer: &[u8], out: &Path, rect: (i64, i64, i64, i64), size: (u32, u32)) -> Result<(), String> {
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let decoded = image::ImageReader::new(Cursor::new(buffer))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;
    let img = apply_orientation(decoded, read_exif_orientation(buffer));
    let (iw, ih) = (img.width() as i64, img.height() as i64);
    let x = rect.0.clamp(0, (iw - 1).max(0));
    let y = rect.1.clamp(0, (ih - 1).max(0));
    let w = rect.2.max(1).min(iw - x).max(1);
    let h = rect.3.max(1).min(ih - y).max(1);
    let mut img = img.crop_imm(x as u32, y as u32, w as u32, h as u32);
    if (size.0 as i64) < w || (size.1 as i64) < h {
        img = img.resize_exact(size.0, size.1, image::imageops::FilterType::Lanczos3);
    }
    let rgb = img.to_rgb8();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = PathBuf::from(format!("{}.{nanos:x}.part", out.display()));
    {
        let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 85);
        if let Err(e) = enc.encode(rgb.as_raw(), rgb.width(), rgb.height(), image::ExtendedColorType::Rgb8) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.to_string());
        }
    }
    std::fs::rename(&tmp, out).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

/// `renderSlot(db, tagId, slot, photo, crop)`.
fn render_slot(conn: &Connection, db_path: &str, tag_id: i64, slot: &str, photo: &Value, crop: Option<&Crop>) -> Result<(), PhotoError> {
    if db_path.is_empty() {
        return Err(PhotoError::new("Library path is not available.", 500));
    }
    let (meta_id, card_ratio) = read_tag_layout(conn, tag_id)?;
    let source = photos::tag_photo_file_path(db_path, photo["id"].as_i64().unwrap_or(0));
    let Ok(buffer) = std::fs::read(&source) else {
        return Err(PhotoError::new("The photo file is missing.", 404));
    };
    let ratio = slot_aspect_ratio(slot, card_ratio);
    let rect = resolve_crop_rect(
        photo["width"].as_f64().unwrap_or(0.0),
        photo["height"].as_f64().unwrap_or(0.0),
        ratio,
        crop,
    );
    crop_and_save(&buffer, &slot_file_path(db_path, meta_id, tag_id, slot), rect, slot_output_size(slot, ratio))
        .map_err(|e| PhotoError::new(e, 500))
}

/// `setTagImageFromPhoto(db, tagId, slot, photoId, crop)` -> slot info.
pub fn set_from_photo(conn: &Connection, db_path: &str, tag_id: i64, slot: &str, photo_id: i64, crop: Option<&Crop>) -> Result<Value, PhotoError> {
    let Some(photo) = photos::find_by_id(conn, tag_id, photo_id)? else {
        return Err(PhotoError::new("Photo not found.", 404));
    };
    render_slot(conn, db_path, tag_id, slot, &photo, crop)?;
    Ok(upsert_slot(conn, tag_id, slot, Some(photo_id), crop)?.to_json())
}

/// `clearTagImageSlot(db, tagId, slot)`: the photo it came from stays.
pub fn clear_slot(conn: &Connection, db_path: &str, tag_id: i64, slot: &str) -> Result<(), PhotoError> {
    let (meta_id, _) = read_tag_layout(conn, tag_id)?;
    conn.execute("DELETE FROM tagImageSlots WHERE tagId = ?1 AND slot = ?2", params![tag_id, slot])?;
    if !db_path.is_empty() {
        photos::unlink_quietly(&slot_file_path(db_path, meta_id, tag_id, slot));
    }
    Ok(())
}

/// `rerenderCategorySlots(db, metaId)`: main images made from a photo are cut
/// again for the category's new card shape. Returns how many were rendered.
pub fn rerender_category_slots(conn: &Connection, db_path: &str, meta_id: i64) -> usize {
    let rows: Vec<(i64, String)> = conn
        .prepare(
            "SELECT s.tagId AS tagId, s.slot AS slot FROM tagImageSlots s
             JOIN tags t ON t.id = s.tagId
             WHERE t.metaId = ?1 AND s.photoId IS NOT NULL",
        )
        .and_then(|mut stmt| stmt.query_map([meta_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
        .unwrap_or_default();
    let mut done = 0;
    for (tag_id, slot) in rows {
        if slot != "main" {
            continue;
        }
        let Ok(Some(info)) = find_slot(conn, tag_id, &slot) else { continue };
        let Some(photo) = info.photo_id.and_then(|id| photos::find_by_id(conn, tag_id, id).ok().flatten()) else {
            continue;
        };
        if render_slot(conn, db_path, tag_id, &slot, &photo, info.crop.as_ref()).is_ok() {
            done += 1;
        }
    }
    done
}

// ------------------------------------------------------- legacy slot migration

const LEGACY_SLOTS: [&str; 4] = ["main", "alt", "custom1", "custom2"];
const MIGRATED_LEGACY_DIR: &str = ".migrated";

fn photo_file_is_usable(db_path: &str, photo_id: i64) -> bool {
    std::fs::metadata(photos::tag_photo_file_path(db_path, photo_id)).is_ok_and(|m| m.len() > 0)
}

fn copy_durably(from: &Path, to: &Path, expected: u64) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(from, to)?;
    let file = std::fs::File::open(to)?;
    file.sync_all()?;
    if file.metadata()?.len() != expected {
        return Err(std::io::Error::other("copy is incomplete"));
    }
    Ok(())
}

fn set_legacy_file_aside(file: &Path) -> std::io::Result<()> {
    let dir = file.parent().unwrap_or(Path::new("")).join(MIGRATED_LEGACY_DIR);
    std::fs::create_dir_all(&dir)?;
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut target = dir.join(&name);
    if target.exists() {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        target = dir.join(format!("{ms}-{name}"));
    }
    std::fs::rename(file, target)
}

fn migrate_one(conn: &Connection, db_path: &str, tag_id: i64, slot: &str, file: &Path, matched: &mut i64, imported: &mut i64, removed: &mut i64) -> Result<i64, String> {
    let buffer = std::fs::read(file).map_err(|e| e.to_string())?;
    let hash = photos::hash_quietly(file);
    let found = match &hash {
        Some(h) => photos::find_duplicate_photo(conn, db_path, tag_id, 0, h).map_err(|e| e.to_string())?,
        None => None,
    };
    let photo_id = match found.filter(|id| photo_file_is_usable(db_path, *id)) {
        Some(id) => {
            *matched += 1;
            id
        }
        None => {
            let (width, height) = metadata_from_bytes(&buffer)
                .map(|m| photos::fit_tag_photo_size(m.width as f64, m.height as f64))
                .unwrap_or((0, 0));
            if width == 0 || height == 0 {
                return Err("unreadable image".into());
            }
            let row = photos::insert(
                conn,
                &photos::Insert {
                    tag_id,
                    source: "import",
                    width,
                    height,
                    favorite: false,
                    caption: Value::Null,
                    year: Value::Null,
                    source_media_id: None,
                    attribution: None,
                },
            )
            .map_err(|e| e.to_string())?;
            let id = row["id"].as_i64().unwrap_or(0);
            if let Err(e) = copy_durably(file, &photos::tag_photo_file_path(db_path, id), buffer.len() as u64) {
                let _ = photos::delete_row(conn, tag_id, id);
                return Err(e.to_string());
            }
            if let Some(h) = &hash {
                photos::set_phash(conn, id, h).map_err(|e| e.to_string())?;
            }
            *imported += 1;
            id
        }
    };
    if slot == "main" {
        upsert_slot(conn, tag_id, "main", Some(photo_id), None).map_err(|e| e.to_string())?;
    } else {
        set_legacy_file_aside(file).map_err(|e| e.to_string())?;
        *removed += 1;
    }
    Ok(photo_id)
}

/// `migrateTagSlotsToPhotos(db, tagId)`: the tag's old image files (main, alt,
/// custom1, custom2) become photos; the main one is linked as the main slot,
/// the others are moved aside to `meta/<metaId>/.migrated/`.
pub fn migrate_tag_slots_to_photos(conn: &Connection, db_path: &str, tag_id: i64) -> Value {
    let (mut tags_n, mut imported, mut matched, mut removed, mut failed) = (0i64, 0i64, 0i64, 0i64, 0i64);
    let meta_id: Option<i64> = if db_path.is_empty() {
        None
    } else {
        conn.query_row("SELECT metaId FROM tags WHERE metaId IS NOT NULL AND id = ?1", [tag_id], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    };
    if let Some(meta_id) = meta_id {
        let meta_dir = Path::new(db_path).join("meta").join(meta_id.to_string());
        let pending: Vec<(&str, PathBuf)> = LEGACY_SLOTS
            .iter()
            .map(|slot| (*slot, meta_dir.join(format!("{tag_id}_{slot}.jpg"))))
            .filter(|(slot, file)| {
                file.exists() && (*slot != "main" || !matches!(find_slot(conn, tag_id, "main"), Ok(Some(_))))
            })
            .collect();
        if !pending.is_empty() {
            tags_n += 1;
            let mut migrated: Vec<i64> = Vec::new();
            for (slot, file) in &pending {
                match migrate_one(conn, db_path, tag_id, slot, file, &mut matched, &mut imported, &mut removed) {
                    Ok(id) => {
                        if !migrated.contains(&id) {
                            migrated.push(id);
                        }
                    }
                    Err(_) => failed += 1,
                }
            }
            if !migrated.is_empty() {
                let _ = photos::reorder(conn, tag_id, &migrated);
            }
        }
    }
    json!({ "tags": tags_n, "imported": imported, "matched": matched, "removed": removed, "failed": failed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_math_matches_node() {
        assert_eq!(normalize_tag_crop(Some(&json!({"x": -1, "y": 0.99, "w": 2, "h": 0.5}))), Some(Crop { x: 0.0, y: 0.95, w: 1.0, h: 0.050000000000000044 }));
        assert_eq!(normalize_tag_crop(Some(&json!({"x": 0, "y": 0, "w": 0.01, "h": 1}))), None);
        assert_eq!(normalize_tag_crop(Some(&json!({"x": "0", "y": 0, "w": 1, "h": 1}))), None);
        assert_eq!(slot_output_size("main", 2.0 / 3.0), (600, 900));
        assert_eq!(slot_output_size("header", TAG_HEADER_ASPECT), (1400, 609));
        // Automatic: full width, 30% focus from the top.
        assert_eq!(resolve_crop_rect(1000.0, 1000.0, 2.0, None), (0, 150, 1000, 500));
        let c = Crop { x: 0.5, y: 0.0, w: 0.5, h: 1.0 };
        assert_eq!(resolve_crop_rect(1000.0, 1000.0, 1.0, Some(&c)), (500, 250, 500, 500));
    }
}
