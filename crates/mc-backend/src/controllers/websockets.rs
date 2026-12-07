//! Port of the express-ws sockets mounted at the server root:
//! `/watcher` (`app/tasks/watcherWsHandler.ts`) and `/moving`
//! (`app/tasks/movingWsHandler.ts`). Neither is behind the `/api` auth gate.

use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Map, Value};
use tokio::sync::mpsc::{self, UnboundedSender};

use crate::services::folder_watcher::{self, FolderWatcher};
use crate::services::move_file::{self, codes, PreparedMoveItem};
use crate::services::watcher_sync::{self as ws_sync, js_string, FolderState};

const FILE_EVENT_DEBOUNCE_MS: u64 = 200;

/// Splits the socket into an outbound queue (writer task) and an inbound
/// stream of text frames; `on_text(None)` marks the close.
fn spawn_io(socket: WebSocket) -> (UnboundedSender<String>, mpsc::UnboundedReceiver<Option<String>>) {
    let (mut sink, mut stream) = socket.split();
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
    tokio::spawn(async move {
        while let Some(text) = out_rx.recv().await {
            if sink.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
    });
    let (in_tx, in_rx) = mpsc::unbounded_channel::<Option<String>>();
    tokio::spawn(async move {
        while let Some(msg) = stream.next().await {
            let text = match msg {
                Ok(Message::Text(t)) => t.to_string(),
                Ok(Message::Binary(b)) => String::from_utf8_lossy(&b).into_owned(),
                Ok(Message::Close(_)) | Err(_) => break,
                Ok(_) => continue,
            };
            if in_tx.send(Some(text)).is_err() {
                return;
            }
        }
        let _ = in_tx.send(None);
    });
    (out_tx, in_rx)
}

fn send(out: &UnboundedSender<String>, payload: Value) {
    let _ = out.send(payload.to_string());
}

// ============================================================================
// /watcher
// ============================================================================

pub async fn ws_watcher(ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(watcher_socket)
}

enum Ev {
    Client(String),
    Fs { gen: u64, add: bool, path: String },
    Ready { gen: u64, watcher: FolderWatcher, has_roots: bool },
    Debounce(u64),
    FullDone { epoch: u64, res: Result<Vec<FolderState>, String> },
    RefreshDone { epoch: u64, res: Result<Vec<FolderState>, String> },
    Closed,
}

struct WatcherActor {
    out: UnboundedSender<String>,
    ev: UnboundedSender<Ev>,
    watcher: Option<FolderWatcher>,
    watched_folders: Vec<Value>,
    states: Vec<FolderState>,
    /// Bumped by `setFolders` / `reset`: a sync result computed against an
    /// older folder set is discarded (Node mutates orphaned state objects).
    epoch: u64,
    processing: bool,
    pending_full: bool,
    pending_refresh: bool,
    pending_events: Vec<(bool, String)>,
    debounce_seq: u64,
    last_key: String,
    scan_active: bool,
    scan_failed: bool,
    scan_error: Option<String>,
    gen: u64,
}

async fn watcher_socket(socket: WebSocket) {
    let (out, mut inbound) = spawn_io(socket);
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<Ev>();
    {
        let ev_tx = ev_tx.clone();
        tokio::spawn(async move {
            while let Some(m) = inbound.recv().await {
                match m {
                    Some(t) => {
                        let _ = ev_tx.send(Ev::Client(t));
                    }
                    None => break,
                }
            }
            let _ = ev_tx.send(Ev::Closed);
        });
    }
    let mut a = WatcherActor {
        out,
        ev: ev_tx,
        watcher: None,
        watched_folders: Vec::new(),
        states: Vec::new(),
        epoch: 0,
        processing: false,
        pending_full: false,
        pending_refresh: false,
        pending_events: Vec::new(),
        debounce_seq: 0,
        last_key: String::new(),
        scan_active: false,
        scan_failed: false,
        scan_error: None,
        gen: 0,
    };
    while let Some(ev) = ev_rx.recv().await {
        match ev {
            Ev::Client(text) => a.on_message(&text),
            Ev::Fs { gen, add, path } => {
                if gen == a.gen && a.watcher.is_some() {
                    a.queue_file_event(add, path);
                }
            }
            Ev::Ready { gen, watcher, has_roots } => {
                if gen != a.gen {
                    drop(watcher);
                    continue;
                }
                a.watcher = Some(watcher);
                // With no roots Node emits `ready` before any listener is
                // attached, so no full sync ever runs.
                if has_roots {
                    a.run_full_sync();
                }
            }
            Ev::Debounce(seq) => {
                if seq == a.debounce_seq && !a.processing && a.process_pending_events() {
                    a.send_reports();
                }
            }
            Ev::FullDone { epoch, res } => a.on_full_done(epoch, res),
            Ev::RefreshDone { epoch, res } => a.on_refresh_done(epoch, res),
            Ev::Closed => {
                a.gen += 1;
                a.debounce_seq += 1;
                a.watcher = None;
                break;
            }
        }
    }
}

/// `{ folderPath: string[] }` → ordered `(root, exts)` entries.
fn parse_extensions_map(v: Option<&Value>) -> Vec<(String, Vec<String>)> {
    match v {
        Some(Value::Object(m)) => m
            .iter()
            .map(|(k, exts)| {
                let list = match exts {
                    Value::Array(a) => a
                        .iter()
                        .map(|e| match e {
                            Value::Null | Value::Bool(false) => String::new(),
                            Value::String(s) => s.clone(),
                            Value::Number(n) if n.as_f64() == Some(0.0) => String::new(),
                            other => js_string(other),
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                (k.clone(), list)
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn error_message_db() -> String {
    "No active library database".to_string()
}

fn open_active_db() -> Result<rusqlite::Connection, String> {
    let path = crate::runtime::active_db().ok_or_else(error_message_db)?;
    crate::db::open_readonly(&path).map_err(|e| e.to_string())
}

impl WatcherActor {
    fn send_reports(&self) {
        send(&self.out, json!({"type": "files", "data": ws_sync::get_reports(&self.states)}));
    }

    fn send_scan_start(&self) {
        if self.watched_folders.is_empty() {
            return;
        }
        let names: Vec<String> = self.watched_folders.iter().map(ws_sync::scan_start_folder_name).collect();
        send(
            &self.out,
            json!({"type": "scanStart", "data": {"folderCount": self.watched_folders.len(), "folderNames": names}}),
        );
    }

    fn send_scan_complete(&self) {
        let reports = ws_sync::get_reports(&self.states);
        let mut data = ws_sync::build_scan_summary(&reports);
        data.insert("failed".into(), Value::Bool(self.scan_failed));
        if let Some(e) = &self.scan_error {
            data.insert("error".into(), Value::String(e.clone()));
        }
        send(&self.out, json!({"type": "scanComplete", "data": Value::Object(data)}));
    }

    fn process_pending_events(&mut self) -> bool {
        if self.pending_events.is_empty() {
            return false;
        }
        let queued = std::mem::take(&mut self.pending_events);
        let mut changed = false;
        for (add, path) in queued {
            changed = ws_sync::apply_file_event(&mut self.states, add, &path) || changed;
        }
        changed
    }

    fn queue_file_event(&mut self, add: bool, path: String) {
        self.pending_events.push((add, path));
        if self.processing {
            return;
        }
        self.debounce_seq += 1;
        let seq = self.debounce_seq;
        let ev = self.ev.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(FILE_EVENT_DEBOUNCE_MS)).await;
            let _ = ev.send(Ev::Debounce(seq));
        });
    }

    fn set_folders(&mut self, folders: &[Value]) {
        self.epoch += 1;
        self.states = ws_sync::build_folder_states(folders);
    }

    fn run_full_sync(&mut self) {
        if self.watcher.is_none() {
            return;
        }
        if self.processing {
            self.pending_full = true;
            return;
        }
        self.processing = true;
        self.pending_full = false;
        if !self.scan_active {
            self.scan_active = true;
            self.scan_failed = false;
            self.scan_error = None;
            self.send_scan_start();
        }
        let folders = self.watched_folders.clone();
        self.set_folders(&folders);
        let mut states = self.states.clone();
        let epoch = self.epoch;
        let ev = self.ev.clone();
        let auto_target = crate::runtime::active_db();
        tokio::task::spawn_blocking(move || {
            let res = open_active_db()
                .and_then(|conn| ws_sync::full_sync(&conn, &mut states).map_err(|e| e.to_string()))
                .map(|_| states);
            if res.is_ok() {
                // `requestAutomaticCopyDiscovery(db, folders.map(f => ({key: f.path,
                // excluded: f.excludedPaths || []})), 'folder_update')`.
                if let Some(db_path) = auto_target.as_deref() {
                    let roots: Vec<_> = folders
                        .iter()
                        .filter_map(|f| {
                            let key = f.get("path")?.as_str()?;
                            Some(crate::controllers::copy_discovery::AutoRootInput::local(
                                key,
                                Some(ws_sync::excluded_paths(f)),
                            ))
                        })
                        .collect();
                    crate::controllers::copy_discovery::request_on_library(db_path, &roots, "folder_update", false);
                }
            }
            let _ = ev.send(Ev::FullDone { epoch, res });
        });
    }

    fn on_full_done(&mut self, epoch: u64, res: Result<Vec<FolderState>, String>) {
        match res {
            Ok(states) => {
                if epoch == self.epoch {
                    self.states = states;
                }
                if !self.pending_events.is_empty() {
                    tracing::info!(
                        "[watcher] dropping {} file events queued during fullSync",
                        self.pending_events.len()
                    );
                    self.pending_events.clear();
                }
                self.send_reports();
            }
            Err(e) => {
                self.scan_failed = true;
                self.scan_error = Some(e.clone());
                tracing::error!("Error in watcher full sync: {e}");
            }
        }
        self.processing = false;
        if self.pending_full {
            self.pending_full = false;
            self.run_full_sync();
        } else if self.pending_refresh {
            self.pending_refresh = false;
            self.run_db_refresh();
        } else if self.scan_active {
            self.send_scan_complete();
            self.scan_active = false;
            self.scan_failed = false;
            self.scan_error = None;
        }
    }

    fn run_db_refresh(&mut self) {
        if self.watcher.is_none() {
            return;
        }
        if self.processing {
            self.pending_refresh = true;
            return;
        }
        self.processing = true;
        let folders = self.watched_folders.clone();
        ws_sync::sync_folder_metadata(&mut self.states, &folders);
        let mut states = self.states.clone();
        let epoch = self.epoch;
        let ev = self.ev.clone();
        tokio::task::spawn_blocking(move || {
            let res = open_active_db()
                .and_then(|conn| ws_sync::refresh_db_paths(&conn, &mut states).map_err(|e| e.to_string()))
                .map(|_| states);
            let _ = ev.send(Ev::RefreshDone { epoch, res });
        });
    }

    fn on_refresh_done(&mut self, epoch: u64, res: Result<Vec<FolderState>, String>) {
        match res {
            Ok(states) => {
                if epoch == self.epoch {
                    self.states = states;
                }
                self.send_reports();
            }
            Err(e) => tracing::error!("Error in watcher db refresh: {e}"),
        }
        self.processing = false;
        if self.process_pending_events() {
            self.send_reports();
        }
        if self.pending_full {
            self.pending_full = false;
            self.run_full_sync();
        } else if self.pending_refresh {
            self.pending_refresh = false;
            self.run_db_refresh();
        }
    }

    fn start_watcher(&mut self, folders: &[Value], extensions: Vec<(String, Vec<String>)>) {
        self.gen += 1;
        let gen = self.gen;
        self.watcher = None;
        let folder_paths: Vec<String> = folders
            .iter()
            .map(|f| match f.get("path") {
                Some(Value::String(s)) => s.clone(),
                Some(other) => js_string(other),
                None => "undefined".into(),
            })
            .collect();
        let excluded = ws_sync::collect_excluded_watch_paths(folders);
        self.set_folders(folders);

        let ev = self.ev.clone();
        let handle = tokio::runtime::Handle::current();
        // `pinSourceDb(db)`: a stale watcher must not notify a newer library.
        let auto_target = crate::runtime::active_db();
        tokio::task::spawn_blocking(move || {
            let emit_ev = ev.clone();
            let emit: folder_watcher::EmitFn = std::sync::Arc::new(move |add, path| {
                if add {
                    if let Some(db_path) = auto_target.as_deref() {
                        crate::controllers::copy_discovery::request_on_library(
                            db_path,
                            &[crate::controllers::copy_discovery::AutoRootInput::local(&path, None)],
                            "folder_update",
                            false,
                        );
                    }
                }
                let _ = emit_ev.send(Ev::Fs { gen, add, path });
            });
            let (watcher, has_roots) =
                folder_watcher::watch_folders(handle, &folder_paths, &extensions, &excluded, emit);
            let _ = ev.send(Ev::Ready { gen, watcher, has_roots });
        });
    }

    fn update_watcher(&mut self, folders: Vec<Value>, extensions: Vec<(String, Vec<String>)>) {
        let next_key = ws_sync::folders_config_key(&folders);
        let unchanged = ws_sync::folders_config_unchanged(&self.last_key, &folders);
        self.watched_folders = folders.clone();
        self.last_key = next_key;
        if self.watcher.is_some() && unchanged {
            if !self.processing {
                self.run_db_refresh();
            } else {
                self.pending_refresh = true;
            }
            return;
        }
        self.start_watcher(&folders, extensions);
    }

    fn on_message(&mut self, text: &str) {
        let data: Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("Error processing WebSocket message: {e}");
                return;
            }
        };
        let Some(obj) = data.as_object() else { return };
        let folders = || -> Option<Vec<Value>> {
            match obj.get("folders") {
                None | Some(Value::Null) | Some(Value::Bool(false)) => Some(Vec::new()),
                Some(Value::Array(a)) => Some(a.clone()),
                Some(Value::String(s)) if s.is_empty() => Some(Vec::new()),
                Some(Value::Number(n)) if n.as_f64() == Some(0.0) => Some(Vec::new()),
                _ => None,
            }
        };
        match obj.get("type").and_then(Value::as_str) {
            Some("start") => {
                let Some(f) = folders() else {
                    tracing::error!("Error processing WebSocket message: invalid folders");
                    return;
                };
                self.watched_folders = f.clone();
                self.last_key = ws_sync::folders_config_key(&f);
                self.start_watcher(&f, parse_extensions_map(obj.get("extensions")));
            }
            Some("update") => {
                let Some(f) = folders() else {
                    tracing::error!("Error processing WebSocket message: invalid folders");
                    return;
                };
                self.update_watcher(f, parse_extensions_map(obj.get("extensions")));
            }
            Some("refresh") => {
                if self.watcher.is_none() {
                    return;
                }
                if !self.processing {
                    self.run_db_refresh();
                } else {
                    self.pending_refresh = true;
                }
            }
            Some("rescan") => {
                if self.watcher.is_some() {
                    self.run_full_sync();
                }
            }
            Some("stop") => {
                self.gen += 1;
                self.watcher = None;
                self.epoch += 1;
                self.states = Vec::new();
                self.pending_events.clear();
                self.last_key.clear();
                self.scan_active = false;
                self.scan_failed = false;
                self.scan_error = None;
                send(&self.out, json!({"type": "closed"}));
            }
            _ => {}
        }
    }
}

// ============================================================================
// /moving
// ============================================================================

pub async fn ws_moving(ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(moving_socket)
}

async fn moving_socket(socket: WebSocket) {
    let (out, mut inbound) = spawn_io(socket);
    while let Some(Some(text)) = inbound.recv().await {
        let out = out.clone();
        // Node handles every message concurrently (async handler per frame).
        tokio::task::spawn_blocking(move || {
            if handle_moving_message(&text, &out).is_err() {
                send(&out, json!({"type": "close", "moved": 0, "failed": 0, "total": 0, "error": true}));
            }
        });
    }
}

/// Inserts `key: value` only when the value is not `undefined`.
fn put(o: &mut Map<String, Value>, key: &str, v: Option<Value>) {
    if let Some(v) = v {
        o.insert(key.into(), v);
    }
}

/// `Math.round(x)`.
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

fn num(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 9.0e15 {
        json!(x as i64)
    } else {
        json!(x)
    }
}

fn handle_moving_message(text: &str, out: &UnboundedSender<String>) -> Result<(), ()> {
    let parsed: Value = serde_json::from_str(text).map_err(|e| {
        tracing::error!("Moving WebSocket error: {e}");
    })?;
    // `parsed.type` on null throws.
    if parsed.is_null() {
        return Err(());
    }
    match parsed.get("type").and_then(Value::as_str) {
        Some("move") => move_files(&parsed, out),
        Some("rename") => rename_file_on_disk(&parsed, out),
        _ => Ok(()),
    }
}

/// `normalizeMoveMessageItems(msg)` → `(id, folder)`; `None` folder = not a
/// string (`path.join` would throw). Errors mirror a JS TypeError.
fn normalize_move_items(msg: &Value) -> Result<Vec<(Option<Value>, Option<String>)>, ()> {
    if let Some(Value::Array(items)) = msg.get("items") {
        if !items.is_empty() {
            return items
                .iter()
                .map(|item| match item {
                    Value::Null => Err(()),
                    Value::Object(o) => Ok((
                        o.get("id").cloned(),
                        match o.get("folder") {
                            Some(Value::String(s)) => Some(s.clone()),
                            _ => None,
                        },
                    )),
                    // Primitive items: `.id` / `.folder` are undefined.
                    _ => Ok((None, None)),
                })
                .collect();
        }
    }
    let folder = match msg.get("folder") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(other) => js_string(other),
    };
    match msg.get("ids") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => Ok(Vec::new()),
        Some(Value::String(s)) if s.is_empty() => Ok(Vec::new()),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => Ok(Vec::new()),
        Some(Value::Array(ids)) => Ok(ids.iter().map(|id| (Some(id.clone()), Some(folder.clone()))).collect()),
        _ => Err(()),
    }
}

fn item_head(o: &mut Map<String, Value>, item: &PreparedMoveItem) {
    put(o, "id", item.id.clone());
    put(o, "fileName", item.file_name.clone().map(Value::String));
    put(o, "folder", item.folder.clone().map(Value::String));
}

fn move_files(msg: &Value, out: &UnboundedSender<String>) -> Result<(), ()> {
    let items = normalize_move_items(msg)?;
    if items.is_empty() {
        send(out, json!({"type": "close", "moved": 0, "failed": 0, "total": 0}));
        return Ok(());
    }
    let total = items.len();
    let conn = crate::runtime::active_db()
        .ok_or(())
        .and_then(|p| crate::db::open_rw(&p).map_err(|_| ()))?;
    let batch = move_file::prepare_move_items(&conn, &items)?;
    let total_bytes = batch.total_bytes;
    let (valid, pre_errors): (Vec<&PreparedMoveItem>, Vec<&PreparedMoveItem>) =
        batch.prepared.iter().partition(|i| i.error_code.is_none());

    if let Some(disk) = move_file::check_batch_disk_space(&batch.prepared, batch.bytes_needing_copy) {
        send(out, json!({"type": "init", "total": total, "totalBytes": total_bytes, "estimatedSeconds": 0}));
        for item in &valid {
            let mut o = Map::new();
            o.insert("type".into(), json!("error"));
            item_head(&mut o, item);
            o.insert("code".into(), json!("NO_SPACE"));
            o.insert("required".into(), json!(disk.required));
            o.insert("available".into(), json!(disk.available));
            send(out, Value::Object(o));
        }
        for item in &pre_errors {
            let mut o = Map::new();
            o.insert("type".into(), json!("error"));
            item_head(&mut o, item);
            o.insert("code".into(), json!(item.error_code.unwrap_or(codes::UNKNOWN)));
            send(out, Value::Object(o));
        }
        send(
            out,
            json!({"type": "close", "moved": 0, "failed": total, "total": total, "totalBytes": total_bytes}),
        );
        return Ok(());
    }

    let estimated = move_file::estimate_seconds(total_bytes, batch.bytes_needing_copy);
    send(
        out,
        json!({"type": "init", "total": total, "totalBytes": total_bytes, "estimatedSeconds": estimated, "preFailed": pre_errors.len()}),
    );
    let mut moved = 0usize;
    let mut failed = pre_errors.len();
    let mut processed = pre_errors.len();
    let started = Instant::now();
    let mut bytes_copied: u64 = 0;

    for item in &pre_errors {
        let mut o = Map::new();
        o.insert("type".into(), json!("error"));
        item_head(&mut o, item);
        o.insert("code".into(), json!(item.error_code.unwrap_or(codes::UNKNOWN)));
        send(out, Value::Object(o));
    }

    for item in &valid {
        processed += 1;
        if item.skip {
            bytes_copied += item.size.unwrap_or(0);
            moved += 1;
            let mut o = Map::new();
            o.insert("type".into(), json!("success"));
            item_head(&mut o, item);
            put(&mut o, "newPath", item.new_path.clone().map(Value::String));
            o.insert("skipped".into(), json!(true));
            send(out, Value::Object(o));
            continue;
        }
        let file_start = bytes_copied;
        let old_path = item.old_path.clone().unwrap_or_default();
        let new_path = item.new_path.clone().unwrap_or_default();
        let mut on_progress = |transferred: u64, size: u64| {
            let current = file_start + transferred;
            let elapsed = started.elapsed().as_millis() as f64 / 1000.0;
            let speed = if elapsed > 0.0 { current as f64 / elapsed } else { 0.0 };
            let remaining = (total_bytes as f64 - current as f64).max(0.0);
            let eta = if speed > 0.0 { num((remaining / speed).ceil()) } else { json!(estimated) };
            let mut o = Map::new();
            o.insert("type".into(), json!("progress"));
            o.insert("current".into(), json!(processed));
            o.insert("total".into(), json!(total));
            put(&mut o, "fileName", item.file_name.clone().map(Value::String));
            o.insert(
                "fileProgress".into(),
                if size > 0 { num(js_round(transferred as f64 / size as f64 * 100.0)) } else { json!(100) },
            );
            o.insert(
                "overallProgress".into(),
                if total_bytes > 0 {
                    num(js_round(current as f64 / total_bytes as f64 * 100.0))
                } else {
                    num(js_round(processed as f64 / total as f64 * 100.0))
                },
            );
            o.insert("etaSeconds".into(), eta);
            o.insert("transferredBytes".into(), json!(current));
            o.insert("totalBytes".into(), json!(total_bytes));
            send(out, Value::Object(o));
        };
        match move_file::move_file_with_progress(&old_path, &new_path, &mut on_progress) {
            Ok(()) => {
                bytes_copied += item.size.unwrap_or(0);
                let db_res = item
                    .id
                    .as_ref()
                    .and_then(move_file::js_number_id)
                    .ok_or_else(|| "Media not found".to_string())
                    .and_then(|id| {
                        let mut data = Map::new();
                        data.insert("path".into(), Value::String(new_path.clone()));
                        crate::repositories::media::update_by_id(&conn, id, &data, false)
                    });
                if let Err(e) = db_res {
                    if let Err(rb) = move_file::move_file(&new_path, &old_path) {
                        tracing::error!("Rollback failed for {:?}: {}", item.file_name, rb.message);
                    }
                    failed += 1;
                    tracing::error!("Error updating database for {:?}: {e}", item.file_name);
                    let mut o = Map::new();
                    o.insert("type".into(), json!("error"));
                    item_head(&mut o, item);
                    o.insert("code".into(), json!("DB_UPDATE"));
                    o.insert("message".into(), json!(e));
                    send(out, Value::Object(o));
                    continue;
                }
                moved += 1;
                let mut o = Map::new();
                o.insert("type".into(), json!("success"));
                item_head(&mut o, item);
                put(&mut o, "newPath", item.new_path.clone().map(Value::String));
                send(out, Value::Object(o));
            }
            Err(err) => {
                failed += 1;
                tracing::error!("Error moving file {:?}: {}", item.file_name, err.message);
                let mut o = Map::new();
                o.insert("type".into(), json!("error"));
                item_head(&mut o, item);
                o.insert(
                    "code".into(),
                    json!(if err.code.is_empty() { codes::UNKNOWN.to_string() } else { err.code.clone() }),
                );
                put(&mut o, "required", err.required.map(|v| json!(v)));
                put(&mut o, "available", err.available.map(|v| json!(v)));
                o.insert("message".into(), json!(err.message));
                send(out, Value::Object(o));
            }
        }
    }

    send(
        out,
        json!({"type": "close", "moved": moved, "failed": failed, "total": total, "totalBytes": total_bytes,
               "elapsedSeconds": num((started.elapsed().as_millis() as f64 / 1000.0).ceil())}),
    );
    Ok(())
}

fn rename_file_on_disk(msg: &Value, out: &UnboundedSender<String>) -> Result<(), ()> {
    let truthy = |v: Option<&Value>| match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
        _ => true,
    };
    if !truthy(msg.get("old_path")) || !truthy(msg.get("new_path")) {
        send(out, json!({"type": "close", "moved": 0, "failed": 1, "total": 1}));
        return Ok(());
    }
    // `path.basename` on a non-string throws.
    let (Some(old_path), Some(new_path)) = (
        msg.get("old_path").and_then(Value::as_str),
        msg.get("new_path").and_then(Value::as_str),
    ) else {
        return Err(());
    };
    let prepared = move_file::prepare_rename(old_path, new_path);
    if let Some(code) = &prepared.error_code {
        send(out, json!({"type": "init", "total": 1, "totalBytes": 0, "estimatedSeconds": 0, "preFailed": 1}));
        send(out, json!({"type": "error", "fileName": prepared.file_name, "folder": prepared.folder, "code": code}));
        send(out, json!({"type": "close", "moved": 0, "failed": 1, "total": 1, "totalBytes": 0}));
        return Ok(());
    }
    let total_bytes = prepared.size.unwrap_or(0);
    let bytes_needing_copy = if prepared.cross_device { total_bytes } else { 0 };
    if let Some(disk) = move_file::check_rename_disk_space(&prepared) {
        send(out, json!({"type": "init", "total": 1, "totalBytes": total_bytes, "estimatedSeconds": 0}));
        send(
            out,
            json!({"type": "error", "fileName": prepared.file_name, "folder": prepared.folder, "code": "NO_SPACE",
                   "required": disk.required, "available": disk.available}),
        );
        send(out, json!({"type": "close", "moved": 0, "failed": 1, "total": 1, "totalBytes": total_bytes}));
        return Ok(());
    }
    let estimated = move_file::estimate_seconds(total_bytes, bytes_needing_copy);
    send(
        out,
        json!({"type": "init", "total": 1, "totalBytes": total_bytes, "estimatedSeconds": estimated, "preFailed": 0}),
    );
    let started = Instant::now();
    let mut moved = 0;
    let mut failed = 0;
    if prepared.skip {
        moved = 1;
        send(
            out,
            json!({"type": "success", "fileName": prepared.file_name, "folder": prepared.folder, "newPath": prepared.new_path, "skipped": true}),
        );
    } else {
        let mut on_progress = |transferred: u64, size: u64| {
            let elapsed = started.elapsed().as_millis() as f64 / 1000.0;
            let speed = if elapsed > 0.0 { transferred as f64 / elapsed } else { 0.0 };
            let remaining = (total_bytes as f64 - transferred as f64).max(0.0);
            let eta = if speed > 0.0 { num((remaining / speed).ceil()) } else { json!(estimated) };
            send(
                out,
                json!({"type": "progress", "current": 1, "total": 1, "fileName": prepared.file_name,
                       "fileProgress": if size > 0 { num(js_round(transferred as f64 / size as f64 * 100.0)) } else { json!(100) },
                       "overallProgress": if total_bytes > 0 { num(js_round(transferred as f64 / total_bytes as f64 * 100.0)) } else { json!(100) },
                       "etaSeconds": eta, "transferredBytes": transferred, "totalBytes": total_bytes}),
            );
        };
        match move_file::move_file_with_progress(&prepared.old_path, &prepared.new_path, &mut on_progress) {
            Ok(()) => {
                moved = 1;
                send(
                    out,
                    json!({"type": "success", "fileName": prepared.file_name, "folder": prepared.folder, "newPath": prepared.new_path}),
                );
            }
            Err(err) => {
                failed = 1;
                tracing::error!("Error renaming file {}: {}", prepared.file_name, err.message);
                let mut o = Map::new();
                o.insert("type".into(), json!("error"));
                o.insert("fileName".into(), json!(prepared.file_name));
                o.insert("folder".into(), json!(prepared.folder));
                o.insert(
                    "code".into(),
                    json!(if err.code.is_empty() { codes::UNKNOWN.to_string() } else { err.code.clone() }),
                );
                put(&mut o, "required", err.required.map(|v| json!(v)));
                put(&mut o, "available", err.available.map(|v| json!(v)));
                o.insert("message".into(), json!(err.message));
                send(out, Value::Object(o));
            }
        }
    }
    send(
        out,
        json!({"type": "close", "moved": moved, "failed": failed, "total": 1, "totalBytes": total_bytes,
               "elapsedSeconds": num((started.elapsed().as_millis() as f64 / 1000.0).ceil())}),
    );
    Ok(())
}
