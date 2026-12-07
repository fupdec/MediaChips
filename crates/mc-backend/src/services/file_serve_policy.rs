//! Port of `api/services/fileServePolicy.ts` (+ `api/utils/isPathInside.ts`):
//! the guard for `/api/get-file`. The endpoint resolves arbitrary absolute
//! paths (media can live anywhere the user points the library at), so instead
//! of an allowlist of roots it refuses what a media viewer never needs: hidden
//! files/folders (`~/.ssh`, `.env`, `.git`…), credential and database files,
//! extensionless files (cookie stores, `id_rsa`…) and OS internals. The app's
//! own storage folder is trusted for hidden/extensionless thumbs, but databases
//! and tokens stay blocked there too. Non-media files (documents, text,
//! archives, configs) are served only when they belong to the library.

use std::sync::OnceLock;

use crate::controllers::copy_discovery::media_file_kind;
use crate::validation::js_extname;

const BLOCKED_EXTENSIONS: &[&str] = &[
    ".db", ".db-wal", ".db-shm", ".db-journal",
    ".sqlite", ".sqlite3", ".sqlite-wal", ".sqlite-shm",
    ".pem", ".key", ".p12", ".pfx", ".crt", ".cer", ".der", ".asc", ".gpg", ".pgp",
    ".kdbx", ".keychain", ".keychain-db", ".ovpn", ".ppk",
    ".env", ".npmrc", ".netrc", ".pgpass",
];

const BLOCKED_BASENAMES: &[&str] = &[
    "tokens.json",
    "drive-oauth-tokens.json",
    "credentials.json",
    "client_secret.json",
    "login data",
    "cookies",
    "web data",
];

/// Pictures, video and audio are served from anywhere (the UI previews files
/// before they are added); these extend `mediaFileKind`.
const EXTRA_OPEN_MEDIA_EXTENSIONS: &[&str] = &[".tif", ".tiff", ".heic", ".heif", ".svg", ".opus", ".ico"];

const POSIX_SYSTEM_ROOTS: &[&str] = &["/etc", "/proc", "/sys", "/dev", "/private/etc", "/private/var/db"];

/// Path flavour the policy evaluates with (`options.platform`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServePlatform {
    Win32,
    Posix,
}

impl ServePlatform {
    pub fn native() -> Self {
        if cfg!(windows) {
            ServePlatform::Win32
        } else {
            ServePlatform::Posix
        }
    }
}

/// `Ok(())` = allowed; `Err(reason)` = refused with that reason.
pub type FileServeDecision = Result<(), &'static str>;

/// `FileServePolicyOptions`.
#[derive(Default)]
pub struct FileServeOptions<'a> {
    /// Folders whose hidden / extensionless files are app-managed (thumbs, meta).
    pub trusted_roots: &'a [String],
    /// `None` = the running platform.
    pub platform: Option<ServePlatform>,
    /// When given, non-media files are served only if this says they belong to
    /// the library (asked with the requested and the real path).
    pub is_library_path: Option<&'a dyn Fn(&str) -> bool>,
}

/// `isOpenMediaExtension(ext)` (`ext` with its leading dot).
pub fn is_open_media_extension(ext: &str) -> bool {
    let normalized = ext.to_lowercase();
    EXTRA_OPEN_MEDIA_EXTENSIONS.contains(&normalized.as_str())
        || media_file_kind(&format!("x{normalized}")).is_some()
}

/// Node `path.posix.resolve(p)` for one argument (relative paths resolve
/// against the process cwd with `\` treated as a regular character).
fn posix_resolve(p: &str) -> String {
    let joined = if p.starts_with('/') {
        p.to_string()
    } else {
        let cwd = std::env::current_dir()
            .map(|c| c.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| "/".to_string());
        format!("{cwd}/{p}")
    };
    let mut out: Vec<&str> = Vec::new();
    for seg in joined.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            s => out.push(s),
        }
    }
    format!("/{}", out.join("/"))
}

/// Node `path.win32.resolve(p)` for a single argument, on every host.
///
/// `crate::paths::win32_resolve` intentionally uses host (posix) semantics
/// outside Windows. Node's `fileServePolicy` still uses `path.win32` when
/// `options.platform === 'win32'`, even on macOS/Linux — so policy evaluation
/// must keep Windows drive/UNC paths intact instead of joining them to the
/// posix cwd (which would turn `C:\Windows\...` into a harmless media path).
fn win32_path_resolve(p: &str) -> String {
    let raw = p.replace('/', "\\");
    let b = raw.as_bytes();
    let is_sep = |c: u8| c == b'\\';

    let (root, rest): (String, &str) = if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        let root = raw[..2].to_string();
        if b.len() >= 3 && is_sep(b[2]) {
            (format!("{root}\\"), &raw[3..])
        } else {
            (root, &raw[2..])
        }
    } else if b.len() >= 2 && is_sep(b[0]) && is_sep(b[1]) {
        // UNC `\\server\share\...`
        let mut i = 2;
        let mut parts = 0;
        while i < b.len() {
            if is_sep(b[i]) {
                parts += 1;
                if parts == 2 {
                    i += 1;
                    break;
                }
            }
            i += 1;
        }
        if parts == 2 {
            (raw[..i].to_string(), &raw[i..])
        } else {
            (raw.clone(), "")
        }
    } else if !b.is_empty() && is_sep(b[0]) {
        ("\\".to_string(), &raw[1..])
    } else {
        // Relative Windows path: Node would resolve against the process cwd.
        // Policy tests only pass absolute Windows paths; keep the literal.
        return raw;
    };

    let mut out: Vec<&str> = Vec::new();
    for seg in rest.split('\\') {
        match seg {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            s => out.push(s),
        }
    }
    if out.is_empty() {
        if root.ends_with('\\') {
            root
        } else {
            format!("{root}\\")
        }
    } else if root.ends_with('\\') {
        format!("{root}{}", out.join("\\"))
    } else {
        format!("{root}\\{}", out.join("\\"))
    }
}

fn resolve_with(platform: ServePlatform, p: &str) -> String {
    match platform {
        ServePlatform::Win32 => win32_path_resolve(p),
        ServePlatform::Posix => posix_resolve(p),
    }
}

/// Drop the verbatim prefix `std::fs::canonicalize` adds on Windows, so the
/// result looks like Node's `fs.realpathSync.native`.
fn strip_verbatim(p: String) -> String {
    if let Some(rest) = p.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    if let Some(rest) = p.strip_prefix(r"\\?\") {
        return rest.to_string();
    }
    p
}

/// `realPathOrSelf`: the real path when evaluating natively (missing files
/// fall through; the route rejects them later), else the resolved path.
fn real_path_or_self(target: &str, platform: ServePlatform, native: bool) -> String {
    if native {
        if let Ok(real) = std::fs::canonicalize(target) {
            return strip_verbatim(real.to_string_lossy().into_owned());
        }
    }
    resolve_with(platform, target)
}

fn inside_resolved(platform: ServePlatform, parent: &str, child: &str) -> bool {
    let (parent, child) = match platform {
        // `path.win32.relative` compares case-insensitively.
        ServePlatform::Win32 => (parent.to_lowercase().replace('/', "\\"), child.to_lowercase().replace('/', "\\")),
        ServePlatform::Posix => (parent.to_string(), child.to_string()),
    };
    let sep = if platform == ServePlatform::Win32 { '\\' } else { '/' };
    if child == parent {
        return true;
    }
    let prefix = if parent.ends_with(sep) { parent } else { format!("{parent}{sep}") };
    child.starts_with(&prefix)
}

fn is_inside(platform: ServePlatform, parent: &str, child: &str) -> bool {
    inside_resolved(platform, &resolve_with(platform, parent), &resolve_with(platform, child))
}

/// `isPathInside(parent, child)` with the running platform's path rules:
/// true when `child` is `parent` or a path under it (zip-slip safe).
pub fn is_path_inside(parent: &str, child: &str) -> bool {
    is_inside(ServePlatform::native(), parent, child)
}

/// Length of `path.parse(target).root` for a resolved path.
fn root_len(platform: ServePlatform, target: &str) -> usize {
    match platform {
        ServePlatform::Posix => usize::from(target.starts_with('/')),
        ServePlatform::Win32 => {
            let b = target.as_bytes();
            let is_sep = |c: u8| c == b'\\' || c == b'/';
            if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
                return if b.len() >= 3 && is_sep(b[2]) { 3 } else { 2 };
            }
            if b.len() >= 2 && is_sep(b[0]) && is_sep(b[1]) {
                // UNC: `\\server\share\`.
                let mut i = 2;
                let mut parts = 0;
                while i < b.len() {
                    if is_sep(b[i]) {
                        parts += 1;
                        if parts == 2 {
                            return i + 1;
                        }
                    }
                    i += 1;
                }
                return b.len();
            }
            usize::from(!b.is_empty() && is_sep(b[0]))
        }
    }
}

fn has_hidden_segment(platform: ServePlatform, target: &str) -> bool {
    let rest = &target[root_len(platform, target).min(target.len())..];
    rest.split(['\\', '/'])
        .any(|seg| seg.starts_with('.') && seg != "." && seg != "..")
}

fn is_windows_system_path(target: &str) -> bool {
    static RES: OnceLock<[regex::Regex; 2]> = OnceLock::new();
    let res = RES.get_or_init(|| {
        [
            regex::Regex::new(r"^[a-z]:\\windows(\\|$)").expect("valid regex"),
            regex::Regex::new(r"^[a-z]:\\programdata\\microsoft(\\|$)").expect("valid regex"),
        ]
    });
    let lower = target.to_lowercase().replace('/', "\\");
    res.iter().any(|re| re.is_match(&lower))
}

fn basename_for(platform: ServePlatform, p: &str) -> String {
    match platform {
        // Always Windows rules (see `win32_path_resolve`); do not use the
        // host-aliased `paths::win32_basename`, which is posix outside Windows.
        ServePlatform::Win32 => {
            let trimmed = p.trim_end_matches(['\\', '/']);
            let start = if trimmed.as_bytes().len() >= 2 && trimmed.as_bytes()[1] == b':' {
                2
            } else {
                0
            };
            trimmed[start..]
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or("")
                .to_string()
        }
        ServePlatform::Posix => p.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string(),
    }
}

/// `evaluateFileServe(filePath, options)`.
pub fn evaluate_file_serve(file_path: &str, options: &FileServeOptions<'_>) -> FileServeDecision {
    let platform = options.platform.unwrap_or_else(ServePlatform::native);
    let native = platform == ServePlatform::native();
    let resolved = real_path_or_self(file_path, platform, native);
    let basename = basename_for(platform, &resolved).to_lowercase();
    let ext = js_extname(&basename).to_string();

    if BLOCKED_EXTENSIONS.contains(&ext.as_str())
        || BLOCKED_BASENAMES.contains(&basename.as_str())
        || basename.starts_with(".env")
    {
        return Err("sensitive-file");
    }

    match platform {
        ServePlatform::Win32 => {
            if is_windows_system_path(&resolved) {
                return Err("system-path");
            }
        }
        ServePlatform::Posix => {
            if POSIX_SYSTEM_ROOTS.iter().any(|root| is_inside(platform, root, &resolved)) {
                return Err("system-path");
            }
        }
    }

    let trusted = options
        .trusted_roots
        .iter()
        .filter(|root| !root.trim().is_empty())
        .any(|root| is_inside(platform, &real_path_or_self(root, platform, native), &resolved));
    if trusted {
        return Ok(());
    }

    if has_hidden_segment(platform, &resolved) {
        return Err("hidden-path");
    }
    if ext.is_empty() {
        return Err("no-extension");
    }

    if let Some(is_library_path) = options.is_library_path {
        if !is_open_media_extension(&ext) {
            let in_library =
                is_library_path(file_path) || (resolved != file_path && is_library_path(&resolved));
            if !in_library {
                return Err("not-in-library");
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn posix() -> FileServeOptions<'static> {
        FileServeOptions { platform: Some(ServePlatform::Posix), ..Default::default() }
    }

    fn eval(path: &str, options: &FileServeOptions<'_>) -> FileServeDecision {
        evaluate_file_serve(path, options)
    }

    #[test]
    fn serves_ordinary_media_and_text_preview_files() {
        assert!(eval("/Users/me/Movies/clip.mp4", &posix()).is_ok());
        assert!(eval("/media/nas/Photos/IMG_0001.HEIC", &posix()).is_ok());
        assert!(eval("/Users/me/Documents/notes.md", &posix()).is_ok());
    }

    #[test]
    fn refuses_credentials_and_hidden_folders() {
        assert_eq!(eval("/Users/me/.ssh/id_ed25519", &posix()), Err("hidden-path"));
        assert!(eval("/Users/me/.aws/credentials", &posix()).is_err());
        assert_eq!(eval("/srv/app/.env", &posix()), Err("sensitive-file"));
        assert_eq!(eval("/srv/app/.env.local", &posix()), Err("sensitive-file"));
    }

    #[test]
    fn refuses_databases_keys_and_token_stores_anywhere() {
        let roots = vec!["/data/app_storage".to_string()];
        let trusted = FileServeOptions { trusted_roots: &roots, ..posix() };
        assert!(eval("/data/app_storage/default/db.sqlite", &trusted).is_err());
        assert!(eval("/data/drive/tokens.json", &posix()).is_err());
        assert!(eval("/Users/me/Downloads/server.pem", &posix()).is_err());
    }

    #[test]
    fn refuses_extensionless_files_like_cookie_stores() {
        assert!(eval("/Users/me/Library/Application Support/Google/Chrome/Default/Cookies", &posix()).is_err());
        assert_eq!(eval("/Users/me/Downloads/README", &posix()), Err("no-extension"));
    }

    #[test]
    fn refuses_os_internals() {
        assert_eq!(eval("/etc/passwd", &posix()), Err("system-path"));
        assert_eq!(eval("/proc/self/environ", &posix()), Err("system-path"));
        let win = FileServeOptions { platform: Some(ServePlatform::Win32), ..Default::default() };
        assert_eq!(eval(r"C:\Windows\System32\config\SAM.jpg", &win), Err("system-path"));
        assert_eq!(eval(r"C:\ProgramData\Microsoft\Crypto\x.jpg", &win), Err("system-path"));
        assert!(eval(r"C:\WindowsApps\x.jpg", &win).is_ok());
    }

    #[test]
    fn trusts_app_storage_for_hidden_or_extensionless_thumbs() {
        let roots = vec!["/home/me/.config/MediaChips/app_storage".to_string()];
        let options = FileServeOptions { trusted_roots: &roots, ..posix() };
        assert!(eval("/home/me/.config/MediaChips/app_storage/default/media/thumbs/42", &options).is_ok());
        assert!(eval("/home/me/.config/other/secret.jpg", &options).is_err());
    }

    #[test]
    fn win32_hidden_segments_and_trusted_roots_ignore_case() {
        let roots = vec![r"C:\Users\me\AppData\Roaming\MediaChips".to_string()];
        let win = FileServeOptions { platform: Some(ServePlatform::Win32), trusted_roots: &roots, ..Default::default() };
        assert!(eval(r"c:\users\ME\appdata\roaming\mediachips\.cache\thumb", &win).is_ok());
        assert_eq!(eval(r"D:\work\.git\config.txt", &win), Err("hidden-path"));
        assert_eq!(eval(r"D:\work\README", &win), Err("no-extension"));
        assert!(eval(r"D:\Videos\clip.mp4", &win).is_ok());
    }

    fn library() -> HashSet<&'static str> {
        ["/Users/me/Books/novel.pdf", "/Users/me/Notes/todo.md", "/Users/me/Comics/issue1.cbz"]
            .into_iter()
            .collect()
    }

    #[test]
    fn library_check_serves_media_from_anywhere() {
        let lib = library();
        let check = |p: &str| lib.contains(p);
        let options = FileServeOptions { is_library_path: Some(&check), ..posix() };
        assert!(eval("/Users/me/Downloads/clip.mkv", &options).is_ok());
        assert!(eval("/Users/me/Desktop/photo.HEIC", &options).is_ok());
        assert!(eval("/Users/me/Music/song.opus", &options).is_ok());
    }

    #[test]
    fn library_check_serves_other_files_only_from_the_library() {
        let lib = library();
        let check = |p: &str| lib.contains(p);
        let options = FileServeOptions { is_library_path: Some(&check), ..posix() };
        assert!(eval("/Users/me/Books/novel.pdf", &options).is_ok());
        assert!(eval("/Users/me/Notes/todo.md", &options).is_ok());
        assert!(eval("/Users/me/Comics/issue1.cbz", &options).is_ok());
        for target in [
            "/Users/me/Documents/passwords.txt",
            "/Users/me/Documents/taxes.xlsx",
            "/Users/me/Library/Application Support/Firefox/Profiles/abc/logins.json",
            "/Users/me/Downloads/archive.zip",
        ] {
            assert_eq!(eval(target, &options), Err("not-in-library"), "{target}");
        }
    }

    #[test]
    fn library_check_keeps_app_folders_open_and_secrets_closed() {
        let lib = library();
        let check = |p: &str| lib.contains(p);
        let roots = vec!["/data/app_storage".to_string()];
        let trusted = FileServeOptions { trusted_roots: &roots, is_library_path: Some(&check), ..posix() };
        assert!(eval("/data/app_storage/meta/notes.json", &trusted).is_ok());
        let always = |_: &str| true;
        let with_key = FileServeOptions { is_library_path: Some(&always), ..posix() };
        assert_eq!(eval("/Users/me/keys/server.pem", &with_key), Err("sensitive-file"));
    }

    #[test]
    fn is_path_inside_rejects_look_alike_siblings_and_dot_dot() {
        let root = std::env::temp_dir().join("mc-inside-root");
        let root_s = root.to_string_lossy().into_owned();
        let sep = std::path::MAIN_SEPARATOR;
        assert!(is_path_inside(&root_s, &root_s));
        assert!(is_path_inside(&root_s, &format!("{root_s}{sep}a{sep}b.txt")));
        assert!(!is_path_inside(&root_s, &format!("{root_s}-other{sep}x.txt")));
        assert!(!is_path_inside(&root_s, &format!("{root_s}{sep}..{sep}secret.txt")));
    }
}
