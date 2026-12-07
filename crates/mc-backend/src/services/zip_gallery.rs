//! Virtual zip-gallery helpers — a port of `api/services/zipVirtualPath.ts` and
//! the `listZipImageEntries` reader from `api/services/zipGallery.ts`.
//!
//! A ".zip" archive of images is exposed as a set of *virtual* media paths
//! (`/abs/archive.zip!/entry.jpg`). `list_zip_image_entries` reads an archive's
//! central directory (never decompressing), filters entries by extension and the
//! safety/size limits, and returns either the matching entries or a single
//! whole-archive "skipped" reason. Only the pieces `getFileList` needs are ported;
//! the per-entry data readers used by `get-file` remain deferred.

use std::collections::HashSet;
use std::fs;

use serde_json::{json, Value};

use crate::paths::normalize_media_path;
use crate::services::plugin_install::read_zip_entries;
use crate::validation::js_extname;

/// Virtual media path separator: `/abs/archive.zip!/relative/entry.jpg`.
pub const ZIP_VIRTUAL_SEP: &str = "!/";
/// Skip an archive larger than this (2 GiB).
pub const MAX_ZIP_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Skip an archive with more than this many matching image entries.
pub const MAX_ZIP_IMAGE_ENTRIES: usize = 5000;
/// Skip a single entry whose uncompressed size exceeds this (50 MiB).
pub const MAX_ENTRY_UNCOMPRESSED_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Clone, Copy)]
pub enum ZipSkipReason {
    TooLarge,
    TooManyEntries,
    NotZip,
    Unreadable,
    Encrypted,
}

impl ZipSkipReason {
    fn as_str(self) -> &'static str {
        match self {
            ZipSkipReason::TooLarge => "too_large",
            ZipSkipReason::TooManyEntries => "too_many_entries",
            ZipSkipReason::NotZip => "not_zip",
            ZipSkipReason::Unreadable => "unreadable",
            ZipSkipReason::Encrypted => "encrypted",
        }
    }
}

/// `buildZipSkipMessage(zipPath, reason)` — the literal numeric limits are spelled
/// out exactly as the JS template interpolates them.
pub fn build_zip_skip_message(zip_path: &str, reason: ZipSkipReason) -> String {
    match reason {
        ZipSkipReason::TooLarge => {
            format!("Skipped ZIP (too large, >{MAX_ZIP_BYTES} bytes): {zip_path}")
        }
        ZipSkipReason::TooManyEntries => {
            format!("Skipped ZIP (too many images, >{MAX_ZIP_IMAGE_ENTRIES}): {zip_path}")
        }
        ZipSkipReason::NotZip => format!("Skipped path (not a .zip file): {zip_path}"),
        ZipSkipReason::Encrypted => format!("Skipped ZIP (encrypted entries): {zip_path}"),
        ZipSkipReason::Unreadable => format!("Skipped ZIP (unreadable): {zip_path}"),
    }
}

/// A whole-archive skip record, serialized as `{ path, reason, message }`.
pub fn skipped_value(zip_path: &str, reason: ZipSkipReason) -> Value {
    json!({
        "path": zip_path,
        "reason": reason.as_str(),
        "message": build_zip_skip_message(zip_path, reason),
    })
}

/// `isZipFilePath(filePath)` — `extname(...).toLowerCase() === '.zip'`.
pub fn is_zip_file_path(file_path: &str) -> bool {
    js_extname(file_path).to_lowercase() == ".zip"
}

/// `normalizeZipEntryName`: backslashes → `/`, strip leading and trailing slashes.
pub fn normalize_zip_entry_name(entry_name: &str) -> String {
    let forward = entry_name.replace('\\', "/");
    forward.trim_start_matches('/').trim_end_matches('/').to_string()
}

/// `isSafeZipEntryName(entryName)`: reject NUL, absolute, drive-letter, and any
/// empty / `.` / `..` path segment.
pub fn is_safe_zip_entry_name(entry_name: &str) -> bool {
    let raw = entry_name.replace('\\', "/");
    if raw.is_empty() || raw.contains('\0') {
        return false;
    }
    if raw.starts_with('/') || is_drive_letter_prefixed(&raw) {
        return false;
    }
    let normalized = normalize_zip_entry_name(entry_name);
    if normalized.is_empty() {
        return false;
    }
    for part in normalized.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return false;
        }
    }
    true
}

/// `/^[a-zA-Z]:/` (also covers `path.isAbsolute` for a `C:/…` entry on win32).
fn is_drive_letter_prefixed(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

/// `buildVirtualZipPath(zipPath, entryName)` — `None` when the entry normalizes
/// empty (Node throws; the only caller already filters those out).
pub fn build_virtual_zip_path(zip_path: &str, entry_name: &str) -> Option<String> {
    let normalized_zip = normalize_media_path(zip_path);
    let normalized_entry = normalize_zip_entry_name(entry_name);
    if normalized_entry.is_empty() {
        return None;
    }
    Some(format!("{normalized_zip}{ZIP_VIRTUAL_SEP}{normalized_entry}"))
}

/// `path.posix.basename(name)` — the segment after the last `/`.
fn posix_basename(name: &str) -> &str {
    match name.rfind('/') {
        Some(i) => &name[i + 1..],
        None => name,
    }
}

/// `entryExtension(entryName)`: lowercase extension (no dot) of the posix
/// basename, or "" when there is none / the name is a dotfile.
pub fn entry_extension(entry_name: &str) -> String {
    let normalized = normalize_zip_entry_name(entry_name);
    let base = posix_basename(&normalized);
    match base.rfind('.') {
        Some(dot) if dot > 0 => base[dot + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// `extensionSet(extensions)`: trimmed, lowercased, leading-dot-stripped, non-empty.
pub fn extension_set(extensions: &[String]) -> HashSet<String> {
    let mut set = HashSet::new();
    for ext in extensions {
        let cleaned = ext.trim().to_lowercase();
        let cleaned = cleaned.strip_prefix('.').unwrap_or(&cleaned).to_string();
        if !cleaned.is_empty() {
            set.insert(cleaned);
        }
    }
    set
}

/// One matched image entry (only `virtualPath` is consumed by `getFileList`).
pub struct ZipImageEntry {
    pub virtual_path: String,
}

/// `listZipImageEntries(zipPathRaw, extensions)` with the default limits.
/// `Ok(entries)` lists the matching image entries (central-directory order);
/// `Err(skipped)` is a whole-archive skip record (`{path,reason,message}`).
pub fn list_zip_image_entries(
    zip_path_raw: &str,
    extensions: &[String],
) -> Result<Vec<ZipImageEntry>, Value> {
    let zip_path = normalize_media_path(zip_path_raw);

    if !is_zip_file_path(&zip_path) {
        return Err(skipped_value(&zip_path, ZipSkipReason::NotZip));
    }

    let meta = match fs::metadata(&zip_path) {
        Ok(m) => m,
        Err(_) => return Err(skipped_value(&zip_path, ZipSkipReason::Unreadable)),
    };
    if !meta.is_file() {
        return Err(skipped_value(&zip_path, ZipSkipReason::NotZip));
    }
    if meta.len() > MAX_ZIP_BYTES {
        return Err(skipped_value(&zip_path, ZipSkipReason::TooLarge));
    }

    let allowed = extension_set(extensions);

    // node-stream-zip (`zip.entries()`) reads the archive's central directory and
    // runs `validateName()` on each entry, throwing on the first malicious name —
    // the shared reader mirrors both, and any read/parse failure maps to the JS
    // `catch` that yields `unreadable`.
    let bytes = match fs::read(&zip_path) {
        Ok(b) => b,
        Err(_) => return Err(skipped_value(&zip_path, ZipSkipReason::Unreadable)),
    };
    let entries = match read_zip_entries(&bytes) {
        Ok(e) => e,
        Err(_) => return Err(skipped_value(&zip_path, ZipSkipReason::Unreadable)),
    };

    let mut matched: Vec<ZipImageEntry> = Vec::new();
    for entry in &entries {
        if entry.is_directory() {
            continue;
        }
        if entry.encrypted() {
            return Err(skipped_value(&zip_path, ZipSkipReason::Encrypted));
        }

        let entry_name = normalize_zip_entry_name(entry.name());
        if !is_safe_zip_entry_name(&entry_name) {
            continue;
        }
        let ext = entry_extension(&entry_name);
        if ext.is_empty() || !allowed.contains(&ext) {
            continue;
        }
        if entry.size() as u64 > MAX_ENTRY_UNCOMPRESSED_BYTES {
            continue;
        }

        if let Some(virtual_path) = build_virtual_zip_path(&zip_path, &entry_name) {
            matched.push(ZipImageEntry { virtual_path });
        }

        if matched.len() > MAX_ZIP_IMAGE_ENTRIES {
            return Err(skipped_value(&zip_path, ZipSkipReason::TooManyEntries));
        }
    }

    Ok(matched)
}

// ---------------------------------------------------------------------------
// Directory walk + zip-gallery expansion (port of `collectFilesWithZipGalleries`
// in `zipGallery.ts` and `collectMediaFilesFromRoots` in `mediaFileWalk.ts`).
// ---------------------------------------------------------------------------

use regex::Regex;

use crate::paths::win32_join;

/// Why `collectFilesWithZipGalleries` threw (the only two outcomes `getFileList`
/// distinguishes): the root is a non-directory, non-file (Node `throw new
/// Error('not directory')`), or `lstat(root)` itself failed and the error
/// propagated.
pub enum CollectError {
    NotDirectory,
    Lstat(String),
}

/// `{ files, skippedZips }`.
pub struct ZipGalleryFiles {
    pub files: Vec<String>,
    pub skipped: Vec<Value>,
}

pub(crate) enum Classify {
    Match,
    Extra,
    Skip,
}

/// `collectMediaFilesFromRoots(roots, { excluded, classifyFile })` — a DFS over
/// the roots (LIFO stack of directories). An unreadable directory is skipped; a
/// path containing any `excluded` substring is skipped; symlink entries are
/// neither dir nor file, so they are ignored (matching `readdir(withFileTypes)`).
pub(crate) fn collect_media_files_from_roots(
    roots: Vec<String>,
    excluded: &[String],
    classify: &dyn Fn(&str) -> Classify,
) -> (Vec<String>, Vec<String>) {
    let mut files: Vec<String> = Vec::new();
    let mut extras: Vec<String> = Vec::new();
    let mut stack = roots;

    while let Some(dir) = stack.pop() {
        let read = match fs::read_dir(&dir) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for entry in read {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let file_path = win32_join(&[dir.as_str(), name.as_ref()]);

            if excluded.iter().any(|ex| file_path.contains(ex.as_str())) {
                continue;
            }

            let file_type = match entry.file_type() {
                Ok(t) => t,
                Err(_) => continue,
            };
            if file_type.is_dir() {
                stack.push(file_path);
            } else if file_type.is_file() {
                match classify(&file_path) {
                    Classify::Match => files.push(file_path),
                    Classify::Extra => extras.push(file_path),
                    Classify::Skip => {}
                }
            }
        }
    }

    (files, extras)
}

/// `collectFilesWithZipGalleries({ entryPath, regex, excluded, extensions,
/// expandZips })`. `regex` filters loose files (tested against the lowercased
/// path); when `expandZips`, `.zip` files are expanded into virtual image paths
/// via `list_zip_image_entries`, and whole-archive skips accumulate in `skipped`.
pub fn collect_files_with_zip_galleries(
    entry_path: &str,
    regex: &Regex,
    excluded: &[String],
    extensions: &[String],
    expand_zips: bool,
) -> Result<ZipGalleryFiles, CollectError> {
    let root = normalize_media_path(entry_path);
    let mut skipped: Vec<Value> = Vec::new();
    let mut files: Vec<String> = Vec::new();

    // `fs.promises.lstat(root)` — does not follow symlinks; a failure propagates.
    let root_stat = match fs::symlink_metadata(&root) {
        Ok(m) => m,
        Err(e) => {
            let msg = if e.kind() == std::io::ErrorKind::NotFound {
                format!("ENOENT: no such file or directory, lstat '{root}'")
            } else {
                format!("{e}, lstat '{root}'")
            };
            return Err(CollectError::Lstat(msg));
        }
    };
    let file_type = root_stat.file_type();

    if file_type.is_file() {
        if expand_zips && is_zip_file_path(&root) {
            match list_zip_image_entries(&root, extensions) {
                Ok(entries) => {
                    for e in entries {
                        files.push(e.virtual_path);
                    }
                }
                Err(sk) => skipped.push(sk),
            }
            return Ok(ZipGalleryFiles { files, skipped });
        }
        if regex.is_match(&root.to_lowercase()) {
            files.push(root);
        }
        return Ok(ZipGalleryFiles { files, skipped });
    }

    if !file_type.is_dir() {
        return Err(CollectError::NotDirectory);
    }

    let classify = |file_path: &str| -> Classify {
        if expand_zips && is_zip_file_path(file_path) {
            return Classify::Extra;
        }
        if regex.is_match(&file_path.to_lowercase()) {
            return Classify::Match;
        }
        Classify::Skip
    };
    let (walked, zip_paths) = collect_media_files_from_roots(vec![root], excluded, &classify);
    for f in walked {
        files.push(f);
    }

    if expand_zips {
        for zip_path in zip_paths {
            match list_zip_image_entries(&zip_path, extensions) {
                Ok(entries) => {
                    for e in entries {
                        files.push(e.virtual_path);
                    }
                }
                Err(sk) => skipped.push(sk),
            }
        }
    }

    Ok(ZipGalleryFiles { files, skipped })
}

// ---------------------------------------------------------------------------
// Per-entry readers used by `GET /api/get-file` — a port of `isVirtualZipPath`
// + `parseVirtualZipPath` + `readZipEntryBuffer` from `zipVirtualPath.ts` /
// `zipGallery.ts`. Unlike `list_zip_image_entries` (central directory only),
// `read_zip_entry_buffer` decompresses a single entry's bytes.
// ---------------------------------------------------------------------------

/// `isVirtualZipPath(filePath)`: true only for a `something.zip!/entry` path.
/// `idx <= 0` is rejected so a leading separator, or an ordinary folder that
/// merely contains `!` (e.g. `Back Out Again!/01.jpg`), is not a zip path.
pub fn is_virtual_zip_path(file_path: &str) -> bool {
    let idx = match file_path.find(ZIP_VIRTUAL_SEP) {
        Some(i) => i,
        None => return false,
    };
    if idx == 0 {
        return false;
    }
    file_path[..idx]
        .replace('\\', "/")
        .to_lowercase()
        .ends_with(".zip")
}

/// Result of `parseVirtualZipPath` — the archive path and the normalized entry.
pub struct ParsedVirtualZip {
    pub zip_path: String,
    pub entry_name: String,
}

/// `parseVirtualZipPath(filePath)` (the `zipVirtualPath.ts` variant used by
/// `readZipEntryBuffer`): split at `!/`, `normalizeMediaPath` the archive path
/// and `normalizeZipEntryName` the entry, then reject unless the archive is a
/// `.zip` and the entry name is safe.
pub fn parse_virtual_zip_path(file_path: &str) -> Option<ParsedVirtualZip> {
    if !is_virtual_zip_path(file_path) {
        return None;
    }
    let idx = file_path.find(ZIP_VIRTUAL_SEP)?;
    if idx == 0 {
        return None;
    }
    let zip_path = normalize_media_path(&file_path[..idx]);
    let entry_name = normalize_zip_entry_name(&file_path[idx + ZIP_VIRTUAL_SEP.len()..]);
    if zip_path.is_empty()
        || !is_zip_file_path(&zip_path)
        || entry_name.is_empty()
        || !is_safe_zip_entry_name(&entry_name)
    {
        return None;
    }
    Some(ParsedVirtualZip {
        zip_path,
        entry_name,
    })
}

/// A single zip entry's decompressed bytes plus the metadata `get-file` needs
/// for its ETag. The returned `entry_name` is the parsed/normalized name, and
/// `buffer.len()` is the `filesize` (matching Node's `buffer.length`).
pub struct ZipEntryBuffer {
    pub buffer: Vec<u8>,
    pub entry_name: String,
    pub zip_mtime_ms: u128,
}

/// `readZipEntryBuffer(virtualPath)`: `None` on any failure (missing archive,
/// not a file, missing/dir/encrypted entry, entry over the uncompressed cap, or
/// a read error), exactly as the Node reader returns `null`.
pub fn read_zip_entry_buffer(virtual_path: &str) -> Option<ZipEntryBuffer> {
    let parsed = parse_virtual_zip_path(virtual_path)?;

    let meta = fs::metadata(&parsed.zip_path).ok()?;
    if !meta.is_file() {
        return None;
    }
    // `zipStats.mtimeMs` as whole milliseconds since the epoch.
    let zip_mtime_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis())
        .unwrap_or(0);

    let file = fs::File::open(&parsed.zip_path).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;

    // `zip.entry(entryName)` (exact stored-name match), then the
    // `normalizeZipEntryName(item.name) === entryName` fallback scan — both over
    // the central directory (`by_index_raw`), with no decompression yet.
    let mut matched: Option<(usize, bool, bool, u64)> = None;
    let mut fallback: Option<(usize, bool, bool, u64)> = None;
    for i in 0..archive.len() {
        let raw = archive.by_index_raw(i).ok()?;
        let name = raw.name().to_string();
        let info = (i, raw.is_dir(), raw.encrypted(), raw.size());
        if name == parsed.entry_name {
            matched = Some(info);
            break;
        }
        if fallback.is_none() && normalize_zip_entry_name(&name) == parsed.entry_name {
            fallback = Some(info);
        }
    }
    let (index, is_dir, encrypted, size) = matched.or(fallback)?;

    // `!entry || entry.isDirectory || isEncryptedZipEntry(entry)` → null.
    if is_dir || encrypted {
        return None;
    }
    // `Number(entry.size) || 0 > MAX_ENTRY_UNCOMPRESSED_BYTES` → null.
    if size > MAX_ENTRY_UNCOMPRESSED_BYTES {
        return None;
    }

    let mut entry = archive.by_index(index).ok()?;
    let mut buffer = Vec::with_capacity(size as usize);
    std::io::Read::read_to_end(&mut entry, &mut buffer).ok()?;

    Some(ZipEntryBuffer {
        buffer,
        entry_name: parsed.entry_name,
        zip_mtime_ms,
    })
}

/// `zipEntryExists(filePath)` (zipGallery.ts): whether a virtual-zip path points
/// at a real, non-directory, non-encrypted entry inside an existing `.zip`.
/// Returns `false` on any failure, exactly as the Node helper returns `false`
/// (`parseVirtualZipPath` null, `fs.access(F_OK)` failure, missing/dir/encrypted
/// entry, or an archive-open error). Unlike `read_zip_entry_buffer` there is no
/// uncompressed-size cap and no decompression — only a central-directory lookup.
pub fn zip_entry_exists(virtual_path: &str) -> bool {
    let parsed = match parse_virtual_zip_path(virtual_path) {
        Some(p) => p,
        None => return false,
    };
    // `await fs.promises.access(zipPath, fs.constants.F_OK)` — the archive must exist.
    if fs::metadata(&parsed.zip_path).is_err() {
        return false;
    }
    let file = match fs::File::open(&parsed.zip_path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut archive = match zip::ZipArchive::new(file) {
        Ok(a) => a,
        Err(_) => return false,
    };
    // `zip.entry(entryName)` (exact stored-name match), then the
    // `normalizeZipEntryName(item.name) === entryName` fallback scan.
    let mut matched: Option<(bool, bool)> = None;
    let mut fallback: Option<(bool, bool)> = None;
    for i in 0..archive.len() {
        let raw = match archive.by_index_raw(i) {
            Ok(r) => r,
            Err(_) => return false,
        };
        let name = raw.name().to_string();
        let info = (raw.is_dir(), raw.encrypted());
        if name == parsed.entry_name {
            matched = Some(info);
            break;
        }
        if fallback.is_none() && normalize_zip_entry_name(&name) == parsed.entry_name {
            fallback = Some(info);
        }
    }
    // `Boolean(hit && !hit.isDirectory && !isEncryptedZipEntry(hit))`.
    match matched.or(fallback) {
        Some((is_dir, encrypted)) => !is_dir && !encrypted,
        None => false,
    }
}

/// `getZipEntryInfo(virtualPath)?.filesize` — the uncompressed size of a
/// virtual-zip entry (the only field `ensureMediaMetadataBulk` consumes), or
/// `None` on any failure. Mirrors `getZipEntryInfo`: `parseVirtualZipPath` must
/// succeed, the archive must exist, the entry must resolve (exact stored-name
/// match, then `normalizeZipEntryName` fallback) and be a non-directory,
/// non-encrypted entry, and `Number(entry.size) || 0` must be `> 0` and
/// `<= MAX_ENTRY_UNCOMPRESSED_BYTES`. No decompression — a central-directory
/// lookup only.
pub fn get_zip_entry_size(virtual_path: &str) -> Option<u64> {
    let parsed = parse_virtual_zip_path(virtual_path)?;
    // `await fs.promises.access(zipPath, fs.constants.F_OK)`.
    fs::metadata(&parsed.zip_path).ok()?;
    let file = fs::File::open(&parsed.zip_path).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;

    let mut matched: Option<(bool, bool, u64)> = None;
    let mut fallback: Option<(bool, bool, u64)> = None;
    for i in 0..archive.len() {
        let raw = archive.by_index_raw(i).ok()?;
        let name = raw.name().to_string();
        let info = (raw.is_dir(), raw.encrypted(), raw.size());
        if name == parsed.entry_name {
            matched = Some(info);
            break;
        }
        if fallback.is_none() && normalize_zip_entry_name(&name) == parsed.entry_name {
            fallback = Some(info);
        }
    }

    let (is_dir, encrypted, size) = matched.or(fallback)?;
    // `!entry || entry.isDirectory || isEncryptedZipEntry(entry)` → null.
    if is_dir || encrypted {
        return None;
    }
    // `filesize <= 0 || filesize > MAX_ENTRY_UNCOMPRESSED_BYTES` → null.
    // (`size` is an unsigned u64, so the `<= 0` branch reduces to `== 0`.)
    if size == 0 || size > MAX_ENTRY_UNCOMPRESSED_BYTES {
        return None;
    }
    Some(size)
}

/// The full `getZipEntryInfo(virtualPath)` return (what `addMediaToDb` consumes
/// for a virtual-zip add): `{ zipPath, basename, ext, filesize }`, or `None` on
/// any failure, with the same gating as `get_zip_entry_size`. `basename` is
/// `path.posix.basename(entryName)` and `ext` is `path.posix.extname(basename)`
/// (the entry name is already `/`-separated after `normalizeZipEntryName`).
pub struct ZipEntryInfo {
    pub zip_path: String,
    pub basename: String,
    pub ext: String,
    pub filesize: u64,
}

pub fn get_zip_entry_info(virtual_path: &str) -> Option<ZipEntryInfo> {
    let parsed = parse_virtual_zip_path(virtual_path)?;
    let filesize = get_zip_entry_size(virtual_path)?;
    let basename = posix_basename(&parsed.entry_name).to_string();
    let ext = posix_extname(&basename);
    Some(ZipEntryInfo {
        zip_path: parsed.zip_path,
        basename,
        ext,
        filesize,
    })
}

/// `path.posix.extname(base)`: the final `.`-extension *with* the dot and in the
/// original case (unlike `entry_extension`, which strips the dot and
/// lowercases), empty for a leading-dot name (`.gitignore`) or no dot at all.
fn posix_extname(base: &str) -> String {
    match base.rfind('.') {
        Some(i) if i > 0 => base[i..].to_string(),
        _ => String::new(),
    }
}
