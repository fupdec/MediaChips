//! `faceCropStore.ts` `ensureFaceCropsForMedia`: rebuild review crop JPEGs from
//! stored boxes + timestamps (ffmpeg frame at 1280 wide → padded square crop).
//! JPEG bytes differ from sharp/mozjpeg (crate `image`): structural parity only.

use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde_json::Value;

use crate::repositories::{faces, media};
use crate::validation::js_to_number;

pub const FACE_CROPS_RELATIVE_ROOT: &str = "media/videos/faces";
pub const FACE_CROP_FRAME_WIDTH: u32 = 1280;
pub(crate) const CROP_PADDING: f64 = 0.2;

/// `resolveAbsoluteCropPath(dbPath, cropPath)`.
pub fn resolve_stored_crop_path(db_path: &str, crop_path: Option<&str>) -> Option<PathBuf> {
    let crop = crop_path.filter(|c| !c.is_empty())?;
    let p = Path::new(crop);
    if p.is_absolute() {
        return if p.exists() { Some(p.to_path_buf()) } else { None };
    }
    let abs = Path::new(db_path).join(crop);
    if abs.exists() {
        Some(abs)
    } else {
        None
    }
}

pub(crate) fn cleanup_dir(dir: &Path) {
    if !dir.exists() {
        return;
    }
    for attempt in 0..5u64 {
        if std::fs::remove_dir_all(dir).is_ok() || !dir.exists() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(40 * (attempt + 1)));
    }
}

/// `purgeOtherMediaFaceCrops(db, keepMediaId)`.
pub fn purge_other_media_face_crops(conn: &Connection, db_path: &str, keep_media_id: i64) -> Result<(), String> {
    let root = Path::new(db_path).join(FACE_CROPS_RELATIVE_ROOT.replace('/', std::path::MAIN_SEPARATOR_STR));
    if root.exists() {
        if let Ok(entries) = std::fs::read_dir(&root) {
            let keep = keep_media_id.to_string();
            for entry in entries.flatten() {
                if entry.file_name().to_string_lossy() == keep {
                    continue;
                }
                let p = entry.path();
                if p.is_dir() {
                    cleanup_dir(&p);
                } else {
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
    }
    faces::clear_crop_paths_except_media_id(conn, keep_media_id).map_err(|e| e.to_string())?;
    Ok(())
}

pub struct CropRect {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

/// `computePaddedSquareCropRect(box, w, h, padding)`.
pub fn compute_padded_square_crop_rect(
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    image_width: f64,
    image_height: f64,
    padding: f64,
) -> CropRect {
    let pad_x = w * padding;
    let pad_y = h * padding;
    let mut left = x - pad_x;
    let mut top = y - pad_y;
    let mut right = x + w + pad_x;
    let mut bottom = y + h + pad_y;
    let side = (right - left).max(bottom - top);
    let cx = (left + right) / 2.0;
    let cy = (top + bottom) / 2.0;
    left = cx - side / 2.0;
    top = cy - side / 2.0;
    right = cx + side / 2.0;
    bottom = cy + side / 2.0;
    if left < 0.0 {
        right -= left;
        left = 0.0;
    }
    if top < 0.0 {
        bottom -= top;
        top = 0.0;
    }
    if right > image_width {
        left -= right - image_width;
        right = image_width;
    }
    if bottom > image_height {
        top -= bottom - image_height;
        bottom = image_height;
    }
    let left = left.floor().max(0.0);
    let top = top.floor().max(0.0);
    let right = right.ceil().min(image_width);
    let bottom = bottom.ceil().min(image_height);
    CropRect {
        left: left as u32,
        top: top as u32,
        width: (right - left).max(1.0) as u32,
        height: (bottom - top).max(1.0) as u32,
    }
}

pub(crate) fn write_crop_jpeg(img: &image::RgbaImage, rect: &CropRect, out: &Path) -> Result<(), String> {
    let (iw, ih) = img.dimensions();
    if rect.left >= iw || rect.top >= ih || rect.left + rect.width > iw || rect.top + rect.height > ih {
        return Err("extract_area: bad extract area".into());
    }
    let sub = image::imageops::crop_imm(img, rect.left, rect.top, rect.width, rect.height).to_image();
    let rgb = image::DynamicImage::ImageRgba8(sub).to_rgb8();
    let tmp = out.with_extension("jpg.tmp");
    {
        let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 90);
        if let Err(e) = enc.encode(rgb.as_raw(), rect.width, rect.height, image::ExtendedColorType::Rgb8) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.to_string());
        }
    }
    std::fs::rename(&tmp, out).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

fn num0(v: Option<&Value>) -> f64 {
    let n = js_to_number(v.unwrap_or(&Value::Null));
    if n.is_nan() {
        0.0
    } else {
        n
    }
}

fn make_temp_dir() -> Result<PathBuf, String> {
    make_temp_dir_with_prefix("mediachips-face-crops-")
}

pub(crate) fn make_temp_dir_with_prefix(prefix: &str) -> Result<PathBuf, String> {
    let base = std::env::temp_dir();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    for i in 0..100u32 {
        let dir = base.join(format!("{prefix}{:x}{}", nanos, i));
        if std::fs::create_dir(&dir).is_ok() {
            return Ok(dir);
        }
    }
    Err("mkdtemp failed".into())
}

/// `ensureFaceCropsForMedia(db, mediaId)` → number of crops written.
pub fn ensure_face_crops_for_media(conn: &Connection, db_path: &str, media_id: i64) -> Result<i64, String> {
    if db_path.is_empty() || media_id <= 0 {
        return Ok(0);
    }
    let rows = faces::find_by_media_id(conn, media_id).map_err(|e| e.to_string())?;
    if rows.is_empty() {
        return Ok(0);
    }
    let missing: Vec<&Value> = rows
        .iter()
        .filter(|f| resolve_stored_crop_path(db_path, f.get("cropPath").and_then(|v| v.as_str())).is_none())
        .collect();
    if missing.is_empty() {
        return Ok(0);
    }
    purge_other_media_face_crops(conn, db_path, media_id)?;

    let Some(media_row) = media::find_by_id(conn, media_id).map_err(|e| e.to_string())? else { return Ok(0) };
    let media_path = match media_row.get("path") {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        _ => return Ok(0),
    };
    let resolved = crate::services::oshash_backfill::resolve_existing_path(&media_path).unwrap_or(media_path);
    if resolved.is_empty() || !Path::new(&resolved).exists() {
        return Ok(0);
    }

    let faces_dir = Path::new(db_path).join(FACE_CROPS_RELATIVE_ROOT.replace('/', std::path::MAIN_SEPARATOR_STR)).join(media_id.to_string());
    std::fs::create_dir_all(&faces_dir).map_err(|e| e.to_string())?;

    // groupItemsByKey(missing, face.timestamp || '00:00:00'), insertion order.
    let mut groups: Vec<(String, Vec<&Value>)> = Vec::new();
    for face in missing {
        let ts = match face.get("timestamp") {
            Some(Value::String(s)) if !s.is_empty() => s.clone(),
            _ => "00:00:00".to_string(),
        };
        match groups.iter_mut().find(|(k, _)| *k == ts) {
            Some((_, list)) => list.push(face),
            None => groups.push((ts, vec![face])),
        }
    }

    let tmp_dir = make_temp_dir()?;
    let mut created = 0i64;
    let vf = format!("scale={FACE_CROP_FRAME_WIDTH}:-1");
    for (index, (ts, faces_at_ts)) in groups.iter().enumerate() {
        let frame_path = tmp_dir.join(format!("frame_{index}.jpg"));
        let frame_str = frame_path.to_string_lossy().to_string();
        if crate::services::ffmpeg::extract_video_frame(&resolved, &frame_str, Some(ts), Some(&vf), None).is_err() {
            continue;
        }
        let Ok(img) = image::open(&frame_path) else { continue };
        let img = img.to_rgba8();
        let (iw, ih) = img.dimensions();
        for face in faces_at_ts {
            let id = num0(face.get("id")) as i64;
            let filename = format!("face_{:0>3}.jpg", id);
            let absolute = faces_dir.join(&filename);
            let rect = compute_padded_square_crop_rect(
                num0(face.get("x")),
                num0(face.get("y")),
                num0(face.get("width")),
                num0(face.get("height")),
                iw as f64,
                ih as f64,
                CROP_PADDING,
            );
            if write_crop_jpeg(&img, &rect, &absolute).is_err() {
                continue;
            }
            // path.join on win32 → backslashes.
            let relative = format!(
                "{}{sep}{media_id}{sep}{filename}",
                FACE_CROPS_RELATIVE_ROOT.replace('/', std::path::MAIN_SEPARATOR_STR),
                sep = std::path::MAIN_SEPARATOR
            );
            if faces::update_crop_path(conn, id, Some(&relative)).is_ok() {
                created += 1;
            }
        }
    }
    cleanup_dir(&tmp_dir);
    Ok(created)
}
