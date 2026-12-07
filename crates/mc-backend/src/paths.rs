//! Path normalization foundation — a faithful port of the Node helpers the data
//! API relies on when it canonicalizes user-facing paths:
//!
//!   * `api/utils/normalizeUserPath.ts`  — `normalizeUserPath` / `normalizeMediaPath`
//!   * `api/utils/watcherFolderPaths.ts` — `buildFolderPathLikePatterns`
//!
//! `normalizeMediaPath` is `path.win32.normalize` followed by Unicode NFC. On
//! Windows the Node backend's `path` module *is* `path.win32`, so this module
//! reproduces Node's own win32 `normalize` / `resolve` algorithms (see
//! `lib/path.js`). Those algorithms index the input by UTF-16 code unit, so we
//! operate on `Vec<u16>` to stay byte-for-byte faithful even for astral
//! characters; the only structural characters (`/ \ . :`, `A`-`Z`/`a`-`z`) are
//! ASCII, so slice boundaries never split a surrogate pair.
//!
//! Unlike ICU locale collation (which depends on the runtime's resolved locale
//! and is therefore *not* reproduced here), `path.win32.normalize` is a pure,
//! deterministic string algorithm. `path.resolve` reads `process.cwd()` only for
//! *relative* inputs; the folder paths stored by MediaChips are always absolute
//! device-rooted paths, for which `resolve` never consults the cwd — so the
//! result is deterministic and matches the Node backend regardless of the two
//! processes' working directories. The cwd-dependent branches are still
//! reproduced structurally for completeness.

use unicode_normalization::UnicodeNormalization;

// Character codes, as Node's `lib/path.js` names them.
const DOT: u16 = 46; // '.'
const FWD: u16 = 47; // '/'
const BACK: u16 = 92; // '\'
const COLON: u16 = 58; // ':'

fn is_path_sep(c: u16) -> bool {
    c == FWD || c == BACK
}

fn is_posix_path_sep(c: u16) -> bool {
    c == FWD
}

fn is_windows_device_root(c: u16) -> bool {
    (65..=90).contains(&c) || (97..=122).contains(&c) // A-Z or a-z
}

/// Unicode NFC, matching JS `String.prototype.normalize('NFC')`.
fn nfc(s: &str) -> String {
    s.nfc().collect()
}

/// ECMAScript `String.prototype.trim`: the WhiteSpace + LineTerminator set.
/// This differs from Rust's `char::is_whitespace`: JS excludes U+0085 (NEL) and
/// includes U+FEFF (BOM / ZERO WIDTH NO-BREAK SPACE).
pub fn is_js_whitespace(c: char) -> bool {
    let u = c as u32;
    matches!(
        u,
        0x0009 | 0x000A | 0x000B | 0x000C | 0x000D | 0x0020 | 0x00A0 | 0x1680 |
        0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000 | 0xFEFF
    ) || (0x2000..=0x200A).contains(&u)
}

pub fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

/// Node `normalizeString(path, allowAboveRoot, separator, isPathSeparator)` for
/// the win32 case (`separator = '\\'`), operating on UTF-16 code units.
fn normalize_string(path: &[u16], allow_above_root: bool, separator: u16) -> Vec<u16> {
    let mut res: Vec<u16> = Vec::new();
    let mut last_segment_length: isize = 0;
    let mut last_slash: isize = -1;
    let mut dots: isize = 0;
    let mut code: u16 = 0;
    let len = path.len() as isize;

    let mut i: isize = 0;
    while i <= len {
        if i < len {
            code = path[i as usize];
        } else if is_path_sep(code) {
            break;
        } else {
            code = FWD;
        }

        if is_path_sep(code) {
            if last_slash == i - 1 || dots == 1 {
                // NOOP: an empty segment ("//") or a "." segment.
            } else if dots == 2 {
                let last_is_dotdot = res.len() >= 2
                    && last_segment_length == 2
                    && res[res.len() - 1] == DOT
                    && res[res.len() - 2] == DOT;
                if !last_is_dotdot {
                    if res.len() > 2 {
                        match res.iter().rposition(|&c| c == separator) {
                            None => {
                                res.clear();
                                last_segment_length = 0;
                            }
                            Some(last_slash_index) => {
                                res.truncate(last_slash_index);
                                let new_last = res
                                    .iter()
                                    .rposition(|&c| c == separator)
                                    .map(|x| x as isize)
                                    .unwrap_or(-1);
                                last_segment_length = res.len() as isize - 1 - new_last;
                            }
                        }
                        last_slash = i;
                        dots = 0;
                        i += 1;
                        continue;
                    } else if !res.is_empty() {
                        res.clear();
                        last_segment_length = 0;
                        last_slash = i;
                        dots = 0;
                        i += 1;
                        continue;
                    }
                }
                if allow_above_root {
                    if !res.is_empty() {
                        res.push(separator);
                    }
                    res.push(DOT);
                    res.push(DOT);
                    last_segment_length = 2;
                }
            } else {
                if !res.is_empty() {
                    res.push(separator);
                }
                res.extend_from_slice(&path[(last_slash + 1) as usize..i as usize]);
                last_segment_length = i - last_slash - 1;
            }
            last_slash = i;
            dots = 0;
        } else if code == DOT && dots != -1 {
            dots += 1;
        } else {
            dots = -1;
        }
        i += 1;
    }
    res
}

/// Node `path.win32.normalize(path)`.
#[cfg_attr(not(windows), allow(unreachable_code, unused_variables, unused_mut))]
pub(crate) fn win32_normalize(path_str: &str) -> String {
    // Host `path` semantics: `path.posix` outside Windows (see `posix` below).
    #[cfg(not(windows))]
    return posix::normalize(path_str);
    let path: Vec<u16> = path_str.encode_utf16().collect();
    let len = path.len();
    if len == 0 {
        return ".".to_string();
    }
    let code = path[0];
    if len == 1 {
        return if is_posix_path_sep(code) {
            "\\".to_string()
        } else {
            path_str.to_string()
        };
    }

    let mut root_end: usize = 0;
    let mut device: Option<Vec<u16>> = None;
    let mut is_absolute = false;

    if is_path_sep(code) {
        is_absolute = true;
        if is_path_sep(path[1]) {
            // Possible UNC root.
            let mut j = 2usize;
            let mut last = j;
            while j < len && !is_path_sep(path[j]) {
                j += 1;
            }
            if j < len && j != last {
                let first_part = path[last..j].to_vec();
                last = j;
                while j < len && is_path_sep(path[j]) {
                    j += 1;
                }
                if j < len && j != last {
                    last = j;
                    while j < len && !is_path_sep(path[j]) {
                        j += 1;
                    }
                    if j == len {
                        // Whole input is a UNC root.
                        let mut out: Vec<u16> = vec![BACK, BACK];
                        out.extend_from_slice(&first_part);
                        out.push(BACK);
                        out.extend_from_slice(&path[last..]);
                        out.push(BACK);
                        return String::from_utf16_lossy(&out);
                    }
                    if j != last {
                        let mut d: Vec<u16> = vec![BACK, BACK];
                        d.extend_from_slice(&first_part);
                        d.push(BACK);
                        d.extend_from_slice(&path[last..j]);
                        device = Some(d);
                        root_end = j;
                    }
                }
            }
        } else {
            root_end = 1;
        }
    } else if is_windows_device_root(code) && path[1] == COLON {
        device = Some(path[0..2].to_vec());
        root_end = 2;
        if len > 2 && is_path_sep(path[2]) {
            is_absolute = true;
            root_end = 3;
        }
    }

    let mut tail: Vec<u16> = if root_end < len {
        normalize_string(&path[root_end..], !is_absolute, BACK)
    } else {
        Vec::new()
    };
    if tail.is_empty() && !is_absolute {
        tail = vec![DOT];
    }
    if !tail.is_empty() && is_path_sep(path[len - 1]) {
        tail.push(BACK);
    }

    let result: Vec<u16> = match device {
        None => {
            if is_absolute {
                let mut v = vec![BACK];
                v.extend_from_slice(&tail);
                v
            } else {
                tail
            }
        }
        Some(d) => {
            let mut v = d;
            if is_absolute {
                v.push(BACK);
            }
            v.extend_from_slice(&tail);
            v
        }
    };
    String::from_utf16_lossy(&result)
}

/// `process.cwd()` as UTF-16 (only consulted for relative inputs).
fn cwd_utf16() -> Vec<u16> {
    std::env::current_dir()
        .map(|p| p.to_string_lossy().encode_utf16().collect())
        .unwrap_or_default()
}

fn to_lower(units: &[u16]) -> String {
    String::from_utf16_lossy(units).to_lowercase()
}

/// Node `path.win32.resolve(...paths)`.
#[cfg_attr(not(windows), allow(unreachable_code, unused_variables, unused_mut))]
pub(crate) fn win32_resolve(args: &[&str]) -> String {
    // Host `path` semantics: `path.posix` outside Windows (see `posix` below).
    #[cfg(not(windows))]
    return posix::resolve(args);
    let mut resolved_device: Vec<u16> = Vec::new();
    let mut resolved_tail: Vec<u16> = Vec::new();
    let mut resolved_absolute = false;

    let mut i: isize = args.len() as isize - 1;
    while i >= -1 {
        let path_owned: Vec<u16>;
        if i >= 0 {
            let a = args[i as usize];
            if a.is_empty() {
                i -= 1;
                continue;
            }
            path_owned = a.encode_utf16().collect();
        } else if resolved_device.is_empty() {
            path_owned = cwd_utf16();
        } else {
            // Drive-specific cwd: we do not track per-drive `=C:` env vars, so
            // fall back to the process cwd, and if it is not on the resolved
            // drive, default to the drive root (`<device>\`).
            let cwd = cwd_utf16();
            if cwd.len() >= 3 && to_lower(&cwd[0..2]) != to_lower(&resolved_device) && cwd[2] == BACK
            {
                let mut v = resolved_device.clone();
                v.push(BACK);
                path_owned = v;
            } else {
                path_owned = cwd;
            }
        }

        let path = &path_owned[..];
        let len = path.len();
        let mut root_end: usize = 0;
        let mut device: Vec<u16> = Vec::new();
        let mut is_absolute = false;
        let code = if len > 0 { path[0] } else { 0 };

        if len == 1 {
            if is_path_sep(code) {
                root_end = 1;
                is_absolute = true;
            }
        } else if is_path_sep(code) {
            is_absolute = true;
            if is_path_sep(path[1]) {
                let mut j = 2usize;
                let mut last = j;
                while j < len && !is_path_sep(path[j]) {
                    j += 1;
                }
                if j < len && j != last {
                    let first_part = path[last..j].to_vec();
                    last = j;
                    while j < len && is_path_sep(path[j]) {
                        j += 1;
                    }
                    if j < len && j != last {
                        last = j;
                        while j < len && !is_path_sep(path[j]) {
                            j += 1;
                        }
                        if j == len {
                            let mut d: Vec<u16> = vec![BACK, BACK];
                            d.extend_from_slice(&first_part);
                            d.push(BACK);
                            d.extend_from_slice(&path[last..]);
                            device = d;
                            root_end = j;
                        } else if j != last {
                            let mut d: Vec<u16> = vec![BACK, BACK];
                            d.extend_from_slice(&first_part);
                            d.push(BACK);
                            d.extend_from_slice(&path[last..j]);
                            device = d;
                            root_end = j;
                        }
                    }
                }
            } else {
                root_end = 1;
            }
        } else if is_windows_device_root(code) && path[1] == COLON {
            device = path[0..2].to_vec();
            root_end = 2;
            if len > 2 && is_path_sep(path[2]) {
                is_absolute = true;
                root_end = 3;
            }
        }

        if !device.is_empty() {
            if !resolved_device.is_empty() {
                if to_lower(&device) != to_lower(&resolved_device) {
                    i -= 1;
                    continue;
                }
            } else {
                resolved_device = device.clone();
            }
        }

        if resolved_absolute {
            if !resolved_device.is_empty() {
                break;
            }
        } else {
            let mut nt: Vec<u16> = path[root_end..].to_vec();
            nt.push(BACK);
            nt.extend_from_slice(&resolved_tail);
            resolved_tail = nt;
            resolved_absolute = is_absolute;
            if is_absolute && !resolved_device.is_empty() {
                break;
            }
        }
        i -= 1;
    }

    let normalized_tail = normalize_string(&resolved_tail, !resolved_absolute, BACK);
    if resolved_absolute {
        let mut v = resolved_device.clone();
        v.push(BACK);
        v.extend_from_slice(&normalized_tail);
        String::from_utf16_lossy(&v)
    } else {
        let mut v = resolved_device.clone();
        v.extend_from_slice(&normalized_tail);
        let s = String::from_utf16_lossy(&v);
        if s.is_empty() {
            ".".to_string()
        } else {
            s
        }
    }
}

/// `String.prototype.slice(start, end)` over UTF-16 code units, with JS's
/// out-of-range clamping (indices beyond the string clamp to its length; a
/// start past end yields "").
fn js_slice_u16(units: &[u16], start: usize, end: usize) -> String {
    let len = units.len();
    let s = start.min(len);
    let e = end.min(len).max(s);
    String::from_utf16_lossy(&units[s..e])
}

/// Node `path.win32.isAbsolute(path)`.
#[cfg_attr(not(windows), allow(unreachable_code, unused_variables, unused_mut))]
pub fn win32_is_absolute(path_str: &str) -> bool {
    // Host `path` semantics: `path.posix` outside Windows (see `posix` below).
    #[cfg(not(windows))]
    return posix::is_absolute(path_str);
    let p: Vec<u16> = path_str.encode_utf16().collect();
    let len = p.len();
    if len == 0 {
        return false;
    }
    let code = p[0];
    is_path_sep(code)
        || (len > 2 && is_windows_device_root(code) && p[1] == COLON && is_path_sep(p[2]))
}

/// Node `path.win32.relative(from, to)`. Both arguments are first `resolve`d to
/// absolute paths; the common prefix is found case-insensitively (`toLowerCase`,
/// as Windows compares paths) while the emitted tail is sliced from the
/// original-case resolved `to`.
#[cfg_attr(not(windows), allow(unreachable_code, unused_variables, unused_mut))]
fn win32_relative(from: &str, to: &str) -> String {
    // Host `path` semantics: `path.posix` outside Windows (see `posix` below).
    #[cfg(not(windows))]
    return posix::relative(from, to);
    if from == to {
        return String::new();
    }
    let from_orig = win32_resolve(&[from]);
    let to_orig = win32_resolve(&[to]);
    if from_orig == to_orig {
        return String::new();
    }
    // Comparison copies are lowercased (JS `.toLowerCase()`); the output is
    // sliced from `to_orig` (original case) using indices computed on the
    // lowercased units — matching Node exactly.
    let from_lc: Vec<u16> = from_orig.to_lowercase().encode_utf16().collect();
    let to_lc: Vec<u16> = to_orig.to_lowercase().encode_utf16().collect();
    let to_orig_u: Vec<u16> = to_orig.encode_utf16().collect();
    if from_lc == to_lc {
        return String::new();
    }

    // Trim leading backslashes.
    let mut from_start = 0usize;
    while from_start < from_lc.len() && from_lc[from_start] == BACK {
        from_start += 1;
    }
    // Trim trailing backslashes (UNC paths only).
    let mut from_end = from_lc.len();
    while from_end.saturating_sub(1) > from_start && from_lc[from_end - 1] == BACK {
        from_end -= 1;
    }
    let from_len = from_end - from_start;

    let mut to_start = 0usize;
    while to_start < to_lc.len() && to_lc[to_start] == BACK {
        to_start += 1;
    }
    let mut to_end = to_lc.len();
    while to_end.saturating_sub(1) > to_start && to_lc[to_end - 1] == BACK {
        to_end -= 1;
    }
    let to_len = to_end - to_start;

    let length = from_len.min(to_len);
    let mut last_common_sep: isize = -1;
    let mut i = 0usize;
    while i < length {
        let from_code = from_lc[from_start + i];
        if from_code != to_lc[to_start + i] {
            break;
        } else if from_code == BACK {
            last_common_sep = i as isize;
        }
        i += 1;
    }

    if i != length {
        if last_common_sep == -1 {
            return to_orig;
        }
    } else {
        if to_len > length {
            if to_lc[to_start + i] == BACK {
                // `from` is the exact base path for `to`.
                return js_slice_u16(&to_orig_u, to_start + i + 1, to_orig_u.len());
            }
            if i == 2 {
                // `from` is the device root.
                return js_slice_u16(&to_orig_u, to_start + i, to_orig_u.len());
            }
        }
        if from_len > length {
            if from_lc[from_start + i] == BACK {
                last_common_sep = i as isize;
            } else if i == 2 {
                last_common_sep = 3;
            }
        }
        if last_common_sep == -1 {
            last_common_sep = 0;
        }
    }

    let mut out = String::new();
    let mut j = from_start + (last_common_sep as usize) + 1;
    while j <= from_end {
        if j == from_end || from_lc[j] == BACK {
            if out.is_empty() {
                out.push_str("..");
            } else {
                out.push_str("\\..");
            }
        }
        j += 1;
    }

    let to_start2 = to_start + (last_common_sep as usize);

    if !out.is_empty() {
        let tail = js_slice_u16(&to_orig_u, to_start2, to_end);
        return format!("{out}{tail}");
    }

    let mut ts = to_start2;
    if ts < to_orig_u.len() && to_orig_u[ts] == BACK {
        ts += 1;
    }
    js_slice_u16(&to_orig_u, ts, to_end)
}

/// `isPathInsideFolder(filePath, folderPath)` (`api/utils/normalizeUserPath.ts`):
/// true when `filePath` is a strict descendant of `folderPath` (never the folder
/// itself, and never outside it). Both are `normalizeMediaPath`d then `resolve`d
/// before the relative path between them is computed.
pub fn is_path_inside_folder(file_path: &str, folder_path: &str) -> bool {
    if file_path.is_empty() || folder_path.is_empty() {
        return false;
    }
    let nf = normalize_media_path(file_path);
    let ndir = normalize_media_path(folder_path);
    let normalized_file = win32_resolve(&[&nf]);
    let normalized_folder = win32_resolve(&[&ndir]);
    let relative = win32_relative(&normalized_folder, &normalized_file);
    if relative.is_empty() || relative == "." {
        return false;
    }
    !relative.starts_with("..") && !win32_is_absolute(&relative)
}

/// `resolveSafeDbFilePath(dbPath, relativePath)` from the adult scraper
/// controller (`packages/plugin-adult/src/server/Scraper.controller.js`):
/// resolve `relativePath` against `dbPath` (used directly as the root) and
/// return the absolute path only while it stays strictly inside that root.
/// Unlike `is_path_inside_folder`, it does NOT run `normalize_media_path`
/// first — the Node helper calls `path.resolve`/`path.relative`/`path.isAbsolute`
/// on the raw strings.
pub fn resolve_safe_db_file_path(db_path: &str, relative_path: &str) -> Option<String> {
    let root = win32_resolve(&[db_path]);
    let absolute = win32_resolve(&[&root, relative_path]);
    let relative = win32_relative(&root, &absolute);
    if relative.is_empty() || relative.starts_with("..") || win32_is_absolute(&relative) {
        return None;
    }
    Some(absolute)
}

/// `normalizeUserPath(value)` for the string case: trim, then strip a single
/// pair of matching surrounding quotes and trim again. (The Node function
/// returns non-string input untouched; every caller here passes a string.)
pub(crate) fn normalize_user_path(value: &str) -> String {
    let result = js_trim(value);
    // `result.length < 2` is a UTF-16 code-unit length in Node.
    if result.encode_utf16().count() < 2 {
        return result.to_string();
    }
    let first = result.chars().next().unwrap();
    let last = result.chars().last().unwrap();
    let is_quoted = (first == '\'' && last == '\'')
        || (first == '"' && last == '"')
        || (first == '\u{2018}' && last == '\u{2019}')
        || (first == '\u{201C}' && last == '\u{201D}')
        || (first == '`' && last == '`');
    if !is_quoted {
        return result.to_string();
    }
    // `result.slice(1, -1)`: drop the first and last chars (the matched quotes
    // are BMP, so one char == one UTF-16 unit), then trim.
    let start = result
        .char_indices()
        .nth(1)
        .map(|(idx, _)| idx)
        .unwrap_or(result.len());
    let last_char_start = result
        .char_indices()
        .last()
        .map(|(idx, _)| idx)
        .unwrap_or(0);
    js_trim(&result[start..last_char_start]).to_string()
}

const ZIP_VIRTUAL_SEP: &str = "!/";

/// `normalizeMediaPath(value)` for the string case: unquote, then
/// `path.win32.normalize` + NFC, with special handling for the `!/` ZIP virtual
/// separator (the archive path is normalized, the in-archive entry keeps `/`).
pub fn normalize_media_path(value: &str) -> String {
    let user_path = normalize_user_path(value);

    if let Some(idx) = user_path.find(ZIP_VIRTUAL_SEP) {
        if idx > 0 {
            let zip_part = nfc(&win32_normalize(&user_path[..idx]));
            let entry_part = nfc(&user_path[idx + ZIP_VIRTUAL_SEP.len()..].replace('\\', "/"));
            return format!("{zip_part}{ZIP_VIRTUAL_SEP}{entry_part}");
        }
    }

    nfc(&win32_normalize(&user_path))
}

/// JS `value.replace(/[\\/]+$/, '')`.
fn strip_trailing_seps(s: &str) -> String {
    s.trim_end_matches(|c| c == '\\' || c == '/').to_string()
}

/// `canonicalizeFolderPath(folderPath)` (`api/db/repositories/folderPaths.ts`):
/// `normalizeMediaPath(folderPath).replace(/[\\/]+$/, '')`. The stored,
/// de-duplicated key form of a folder path — win32-normalized, NFC, with any
/// trailing separators stripped.
pub fn canonicalize_folder_path(folder_path: &str) -> String {
    strip_trailing_seps(&normalize_media_path(folder_path))
}

/// Node `addSlashVariants`: the value itself, its all-forward-slash form, and
/// its all-backslash form, deduped (Set semantics), insertion order preserved.
fn add_slash_variants(target: &mut Vec<String>, value: &str) {
    for v in [
        value.to_string(),
        value.replace('\\', "/"),
        value.replace('/', "\\"),
    ] {
        if !target.contains(&v) {
            target.push(v);
        }
    }
}

/// `buildFolderPathLikePatterns(folderPath)` — the set of `LIKE` prefixes that
/// match media rows stored beneath `folderPath`, covering both slash directions
/// and the `path.resolve`d form when it differs. Order is irrelevant (the
/// patterns are only ever combined with `OR`), but Set insertion order is
/// preserved anyway.
fn escape_like(value: &str) -> String {
    value.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

pub fn build_folder_path_like_patterns(folder_path: &str) -> Vec<String> {
    let normalized = strip_trailing_seps(&normalize_media_path(folder_path));
    if normalized.is_empty() {
        return Vec::new();
    }

    let mut prefixes: Vec<String> = Vec::new();
    add_slash_variants(&mut prefixes, &normalized);

    let resolved = strip_trailing_seps(&win32_resolve(&[&normalized]));
    if resolved != normalized {
        add_slash_variants(&mut prefixes, &resolved);
    }

    let mut patterns: Vec<String> = Vec::new();
    for prefix in &prefixes {
        for sep in ["/", "\\"] {
            // The folder part is escaped, so "my_stuff" no longer matches "myXstuff";
            // use as `column LIKE pattern ESCAPE '\'`.
            let pattern = format!("{}%", escape_like(&format!("{prefix}{sep}")));
            if !patterns.contains(&pattern) {
                patterns.push(pattern);
            }
        }
    }
    patterns
}

// ---------------------------------------------------------------------------
// Media lookup path variants (`stripFileUrl` + `buildPathLookupVariants`), used
// by the by-path endpoints (Mark chapters, Media lookup).
// ---------------------------------------------------------------------------

fn hex_val(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// `decodeURIComponent(s)`: percent-decode every `%XX` escape to a byte and
/// reinterpret the resulting byte stream as UTF-8. Returns `None` exactly where
/// JS throws a `URIError` — a `%` not followed by two hex digits, or a decoded
/// byte stream that is not valid UTF-8. A `%` is ASCII, so operating on the UTF-8
/// bytes (rather than UTF-16 units) yields the same string JS would build.
pub(crate) fn decode_uri_component(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_val(bytes[i + 1])?;
            let lo = hex_val(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// ASCII case-insensitive prefix test (`/^prefix/i` where `prefix` is ASCII).
fn starts_with_ci(s: &str, prefix: &str) -> bool {
    let sb = s.as_bytes();
    let pb = prefix.as_bytes();
    sb.len() >= pb.len() && sb[..pb.len()].eq_ignore_ascii_case(pb)
}

/// JS `value.replace(/^file:\/\/\/?/i, '')`: drop a leading `file://` plus an
/// optional third slash. Requires the full `file://` (two slashes); a single
/// `file:/` does not match.
fn strip_file_scheme_slashes(s: &str) -> String {
    let b = s.as_bytes();
    if b.len() >= 7 && b[..5].eq_ignore_ascii_case(b"file:") && b[5] == b'/' && b[6] == b'/' {
        let cut = if b.len() > 7 && b[7] == b'/' { 8 } else { 7 };
        s[cut..].to_string()
    } else {
        s.to_string()
    }
}

/// JS `/^\/[A-Za-z]:[\\/]/.test(result)`: a leading slash, a drive letter, a
/// colon, then a separator (e.g. `/C:/video.mp4`).
fn is_slash_drive_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 4
        && b[0] == b'/'
        && b[1].is_ascii_alphabetic()
        && b[2] == b':'
        && (b[3] == b'\\' || b[3] == b'/')
}

/// `stripFileUrl(value)` (api/utils/stripFileUrl.ts): trim; if the value has a
/// `file:` scheme (case-insensitive) percent-decode it (keeping it undecoded on a
/// malformed escape), strip the `file://` prefix (+ optional third slash) and any
/// `localhost/` prefix, then drop the leading slash of a `/C:/`-style drive path.
pub fn strip_file_url(value: &str) -> String {
    let mut result = js_trim(value).to_string();
    if !starts_with_ci(&result, "file:") {
        return result;
    }
    if let Some(decoded) = decode_uri_component(&result) {
        result = decoded;
    }
    result = strip_file_scheme_slashes(&result);
    if starts_with_ci(&result, "localhost/") {
        result = result["localhost/".len()..].to_string();
    }
    if is_slash_drive_prefix(&result) {
        result = result[1..].to_string();
    }
    result
}

/// `pathVariants(path)` (api/utils/pathVariants.ts): the value itself plus its
/// NFC and NFD forms, deduped with `Set` semantics (insertion order preserved).
/// An empty string yields `[]`.
pub fn path_variants(path_to_file: &str) -> Vec<String> {
    if path_to_file.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    for v in [
        path_to_file.to_string(),
        path_to_file.nfc().collect::<String>(),
        path_to_file.nfd().collect::<String>(),
    ] {
        if !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

/// `buildPathLookupVariants(value)` (api/utils/normalizeUserPath.ts): the
/// canonical `normalizeMediaPath` form and its all-`/` / all-`\` slash variants
/// (seeds), each expanded through `pathVariants` (NFC/NFD), everything deduped
/// with `Set` semantics and insertion order preserved.
pub fn build_path_lookup_variants(value: &str) -> Vec<String> {
    let canonical = normalize_media_path(value);
    let mut seeds: Vec<String> = Vec::new();
    if !canonical.is_empty() {
        for s in [
            canonical.clone(),
            canonical.replace('\\', "/"),
            canonical.replace('/', "\\"),
        ] {
            if !seeds.contains(&s) {
                seeds.push(s);
            }
        }
    }
    let mut variants: Vec<String> = Vec::new();
    for seed in &seeds {
        for v in path_variants(seed) {
            if !variants.contains(&v) {
                variants.push(v);
            }
        }
    }
    variants
}

// ---------------------------------------------------------------------------
// Watch-folder scan helpers: `path.win32.join` (traversal) and `pathsEquivalent`
// (exclude matching). Used by `services::watch_folder_risk`.
// ---------------------------------------------------------------------------

/// Node `path.win32.join(...parts)`: concatenate the non-empty parts with `\`,
/// apply the UNC leading-separator collapse, then `path.win32.normalize`. Unlike
/// `normalize_media_path` it does *not* apply Unicode NFC — matching `path.join`,
/// so a scan keys the exact on-disk entry names (NTFS stores UTF-16 verbatim).
#[cfg_attr(not(windows), allow(unreachable_code, unused_variables, unused_mut))]
pub(crate) fn win32_join(parts: &[&str]) -> String {
    // Host `path` semantics: `path.posix` outside Windows (see `posix` below).
    #[cfg(not(windows))]
    return posix::join(parts);
    fn is_sep(b: u8) -> bool {
        b == b'\\' || b == b'/'
    }
    let mut joined: Option<String> = None;
    let mut first_part: &str = "";
    for &arg in parts {
        if !arg.is_empty() {
            match joined {
                None => {
                    joined = Some(arg.to_string());
                    first_part = arg;
                }
                Some(ref mut j) => {
                    j.push('\\');
                    j.push_str(arg);
                }
            }
        }
    }
    let mut joined = match joined {
        Some(j) => j,
        None => return ".".to_string(),
    };
    // Reproduce Node's UNC-aware leading-separator collapse. `\` and `/` are
    // ASCII, so the byte indices below are always char boundaries.
    let fp = first_part.as_bytes();
    let mut needs_replace = true;
    let mut slash_count = 0usize;
    if !fp.is_empty() && is_sep(fp[0]) {
        slash_count += 1;
        if fp.len() > 1 && is_sep(fp[1]) {
            slash_count += 1;
            if fp.len() > 2 {
                if is_sep(fp[2]) {
                    slash_count += 1;
                } else {
                    needs_replace = false;
                }
            }
        }
    }
    if needs_replace {
        let jb = joined.as_bytes();
        while slash_count < jb.len() && is_sep(jb[slash_count]) {
            slash_count += 1;
        }
        if slash_count >= 2 {
            joined = format!("\\{}", &joined[slash_count..]);
        }
    }
    win32_normalize(&joined)
}

/// Node `path.win32.basename(path)` (no `ext` argument): the last path
/// component, with any trailing separators stripped and a leading `X:` drive
/// root disregarded. Operates on UTF-16 code units (like `charCodeAt`/`length`
/// /`slice`): separators (`/`, `\`) and the drive letter are BMP, so the
/// start/end cut points never split a surrogate pair.
#[cfg_attr(not(windows), allow(unreachable_code, unused_variables, unused_mut))]
pub(crate) fn win32_basename(path: &str) -> String {
    // Host `path` semantics: `path.posix` outside Windows (see `posix` below).
    #[cfg(not(windows))]
    return posix::basename(path);
    let units: Vec<u16> = path.encode_utf16().collect();
    let is_sep = |c: u16| c == b'\\' as u16 || c == b'/' as u16;
    let is_drive_root = |c: u16| {
        (c >= b'A' as u16 && c <= b'Z' as u16) || (c >= b'a' as u16 && c <= b'z' as u16)
    };
    let mut start: usize = 0;
    let mut end: isize = -1;
    let mut matched_slash = true;
    // Skip a `X:` drive prefix so its separator is not treated as a trailing one.
    if units.len() >= 2 && is_drive_root(units[0]) && units[1] == b':' as u16 {
        start = 2;
    }
    let mut i = units.len() as isize - 1;
    while i >= start as isize {
        let code = units[i as usize];
        if is_sep(code) {
            if !matched_slash {
                start = (i + 1) as usize;
                break;
            }
        } else if end == -1 {
            matched_slash = false;
            end = i + 1;
        }
        i -= 1;
    }
    if end == -1 {
        return String::new();
    }
    String::from_utf16_lossy(&units[start..end as usize])
}

/// Node `path.win32.dirname(path)`: the directory portion of a Windows path.
/// Mirrors Node's implementation on UTF-16 code units (`charCodeAt`): the
/// separators (`/`, `\`), colon and drive letters are all BMP, so the slice
/// cut points never split a surrogate pair.
#[cfg_attr(not(windows), allow(unreachable_code, unused_variables, unused_mut))]
pub(crate) fn win32_dirname(path: &str) -> String {
    // Host `path` semantics: `path.posix` outside Windows (see `posix` below).
    #[cfg(not(windows))]
    return posix::dirname(path);
    let units: Vec<u16> = path.encode_utf16().collect();
    let len = units.len();
    if len == 0 {
        return ".".to_string();
    }
    let is_sep = |c: u16| c == b'\\' as u16 || c == b'/' as u16;
    let is_drive_root = |c: u16| {
        (c >= b'A' as u16 && c <= b'Z' as u16) || (c >= b'a' as u16 && c <= b'z' as u16)
    };
    let code = units[0];
    if len == 1 {
        return if is_sep(code) {
            path.to_string()
        } else {
            ".".to_string()
        };
    }

    let mut root_end: isize = -1;
    let mut offset: usize = 0;
    if is_sep(code) {
        // Possible UNC root.
        root_end = 1;
        offset = 1;
        if is_sep(units[1]) {
            // Matched double path separator at beginning.
            let mut j = 2usize;
            let mut last = j;
            while j < len && !is_sep(units[j]) {
                j += 1;
            }
            if j < len && j != last {
                last = j;
                while j < len && is_sep(units[j]) {
                    j += 1;
                }
                if j < len && j != last {
                    last = j;
                    while j < len && !is_sep(units[j]) {
                        j += 1;
                    }
                    if j == len {
                        // Matched a UNC root only.
                        return path.to_string();
                    }
                    if j != last {
                        // UNC root with leftovers: include the separator after it.
                        root_end = (j + 1) as isize;
                        offset = j + 1;
                    }
                }
            }
        }
    } else if is_drive_root(code) && units[1] == b':' as u16 {
        // Possible device root.
        root_end = if len > 2 && is_sep(units[2]) { 3 } else { 2 };
        offset = root_end as usize;
    }

    let mut end: isize = -1;
    let mut matched_slash = true;
    let mut i = len as isize - 1;
    while i >= offset as isize {
        if is_sep(units[i as usize]) {
            if !matched_slash {
                end = i;
                break;
            }
        } else {
            matched_slash = false;
        }
        i -= 1;
    }

    if end == -1 {
        if root_end == -1 {
            return ".".to_string();
        }
        end = root_end;
    }
    String::from_utf16_lossy(&units[..end as usize])
}

/// `pathsEquivalent(left, right)` (`api/utils/normalizeUserPath.ts`): true when
/// two paths denote the same location — identical, equal after
/// `normalizeMediaPath` (case-sensitive then case-insensitive), or sharing any
/// lowercased NFC/NFD variant.
pub fn paths_equivalent(left: &str, right: &str) -> bool {
    if left.is_empty() || right.is_empty() {
        return false;
    }
    if left == right {
        return true;
    }
    let left_canonical = normalize_media_path(left);
    let right_canonical = normalize_media_path(right);
    if left_canonical == right_canonical {
        return true;
    }
    if left_canonical.to_lowercase() == right_canonical.to_lowercase() {
        return true;
    }
    let left_set: std::collections::HashSet<String> = path_variants(&left_canonical)
        .into_iter()
        .map(|item| item.to_lowercase())
        .collect();
    path_variants(&right_canonical)
        .into_iter()
        .any(|item| left_set.contains(&item.to_lowercase()))
}

// ---------------------------------------------------------------------------
// Host path semantics on macOS / Linux.
//
// The `win32_*` helpers above reproduce Node's `path.win32`, which is what the
// Node backend's plain `path` module *is* on Windows. On macOS and Linux Node's
// `path` is `path.posix`, so there the same helpers dispatch to this module:
// otherwise every absolute POSIX path (`/Users/me/clip.mp4`) is rewritten to
// `\Users\me\clip.mp4` and no local file can be found.
// ---------------------------------------------------------------------------
#[cfg_attr(windows, allow(dead_code))]
pub(crate) mod posix {
    /// Node `normalizeString(path, allowAboveRoot, '/')`, segment-based.
    fn normalize_segments(path: &str, allow_above_root: bool) -> String {
        let mut out: Vec<&str> = Vec::new();
        for seg in path.split('/') {
            match seg {
                "" | "." => {}
                ".." => {
                    if matches!(out.last(), Some(last) if *last != "..") {
                        out.pop();
                    } else if allow_above_root {
                        out.push("..");
                    }
                }
                s => out.push(s),
            }
        }
        out.join("/")
    }

    /// Node `path.posix.isAbsolute`.
    pub(crate) fn is_absolute(path: &str) -> bool {
        path.starts_with('/')
    }

    /// Node `path.posix.normalize`.
    pub(crate) fn normalize(path: &str) -> String {
        if path.is_empty() {
            return ".".to_string();
        }
        let absolute = is_absolute(path);
        let trailing = path.ends_with('/');
        let mut res = normalize_segments(path, !absolute);
        if res.is_empty() {
            if absolute {
                return "/".to_string();
            }
            return if trailing { "./".to_string() } else { ".".to_string() };
        }
        if trailing {
            res.push('/');
        }
        if absolute {
            format!("/{res}")
        } else {
            res
        }
    }

    /// Node `path.posix.join`.
    pub(crate) fn join(parts: &[&str]) -> String {
        let joined: Vec<&str> = parts.iter().copied().filter(|p| !p.is_empty()).collect();
        if joined.is_empty() {
            return ".".to_string();
        }
        normalize(&joined.join("/"))
    }

    /// Node `path.posix.resolve` (relative input resolves against the cwd).
    pub(crate) fn resolve(args: &[&str]) -> String {
        let mut resolved = String::new();
        let mut absolute = false;
        let cwd = std::env::current_dir()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "/".to_string());
        let mut i = args.len() as isize - 1;
        while i >= -1 && !absolute {
            let path = if i >= 0 { args[i as usize] } else { cwd.as_str() };
            i -= 1;
            if path.is_empty() {
                continue;
            }
            resolved = if resolved.is_empty() { path.to_string() } else { format!("{path}/{resolved}") };
            absolute = is_absolute(path);
        }
        let res = normalize_segments(&resolved, !absolute);
        if absolute {
            format!("/{res}")
        } else if res.is_empty() {
            ".".to_string()
        } else {
            res
        }
    }

    /// Node `path.posix.relative`.
    pub(crate) fn relative(from: &str, to: &str) -> String {
        if from == to {
            return String::new();
        }
        let from = resolve(&[from]);
        let to = resolve(&[to]);
        if from == to {
            return String::new();
        }
        let f: Vec<&str> = from.split('/').filter(|s| !s.is_empty()).collect();
        let t: Vec<&str> = to.split('/').filter(|s| !s.is_empty()).collect();
        let common = f.iter().zip(t.iter()).take_while(|(a, b)| a == b).count();
        let mut out: Vec<&str> = std::iter::repeat("..").take(f.len() - common).collect();
        out.extend_from_slice(&t[common..]);
        out.join("/")
    }

    /// Node `path.posix.basename` (no `ext`).
    pub(crate) fn basename(path: &str) -> String {
        let b = path.as_bytes();
        let mut start = 0usize;
        let mut end: isize = -1;
        let mut matched_slash = true;
        let mut i = b.len() as isize - 1;
        while i >= 0 {
            if b[i as usize] == b'/' {
                if !matched_slash {
                    start = (i + 1) as usize;
                    break;
                }
            } else if end == -1 {
                matched_slash = false;
                end = i + 1;
            }
            i -= 1;
        }
        if end == -1 {
            return String::new();
        }
        path[start..end as usize].to_string()
    }

    /// Node `path.posix.dirname`.
    pub(crate) fn dirname(path: &str) -> String {
        let b = path.as_bytes();
        if b.is_empty() {
            return ".".to_string();
        }
        let has_root = b[0] == b'/';
        let mut end: isize = -1;
        let mut matched_slash = true;
        let mut i = b.len() as isize - 1;
        while i >= 1 {
            if b[i as usize] == b'/' {
                if !matched_slash {
                    end = i;
                    break;
                }
            } else {
                matched_slash = false;
            }
            i -= 1;
        }
        if end == -1 {
            return if has_root { "/".to_string() } else { ".".to_string() };
        }
        if has_root && end == 1 {
            return "//".to_string();
        }
        path[..end as usize].to_string()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn matches_node_posix() {
            assert_eq!(normalize("/a//b/../c/./d/"), "/a/c/d/");
            assert_eq!(normalize("a/../../b"), "../b");
            assert_eq!(normalize(""), ".");
            assert_eq!(normalize("/.."), "/");
            assert_eq!(join(&["/a", "b", "../c"]), "/a/c");
            assert_eq!(join(&[]), ".");
            assert_eq!(resolve(&["/a/b", "../c"]), "/a/c");
            assert_eq!(resolve(&["/a", "/b"]), "/b");
            assert_eq!(relative("/a/b", "/a/c/d"), "../c/d");
            assert_eq!(relative("/a", "/a/b"), "b");
            assert_eq!(relative("/a/b", "/a"), "..");
            assert_eq!(basename("/a/b.mp4"), "b.mp4");
            assert_eq!(basename("/a/b/"), "b");
            assert_eq!(basename("/"), "");
            assert_eq!(dirname("/a/b.mp4"), "/a");
            assert_eq!(dirname("/a"), "/");
            assert_eq!(dirname("a"), ".");
            assert_eq!(dirname("/a//b"), "/a/");
            assert!(is_absolute("/x"));
            assert!(!is_absolute("x/y"));
        }
    }
}
