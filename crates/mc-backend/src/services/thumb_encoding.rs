//! `thumbEncoding` — a faithful port of `api/services/thumbEncoding.ts`, backing
//! the filesystem reads in `getThumbs` (`POST /api/Media/thumbs`) and
//! `Tag.getThumbs`.
//!
//! The only side effect is reading image files from disk; each existing file is
//! returned as a `data:image/jpeg;base64,<bytes>` URL. The MIME is hard-coded to
//! `image/jpeg` exactly as Node does (it never sniffs the real format), and the
//! base64 is standard RFC 4648 with padding — byte-for-byte what Node's
//! `Buffer.toString('base64')` emits.

use std::path::Path;

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 (RFC 4648) with `=` padding — matches
/// `Buffer.from(bytes).toString('base64')`.
pub fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut chunks = input.chunks_exact(3);
    for chunk in &mut chunks {
        let n = ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | (chunk[2] as u32);
        out.push(B64[((n >> 18) & 63) as usize] as char);
        out.push(B64[((n >> 12) & 63) as usize] as char);
        out.push(B64[((n >> 6) & 63) as usize] as char);
        out.push(B64[(n & 63) as usize] as char);
    }
    let rem = chunks.remainder();
    match rem.len() {
        1 => {
            let n = (rem[0] as u32) << 16;
            out.push(B64[((n >> 18) & 63) as usize] as char);
            out.push(B64[((n >> 12) & 63) as usize] as char);
            out.push('=');
            out.push('=');
        }
        2 => {
            let n = ((rem[0] as u32) << 16) | ((rem[1] as u32) << 8);
            out.push(B64[((n >> 18) & 63) as usize] as char);
            out.push(B64[((n >> 12) & 63) as usize] as char);
            out.push(B64[((n >> 6) & 63) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

/// `readImageAsDataUrl`: read the file and wrap it as a JPEG data URL, or `None`
/// if the read fails (the Node `try/catch` returns null). An empty file yields
/// `data:image/jpeg;base64,` (an empty payload), still `Some`.
pub fn read_image_as_data_url(file_path: &Path) -> Option<String> {
    match std::fs::read(file_path) {
        Ok(bytes) => Some(format!("data:image/jpeg;base64,{}", base64_encode(&bytes))),
        Err(_) => None,
    }
}

/// `readFirstExistingImageDataUrl(baseDir, id, subfolders, fileName)`.
///
/// Tries each subfolder in order; the **first existing** `baseDir/<sub>/<fileName>`
/// wins — Node commits to it (`await fs.access` then `return readImageAsDataUrl`),
/// so if that file exists but cannot be read the result is `None` and later
/// subfolders are **not** tried. `Path::exists()` mirrors `fs.access` (F_OK:
/// existence only, true for directories too), and a failed read of a directory or
/// unreadable file mirrors the `readImageAsDataUrl` catch → null.
pub fn read_first_existing_image_data_url(
    base_dir: &Path,
    file_name: &str,
    subfolders: &[&str],
) -> Option<String> {
    for sub in subfolders {
        let file_path = base_dir.join(sub).join(file_name);
        if file_path.exists() {
            return read_image_as_data_url(&file_path);
        }
    }
    None
}
