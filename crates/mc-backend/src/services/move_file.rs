//! Port of the rename slice of `app/tasks/moveFile.ts` used by
//! `POST /api/Task/renameFile`: `prepareRename`, `checkRenameDiskSpace` and
//! `moveFile` (the HTTP rename path never passes an `onProgress` handler, so the
//! streaming-copy progress callbacks collapse to a plain copy).

use std::fs;

use crate::paths::{win32_basename, win32_dirname, win32_normalize};

/// `ERROR_CODES`.
pub mod codes {
    pub const NOT_FOUND: &str = "NOT_FOUND";
    pub const EXISTS: &str = "EXISTS";
    pub const NO_SPACE: &str = "NO_SPACE";
    pub const ACCESS_DENIED: &str = "ACCESS_DENIED";
    pub const DB_NOT_FOUND: &str = "DB_NOT_FOUND";
    pub const UNKNOWN: &str = "UNKNOWN";
}

/// `DiskSpaceError` (rename variant: no `root`).
pub struct DiskSpaceError {
    pub required: u64,
    pub available: u64,
}

/// A thrown `MoveFileError`: `{ message, code, required?, available? }`.
pub struct MoveError {
    pub code: String,
    pub message: String,
    pub required: Option<u64>,
    pub available: Option<u64>,
}

/// `PreparedRenameItem` — only the fields the `renameFile` controller reads.
pub struct PreparedRename {
    pub file_name: String,
    pub folder: String,
    /// `Some(code)` ⇒ `prepared.error` with that `code` (the message the
    /// controller sends is the code string itself).
    pub error_code: Option<String>,
    /// `prepared.skip === true`.
    pub skip: bool,
    pub size: Option<u64>,
    pub cross_device: bool,
    pub new_path: String,
    pub old_path: String,
}

/// `path.resolve(p)` for the single-argument case: an absolute path normalizes to
/// itself; a relative one is joined onto `process.cwd()` first.
fn resolve(p: &str) -> String {
    if is_absolute(p) {
        win32_normalize(p)
    } else {
        match std::env::current_dir() {
            Ok(cwd) => win32_normalize(&format!("{}{}{}", cwd.to_string_lossy(), std::path::MAIN_SEPARATOR, p)),
            Err(_) => win32_normalize(p),
        }
    }
}

fn is_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return b.len() >= 3 && (b[2] == b'\\' || b[2] == b'/');
    }
    p.starts_with('\\') || p.starts_with('/')
}

/// The volume identity used for the cross-device heuristic: the uppercased drive
/// letter (`C:` → `Some('C')`). `None` for UNC / rootless paths, which fall back
/// to a same-device assumption — `moveFile`'s rename→EXDEV fallback still copies
/// correctly if that guess is wrong.
fn drive_letter(p: &str) -> Option<char> {
    let b = p.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        Some((b[0] as char).to_ascii_uppercase())
    } else {
        None
    }
}

/// `isCrossDevice(src, dst)`: creates the destination directory (like Node's
/// `fs.mkdir(destDir, {recursive:true})`) and compares the two volumes.
fn is_cross_device(src: &str, dst: &str) -> bool {
    let dest_dir = win32_dirname(dst);
    let _ = fs::create_dir_all(&dest_dir);
    match (drive_letter(src), drive_letter(dst)) {
        (Some(a), Some(b)) => a != b,
        // Unknown volume on either side → assume same device (false). Node's
        // precise `stat().dev` check can't be matched without unstable APIs, and
        // `moveFile` falls back to copy+delete on an actual EXDEV anyway.
        _ => false,
    }
}

/// `getFreeDiskSpace(targetPath)` → bytes available to the caller, or `None`.
#[cfg(windows)]
pub(crate) fn get_free_disk_space(target_path: &str) -> Option<u64> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            lp_directory_name: *const u16,
            lp_free_bytes_available_to_caller: *mut u64,
            lp_total_number_of_bytes: *mut u64,
            lp_total_number_of_free_bytes: *mut u64,
        ) -> i32;
    }

    // `stat(targetPath).isDirectory() ? targetPath : path.dirname(targetPath)`.
    let dir = match fs::metadata(target_path) {
        Ok(m) if m.is_dir() => target_path.to_string(),
        _ => win32_dirname(target_path),
    };
    let wide: Vec<u16> = OsStr::new(&dir).encode_wide().chain(std::iter::once(0)).collect();
    let mut free_avail: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free_avail,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        Some(free_avail)
    } else {
        None
    }
}

#[cfg(not(windows))]
pub(crate) fn get_free_disk_space(_target_path: &str) -> Option<u64> {
    // `statfs` is not wired up off-Windows; Node returns `null` on failure and
    // simply skips the NO_SPACE guard, which is the same observable behaviour.
    None
}

/// `prepareRename(oldPath, newPath)`.
pub fn prepare_rename(old_path: &str, new_path: &str) -> PreparedRename {
    let file_name = win32_basename(new_path);
    let folder = win32_dirname(new_path);

    // `fs.stat(oldPath).catch(() => null)`.
    let source_meta = fs::metadata(old_path).ok();
    let source_meta = match source_meta {
        None => {
            return PreparedRename {
                file_name,
                folder,
                error_code: Some(codes::NOT_FOUND.to_string()),
                skip: false,
                size: None,
                cross_device: false,
                new_path: new_path.to_string(),
                old_path: old_path.to_string(),
            }
        }
        Some(m) => m,
    };

    // `path.resolve(oldPath) === path.resolve(newPath)`.
    if resolve(old_path) == resolve(new_path) {
        return PreparedRename {
            file_name,
            folder,
            error_code: None,
            skip: true,
            size: Some(source_meta.len()),
            cross_device: false,
            new_path: new_path.to_string(),
            old_path: old_path.to_string(),
        };
    }

    // `fs.stat(newPath).catch(() => null)`.
    if fs::metadata(new_path).is_ok() {
        return PreparedRename {
            file_name,
            folder,
            error_code: Some(codes::EXISTS.to_string()),
            skip: false,
            size: None,
            cross_device: false,
            new_path: new_path.to_string(),
            old_path: old_path.to_string(),
        };
    }

    let size = source_meta.len();
    let cross_device = is_cross_device(old_path, new_path);

    PreparedRename {
        file_name,
        folder,
        error_code: None,
        skip: false,
        size: Some(size),
        cross_device,
        new_path: new_path.to_string(),
        old_path: old_path.to_string(),
    }
}

/// `checkRenameDiskSpace(prepared)`.
pub fn check_rename_disk_space(prepared: &PreparedRename) -> Option<DiskSpaceError> {
    if !prepared.cross_device {
        return None;
    }
    let size = prepared.size?;
    if prepared.new_path.is_empty() {
        return None;
    }
    let free = get_free_disk_space(&prepared.new_path)?;
    if free < size {
        Some(DiskSpaceError {
            required: size,
            available: free,
        })
    } else {
        None
    }
}

/// `copyFileWithProgress` + `fs.unlink(source)`: streams in 64 KiB chunks (the
/// Node read-stream highWaterMark), reporting `(transferred, size)` per chunk and
/// a final `(size, size)`.
fn copy_then_unlink(src: &str, dst: &str, on_progress: &mut dyn FnMut(u64, u64)) -> Result<(), MoveError> {
    copy_with_progress(src, dst, on_progress).map_err(|e| MoveError {
        code: codes::UNKNOWN.to_string(),
        message: if e.to_string().is_empty() {
            "Move failed".to_string()
        } else {
            e.to_string()
        },
        required: None,
        available: None,
    })?;
    fs::remove_file(src).map_err(|e| MoveError {
        code: codes::UNKNOWN.to_string(),
        message: if e.to_string().is_empty() {
            "Move failed".to_string()
        } else {
            e.to_string()
        },
        required: None,
        available: None,
    })?;
    Ok(())
}

fn copy_with_progress(src: &str, dst: &str, on_progress: &mut dyn FnMut(u64, u64)) -> std::io::Result<()> {
    use std::io::{Read, Write};
    let size = fs::metadata(src)?.len();
    let mut reader = fs::File::open(src)?;
    let mut writer = fs::File::create(dst)?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut transferred: u64 = 0;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n])?;
        transferred += n as u64;
        on_progress(transferred, size);
    }
    writer.flush()?;
    drop(writer);
    on_progress(size, size);
    Ok(())
}

/// True when the rename failed because source and destination are on different
/// volumes (Node surfaces this as `EXDEV`).
fn is_cross_device_error(e: &std::io::Error) -> bool {
    // Windows `ERROR_NOT_SAME_DEVICE` = 17; Unix `EXDEV` = 18.
    #[cfg(windows)]
    {
        e.raw_os_error() == Some(17)
    }
    #[cfg(not(windows))]
    {
        e.raw_os_error() == Some(18)
    }
}

/// `moveFile(sourcePath, destinationPath)` — the rename path (no `onProgress`).
pub fn move_file(source_path: &str, destination_path: &str) -> Result<(), MoveError> {
    move_file_with_progress(source_path, destination_path, &mut |_, _| {})
}

/// `moveFile(sourcePath, destinationPath, onProgress)`.
pub fn move_file_with_progress(
    source_path: &str,
    destination_path: &str,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<(), MoveError> {
    if fs::metadata(source_path).is_err() {
        return Err(MoveError {
            code: codes::NOT_FOUND.to_string(),
            message: "Source file not found".to_string(),
            required: None,
            available: None,
        });
    }
    if fs::metadata(destination_path).is_ok() {
        return Err(MoveError {
            code: codes::EXISTS.to_string(),
            message: "Destination file already exists".to_string(),
            required: None,
            available: None,
        });
    }

    let dest_dir = win32_dirname(destination_path);
    let _ = fs::create_dir_all(&dest_dir);

    let cross_device = is_cross_device(source_path, destination_path);

    if cross_device {
        let file_size = fs::metadata(source_path).map(|m| m.len()).unwrap_or(0);
        if let Some(free) = get_free_disk_space(destination_path) {
            if free < file_size {
                return Err(MoveError {
                    code: codes::NO_SPACE.to_string(),
                    message: "Not enough disk space".to_string(),
                    required: Some(file_size),
                    available: Some(free),
                });
            }
        }
        return copy_then_unlink(source_path, destination_path, on_progress);
    }

    match fs::rename(source_path, destination_path) {
        Ok(()) => {
            let size = fs::metadata(destination_path).map(|m| m.len()).unwrap_or(0);
            on_progress(size, size);
            Ok(())
        }
        Err(e) => {
            if is_cross_device_error(&e) {
                let file_size = fs::metadata(source_path).map(|m| m.len()).unwrap_or(0);
                if let Some(free) = get_free_disk_space(destination_path) {
                    if free < file_size {
                        return Err(MoveError {
                            code: codes::NO_SPACE.to_string(),
                            message: "Not enough disk space".to_string(),
                            required: Some(file_size),
                            available: Some(free),
                        });
                    }
                }
                return copy_then_unlink(source_path, destination_path, on_progress);
            }
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                return Err(MoveError {
                    code: codes::ACCESS_DENIED.to_string(),
                    message: "Access denied".to_string(),
                    required: None,
                    available: None,
                });
            }
            let msg = e.to_string();
            Err(MoveError {
                code: codes::UNKNOWN.to_string(),
                message: if msg.is_empty() { "Move failed".to_string() } else { msg },
                required: None,
                available: None,
            })
        }
    }
}

/// `PreparedMoveItem` (batch `move` over the `/moving` socket).
pub struct PreparedMoveItem {
    /// `item.id` exactly as the client sent it (echoed back verbatim).
    pub id: Option<serde_json::Value>,
    pub file_name: Option<String>,
    pub folder: Option<String>,
    pub old_path: Option<String>,
    pub new_path: Option<String>,
    pub error_code: Option<&'static str>,
    pub skip: bool,
    pub size: Option<u64>,
    pub cross_device: bool,
}

/// `{ prepared, totalBytes, bytesNeedingCopy }`.
pub struct PreparedMoveBatch {
    pub prepared: Vec<PreparedMoveItem>,
    pub total_bytes: u64,
    pub bytes_needing_copy: u64,
}

/// `Number(value)` → a whole media id, `None` for NaN / fractional ids (which
/// `findById` never matches).
pub(crate) fn js_number_id(v: &serde_json::Value) -> Option<i64> {
    use serde_json::Value;
    let n = match v {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => {
            let t = crate::paths::js_trim(s);
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().ok()?
            }
        }
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::Null => 0.0,
        _ => return None,
    };
    if n.is_finite() && n.fract() == 0.0 {
        Some(n as i64)
    } else {
        None
    }
}

/// `prepareMoveItems(db, items)` — `items` are `(id, folder)` pairs.
pub fn prepare_move_items(
    conn: &rusqlite::Connection,
    items: &[(Option<serde_json::Value>, Option<String>)],
) -> Result<PreparedMoveBatch, ()> {
    let mut prepared = Vec::with_capacity(items.len());
    let mut total_bytes: u64 = 0;
    let mut bytes_needing_copy: u64 = 0;

    for (id, folder) in items {
        let media = id
            .as_ref()
            .and_then(js_number_id)
            .and_then(|n| crate::repositories::media::find_by_id(conn, n).ok().flatten());
        let media = match media {
            Some(m) => m,
            None => {
                prepared.push(PreparedMoveItem {
                    id: id.clone(),
                    file_name: None,
                    folder: None,
                    old_path: None,
                    new_path: None,
                    error_code: Some(codes::DB_NOT_FOUND),
                    skip: false,
                    size: None,
                    cross_device: false,
                });
                continue;
            }
        };

        let old_path = match media.get("path") {
            Some(serde_json::Value::String(s)) => s.clone(),
            Some(serde_json::Value::Null) | None => String::new(),
            Some(other) => other.to_string(),
        };
        let file_name = win32_basename(&old_path);
        // `path.join(item.folder, fileName)` throws for a non-string folder.
        let Some(folder) = folder.as_ref() else { return Err(()) };
        let new_path = crate::paths::win32_join(&[folder.as_str(), file_name.as_str()]);
        let mut item = PreparedMoveItem {
            id: id.clone(),
            file_name: Some(file_name),
            folder: Some(folder.clone()),
            old_path: Some(old_path.clone()),
            new_path: Some(new_path.clone()),
            error_code: None,
            skip: false,
            size: None,
            cross_device: false,
        };

        let source = match fs::metadata(&old_path) {
            Ok(m) => m,
            Err(_) => {
                item.error_code = Some(codes::NOT_FOUND);
                prepared.push(item);
                continue;
            }
        };

        if resolve(&old_path) == resolve(&new_path) {
            item.skip = true;
            item.size = Some(source.len());
            prepared.push(item);
            continue;
        }

        if fs::metadata(&new_path).is_ok() {
            item.error_code = Some(codes::EXISTS);
            prepared.push(item);
            continue;
        }

        let size = source.len();
        total_bytes += size;
        let cross = is_cross_device(&old_path, &new_path);
        if cross {
            bytes_needing_copy += size;
        }
        item.size = Some(size);
        item.cross_device = cross;
        prepared.push(item);
    }

    Ok(PreparedMoveBatch {
        prepared,
        total_bytes,
        bytes_needing_copy,
    })
}

/// `path.win32.parse(p).root`.
fn win32_root(p: &str) -> String {
    let b = p.as_bytes();
    let is_sep = |c: u8| c == b'\\' || c == b'/';
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        if b.len() >= 3 && is_sep(b[2]) {
            return p[..3].to_string();
        }
        return p[..2].to_string();
    }
    if !b.is_empty() && is_sep(b[0]) {
        if b.len() >= 2 && is_sep(b[1]) {
            // UNC: `\\server\share\`.
            let mut seps = 0;
            for (i, &c) in b.iter().enumerate().skip(2) {
                if is_sep(c) {
                    seps += 1;
                    if seps == 2 {
                        return p[..=i].to_string();
                    }
                }
            }
            return p.to_string();
        }
        return p[..1].to_string();
    }
    String::new()
}

/// `checkBatchDiskSpace(prepared, bytesNeedingCopy)` (the `root` field is never
/// sent over the socket).
pub fn check_batch_disk_space(prepared: &[PreparedMoveItem], bytes_needing_copy: u64) -> Option<DiskSpaceError> {
    if bytes_needing_copy == 0 {
        return None;
    }
    let mut by_root: Vec<(String, u64)> = Vec::new();
    for item in prepared {
        if !item.cross_device || item.error_code.is_some() {
            continue;
        }
        let (Some(new_path), Some(size)) = (item.new_path.as_deref(), item.size) else {
            continue;
        };
        if new_path.is_empty() {
            continue;
        }
        let root = win32_root(new_path);
        match by_root.iter_mut().find(|(r, _)| *r == root) {
            Some(entry) => entry.1 += size,
            None => by_root.push((root, size)),
        }
    }
    for (root, required) in by_root {
        let sample = prepared.iter().find_map(|e| {
            e.new_path
                .as_deref()
                .filter(|p| !p.is_empty() && win32_root(p) == root)
        });
        let Some(sample) = sample else { continue };
        if let Some(free) = get_free_disk_space(sample) {
            if free < required {
                return Some(DiskSpaceError {
                    required,
                    available: free,
                });
            }
        }
    }
    None
}

/// `estimateSeconds(totalBytes, bytesNeedingCopy)`.
pub fn estimate_seconds(total_bytes: u64, bytes_needing_copy: u64) -> u64 {
    let rename_bytes = total_bytes as f64 - bytes_needing_copy as f64;
    let copy_speed = 80.0 * 1024.0 * 1024.0;
    let copy_seconds = bytes_needing_copy as f64 / copy_speed;
    let rename_seconds = if rename_bytes > 0.0 {
        (rename_bytes / (5.0 * 1024.0 * 1024.0 * 1024.0)).ceil().min(2.0)
    } else {
        0.0
    };
    (copy_seconds + rename_seconds).ceil().max(1.0) as u64
}
