//! `api/services/tagImageAiUpscale.ts` (+ `realesrganDownload.ts`,
//! `shared/tagImages.ts`): the one-time V5 tag-image migration. Undersized tag
//! posters/avatars under `<library>/meta/<metaId>/` are upscaled 4× with the
//! portable Real-ESRGAN ncnn-vulkan binary (downloaded once from GitHub and
//! cached under `<root>/models/tag-upscale-cache`), then resized to the slot
//! target with `processAndSaveImage`. A final cleanup syncs `meta/` folders with
//! the DB, deletes orphan tag images and downscales oversized ones, and marks
//! the migration done in settings.
//!
//! The status endpoint reuses `home_health::get_tag_image_ai_upscale_status`
//! (same module-level 60 s cache).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use regex::Regex;
use rusqlite::Connection;
use serde_json::{json, Value};

use crate::paths::win32_join;
use crate::repositories::{meta, settings};
use crate::services::face_models::MEDIACHIPS_DOWNLOAD_USER_AGENT;
use crate::services::home_health;
use crate::services::image_create::process_and_save_image;
use crate::services::image_dims;
use crate::services::local_ai::{estimate_download_eta_seconds, resolve_download_percent};

pub const TAG_IMAGES_AI_UPSCALED_SETTING: &str = "migrations.tagImagesAiUpscaledV5";
pub const REALESRGAN_NCNN_RELEASE: &str = "v0.2.5.0";
pub const REALESRGAN_NCNN_BUILD: &str = "20220424";
pub const REALESRGAN_MODEL_NAME: &str = "realesrgan-x4plus";
pub const REALESRGAN_SCALE: u32 = 4;
pub const TAG_AI_UPSCALE_DOWNLOAD_SIZE_MB: u64 = 50;
const UPSCALER_TIMEOUT_MS: u64 = 120_000;
const DOWNLOAD_ATTEMPTS: u32 = 4;
const DOWNLOAD_TIMEOUT_MS: u64 = 180_000;
const DOWNLOAD_MAX_REDIRECTS: u32 = 8;
const MIN_ZIP_BYTES: u64 = 20 * 1024 * 1024;

const TAG_IMAGE_SAVE_WIDTH: i64 = 600;
const TAG_AVATAR_SAVE_WIDTH: i64 = 320;

const CLEANUP_MESSAGE: &str = "Syncing meta folders, orphan images, and oversized tag images";
const DOWNLOAD_MESSAGE: &str = "Downloading Real-ESRGAN toolchain";

// ---------------------------------------------------------------------------
// shared/tagImages.ts + realesrganDownload.ts (pure helpers)
// ---------------------------------------------------------------------------

/// JS `Math.round`.
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

fn tag_image_name_re() -> &'static Regex {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^([0-9]+)_(main|alt|custom1|custom2|avatar|header)\.(jpe?g|png|webp)$").unwrap()
    })
}

/// `parseTagImageFileName(fileName)` -> `(tagId, type)`.
pub fn parse_tag_image_file_name(file_name: &str) -> Option<(String, String)> {
    let c = tag_image_name_re().captures(file_name)?;
    Some((c[1].to_string(), c[2].to_lowercase()))
}

/// `isTagAiUpscaleType(type)`.
pub fn is_tag_ai_upscale_type(ty: &str) -> bool {
    matches!(ty, "main" | "alt" | "custom1" | "custom2" | "avatar")
}

/// `getTagAiUpscaleTargetWidth(type)`.
fn tag_ai_upscale_target_width(ty: &str) -> Option<i64> {
    match ty {
        "avatar" => Some(TAG_AVATAR_SAVE_WIDTH),
        "main" | "alt" | "custom1" | "custom2" => Some(TAG_IMAGE_SAVE_WIDTH),
        _ => None,
    }
}

/// `getTagImageDownscaleTarget(type, width, height)`.
fn tag_image_downscale_target(ty: &str, width: i64, height: i64) -> Option<(i64, i64)> {
    if width <= 0 || height <= 0 {
        return None;
    }
    if ty == "avatar" {
        if width <= TAG_AVATAR_SAVE_WIDTH && height <= TAG_AVATAR_SAVE_WIDTH {
            return None;
        }
        return Some((TAG_AVATAR_SAVE_WIDTH, TAG_AVATAR_SAVE_WIDTH));
    }
    if matches!(ty, "main" | "alt" | "custom1" | "custom2") {
        if width <= TAG_IMAGE_SAVE_WIDTH {
            return None;
        }
        let aspect = width as f64 / height as f64;
        let h = js_round(TAG_IMAGE_SAVE_WIDTH as f64 / aspect).max(1.0) as i64;
        return Some((TAG_IMAGE_SAVE_WIDTH, h));
    }
    None
}

/// `needsTagAiUpscale(width, height, targetWidth)`.
fn needs_tag_ai_upscale(width: i64, height: i64, target: i64) -> bool {
    width > 0 && height > 0 && width.max(height) < target
}

/// `targetHeightFor(width, height, targetWidth)`.
fn target_height_for(width: i64, height: i64, target: i64) -> i64 {
    let aspect = width as f64 / height as f64;
    if !aspect.is_finite() || aspect <= 0.0 {
        return target;
    }
    js_round(target as f64 / aspect).max(1.0) as i64
}

/// `getRealesrganZipFileName()` for the running platform.
pub fn realesrgan_zip_file_name() -> String {
    let platform = if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(windows) {
        "windows"
    } else {
        "ubuntu"
    };
    format!("realesrgan-ncnn-vulkan-{REALESRGAN_NCNN_BUILD}-{platform}.zip")
}

/// `getRealesrganZipUrl()`.
pub fn realesrgan_zip_url() -> String {
    format!(
        "https://github.com/xinntao/Real-ESRGAN/releases/download/{REALESRGAN_NCNN_RELEASE}/{}",
        realesrgan_zip_file_name()
    )
}

/// `isTransientDownloadError(error)` message test (error codes are folded into
/// the `transient` flag of [`DlError`]).
fn is_transient_message(message: &str) -> bool {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)TLS|socket disconnected|socket hang up|network|ECONNRESET|ETIMEDOUT|timed out").unwrap()
    })
    .is_match(message)
}

// ---------------------------------------------------------------------------
// Settings / dirs
// ---------------------------------------------------------------------------

fn mark_done(conn: &Connection, db_path: &str) -> Result<(), String> {
    settings::upsert_by_option(conn, TAG_IMAGES_AI_UPSCALED_SETTING, Some("1")).map_err(|e| e.to_string())?;
    home_health::clear_tag_image_ai_upscale_status_cache(db_path);
    Ok(())
}

fn cache_dir(root: &Path) -> PathBuf {
    root.join("models").join("tag-upscale-tmp")
}

fn zip_cache_dir(root: &Path) -> PathBuf {
    root.join("models").join("tag-upscale-cache")
}

fn has_usable_zip(zip_path: &Path) -> bool {
    std::fs::metadata(zip_path).map(|m| m.len() >= MIN_ZIP_BYTES).unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Inventory
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct PendingItem {
    path: String,
    meta_id: String,
    tag_id: String,
    ty: String,
    target_width: i64,
    target_height: i64,
}

fn read_dir_names(dir: &Path) -> Vec<(String, bool)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    rd.flatten()
        .map(|e| {
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            (e.file_name().to_string_lossy().into_owned(), is_dir)
        })
        .collect()
}

/// `listPendingTagImages(dbPath)` (via `iterateMetaImageFiles` + `toPendingItem`).
fn list_pending_tag_images(db_path: &str) -> Vec<PendingItem> {
    let meta_root = win32_join(&[db_path, "meta"]);
    let mut out = Vec::new();
    if !Path::new(&meta_root).exists() {
        return out;
    }
    for (meta_id, is_dir) in read_dir_names(Path::new(&meta_root)) {
        if !is_dir {
            continue;
        }
        let dir = win32_join(&[&meta_root, &meta_id]);
        for (file_name, _) in read_dir_names(Path::new(&dir)) {
            let Some((tag_id, ty)) = parse_tag_image_file_name(&file_name) else { continue };
            if !is_tag_ai_upscale_type(&ty) {
                continue;
            }
            let Some(target) = tag_ai_upscale_target_width(&ty) else { continue };
            let path = win32_join(&[&dir, &file_name]);
            let Some(dims) = image_dims::get_image_metadata(&path) else { continue };
            if !needs_tag_ai_upscale(dims.width, dims.height, target) {
                continue;
            }
            out.push(PendingItem {
                path,
                meta_id: meta_id.clone(),
                tag_id,
                ty,
                target_width: target,
                target_height: target_height_for(dims.width, dims.height, target),
            });
        }
    }
    out
}

// ---------------------------------------------------------------------------
// cleanupMetaTagAssets
// ---------------------------------------------------------------------------

fn is_all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn query_ids(conn: &Connection, sql: &str) -> Result<std::collections::HashSet<String>, String> {
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<Vec<i64>>>()
        .map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(|id| id.to_string()).collect())
}

/// `downscaleTagImageIfNeeded(filePath, type)`.
fn downscale_tag_image_if_needed(file_path: &str, ty: &str) -> bool {
    let Some(dims) = image_dims::get_image_metadata(file_path) else { return false };
    let Some((w, h)) = tag_image_downscale_target(ty, dims.width, dims.height) else { return false };
    let Ok(buffer) = std::fs::read(file_path) else { return false };
    process_and_save_image(&buffer, file_path, Some(&json!({"width": w, "height": h}))).is_ok()
}

/// `cleanupMetaTagAssets(db)` -> `{orphansDeleted, foldersRemoved, foldersCreated, imagesResized}`.
fn cleanup_meta_tag_assets(conn: &Connection, db_path: &str) -> Result<[(&'static str, i64); 4], String> {
    let (mut orphans, mut removed, mut created, mut resized) = (0i64, 0i64, 0i64, 0i64);
    let pack = |o, r, c, z| [("orphansDeleted", o), ("foldersRemoved", r), ("foldersCreated", c), ("imagesResized", z)];
    if db_path.is_empty() {
        return Ok(pack(0, 0, 0, 0));
    }
    let known_meta = query_ids(conn, "SELECT id FROM meta")?;
    let array_meta: Vec<String> =
        meta::find_array_ids(conn).map_err(|e| e.to_string())?.into_iter().map(|i| i.to_string()).collect();
    let known_tags = query_ids(conn, "SELECT id FROM tags")?;

    let meta_root = win32_join(&[db_path, "meta"]);
    std::fs::create_dir_all(&meta_root).map_err(|e| e.to_string())?;
    let Ok(rd) = std::fs::read_dir(&meta_root) else { return Ok(pack(orphans, removed, created, resized)) };
    let entries: Vec<(String, bool)> = rd
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.file_type().map(|t| t.is_dir()).unwrap_or(false)))
        .collect();
    for (name, is_dir) in entries {
        if !is_dir || !is_all_digits(&name) || known_meta.contains(&name) {
            continue;
        }
        let dir = win32_join(&[&meta_root, &name]);
        if std::fs::remove_dir_all(&dir).is_ok() || !Path::new(&dir).exists() {
            removed += 1;
        }
    }
    for meta_id in &array_meta {
        let dir = win32_join(&[&meta_root, meta_id]);
        if Path::new(&dir).exists() {
            continue;
        }
        if std::fs::create_dir_all(&dir).is_ok() {
            created += 1;
        }
    }
    let Ok(rd) = std::fs::read_dir(&meta_root) else { return Ok(pack(orphans, removed, created, resized)) };
    let remaining: Vec<(String, bool)> = rd
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.file_type().map(|t| t.is_dir()).unwrap_or(false)))
        .collect();
    for (name, is_dir) in remaining {
        if !is_dir || !is_all_digits(&name) {
            continue;
        }
        let dir = win32_join(&[&meta_root, &name]);
        let Ok(files) = std::fs::read_dir(&dir) else { continue };
        let names: Vec<String> = files.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        for file_name in names {
            let Some((tag_id, ty)) = parse_tag_image_file_name(&file_name) else { continue };
            let file_path = win32_join(&[&dir, &file_name]);
            if !known_tags.contains(&tag_id) {
                // `unlinkIfExists`
                if Path::new(&file_path).exists() {
                    let _ = std::fs::remove_file(&file_path);
                    orphans += 1;
                }
                continue;
            }
            if downscale_tag_image_if_needed(&file_path, &ty) {
                resized += 1;
            }
        }
    }
    Ok(pack(orphans, removed, created, resized))
}

// ---------------------------------------------------------------------------
// Download (`downloadHttpFileWithRetries`)
// ---------------------------------------------------------------------------

struct Progress {
    loaded: AtomicU64,
    /// 0 = unknown (`null`).
    total: AtomicU64,
}

struct DlError {
    message: String,
    transient: bool,
}

fn reqwest_err(e: reqwest::Error) -> DlError {
    let transient = e.is_connect() || e.is_timeout() || e.is_request() || e.is_body();
    let message = if e.is_timeout() {
        format!("Download timed out after {}s", DOWNLOAD_TIMEOUT_MS / 1000)
    } else {
        let mut m = e.to_string();
        let mut src = std::error::Error::source(&e);
        while let Some(s) = src {
            m = format!("{m}: {s}");
            src = s.source();
        }
        m
    };
    DlError { message, transient }
}

fn plain_err(message: String) -> DlError {
    DlError { message, transient: false }
}

/// One `downloadHttpFile` attempt.
async fn download_once(url: &str, destination: &Path, progress: &Progress) -> Result<(), DlError> {
    let label = "Real-ESRGAN package";
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .read_timeout(Duration::from_millis(DOWNLOAD_TIMEOUT_MS))
        .connect_timeout(Duration::from_millis(DOWNLOAD_TIMEOUT_MS))
        .build()
        .map_err(reqwest_err)?;
    let mut current = url.to_string();
    let mut depth = 0u32;
    loop {
        if depth > DOWNLOAD_MAX_REDIRECTS {
            return Err(plain_err(format!("Too many redirects while downloading {label}")));
        }
        let mut resp = client
            .get(&current)
            .header(reqwest::header::USER_AGENT, MEDIACHIPS_DOWNLOAD_USER_AGENT)
            .header(reqwest::header::ACCEPT, "*/*")
            .send()
            .await
            .map_err(reqwest_err)?;
        let code = resp.status().as_u16();
        if (300..400).contains(&code) {
            if let Some(loc) = resp.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()) {
                let base = reqwest::Url::parse(&current).map_err(|e| plain_err(e.to_string()))?;
                current = base.join(loc).map_err(|e| plain_err(e.to_string()))?.to_string();
                depth += 1;
                continue;
            }
        }
        if code != 200 {
            return Err(plain_err(format!("Failed to download {label} (HTTP {code})")));
        }
        progress.total.store(resp.content_length().unwrap_or(0), Ordering::SeqCst);
        let mut tmp = destination.as_os_str().to_owned();
        tmp.push(".download");
        let tmp = PathBuf::from(tmp);
        let mut file = std::fs::File::create(&tmp).map_err(|e| plain_err(e.to_string()))?;
        let mut loaded = 0u64;
        let outcome: Result<(), DlError> = async {
            while let Some(chunk) = resp.chunk().await.map_err(reqwest_err)? {
                file.write_all(&chunk).map_err(|e| plain_err(e.to_string()))?;
                loaded += chunk.len() as u64;
                progress.loaded.store(loaded, Ordering::SeqCst);
            }
            file.flush().map_err(|e| plain_err(e.to_string()))
        }
        .await;
        drop(file);
        if let Err(e) = outcome {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        let size = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
        if size < MIN_ZIP_BYTES {
            let _ = std::fs::remove_file(&tmp);
            return Err(plain_err(format!("Downloaded {label} is too small ({size} bytes)")));
        }
        std::fs::rename(&tmp, destination).map_err(|e| plain_err(e.to_string()))?;
        return Ok(());
    }
}

/// `downloadFile(url, destination, onProgress)` with the Real-ESRGAN retry
/// message.
fn download_file(url: &str, destination: &Path, progress: &Progress) -> Result<(), String> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    let mut last = String::new();
    for attempt in 1..=DOWNLOAD_ATTEMPTS {
        match rt.block_on(download_once(url, destination, progress)) {
            Ok(()) => return Ok(()),
            Err(e) => {
                let mut tmp = destination.as_os_str().to_owned();
                tmp.push(".download");
                let _ = std::fs::remove_file(PathBuf::from(tmp));
                let _ = std::fs::remove_file(destination);
                let transient = e.transient || is_transient_message(&e.message);
                last = e.message;
                if attempt >= DOWNLOAD_ATTEMPTS || !transient {
                    break;
                }
                std::thread::sleep(Duration::from_millis(1000 * (attempt * attempt) as u64));
            }
        }
    }
    Err(format!(
        "Failed to download Real-ESRGAN from GitHub after {DOWNLOAD_ATTEMPTS} attempts \
         (VPN/proxy/TLS issues are common). Try again, or briefly disable VPN. ({last})"
    ))
}

// ---------------------------------------------------------------------------
// Toolchain (zip extract + binary lookup)
// ---------------------------------------------------------------------------

fn is_absolute_fwd(p: &str) -> bool {
    let b = p.as_bytes();
    p.starts_with('/') || (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
}

/// `extractZip(zipPath, dest)` (node-stream-zip with the unsafe-entry pre-pass).
fn extract_zip(zip_path: &Path, dest: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let names: Vec<String> = (0..archive.len())
        .filter_map(|i| archive.by_index_raw(i).ok().map(|f| f.name().to_string()))
        .collect();
    for name in &names {
        if name.is_empty() || name.ends_with('/') {
            continue;
        }
        let normalized = name.replace('\\', "/");
        if normalized.contains("..") || is_absolute_fwd(&normalized) {
            return Err(format!("Unsafe zip entry: {name}"));
        }
    }
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().replace('\\', "/");
        if name.is_empty() {
            continue;
        }
        let target = dest.join(name.trim_end_matches('/'));
        if name.ends_with('/') {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = std::fs::File::create(&target).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// `findUpscalerBinary(root)`: depth-first (stack pop) walk for the platform
/// binary name.
fn find_upscaler_binary(root: &Path) -> Result<PathBuf, String> {
    let preferred = if cfg!(windows) { "realesrgan-ncnn-vulkan.exe" } else { "realesrgan-ncnn-vulkan" };
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let full = entry.path();
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                stack.push(full);
                continue;
            }
            if entry.file_name().to_string_lossy() == preferred {
                return Ok(full);
            }
        }
    }
    Err("Real-ESRGAN binary not found in downloaded package".into())
}

struct Toolchain {
    binary_path: PathBuf,
    work_dir: PathBuf,
    zip_cache_dir: PathBuf,
}

/// `ensureUpscalerToolchain(db, {shouldStop, onProgress})`.
fn ensure_upscaler_toolchain(root: &Path, progress: &Progress, stopped: &AtomicBool) -> Result<Toolchain, String> {
    let work_dir = cache_dir(root);
    let zip_cache = zip_cache_dir(root);
    let _ = std::fs::remove_dir_all(&work_dir);
    std::fs::create_dir_all(&work_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&zip_cache).map_err(|e| e.to_string())?;
    let zip_path = zip_cache.join(realesrgan_zip_file_name());
    if !has_usable_zip(&zip_path) {
        if stopped.load(Ordering::SeqCst) {
            return Err("aborted".into());
        }
        download_file(&realesrgan_zip_url(), &zip_path, progress)?;
    }
    let extract_dir = work_dir.join("extract");
    extract_zip(&zip_path, &extract_dir)?;
    let binary_path = find_upscaler_binary(&extract_dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&binary_path, std::fs::Permissions::from_mode(0o755));
    }
    Ok(Toolchain { binary_path, work_dir, zip_cache_dir: zip_cache })
}

// ---------------------------------------------------------------------------
// Upscale one image
// ---------------------------------------------------------------------------

fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

/// `execFile(binary, args, {timeout, cwd})`: rejects with Node's
/// `Command failed: <cmd>\n<stderr>` message on a non-zero exit or timeout.
fn exec_file(binary: &Path, args: &[String]) -> Result<(), String> {
    let mut cmd = Command::new(binary);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    if let Some(dir) = binary.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let stderr = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut s = Vec::new();
        if let Some(mut e) = stderr {
            let _ = std::io::Read::read_to_end(&mut e, &mut s);
        }
        String::from_utf8_lossy(&s).into_owned()
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(st) => break Some(st),
            None => {
                if started.elapsed() >= Duration::from_millis(UPSCALER_TIMEOUT_MS) {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    };
    let stderr = reader.join().unwrap_or_default();
    match status {
        Some(st) if st.success() => Ok(()),
        _ => Err(format!("Command failed: {} {}\n{}", binary.display(), args.join(" "), stderr)),
    }
}

/// `upscaleOneImage(binaryPath, item, workDir)`.
fn upscale_one_image(binary: &Path, item: &PendingItem, work_dir: &Path) -> Result<(), String> {
    let tmp_out = work_dir.join(format!("out-{}-{}-{}-{}.png", item.meta_id, item.tag_id, item.ty, now_ms()));
    let tmp_str = tmp_out.to_string_lossy().into_owned();
    let args = vec![
        "-i".to_string(),
        item.path.clone(),
        "-o".to_string(),
        tmp_str,
        "-n".to_string(),
        REALESRGAN_MODEL_NAME.to_string(),
        "-s".to_string(),
        REALESRGAN_SCALE.to_string(),
    ];
    exec_file(binary, &args)?;
    if !tmp_out.exists() {
        return Err("Upscaler did not produce an output file".into());
    }
    let buffer = std::fs::read(&tmp_out).map_err(|e| e.to_string())?;
    process_and_save_image(
        &buffer,
        &item.path,
        Some(&json!({"width": item.target_width, "height": item.target_height})),
    )?;
    let _ = std::fs::remove_file(&tmp_out);
    Ok(())
}

// ---------------------------------------------------------------------------
// iterateTagImageAiUpscale
// ---------------------------------------------------------------------------

fn done_event(skipped: bool, processed: usize, total: usize, upscaled: usize, failed: usize, cleanup: &[(&str, i64); 4]) -> Value {
    let mut v = json!({
        "type": "done", "skipped": skipped, "processed": processed, "total": total,
        "upscaled": upscaled, "failed": failed,
    });
    if let Value::Object(m) = &mut v {
        for (k, n) in cleanup {
            m.insert((*k).to_string(), Value::from(*n));
        }
    }
    v
}

/// `iterateTagImageAiUpscale(db, {shouldStop})`. `emit` returns `false` once the
/// client is gone (`shouldStop()`).
pub fn iterate_tag_image_ai_upscale(conn: &Connection, db_path: &str, root: &Path, emit: &mut dyn FnMut(Value) -> bool) {
    if db_path.is_empty() {
        emit(json!({"type": "error", "message": "Database path is not available"}));
        return;
    }
    match home_health::is_tag_image_ai_upscale_done(conn) {
        Ok(true) => {
            emit(json!({"type": "done", "skipped": true, "processed": 0, "total": 0, "upscaled": 0, "failed": 0}));
            return;
        }
        Ok(false) => {}
        Err(e) => {
            emit(json!({"type": "error", "message": e.to_string()}));
            return;
        }
    }
    home_health::clear_tag_image_ai_upscale_status_cache(db_path);
    let pending = list_pending_tag_images(db_path);
    let total = pending.len();
    let mut alive = emit(json!({"type": "status", "pendingCount": total, "total": total}));

    if total == 0 {
        emit(json!({"type": "cleanup", "message": CLEANUP_MESSAGE}));
        let res = cleanup_meta_tag_assets(conn, db_path).and_then(|c| mark_done(conn, db_path).map(|_| c));
        match res {
            Ok(c) => {
                emit(done_event(true, 0, 0, 0, 0, &c));
            }
            Err(e) => {
                emit(json!({"type": "error", "message": e}));
            }
        }
        return;
    }

    let (mut upscaled, mut failed, mut processed) = (0usize, 0usize, 0usize);
    let mut work_dir: Option<PathBuf> = None;
    let mut zip_cache: Option<PathBuf> = None;
    let mut completed = false;

    let result = (|| -> Result<(), String> {
        let expected = TAG_AI_UPSCALE_DOWNLOAD_SIZE_MB * 1024 * 1024;
        let started = Instant::now();
        alive = emit(json!({
            "type": "downloading", "message": DOWNLOAD_MESSAGE,
            "downloadSizeMb": TAG_AI_UPSCALE_DOWNLOAD_SIZE_MB, "percent": 0,
        })) && alive;

        let progress = Arc::new(Progress { loaded: AtomicU64::new(0), total: AtomicU64::new(0) });
        let stopped = Arc::new(AtomicBool::new(!alive));
        let outcome: Arc<Mutex<Option<Result<Toolchain, String>>>> = Arc::new(Mutex::new(None));
        let worker = {
            let (p, s, o, root) = (progress.clone(), stopped.clone(), outcome.clone(), root.to_path_buf());
            std::thread::spawn(move || {
                let r = ensure_upscaler_toolchain(&root, &p, &s);
                *o.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
            })
        };

        // Node's first poll always runs (the toolchain promise awaits FS work
        // before it can settle), so the first iteration is unconditional.
        let mut last_percent: i64 = -1;
        let mut first = true;
        loop {
            if !first && outcome.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                break;
            }
            first = false;
            if !alive {
                stopped.store(true, Ordering::SeqCst);
                emit(json!({"type": "aborted", "processed": processed, "total": total, "upscaled": upscaled, "failed": failed}));
                let _ = worker.join();
                return Err(String::new());
            }
            let loaded = progress.loaded.load(Ordering::SeqCst);
            let t = Some(progress.total.load(Ordering::SeqCst)).filter(|t| *t > 0);
            let percent = resolve_download_percent(loaded, t, expected) as i64;
            if percent != last_percent {
                last_percent = percent;
                let eta = estimate_download_eta_seconds(loaded, t, expected, started.elapsed().as_secs_f64() * 1000.0);
                alive = emit(json!({
                    "type": "downloading", "message": DOWNLOAD_MESSAGE,
                    "downloadSizeMb": TAG_AI_UPSCALE_DOWNLOAD_SIZE_MB, "percent": percent,
                    "loaded": loaded, "total": t, "etaSeconds": eta,
                }));
            }
            std::thread::sleep(Duration::from_millis(400));
        }
        let _ = worker.join();
        let toolchain = outcome
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .unwrap_or_else(|| Err("toolchain worker failed".into()))?;
        work_dir = Some(toolchain.work_dir.clone());
        zip_cache = Some(toolchain.zip_cache_dir.clone());
        if !alive {
            emit(json!({"type": "aborted", "processed": processed, "total": total, "upscaled": upscaled, "failed": failed}));
            return Err(String::new());
        }
        alive = emit(json!({"type": "ready", "total": total}));

        let mut aborted = false;
        for item in &pending {
            if !alive {
                aborted = true;
                break;
            }
            match upscale_one_image(&toolchain.binary_path, item, &toolchain.work_dir) {
                Ok(()) => {
                    upscaled += 1;
                    alive = emit(json!({
                        "type": "item", "status": "upscaled", "path": item.path, "typeName": item.ty,
                        "processed": processed + 1, "total": total, "upscaled": upscaled, "failed": failed,
                    }));
                }
                Err(message) => {
                    failed += 1;
                    alive = emit(json!({
                        "type": "item", "status": "failed", "path": item.path, "typeName": item.ty,
                        "message": message,
                        "processed": processed + 1, "total": total, "upscaled": upscaled, "failed": failed,
                    }));
                }
            }
            processed += 1;
            alive = emit(json!({
                "type": "progress", "processed": processed, "total": total,
                "upscaled": upscaled, "failed": failed, "path": item.path,
            })) && alive;
        }
        if aborted {
            emit(json!({"type": "aborted", "processed": processed, "total": total, "upscaled": upscaled, "failed": failed}));
            return Err(String::new());
        }
        emit(json!({"type": "cleanup", "message": CLEANUP_MESSAGE}));
        let cleanup = cleanup_meta_tag_assets(conn, db_path)?;
        mark_done(conn, db_path)?;
        completed = true;
        emit(done_event(false, processed, total, upscaled, failed, &cleanup));
        Ok(())
    })();

    if let Err(message) = result {
        // An empty message marks an abort that already emitted its event.
        if !message.is_empty() {
            emit(json!({
                "type": "error", "message": message, "processed": processed,
                "total": total, "upscaled": upscaled, "failed": failed,
            }));
        }
    }
    if let Some(dir) = &work_dir {
        let _ = std::fs::remove_dir_all(dir);
    }
    // Keep the zip on failure/abort so the next attempt can skip GitHub.
    if completed {
        if let Some(dir) = &zip_cache {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// `getTagImageAiUpscaleStatus(db)`.
pub fn get_tag_image_ai_upscale_status(conn: &Connection, db_path: &str) -> Result<Value, String> {
    home_health::get_tag_image_ai_upscale_status(conn, db_path).map_err(|e| e.to_string())
}
