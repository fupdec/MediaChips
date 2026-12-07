//! Recursive directory size — a port of `getDirectorySize` from
//! `api/services/directorySize.ts` for the Windows path the backend runs on.
//!
//! Node prefers the OS `du -sk` tool, but only on non-Windows
//! (`if (process.platform === 'win32') return null`); on Windows it always falls
//! through to the manual walk that sums every regular file's `stat().size`. This
//! backend targets Windows, so only that walk is ported.
//!
//! The walk mirrors Node's `readdir(..., {withFileTypes: true})` traversal: it
//! recurses into real subdirectories and sums real files, and — because a
//! `Dirent` for a symlink reports neither `isDirectory()` nor `isFile()` — it
//! skips symlinks entirely (it never follows them). A directory that cannot be
//! read contributes nothing (Node swallows the `readdir` rejection), and a file
//! whose metadata cannot be read counts as `0` (Node's per-file `catch`).

use std::fs;
use std::path::Path;

/// `getDirectorySize(directory)`: total bytes of every regular file under
/// `directory`, recursively. A missing path (or empty string) yields `0`, exactly
/// like Node's `if (!directory || !existsSync(directory)) return 0`.
pub fn get_directory_size(directory: &Path) -> u64 {
    if directory.as_os_str().is_empty() || !directory.exists() {
        return 0;
    }

    let mut total: u64 = 0;
    // A LIFO stack of directories still to visit (the concurrency/order of the
    // Node walk is irrelevant to a plain sum).
    let mut pending: Vec<std::path::PathBuf> = vec![directory.to_path_buf()];

    while let Some(dir) = pending.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            // `listDir(...).catch(() => [])` — an unreadable directory is skipped.
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            // `entry.isDirectory()` / `entry.isFile()` read the dirent's own type,
            // so a symlink (neither) is skipped without being followed.
            let file_type = match entry.file_type() {
                Ok(t) => t,
                Err(_) => continue,
            };
            if file_type.is_dir() {
                pending.push(entry.path());
            } else if file_type.is_file() {
                // `statPath(filePath).size`, with a per-file `catch` → `0`.
                total += entry.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }

    total
}
