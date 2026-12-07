//! Port of `api/services/folderThumb.ts` — reuse a folder sidecar cover
//! (`folder.jpg` / `cover.jpg` / `poster.jpg` …, Kodi/Jellyfin/Explorer style)
//! as a media thumbnail when one sits next to the file. Used by
//! `mediaPostProcess.processVideoMedia`/`processAudioMedia` before falling back
//! to an ffmpeg-extracted thumbnail.

use std::io::Cursor;
use std::path::Path;

use crate::paths::win32_dirname;
use crate::services::image_dims::read_exif_orientation;

/// VIDEO_THUMB_HEIGHT (shared/videoPreview) and the folder-thumb JPEG quality.
const FOLDER_THUMB_HEIGHT: u32 = 320;
const FOLDER_THUMB_JPEG_QUALITY: u8 = 85;

/// `FOLDER_THUMB_CANDIDATES` in order. Windows' filesystem is case-insensitive
/// so the `Folder.*` duplicates are redundant here, but the order is preserved
/// to match Node's first-match semantics.
const FOLDER_THUMB_CANDIDATES: [&str; 12] = [
    "folder.jpg",
    "folder.jpeg",
    "folder.png",
    "Folder.jpg",
    "Folder.jpeg",
    "Folder.png",
    "cover.jpg",
    "cover.jpeg",
    "cover.png",
    "poster.jpg",
    "poster.jpeg",
    "poster.png",
];

/// `findFolderThumbPath(mediaFilePath)`: the absolute path of the first existing
/// sidecar cover next to the media file, or `None`.
pub fn find_folder_thumb_path(media_file_path: &str) -> Option<String> {
    let dir = win32_dirname(media_file_path);
    if dir.is_empty() || dir == "." || dir == "\\" || dir == "/" {
        return None;
    }
    for name in FOLDER_THUMB_CANDIDATES {
        let candidate = if dir.ends_with('\\') || dir.ends_with('/') {
            format!("{dir}{name}")
        } else {
            format!("{dir}\\{name}")
        };
        match std::fs::metadata(&candidate) {
            Ok(meta) if meta.is_file() => return Some(candidate),
            _ => {}
        }
    }
    None
}

/// Apply the standard EXIF orientation transform (what `sharp.rotate()` bakes in).
fn apply_orientation(img: image::DynamicImage, orientation: i64) -> image::DynamicImage {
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

/// `writeFolderThumbTo(sourceImagePath, outputPath)`: decode the cover,
/// `rotate()` (auto-orient), `resize({height:320, withoutEnlargement:true})`,
/// encode JPEG q85, write atomically. Returns `true` on success, `false` on any
/// failure (matching Node's caught-and-logged `return false`).
pub fn write_folder_thumb_to(source_image_path: &str, output_path: &str) -> bool {
    match write_folder_thumb_inner(source_image_path, output_path) {
        Ok(()) => true,
        Err(_) => false,
    }
}

fn write_folder_thumb_inner(source_image_path: &str, output_path: &str) -> Result<(), String> {
    let bytes = std::fs::read(source_image_path).map_err(|e| e.to_string())?;
    if bytes.is_empty() {
        return Err("Empty folder cover".to_string());
    }

    if let Some(parent) = Path::new(output_path).parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let decoded = image::ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;
    let orientation = read_exif_orientation(&bytes);
    let oriented = apply_orientation(decoded, orientation);

    let (w, h) = (oriented.width(), oriented.height());
    if w == 0 || h == 0 {
        return Err("Oriented cover missing dimensions".to_string());
    }
    let resized = if h > FOLDER_THUMB_HEIGHT {
        let target_w =
            (((w as f64) * (FOLDER_THUMB_HEIGHT as f64) / (h as f64)).round() as u32).max(1);
        oriented.resize_exact(
            target_w,
            FOLDER_THUMB_HEIGHT,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        oriented
    };

    let rgb = resized.to_rgb8();
    let (rw, rh) = (rgb.width(), rgb.height());

    // writeFileAtomically: encode into a temp sibling, then rename over target.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = format!("{output_path}.{nanos:x}.part");
    {
        let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut enc =
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, FOLDER_THUMB_JPEG_QUALITY);
        if let Err(e) = enc.encode(rgb.as_raw(), rw, rh, image::ExtendedColorType::Rgb8) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.to_string());
        }
    }
    if let Err(e) = std::fs::rename(&tmp, output_path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(())
}
