//! Port of the hard-delete asset cleanup in `api/services/localAssetCleanup.ts`
//! used by `Media.deleteOne` (permanent branch) and `LibraryReset`
//! (`resetMedia` / `resetTags` permanent branches).
//!
//! Ported: the media-delete family (`deleteMediaGeneratedAssets` and the per-type
//! helpers it dispatches to) and the tag-image cleanup
//! (`deleteTagGeneratedAssets`), plus `moveTagAssetsBetweenCategories` from
//! `api/services/tagMoveToCategory.ts`. `unlinkResolvedPath` is not re-implemented here:
//! callers reuse the existing `check_files_exist::unlink_resolved_path`.
//!
//! These removals are best-effort and never alter the HTTP response of their
//! callers; they are ported for on-disk parity with Node.

use std::collections::HashSet;
use std::path::Path;

use rusqlite::Connection;

use crate::repositories::{faces, marks};

/// `TIMELINE_PARTS` — the ten timeline-strip percentages Node generates per
/// video, each a `<mediaId>_<part>.jpg` under `media/videos/timelines`.
const TIMELINE_PARTS: [i64; 10] = [5, 15, 25, 35, 45, 55, 65, 75, 85, 95];

/// `TAG_IMAGE_SUFFIXES` — the canonical tag-image slots Node generates per tag,
/// each a `meta/<metaId>/<tagId>_<suffix>.jpg`.
const TAG_IMAGE_SUFFIXES: [&str; 6] = ["main", "avatar", "alt", "header", "custom1", "custom2"];

/// `getMediaDeleteAssetFolder(mediaType)` (`api/utils/mediaType.ts`): the on-disk
/// asset folder for a media type key, trimmed + lowercased. `None` for anything
/// that has no managed generated assets.
fn media_delete_asset_folder(media_type: &str) -> Option<&'static str> {
    match media_type.trim().to_lowercase().as_str() {
        "video" => Some("videos"),
        "image" => Some("images"),
        "audio" => Some("audios"),
        "text" => Some("texts"),
        _ => None,
    }
}

/// `unlinkIfExists(filePath)`: remove the file if it is present (best-effort).
/// Returns `true` when a file was unlinked, `false` when it was absent — matching
/// the Node helper, whose return value `deleteTagGeneratedAssets` relies on.
fn unlink_if_exists(path: &Path) -> bool {
    if path.exists() {
        let _ = std::fs::remove_file(path);
        true
    } else {
        false
    }
}

/// `/\.(jpg|jpeg|png|webp)$/i` — case-insensitive image-extension test.
fn has_tag_image_ext(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".png")
        || lower.ends_with(".webp")
}

/// `deleteTagGeneratedAssets(dbPath, metaId, tagId)`: remove a tag's images under
/// `meta/<metaId>/`. First every existing `<tagId>_*.{jpg,jpeg,png,webp}` in the
/// folder, then the canonical `<tagId>_<suffix>.jpg` slots not already removed.
/// Best-effort (FS errors are swallowed, as in Node's try/catch callers).
pub fn delete_tag_generated_assets(db_path: &Path, meta_id: i64, tag_id: i64) {
    if meta_id == 0 || tag_id == 0 {
        return;
    }
    let meta_path = db_path.join("meta").join(meta_id.to_string());
    let prefix = format!("{tag_id}_");
    let mut deleted: HashSet<String> = HashSet::new();
    if meta_path.exists() {
        if let Ok(entries) = std::fs::read_dir(&meta_path) {
            for entry in entries.flatten() {
                let file = entry.file_name().to_string_lossy().into_owned();
                if !file.starts_with(&prefix) || !has_tag_image_ext(&file) {
                    continue;
                }
                if unlink_if_exists(&meta_path.join(&file)) {
                    deleted.insert(file);
                }
            }
        }
    }
    for suffix in TAG_IMAGE_SUFFIXES {
        let file = format!("{tag_id}_{suffix}.jpg");
        if deleted.contains(&file) {
            continue;
        }
        unlink_if_exists(&meta_path.join(&file));
    }
}

/// `moveTagAssetsBetweenCategories(dbPath, sourceMetaId, targetMetaId, tagIds)`
/// (`api/services/tagMoveToCategory.ts`): move each tag's images
/// (`<tagId>_*.{jpg,jpeg,png,webp}`) from `meta/<source>/` to `meta/<target>/`.
/// A file already present at the destination is not overwritten: the source copy
/// is unlinked instead. No-op when there are no tags, the categories coincide or
/// the source folder is missing; the target folder is created on demand.
/// Best-effort (FS errors are swallowed).
pub fn move_tag_assets_between_categories(
    db_path: &Path,
    source_meta_id: i64,
    target_meta_id: i64,
    tag_ids: &[i64],
) {
    if tag_ids.is_empty() || source_meta_id == target_meta_id {
        return;
    }
    let source_dir = db_path.join("meta").join(source_meta_id.to_string());
    let target_dir = db_path.join("meta").join(target_meta_id.to_string());
    if !source_dir.exists() {
        return;
    }
    if !target_dir.exists() {
        let _ = std::fs::create_dir_all(&target_dir);
    }
    let Ok(entries) = std::fs::read_dir(&source_dir) else {
        return;
    };
    let files: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let prefixes: Vec<String> = tag_ids.iter().map(|id| format!("{id}_")).collect();
    for file in files {
        if !prefixes.iter().any(|p| file.starts_with(p.as_str())) {
            continue;
        }
        if !has_tag_image_ext(&file) {
            continue;
        }
        let from = source_dir.join(&file);
        let to = target_dir.join(&file);
        if to.exists() {
            let _ = std::fs::remove_file(&from);
            continue;
        }
        let _ = std::fs::rename(&from, &to);
    }
}

/// `copyTagImages(dbPath, metaId, sourceTagId, newTagId)`
/// (`api/services/tagDuplicate.ts`): copy every `<sourceTagId>_<suffix>` image
/// (`.jpg|.jpeg|.png|.webp`, case-insensitive) in `meta/<metaId>/` to
/// `<newTagId>_<suffix>` in the same folder (overwriting, like
/// `fs.copyFileSync`). Returns how many were copied; failures are skipped.
pub fn copy_tag_images(db_path: &Path, meta_id: i64, source_tag_id: i64, new_tag_id: i64) -> i64 {
    let meta_dir = db_path.join("meta").join(meta_id.to_string());
    if !meta_dir.exists() {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(&meta_dir) else {
        return 0;
    };
    let prefix = format!("{source_tag_id}_");
    let mut copied = 0;
    for entry in entries.flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        if !file.starts_with(&prefix) || !has_tag_image_ext(&file) {
            continue;
        }
        let suffix = &file[prefix.len()..];
        let dest = meta_dir.join(format!("{new_tag_id}_{suffix}"));
        if std::fs::copy(meta_dir.join(&file), dest).is_ok() {
            copied += 1;
        }
    }
    copied
}

/// `deleteMarkGeneratedAsset(dbPath, markId)`: `media/videos/marks/<markId>.jpg`.
pub fn delete_mark_generated_asset(db_path: &Path, mark_id: i64) {
    unlink_if_exists(
        &db_path
            .join("media/videos/marks")
            .join(format!("{mark_id}.jpg")),
    );
}

/// `deleteVideoGeneratedAssets(dbPath, mediaId, markIds)`: thumb, grid, timeline
/// strips, each mark's image, and the per-media faces directory.
fn delete_video_generated_assets(db_path: &Path, media_id: i64, mark_ids: &[i64]) {
    let media_path = db_path.join("media/videos");
    unlink_if_exists(&media_path.join("thumbs").join(format!("{media_id}.jpg")));
    unlink_if_exists(&media_path.join("grids").join(format!("{media_id}.jpg")));
    for part in TIMELINE_PARTS {
        unlink_if_exists(
            &media_path
                .join("timelines")
                .join(format!("{media_id}_{part}.jpg")),
        );
    }
    for &mark_id in mark_ids {
        delete_mark_generated_asset(db_path, mark_id);
    }
    let faces_dir = media_path.join("faces").join(media_id.to_string());
    if faces_dir.exists() {
        let _ = std::fs::remove_dir_all(&faces_dir);
    }
}

/// `deleteImageGeneratedAssets(dbPath, mediaId)`: `media/images/thumbs/<id>.jpg`.
fn delete_image_generated_assets(db_path: &Path, media_id: i64) {
    unlink_if_exists(
        &db_path
            .join("media/images/thumbs")
            .join(format!("{media_id}.jpg")),
    );
}

/// `deleteAudioGeneratedAssets(dbPath, mediaId)`: `media/audios/thumbs/<id>.jpg`.
fn delete_audio_generated_assets(db_path: &Path, media_id: i64) {
    unlink_if_exists(
        &db_path
            .join("media/audios/thumbs")
            .join(format!("{media_id}.jpg")),
    );
}

/// `deleteMediaGeneratedAssets(db, dbPath, media, mediaType)`: dispatch on the
/// media type to the per-type cleanup. `dbPath` is the library directory (the
/// folder holding `db.sqlite` + `media/`). Video cleanup also removes the
/// `faces` rows for the media. Text / unknown types have nothing to clean.
pub fn delete_media_generated_assets(
    conn: &Connection,
    db_path: &Path,
    media_id: i64,
    media_type: &str,
) -> rusqlite::Result<()> {
    match media_delete_asset_folder(media_type) {
        Some("videos") => {
            let mark_ids = marks::find_ids_by_media_id(conn, media_id)?;
            delete_video_generated_assets(db_path, media_id, &mark_ids);
            faces::delete_by_media_id(conn, media_id)?;
        }
        Some("images") => delete_image_generated_assets(db_path, media_id),
        Some("audios") => delete_audio_generated_assets(db_path, media_id),
        _ => {}
    }
    Ok(())
}
