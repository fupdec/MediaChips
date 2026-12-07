//! Port of `api/services/remoteVideoThumbnail.ts` (`ensureRemoteVideoThumbnail`):
//! caches provider covers for web videos, Google Drive and cloud-account media
//! on the first card request. A missing cover never downloads the original.
//!
//! NAS media only returns an already cached cover and otherwise kicks the NAS
//! media-assets worker in the background; the card picks the cover up once the
//! worker has it.
//!
//! Concurrency like Node: three fetches at a time, one per (library, media,
//! source) key — a second request waits for the first and then finds its file
//! — and a five-minute backoff after a failure (at most 500 remembered keys).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::paths::win32_join;
use crate::repositories::media as media_repo;

const FETCH_TIMEOUT: Duration = Duration::from_secs(45);
const FAILURE_BACKOFF: Duration = Duration::from_secs(5 * 60);
const MAX_FAILURES: usize = 500;
const MAX_INPUT_PIXELS: u64 = 16_777_216;
const MAX_EDGE: u32 = 640;

#[derive(Default)]
struct State {
    pending: HashMap<String, Arc<tokio::sync::Mutex<()>>>,
    failed: Vec<(String, Instant)>,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(Default::default)
}

fn queue() -> &'static tokio::sync::Semaphore {
    static QUEUE: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
    QUEUE.get_or_init(|| tokio::sync::Semaphore::new(3))
}

fn recently_failed(key: &str) -> bool {
    let mut s = state().lock().unwrap_or_else(|p| p.into_inner());
    let now = Instant::now();
    s.failed.retain(|(_, until)| *until > now);
    s.failed.iter().any(|(k, _)| k == key)
}

fn remember_failure(key: &str) {
    let mut s = state().lock().unwrap_or_else(|p| p.into_inner());
    s.failed.retain(|(k, _)| k != key);
    if s.failed.len() >= MAX_FAILURES {
        s.failed.remove(0);
    }
    s.failed.push((key.to_string(), Instant::now() + FAILURE_BACKOFF));
}

fn key_lock(key: &str) -> Arc<tokio::sync::Mutex<()>> {
    let mut s = state().lock().unwrap_or_else(|p| p.into_inner());
    s.pending.entry(key.to_string()).or_default().clone()
}

fn release_key(key: &str, lock: &Arc<tokio::sync::Mutex<()>>) {
    let mut s = state().lock().unwrap_or_else(|p| p.into_inner());
    // Only the last holder drops the entry (map + this clone).
    if Arc::strong_count(lock) <= 2 {
        s.pending.remove(key);
    }
}

/// Where a remote cover comes from.
enum Source {
    Web,
    Drive(String),
    Cloud { connection: String, key: String },
}

fn classify(path: &str) -> Option<Source> {
    if crate::services::web_video::is_web_video_path(path) {
        return Some(Source::Web);
    }
    if let Some(id) = crate::controllers::media_copies_bulk::parse_drive_media_path(path) {
        return Some(Source::Drive(id));
    }
    crate::controllers::media_copies_bulk::parse_cloud_media_path_full(path).map(|(_, connection, key)| Source::Cloud { connection, key })
}

/// `{ path, deletedAt }` of the media row, `None` when missing or deleted.
fn live_media_path(db_file: &str, media_id: i64) -> Option<String> {
    let conn = crate::db::open_readonly(db_file).ok()?;
    let media = media_repo::find_by_id(&conn, media_id).ok()??;
    if media.get("deletedAt").is_some_and(|d| !d.is_null()) {
        return None;
    }
    media.get("path").and_then(Value::as_str).filter(|p| !p.is_empty()).map(str::to_string)
}

/// `assertCurrent()`: same library, media not deleted, same source path.
fn assert_current(db_file: &str, media_id: i64, source: &str) -> Result<(), String> {
    if crate::runtime::active_db().as_deref() != Some(db_file) {
        return Err("The active library changed.".into());
    }
    match live_media_path(db_file, media_id) {
        Some(p) if p == source => Ok(()),
        _ => Err("Video source changed.".into()),
    }
}

/// `ensureRemoteVideoThumbnail(db, mediaId)`. `lib` is the library folder,
/// `db_file` its sqlite file.
pub(crate) async fn ensure_remote_video_thumbnail(lib: &str, db_file: &str, media_id: i64) -> Option<String> {
    let source = live_media_path(db_file, media_id)?;
    let destination = win32_join(&[lib, "media/videos/thumbs", &format!("{media_id}.jpg")]);
    if source.to_ascii_lowercase().starts_with("nas://") {
        if crate::controllers::cloud_accounts::nas_thumbnail_version(std::path::Path::new(&destination)).is_some() {
            return Some(destination);
        }
        // A slow NAS probe must not hold image requests open, and it waits while
        // the user scrolls or plays from the NAS instead of competing with it.
        crate::services::nas_media_assets::request(media_id);
        return None;
    }
    let kind = classify(&source)?;
    let key = format!("{lib}:{media_id}:{source}");
    if recently_failed(&key) {
        return None;
    }
    let lock = key_lock(&key);
    let result = {
        let _guard = lock.lock().await;
        if crate::controllers::get_file::is_usable_video_thumb_file(&destination) {
            Some(destination.clone())
        } else if recently_failed(&key) {
            None
        } else {
            fetch_and_store(lib, db_file, media_id, &source, kind, &destination).await.ok().flatten()
        }
    };
    release_key(&key, &lock);
    if result.is_none() && !recently_failed(&key) {
        remember_failure(&key);
    }
    result
}

async fn fetch_and_store(
    lib: &str,
    db_file: &str,
    media_id: i64,
    source: &str,
    kind: Source,
    destination: &str,
) -> Result<Option<String>, String> {
    let _permit = queue().acquire().await.map_err(|e| e.to_string())?;
    assert_current(db_file, media_id, source)?;
    let deadline = Instant::now() + FETCH_TIMEOUT;
    let fetch = async {
        match kind {
            Source::Web => crate::services::web_video::resolve_web_video_thumbnail(db_file, media_id).await,
            Source::Drive(id) => crate::services::drive_transport::thumbnail(&crate::controllers::cloud_drive::drive_config(), &id).await,
            Source::Cloud { connection, key } => {
                let adapter = {
                    let conn = crate::db::open_rw(db_file).map_err(|e| e.to_string())?;
                    crate::services::cloud_adapter::adapter(&conn, &connection).map_err(|f| f.code)?
                };
                adapter.thumbnail(&key).await
            }
        }
    };
    let Some(bytes) = tokio::time::timeout(FETCH_TIMEOUT, fetch).await.map_err(|_| "Thumbnail timed out.".to_string())?? else {
        return Ok(None);
    };
    let jpeg = tokio::task::spawn_blocking(move || encode_cover(&bytes)).await.map_err(|e| e.to_string())??;
    assert_current(db_file, media_id, source)?;
    let dir = std::path::Path::new(destination).parent().ok_or("Invalid thumbnail path.")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let temporary = format!("{destination}.{}.tmp", crate::services::secret_vault::secure_uuid());
    let stored = (|| -> Result<(), String> {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .and_then(|mut f| std::io::Write::write_all(&mut f, &jpeg))
            .map_err(|e| e.to_string())?;
        if Instant::now() > deadline {
            return Err("Thumbnail timed out.".into());
        }
        assert_current(db_file, media_id, source)?;
        // Preserve a custom poster saved while the remote image was loading.
        match std::fs::OpenOptions::new().write(true).create_new(true).open(destination) {
            Ok(mut out) => std::io::Write::write_all(&mut out, &jpeg).map_err(|e| {
                let _ = std::fs::remove_file(destination);
                e.to_string()
            }),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    })();
    let _ = std::fs::remove_file(&temporary);
    stored?;
    if let Ok(conn) = crate::db::open_rw(db_file) {
        let _ = crate::services::visual_hash_backfill::upsert_thumbnail_visual_hash(&conn, lib, media_id);
    }
    Ok(Some(destination.to_string()))
}

/// `sharp(bytes, { limitInputPixels }).rotate().resize(640, 640, inside,
/// withoutEnlargement).jpeg({ quality: 85 })`.
pub(crate) fn encode_cover(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    let (w, h) = reader.into_dimensions().map_err(|e| e.to_string())?;
    if u64::from(w) * u64::from(h) > MAX_INPUT_PIXELS {
        return Err("Input image exceeds pixel limit".into());
    }
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let img = crate::services::image_thumbs_generation::apply_orientation(img, crate::services::image_dims::read_exif_orientation(bytes));
    let (w, h) = (img.width(), img.height());
    let img = if w > MAX_EDGE || h > MAX_EDGE {
        let scale = (f64::from(MAX_EDGE) / f64::from(w)).min(f64::from(MAX_EDGE) / f64::from(h));
        let nw = ((f64::from(w) * scale).round() as u32).clamp(1, MAX_EDGE);
        let nh = ((f64::from(h) * scale).round() as u32).clamp(1, MAX_EDGE);
        img.resize_exact(nw, nh, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&img.to_rgb8())
        .map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb([200, 30, 30]));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    #[test]
    fn covers_fit_inside_640_without_enlargement() {
        let big = image::load_from_memory(&encode_cover(&png(1280, 720)).unwrap()).unwrap();
        assert_eq!((big.width(), big.height()), (640, 360));
        let tall = image::load_from_memory(&encode_cover(&png(300, 1200)).unwrap()).unwrap();
        assert_eq!((tall.width(), tall.height()), (160, 640));
        let small = image::load_from_memory(&encode_cover(&png(320, 180)).unwrap()).unwrap();
        assert_eq!((small.width(), small.height()), (320, 180));
    }

    #[test]
    fn rejects_garbage_and_classifies_sources() {
        assert!(encode_cover(b"not an image").is_err());
        assert!(matches!(classify("gdrive://abc_DEF-1"), Some(Source::Drive(id)) if id == "abc_DEF-1"));
        assert!(matches!(
            classify("dropbox://123e4567-e89b-12d3-a456-426614174000/%2Fclips%2Fa.mp4"),
            Some(Source::Cloud { key, .. }) if key == "/clips/a.mp4"
        ));
        assert!(classify("C:\\videos\\a.mp4").is_none());
    }

    #[test]
    fn failures_back_off() {
        let key = "test-lib:1:gdrive://x";
        assert!(!recently_failed(key));
        remember_failure(key);
        assert!(recently_failed(key));
    }
}
