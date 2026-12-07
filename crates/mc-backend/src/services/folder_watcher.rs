//! Port of `app/tasks/parcelFolderWatcher.ts` on top of the `notify` crate:
//! one recursive subscription per root (polling for UNC / `/Volumes` roots or
//! when the native watch fails), dotfile + exclude + per-root extension
//! filtering, an awaitWriteFinish-style settle on create, and `add` / `unlink`
//! emission. Updates are ignored. Dropping the watcher closes it.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use notify::event::{EventKind, ModifyKind, RenameMode};
use notify::{Config, PollWatcher, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc;

use crate::paths::normalize_media_path;
use crate::repositories::watched_folders::is_path_under_excluded;

/// `add` (true) / `unlink` (false) for one path.
pub type EmitFn = Arc<dyn Fn(bool, String) + Send + Sync>;

struct ExtRoot {
    root_key: String,
    exts: Vec<String>,
}

struct Filter {
    excluded: Vec<String>,
    ext_by_folder: Vec<ExtRoot>,
}

impl Filter {
    /// `shouldIgnore(filePath)`.
    fn should_ignore(&self, file_path: &str) -> bool {
        // /(^|[\/\\])\../
        let b = file_path.as_bytes();
        for i in 0..b.len() {
            if b[i] == b'.' && (i == 0 || b[i - 1] == b'/' || b[i - 1] == b'\\') && i + 1 < b.len() {
                return true;
            }
        }
        is_path_under_excluded(file_path, &self.excluded)
    }

    /// `matchesWatchedExtension(filePath)`.
    fn matches_extension(&self, file_path: &str) -> bool {
        if self.ext_by_folder.is_empty() {
            return true;
        }
        let normalized = {
            let n = normalize_media_path(file_path);
            if n.is_empty() {
                file_path.to_string()
            } else {
                n
            }
        };
        let key = normalized.replace('\\', "/").to_lowercase();
        let ext = win32_extname(&normalized).to_lowercase();
        if ext.is_empty() {
            return false;
        }
        let mut best: Option<&ExtRoot> = None;
        for entry in &self.ext_by_folder {
            if key == entry.root_key || key.starts_with(&format!("{}/", entry.root_key)) {
                if best.map(|b| entry.root_key.len() > b.root_key.len()).unwrap_or(true) {
                    best = Some(entry);
                }
            }
        }
        match best {
            Some(b) => b.exts.iter().any(|e| *e == ext),
            None => false,
        }
    }
}

/// `path.win32.extname(p)` without the leading dot.
fn win32_extname(p: &str) -> String {
    let base = p.rsplit(['/', '\\']).next().unwrap_or("");
    match base.rfind('.') {
        Some(i) if i > 0 => base[i + 1..].to_string(),
        _ => String::new(),
    }
}

/// `needsPollingForPath(root)`.
fn needs_polling(root: &str) -> bool {
    let b = root.as_bytes();
    if b.len() > 2 && b[0] == b'\\' && b[1] == b'\\' {
        if let Some(pos) = root[2..].find('\\') {
            if pos > 0 {
                return true;
            }
        }
    }
    let fwd = root.replace('\\', "/");
    if let Some(rest) = fwd.strip_prefix("//") {
        if let Some(pos) = rest.find('/') {
            if pos > 0 {
                return true;
            }
        }
    }
    cfg!(target_os = "macos") && (fwd == "/Volumes" || fwd.starts_with("/Volumes/"))
}

/// `stabilityThresholdMs(usePolling)`.
fn settle_ms(polling: bool) -> u64 {
    if polling {
        1500
    } else {
        1000
    }
}

enum Raw {
    Create(String, u64),
    Delete(String),
}

/// A running folder watcher. Dropping it closes every subscription.
pub struct FolderWatcher {
    _watchers: Vec<Box<dyn Watcher + Send>>,
    closed: Arc<AtomicBool>,
}

impl Drop for FolderWatcher {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
    }
}

/// `watchFolders({ folderPaths, extensionsByFolder, excludedPaths })`. Must be
/// called inside the tokio runtime (it spawns the settle task); the native
/// subscription setup is blocking, so callers run it on `spawn_blocking`
/// with the handle.
pub fn watch_folders(
    handle: tokio::runtime::Handle,
    folder_paths: &[String],
    extensions_by_folder: &[(String, Vec<String>)],
    excluded_paths: &[String],
    emit: EmitFn,
) -> (FolderWatcher, bool) {
    let filter = Arc::new(Filter {
        excluded: excluded_paths
            .iter()
            .map(|p| normalize_media_path(p))
            .filter(|p| !p.is_empty())
            .collect(),
        ext_by_folder: extensions_by_folder
            .iter()
            .map(|(root, exts)| {
                let n = normalize_media_path(root);
                let normalized = if n.is_empty() { root.clone() } else { n };
                ExtRoot {
                    root_key: normalized
                        .replace('\\', "/")
                        .to_lowercase()
                        .trim_end_matches('/')
                        .to_string(),
                    exts: exts
                        .iter()
                        .map(|e| e.strip_prefix('.').unwrap_or(e).to_lowercase())
                        .collect(),
                }
            })
            .collect(),
    });

    let source: Vec<String> = if !folder_paths.is_empty() {
        folder_paths.to_vec()
    } else {
        extensions_by_folder.iter().map(|(k, _)| k.clone()).collect()
    };
    let mut roots: Vec<String> = Vec::new();
    for item in source {
        let n = normalize_media_path(&item);
        let r = if n.is_empty() { item } else { n };
        if !r.is_empty() && !roots.contains(&r) {
            roots.push(r);
        }
    }

    let closed = Arc::new(AtomicBool::new(false));
    let (tx, mut rx) = mpsc::unbounded_channel::<Raw>();
    let mut watchers: Vec<Box<dyn Watcher + Send>> = Vec::new();

    for root in &roots {
        let polling = needs_polling(root);
        let make_handler = |settle: u64| {
            let tx = tx.clone();
            let filter = filter.clone();
            move |res: notify::Result<notify::Event>| {
                let Ok(event) = res else { return };
                let push = |create: bool, p: &Path| {
                    let fp = p.to_string_lossy().into_owned();
                    if fp.is_empty() || filter.should_ignore(&fp) || !filter.matches_extension(&fp) {
                        return;
                    }
                    let _ = tx.send(if create { Raw::Create(fp, settle) } else { Raw::Delete(fp) });
                };
                match event.kind {
                    EventKind::Create(_) => event.paths.iter().for_each(|p| push(true, p)),
                    EventKind::Remove(_) => event.paths.iter().for_each(|p| push(false, p)),
                    EventKind::Modify(ModifyKind::Name(mode)) => match mode {
                        RenameMode::From => event.paths.iter().for_each(|p| push(false, p)),
                        RenameMode::To => event.paths.iter().for_each(|p| push(true, p)),
                        RenameMode::Both => {
                            if let Some(p) = event.paths.first() {
                                push(false, p);
                            }
                            if let Some(p) = event.paths.get(1) {
                                push(true, p);
                            }
                        }
                        _ => event.paths.iter().for_each(|p| push(p.exists(), p)),
                    },
                    _ => {}
                }
            }
        };

        let start_poll = |settle: u64| -> Option<Box<dyn Watcher + Send>> {
            let cfg = Config::default().with_poll_interval(Duration::from_millis(1000));
            let mut w = PollWatcher::new(make_handler(settle), cfg).ok()?;
            w.watch(Path::new(root), RecursiveMode::Recursive).ok()?;
            Some(Box::new(w))
        };

        if polling {
            if let Some(w) = start_poll(settle_ms(true)) {
                watchers.push(w);
            }
            continue;
        }
        let native = RecommendedWatcher::new(make_handler(settle_ms(false)), Config::default())
            .and_then(|mut w| w.watch(Path::new(root), RecursiveMode::Recursive).map(|_| w));
        match native {
            Ok(w) => watchers.push(Box::new(w)),
            Err(e) => {
                tracing::warn!("[watcher] native subscribe failed, falling back to polling: {root} {e}");
                // Node keeps the native settle threshold for a non-UNC root.
                if let Some(w) = start_poll(settle_ms(false)) {
                    watchers.push(w);
                }
            }
        }
    }
    drop(tx);

    // Settle + emit task: ends when every subscription is dropped.
    let closed_task = closed.clone();
    handle.spawn(async move {
        let pending: Arc<Mutex<HashMap<String, u64>>> = Arc::new(Mutex::new(HashMap::new()));
        let mut seq: u64 = 0;
        while let Some(raw) = rx.recv().await {
            if closed_task.load(Ordering::SeqCst) {
                break;
            }
            match raw {
                Raw::Create(fp, settle) => {
                    seq += 1;
                    let token = seq;
                    pending.lock().unwrap().insert(fp.clone(), token);
                    let pending = pending.clone();
                    let emit = emit.clone();
                    let closed = closed_task.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_millis(settle)).await;
                        {
                            let mut map = pending.lock().unwrap();
                            if map.get(&fp) != Some(&token) {
                                return;
                            }
                            map.remove(&fp);
                        }
                        if closed.load(Ordering::SeqCst) {
                            return;
                        }
                        if !Path::new(&fp).exists() {
                            return;
                        }
                        emit(true, fp);
                    });
                }
                Raw::Delete(fp) => {
                    pending.lock().unwrap().remove(&fp);
                    emit(false, fp);
                }
            }
        }
    });

    let has_roots = !roots.is_empty();
    (
        FolderWatcher {
            _watchers: watchers,
            closed,
        },
        has_roots,
    )
}
