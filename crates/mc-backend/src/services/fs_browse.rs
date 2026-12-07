//! Native filesystem browse bucket — port of the Electron/Express "builtin"
//! routes defined in `app/server/builtinRoutes.js` plus their service helpers:
//!
//!   * `api/services/mediaRoots.js`        — configured / system media roots
//!   * `api/services/systemPlaces.js`      — curated quick-access places
//!   * `api/services/browseDirectory.js`   — folder listing
//!   * `api/services/browseDirectoryMatch.js`
//!   * `api/services/browseOperations.js`  — delete / copy / move / mkdir / rename
//!
//! This is a *native* reimplementation (functional parity, not byte-for-byte
//! against the Node oracle): it uses `std::fs` directly and the path helpers in
//! `crate::paths`. The folder-browser UI drives these endpoints; they are not
//! scoped to a database except `listDirectory`, which marks entries already in
//! the active library.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use rusqlite::Connection;
use serde_json::{json, Value};

use crate::paths::{build_path_lookup_variants, normalize_media_path};
use crate::repositories::media as media_repo;

/// Directory names never surfaced by the browser (system / junk folders).
fn skip_dir_names() -> &'static HashSet<&'static str> {
    use std::sync::OnceLock;
    static NAMES: OnceLock<HashSet<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| {
        [
            ".",
            "..",
            "lost+found",
            "@eaDir",
            "#recycle",
            "$RECYCLE.BIN",
            "System Volume Information",
            "cdrom",
            "floppy",
            "usb",
        ]
        .into_iter()
        .collect()
    })
}

// ---------------------------------------------------------------------------
// Path resolution (`path.resolve` / lexical `..` collapse).
// ---------------------------------------------------------------------------

/// Lexically resolve a path to an absolute, `.`/`..`-collapsed form, mirroring
/// Node's `path.resolve(normalizeMediaPath(value))`. Does not touch the disk.
pub fn resolve_abs(value: &str) -> PathBuf {
    let normalized = normalize_media_path(value);
    let p = PathBuf::from(&normalized);
    let abs = if p.is_absolute() {
        p
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(p)
    };
    collapse(&abs)
}

/// Collapse `.`/`..` components lexically, preserving the prefix/root.
fn collapse(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                // Only pop a `Normal` segment; never above the root/prefix.
                let popped = matches!(
                    out.components().next_back(),
                    Some(Component::Normal(_))
                );
                if popped {
                    out.pop();
                } else if out.as_os_str().is_empty() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Case-insensitive on Windows, case-sensitive elsewhere, component-wise
/// containment: is `target` the same as `root` or nested under it?
pub fn is_path_inside_root(target: &Path, root: &Path) -> bool {
    let t = collapse(target);
    let r = collapse(root);
    #[cfg(windows)]
    {
        let tl = t.to_string_lossy().to_lowercase();
        let rl = r.to_string_lossy().to_lowercase();
        let tp = PathBuf::from(tl);
        let rp = PathBuf::from(rl);
        tp == rp || tp.starts_with(&rp)
    }
    #[cfg(not(windows))]
    {
        t == r || t.starts_with(&r)
    }
}

// ---------------------------------------------------------------------------
// Media roots (`mediaRoots.js`).
// ---------------------------------------------------------------------------

fn env_trimmed(key: &str) -> Option<String> {
    std::env::var(key).ok().and_then(|v| {
        let t = v.trim().to_string();
        if t.is_empty() {
            None
        } else {
            Some(t)
        }
    })
}

/// The backend is the child of a desktop shell rather than a Docker container:
/// the Electron API child (`ELECTRON_RUN_AS_NODE=1`) or the Tauri shell
/// (`MEDIA_CHIPS_DESKTOP=1`). Both also set `MEDIA_CHIPS_DATA_DIR`, which alone
/// would mean the Docker data runtime.
fn is_desktop_child() -> bool {
    std::env::var("ELECTRON_RUN_AS_NODE").ok().as_deref() == Some("1")
        || std::env::var("MEDIA_CHIPS_DESKTOP").ok().as_deref() == Some("1")
}

pub(crate) fn is_docker_data_runtime() -> bool {
    if is_desktop_child() {
        return false;
    }
    env_trimmed("MEDIA_CHIPS_DATA_DIR").is_some()
}

/// `parseConfiguredRoots(envValue)`.
fn parse_configured_roots(env_value: Option<&str>) -> Vec<PathBuf> {
    let explicit = env_value
        .map(|s| s.to_string())
        .or_else(|| env_trimmed("MEDIA_CHIPS_MEDIA_ROOTS"));
    if let Some(ev) = explicit {
        if !ev.trim().is_empty() {
            return ev
                .split(',')
                .map(|e| e.trim())
                .filter(|e| !e.is_empty())
                .map(resolve_abs)
                .collect();
        }
    }
    // `/media` default parent (Linux/Docker) — unlikely on Windows.
    let default_parent = resolve_abs("/media");
    if default_parent.exists() {
        if let Ok(rd) = std::fs::read_dir(&default_parent) {
            let mut roots: Vec<PathBuf> = rd
                .flatten()
                .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                .filter(|e| !skip_dir_names().contains(e.file_name().to_string_lossy().as_ref()))
                .map(|e| default_parent.join(e.file_name()))
                .collect();
            roots.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
            if !roots.is_empty() {
                return roots;
            }
        }
    }
    if !is_docker_data_runtime() {
        return list_system_place_root_paths();
    }
    Vec::new()
}

/// `listMediaRoots(envValue)` → `[{ path, name, children: [{name, path}] }]`.
pub fn list_media_roots(env_value: Option<&str>) -> Vec<Value> {
    let mut result = Vec::new();
    for root in parse_configured_roots(env_value) {
        let meta = match std::fs::metadata(&root) {
            Ok(m) if m.is_dir() => m,
            _ => continue,
        };
        let _ = meta;
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| root.to_string_lossy().to_string());
        result.push(json!({
            "path": root.to_string_lossy(),
            "name": name,
            "children": list_child_directories(&root, 40),
        }));
    }
    result
}

fn list_child_directories(root: &Path, limit: usize) -> Vec<Value> {
    let mut items: Vec<(String, String)> = match std::fs::read_dir(root) {
        Ok(rd) => rd
            .flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .filter(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                !skip_dir_names().contains(n.as_str()) && !n.starts_with('.')
            })
            .take(limit)
            .map(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                (n.clone(), root.join(&n).to_string_lossy().to_string())
            })
            .collect(),
        Err(_) => return Vec::new(),
    };
    items.sort_by(|a, b| locale_cmp(&a.0, &b.0));
    items
        .into_iter()
        .map(|(name, path)| json!({ "name": name, "path": path }))
        .collect()
}

pub fn is_path_inside_media_roots(target: &Path, env_value: Option<&str>) -> bool {
    parse_configured_roots(env_value)
        .iter()
        .any(|root| is_path_inside_root(target, root))
}

/// `findBrowseRootPath`: longest configured root containing `target`.
pub fn find_browse_root_path(target: &Path, env_value: Option<&str>) -> Option<PathBuf> {
    let mut matches: Vec<PathBuf> = parse_configured_roots(env_value)
        .into_iter()
        .map(|r| collapse(&r))
        .filter(|r| is_path_inside_root(target, r))
        .collect();
    matches.sort_by(|a, b| {
        b.to_string_lossy()
            .len()
            .cmp(&a.to_string_lossy().len())
    });
    matches.into_iter().next()
}

// ---------------------------------------------------------------------------
// System places (`systemPlaces.js`).
// ---------------------------------------------------------------------------

fn is_existing_directory(p: &Path) -> bool {
    std::fs::metadata(p).map(|m| m.is_dir()).unwrap_or(false)
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| collapse(&p))
}

fn user_child(home: &Path, names: &[&str]) -> Option<PathBuf> {
    for n in names {
        let c = home.join(n);
        if is_existing_directory(&c) {
            return Some(c);
        }
    }
    None
}

/// `listSystemPlaces()` → `[{ id, path, name, icon }]`.
pub fn list_system_places() -> Vec<Value> {
    let mut places: Vec<Value> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let push = |places: &mut Vec<Value>,
                    seen: &mut HashSet<String>,
                    id: &str,
                    path: &Path,
                    name: &str,
                    icon: &str| {
        let resolved = collapse(path);
        let key = resolved.to_string_lossy().to_string();
        if seen.contains(&key) || !is_existing_directory(&resolved) {
            return;
        }
        seen.insert(key.clone());
        places.push(json!({ "id": id, "path": key, "name": name, "icon": icon }));
    };

    let home = home_dir();
    if let Some(home) = &home {
        let home_name = home
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Home".to_string());
        push(&mut places, &mut seen, "home", home, &home_name, "mdi-home");
        if let Some(d) = user_child(home, &["Desktop", "Рабочий стол"]) {
            push(&mut places, &mut seen, "desktop", &d, "Desktop", "mdi-monitor");
        }
        if let Some(d) = user_child(home, &["Documents", "Документы"]) {
            push(&mut places, &mut seen, "documents", &d, "Documents", "mdi-file-document");
        }
        if let Some(d) = user_child(home, &["Downloads", "Загрузки"]) {
            push(&mut places, &mut seen, "downloads", &d, "Downloads", "mdi-download");
        }
        let videos = if cfg!(target_os = "macos") {
            user_child(home, &["Movies", "Videos", "Видео"])
        } else {
            user_child(home, &["Videos", "Movies", "Видео"])
        };
        if let Some(d) = videos {
            push(&mut places, &mut seen, "videos", &d, "Videos", "mdi-movie");
        }
        if let Some(d) = user_child(home, &["Pictures", "Изображения", "Картинки"]) {
            push(&mut places, &mut seen, "pictures", &d, "Pictures", "mdi-image");
        }
        if let Some(d) = user_child(home, &["Music", "Музыка"]) {
            push(&mut places, &mut seen, "music", &d, "Music", "mdi-music");
        }
    }

    #[cfg(windows)]
    {
        for code in b'A'..=b'Z' {
            let letter = code as char;
            let root = PathBuf::from(format!("{letter}:\\"));
            if !is_existing_directory(&root) {
                continue;
            }
            let id = format!("drive:{letter}");
            let name = format!("{letter}:");
            push(&mut places, &mut seen, &id, &root, &name, "mdi-harddisk");
        }
    }
    #[cfg(not(windows))]
    {
        let root = PathBuf::from("/");
        push(&mut places, &mut seen, "computer", &root, "Computer", "mdi-desktop-classic");
        if cfg!(target_os = "macos") {
            for v in list_unix_volume_places(Path::new("/Volumes"), "volume") {
                if let (Some(id), Some(path), Some(name)) = (
                    v.get("id").and_then(|x| x.as_str()),
                    v.get("path").and_then(|x| x.as_str()),
                    v.get("name").and_then(|x| x.as_str()),
                ) {
                    push(&mut places, &mut seen, id, Path::new(path), name, "mdi-harddisk");
                }
            }
            push(&mut places, &mut seen, "network", Path::new("/Network"), "Network", "mdi-folder-network");
        } else {
            let user_name = home
                .as_ref()
                .and_then(|h| h.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let mut candidates: Vec<PathBuf> = Vec::new();
            if !user_name.is_empty() {
                candidates.push(PathBuf::from(format!("/media/{user_name}")));
            }
            candidates.push(PathBuf::from("/media"));
            candidates.push(PathBuf::from("/mnt"));
            for candidate in candidates {
                for v in list_unix_volume_places(&candidate, "volume") {
                    if let (Some(id), Some(path), Some(name)) = (
                        v.get("id").and_then(|x| x.as_str()),
                        v.get("path").and_then(|x| x.as_str()),
                        v.get("name").and_then(|x| x.as_str()),
                    ) {
                        push(&mut places, &mut seen, id, Path::new(path), name, "mdi-harddisk");
                    }
                }
            }
        }
    }

    places
}

#[cfg(not(windows))]
fn list_unix_volume_places(parent: &Path, id_prefix: &str) -> Vec<Value> {
    if !is_existing_directory(parent) {
        return Vec::new();
    }
    let mut items: Vec<(String, String)> = match std::fs::read_dir(parent) {
        Ok(rd) => rd
            .flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .filter(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                !skip_dir_names().contains(n.as_str()) && !n.starts_with('.')
            })
            .take(40)
            .map(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                (n.clone(), parent.join(&n).to_string_lossy().to_string())
            })
            .filter(|(_, p)| is_existing_directory(Path::new(p)))
            .collect(),
        Err(_) => return Vec::new(),
    };
    items.sort_by(|a, b| locale_cmp(&a.0, &b.0));
    items
        .into_iter()
        .map(|(name, path)| json!({ "id": format!("{id_prefix}:{name}"), "path": path, "name": name, "icon": "mdi-harddisk" }))
        .collect()
}

fn list_system_place_root_paths() -> Vec<PathBuf> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for place in list_system_places() {
        if let Some(p) = place.get("path").and_then(|x| x.as_str()) {
            let resolved = collapse(Path::new(p));
            let key = resolved.to_string_lossy().to_string();
            if seen.insert(key) {
                out.push(resolved);
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// browse/places payload.
// ---------------------------------------------------------------------------

/// `GET /api/browse/places`.
pub fn browse_places() -> Value {
    let explicit_roots = env_trimmed("MEDIA_CHIPS_MEDIA_ROOTS").is_some();
    let container = is_docker_data_runtime();
    if explicit_roots || container {
        let places: Vec<Value> = list_media_roots(None)
            .into_iter()
            .map(|root| {
                let path = root.get("path").and_then(|x| x.as_str()).unwrap_or("");
                json!({
                    "id": format!("media:{path}"),
                    "path": path,
                    "name": root.get("name").cloned().unwrap_or(Value::Null),
                    "icon": "mdi-harddisk",
                })
            })
            .collect();
        return json!({ "container": container, "places": places });
    }
    json!({ "container": false, "places": list_system_places() })
}

/// `GET /api/media-roots`.
pub fn media_roots() -> Value {
    let roots = list_media_roots(None);
    let configured = env_trimmed("MEDIA_CHIPS_MEDIA_ROOTS").is_some() || !roots.is_empty();
    json!({ "roots": roots, "configured": configured })
}

// ---------------------------------------------------------------------------
// Directory listing (`browseDirectory.js`).
// ---------------------------------------------------------------------------

/// Error carrying the HTTP status the Node handler assigns.
pub struct BrowseError {
    pub status: u16,
    pub message: String,
}

impl BrowseError {
    fn new(status: u16, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }
}

fn locale_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

fn parse_extensions(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(arr)) => arr
            .iter()
            .map(|v| match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .map(|s| s.trim().to_lowercase().trim_start_matches('.').to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Some(Value::String(s)) if !s.trim().is_empty() => s
            .split(',')
            .map(|item| item.trim().to_lowercase().trim_start_matches('.').to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

fn file_extension(name: &str) -> Option<String> {
    let ext = Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase());
    ext.filter(|e| !e.is_empty())
}

/// `POST /api/browse/listDirectory`. `conn` lets entries already in the active
/// library be flagged (`inLibrary`/`mediaId`).
pub fn list_browse_directory(
    raw_path: Option<&Value>,
    extensions: Option<&Value>,
    show_hidden: bool,
    conn: Option<&Connection>,
) -> Result<Value, BrowseError> {
    let raw = match raw_path {
        Some(Value::String(s)) if !s.trim().is_empty() => s.clone(),
        _ => return Err(BrowseError::new(400, "Path is required")),
    };
    let current = resolve_abs(&raw);
    if !is_path_inside_media_roots(&current, None) {
        return Err(BrowseError::new(403, "Path is outside configured media roots"));
    }
    let meta = std::fs::metadata(&current)
        .map_err(|_| BrowseError::new(404, "Directory not found"))?;
    if !meta.is_dir() {
        return Err(BrowseError::new(400, "Path is not a directory"));
    }
    let root_path = find_browse_root_path(&current, None);
    let parent_path = resolve_parent_path(&current, root_path.as_deref());
    let allowed: HashSet<String> = parse_extensions(extensions).into_iter().collect();
    let limit = 2000usize;

    let rd = std::fs::read_dir(&current)
        .map_err(|_| BrowseError::new(403, "Unable to read directory"))?;

    let mut directories: Vec<Value> = Vec::new();
    let mut files: Vec<Value> = Vec::new();
    let mut truncated = false;
    let mut count = 0usize;

    for entry in rd.flatten() {
        if count >= limit {
            truncated = true;
            break;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.is_empty() {
            continue;
        }
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        if skip_dir_names().contains(name.as_str()) {
            continue;
        }
        let ft = match entry.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        let is_dir = ft.is_dir();
        let is_file = ft.is_file();
        if !is_dir && !is_file {
            continue;
        }
        count += 1;
        let entry_path = current.join(&name);
        let (size, mtime_ms) = match std::fs::metadata(&entry_path) {
            Ok(m) => {
                let size = if is_file {
                    Value::from(m.len())
                } else {
                    Value::Null
                };
                let mtime = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| Value::from(d.as_secs_f64() * 1000.0))
                    .unwrap_or(Value::Null);
                (size, mtime)
            }
            Err(_) => (Value::Null, Value::Null),
        };
        let extension = if is_file {
            file_extension(&name)
        } else {
            None
        };
        let addable = is_file
            && (allowed.is_empty()
                || extension.as_ref().map(|e| allowed.contains(e)).unwrap_or(false));
        let entry_val = json!({
            "name": name,
            "path": entry_path.to_string_lossy(),
            "isDirectory": is_dir,
            "size": size,
            "mtimeMs": mtime_ms,
            "extension": extension.map(Value::from).unwrap_or(Value::Null),
            "inLibrary": false,
            "addable": addable,
            "mediaId": Value::Null,
        });
        if is_dir {
            directories.push(entry_val);
        } else {
            files.push(entry_val);
        }
    }

    directories.sort_by(|a, b| {
        locale_cmp(
            a.get("name").and_then(|x| x.as_str()).unwrap_or(""),
            b.get("name").and_then(|x| x.as_str()).unwrap_or(""),
        )
    });
    files.sort_by(|a, b| {
        locale_cmp(
            a.get("name").and_then(|x| x.as_str()).unwrap_or(""),
            b.get("name").and_then(|x| x.as_str()).unwrap_or(""),
        )
    });

    let mut entries: Vec<Value> = Vec::with_capacity(directories.len() + files.len());
    entries.append(&mut directories);
    entries.append(&mut files);

    if let Some(conn) = conn {
        mark_entries_in_library(&mut entries, conn);
    }

    Ok(json!({
        "currentPath": current.to_string_lossy(),
        "parentPath": parent_path
            .map(|p| Value::from(p.to_string_lossy().to_string()))
            .unwrap_or(Value::Null),
        "rootPath": root_path
            .map(|p| Value::from(p.to_string_lossy().to_string()))
            .unwrap_or(Value::Null),
        "truncated": truncated,
        "platform": platform_string(),
        "entries": entries,
    }))
}

fn platform_string() -> &'static str {
    if cfg!(windows) {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    }
}

/// `resolveParentPath(currentPath, rootPath)`.
fn resolve_parent_path(current: &Path, root: Option<&Path>) -> Option<PathBuf> {
    let root = root?;
    let normalized_current = collapse(current);
    let normalized_root = collapse(root);
    if normalized_current == normalized_root {
        return None;
    }
    let parent = normalized_current.parent()?.to_path_buf();
    if parent == normalized_current {
        return None;
    }
    if !is_path_inside_media_roots(&parent, None) && parent != normalized_root {
        return None;
    }
    Some(parent)
}

/// `markEntriesInLibrary(entries, mediaRepo)` — per-file lookup by path
/// variants, flagging matches as already in the library.
fn mark_entries_in_library(entries: &mut [Value], conn: &Connection) {
    for entry in entries.iter_mut() {
        if entry.get("isDirectory").and_then(|x| x.as_bool()).unwrap_or(false) {
            continue;
        }
        let path = match entry.get("path").and_then(|x| x.as_str()) {
            Some(p) => p.to_string(),
            None => continue,
        };
        let variants = build_path_lookup_variants(&path);
        if let Ok(Some(row)) = media_repo::find_by_path_variants(conn, &variants) {
            if let Some(obj) = entry.as_object_mut() {
                obj.insert("inLibrary".into(), Value::Bool(true));
                obj.insert("addable".into(), Value::Bool(false));
                obj.insert(
                    "mediaId".into(),
                    row.get("id").cloned().unwrap_or(Value::Null),
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Access control (`browseOperations.js` checkAccess / physicalPath).
// ---------------------------------------------------------------------------

pub(crate) struct Access {
    pub(crate) resolved: PathBuf,
    pub(crate) physical: PathBuf,
}

fn access_error(resolved: &Path) -> BrowseError {
    BrowseError::new(
        403,
        format!("Path is outside configured media roots: {}", resolved.to_string_lossy()),
    )
}

/// Canonicalize the longest existing ancestor, then re-append the missing tail
/// (mirrors `physicalPath`). Falls back to the lexical path when nothing
/// canonicalizes.
fn physical_path(resolved: &Path) -> PathBuf {
    let mut existing = resolved.to_path_buf();
    loop {
        match std::fs::canonicalize(&existing) {
            Ok(canon) => {
                let rel = pathdiff(&existing, resolved);
                return strip_unc(&canon).join(rel);
            }
            Err(_) => {
                let parent = existing.parent().map(|p| p.to_path_buf());
                match parent {
                    Some(p) if p != existing => existing = p,
                    _ => return resolved.to_path_buf(),
                }
            }
        }
    }
}

/// The portion of `full` below `base` (both lexical) — `path.relative(base, full)`
/// for the nested case used by `physicalPath`.
fn pathdiff(base: &Path, full: &Path) -> PathBuf {
    full.strip_prefix(base)
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|_| PathBuf::new())
}

/// Drop the Windows `\\?\` verbatim prefix `canonicalize` adds.
fn strip_unc(p: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let s = p.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    p.to_path_buf()
}

fn is_physical_path_inside_media_roots(target: &Path, env_value: Option<&str>) -> bool {
    let configured: Vec<PathBuf> = match env_value {
        Some(ev) if !ev.trim().is_empty() => ev
            .split(',')
            .map(|r| r.trim())
            .filter(|r| !r.is_empty())
            .map(resolve_abs)
            .collect(),
        _ => list_media_roots(env_value)
            .into_iter()
            .filter_map(|r| r.get("path").and_then(|x| x.as_str()).map(PathBuf::from))
            .collect(),
    };
    configured.iter().any(|root| {
        std::fs::canonicalize(root)
            .map(|canon| is_path_inside_root(target, &strip_unc(&canon)))
            .unwrap_or(false)
    })
}

pub(crate) fn check_access(entry_path: &str, allow_missing: bool) -> Result<Access, BrowseError> {
    let resolved = resolve_abs(entry_path);
    if !is_path_inside_media_roots(&resolved, None) {
        return Err(access_error(&resolved));
    }
    let physical = if allow_missing {
        physical_path(&resolved)
    } else {
        match std::fs::canonicalize(&resolved) {
            Ok(c) => strip_unc(&c),
            Err(e) => {
                if e.kind() == std::io::ErrorKind::NotFound {
                    physical_path(&resolved)
                } else {
                    return Err(BrowseError::new(500, e.to_string()));
                }
            }
        }
    };
    if !is_physical_path_inside_media_roots(&physical, None) {
        return Err(access_error(&resolved));
    }
    Ok(Access { resolved, physical })
}

fn is_path_inside(parent: &Path, child: &Path) -> bool {
    let p = collapse(parent);
    let c = collapse(child);
    c == p || c.starts_with(&p)
}

// ---------------------------------------------------------------------------
// Operations (`browseOperations.js`).
// ---------------------------------------------------------------------------

/// `validateEntries(entries)` → list of entry paths, or a 400 error.
pub fn validate_entries(entries: Option<&Value>) -> Result<Vec<String>, BrowseError> {
    let arr = match entries {
        Some(Value::Array(a)) if !a.is_empty() => a,
        _ => {
            return Err(BrowseError::new(
                400,
                "Entries array is required and must be non-empty",
            ))
        }
    };
    let mut out = Vec::with_capacity(arr.len());
    for entry in arr {
        match entry.get("path") {
            Some(Value::String(s)) if !s.trim().is_empty() => out.push(s.clone()),
            _ => {
                return Err(BrowseError::new(
                    400,
                    r#"Each entry must have a non-empty string "path""#,
                ))
            }
        }
    }
    Ok(out)
}

fn remove_recursive(target: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(target)?;
    if meta.is_dir() {
        std::fs::remove_dir_all(target)
    } else {
        std::fs::remove_file(target)
    }
}

/// `deleteEntries(entries)` → `{ deleted, failed }`.
pub fn delete_entries(entries: &[String]) -> Value {
    let mut deleted = Vec::new();
    let mut failed = Vec::new();
    for entry in entries {
        match check_access(entry, false).and_then(|a| {
            remove_recursive(&a.resolved).map_err(|e| BrowseError::new(500, e.to_string()))
        }) {
            Ok(()) => deleted.push(Value::from(entry.clone())),
            Err(e) => failed.push(json!({ "path": entry, "reason": e.message })),
        }
    }
    json!({ "deleted": deleted, "failed": failed })
}

fn target_exists(target: &Path) -> bool {
    std::fs::symlink_metadata(target).is_ok()
}

fn copy_recursive(src: &Path, dest: &Path) -> std::io::Result<()> {
    let meta = std::fs::metadata(src)?;
    if meta.is_dir() {
        copy_dir_all(src, dest)
    } else {
        std::fs::copy(src, dest).map(|_| ())
    }
}

fn copy_dir_all(src: &Path, dest: &Path) -> std::io::Result<()> {
    std::fs::create_dir(dest)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dest.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_all(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// Shared conflict reason used by copy/move for an existing destination.
fn conflict_reason(target: &Path) -> String {
    format!(
        "A file or folder already exists at destination: {}",
        target.to_string_lossy()
    )
}

/// `copyEntries(entries, destination)` → `{ copied, failed }`.
pub fn copy_entries(entries: &[String], destination: &str) -> Result<Value, BrowseError> {
    let dest = check_access(destination, true)?;
    let mut copied = Vec::new();
    let mut failed = Vec::new();
    for entry in entries {
        match copy_one(entry, &dest) {
            Ok(()) => copied.push(Value::from(entry.clone())),
            Err(f) => failed.push(f),
        }
    }
    Ok(json!({ "copied": copied, "failed": failed }))
}

fn copy_one(entry: &str, dest: &Access) -> Result<(), Value> {
    let src = check_access(entry, false).map_err(|e| json!({ "path": entry, "reason": e.message }))?;
    let is_dir = std::fs::metadata(&src.resolved)
        .map(|m| m.is_dir())
        .unwrap_or(false);
    if is_dir && is_path_inside(&src.physical, &dest.physical) {
        return Err(json!({ "path": entry, "reason": "Cannot copy a directory into itself" }));
    }
    let basename = src.resolved.file_name().unwrap_or_default();
    let target = dest.resolved.join(basename);
    if target_exists(&target) {
        return Err(json!({ "path": entry, "reason": conflict_reason(&target), "status": 409 }));
    }
    copy_recursive(&src.resolved, &target)
        .map_err(|e| json!({ "path": entry, "reason": e.to_string() }))
}

/// `moveEntries(entries, destination)` → `{ moved, failed }`.
pub fn move_entries(entries: &[String], destination: &str) -> Result<Value, BrowseError> {
    let dest = check_access(destination, true)?;
    let mut moved = Vec::new();
    let mut failed = Vec::new();
    for entry in entries {
        match move_one(entry, &dest) {
            Ok(()) => moved.push(Value::from(entry.clone())),
            Err(f) => failed.push(f),
        }
    }
    Ok(json!({ "moved": moved, "failed": failed }))
}

fn move_one(entry: &str, dest: &Access) -> Result<(), Value> {
    let src = check_access(entry, false).map_err(|e| json!({ "path": entry, "reason": e.message }))?;
    let is_dir = std::fs::metadata(&src.resolved)
        .map(|m| m.is_dir())
        .unwrap_or(false);
    if is_dir && is_path_inside(&src.physical, &dest.physical) {
        return Err(json!({ "path": entry, "reason": "Cannot move a directory into itself" }));
    }
    let basename = src.resolved.file_name().unwrap_or_default();
    let target = dest.resolved.join(basename);
    if target_exists(&target) {
        return Err(json!({ "path": entry, "reason": conflict_reason(&target), "status": 409 }));
    }
    rename_cross_device(&src.resolved, &target)
        .map_err(|e| json!({ "path": entry, "reason": e.to_string() }))
}

/// `fs.rename`, falling back to copy+delete across devices (`EXDEV`).
fn rename_cross_device(src: &Path, target: &Path) -> std::io::Result<()> {
    match std::fs::rename(src, target) {
        Ok(()) => Ok(()),
        Err(_) => {
            copy_recursive(src, target)?;
            remove_recursive(src)
        }
    }
}

/// First failed entry's 409 reason, used by the single-entry copy/move short
/// circuit the controller performs.
pub fn single_entry_conflict(result: &Value, entry_count: usize) -> Option<String> {
    if entry_count != 1 {
        return None;
    }
    // Node: `result.failed[0]?.status === 409` — always the `failed` list.
    let first = result.get("failed")?.as_array()?.first()?;
    if first.get("status").and_then(|x| x.as_i64()) == Some(409) {
        first.get("reason").and_then(|x| x.as_str()).map(String::from)
    } else {
        None
    }
}

/// `createFolder(targetPath)` → `{ created }`.
pub fn create_folder(target_path: &str) -> Result<Value, BrowseError> {
    let access = check_access(target_path, true)?;
    std::fs::create_dir(&access.resolved).map_err(|e| {
        // Return a stable, locale-independent message for the common
        // already-exists case (the OS error text is localized on Windows).
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            BrowseError::new(409, "A file or folder with this name already exists")
        } else {
            BrowseError::new(500, e.to_string())
        }
    })?;
    Ok(json!({ "created": target_path }))
}

/// `createFile(targetPath)` → `{ created }`: an empty file, never over an
/// existing one (flag `wx`).
pub fn create_file(target_path: &str) -> Result<Value, BrowseError> {
    let access = check_access(target_path, true)?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&access.resolved)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                BrowseError::new(409, "A file or folder with this name already exists")
            } else {
                BrowseError::new(500, e.to_string())
            }
        })?;
    Ok(json!({ "created": target_path }))
}

/// `renameEntry(oldPath, newName)` → `{ renamed }`.
pub fn rename_entry(old_path: &str, new_name: &str) -> Result<Value, BrowseError> {
    let old = check_access(old_path, false)?;
    let dir = old
        .resolved
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| old.resolved.clone());
    let resolved_new = dir.join(new_name);
    // New name must be a bare basename.
    let basename_ok = Path::new(new_name)
        .file_name()
        .map(|n| n.to_string_lossy() == new_name)
        .unwrap_or(false);
    if !basename_ok || new_name.trim().is_empty() {
        return Err(BrowseError::new(400, "Invalid name"));
    }
    check_access(&resolved_new.to_string_lossy(), true)?;
    if target_exists(&resolved_new) {
        return Err(BrowseError::new(
            409,
            "A file or folder with this name already exists",
        ));
    }
    std::fs::rename(&old.resolved, &resolved_new)
        .map_err(|e| BrowseError::new(500, e.to_string()))?;
    Ok(json!({ "renamed": resolved_new.to_string_lossy() }))
}
