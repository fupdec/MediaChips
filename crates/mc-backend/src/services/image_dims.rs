//! Image-dimension probing — the functional stand-in for the Node
//! `imageMedia.getImageMetadata` path (`api/services/imageMedia.ts` +
//! `api/services/imageGeometry.ts`).
//!
//! Node reads stored pixel dimensions with `sharp` and the EXIF `Orientation`
//! tag with `exifr`, then swaps width/height for orientations 5–8
//! (`getDisplayDimensions`). Here the pure-Rust `image` crate reads the stored
//! dimensions header-only (it ignores EXIF orientation, exactly like sharp's
//! `meta.width`/`meta.height`), and `kamadak-exif` reads the `Orientation` tag,
//! defaulting to 1. Virtual-zip entries are decoded from the entry buffer, like
//! the Node `readZipEntryBuffer` branch.
//!
//! Formats the `image` crate cannot decode (HEIC/AVIF) yield `None` — Node's
//! bundled `libheif`/`sips` fallback has no pure-Rust equivalent, an accepted
//! functional divergence for the metadata-backfill endpoints.

use std::io::Cursor;

use crate::services::zip_gallery;

/// Stored-then-display image dimensions plus the resolved EXIF orientation.
pub struct ImageDims {
    pub width: i64,
    pub height: i64,
    pub orientation: i64,
}

/// `getImageMetadata(pathToFile)`: `None` on any failure (missing/empty file,
/// unreadable archive entry, undecodable image, or non-positive dimensions).
pub fn get_image_metadata(path: &str) -> Option<ImageDims> {
    if zip_gallery::is_virtual_zip_path(path) {
        let entry = zip_gallery::read_zip_entry_buffer(path)?;
        return metadata_from_bytes(&entry.buffer);
    }

    // `assertNonEmptyImageSource`: a missing or 0-byte file produces no metadata.
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    metadata_from_bytes(&bytes)
}

/// `getImageMetadataFromBuffer(buffer)` — decode the header for dimensions and
/// read the EXIF orientation, then apply `getDisplayDimensions`.
pub(crate) fn metadata_from_bytes(bytes: &[u8]) -> Option<ImageDims> {
    if bytes.is_empty() {
        return None;
    }

    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let (w, h) = reader.into_dimensions().ok()?;
    let width = w as i64;
    let height = h as i64;
    if width <= 0 || height <= 0 {
        return None;
    }

    let orientation = read_exif_orientation(bytes);
    // `getDisplayDimensions`: orientations 5–8 rotate 90°, so swap w/h.
    let (dw, dh) = if matches!(orientation, 5 | 6 | 7 | 8) {
        (height, width)
    } else {
        (width, height)
    };

    Some(ImageDims {
        width: dw,
        height: dh,
        orientation,
    })
}

/// `exifr.orientation(...)`: accept an integer in `[1, 8]`, else fall back to 1.
pub(crate) fn read_exif_orientation(bytes: &[u8]) -> i64 {
    let reader = exif::Reader::new();
    let mut cursor = Cursor::new(bytes);
    if let Ok(ex) = reader.read_from_container(&mut cursor) {
        if let Some(field) = ex.get_field(exif::Tag::Orientation, exif::In::PRIMARY) {
            if let Some(v) = field.value.get_uint(0) {
                if (1..=8).contains(&v) {
                    return v as i64;
                }
            }
        }
    }
    1
}
