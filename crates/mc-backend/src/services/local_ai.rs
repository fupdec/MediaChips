//! Local AI (`api/services/localLlm.ts` + `localLlmChat.ts` + `localLlmDownload.ts`
//! + `assistantTools.ts` + `assistantToolQueries.ts` + `shared/docRetrieval.ts`).
//!
//! Tramo L1: model status / enable flag / delete / streamed GGUF download with
//! progress, the chat gates, and the client-driven tool execution
//! (`search_docs`, `search_media`, `list_meta`, `list_tags`). Model loading and
//! generation (node-llama-cpp in the Node backend) are tramo L2: until then a
//! load attempt fails like a node-llama-cpp load error would (status `error`).

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use regex::Regex;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::repositories::{meta as meta_repo, settings as settings_repo};
use crate::services::clip_runtime::{js_trim, model_cache_dir};
use crate::services::face_models::MEDIACHIPS_DOWNLOAD_USER_AGENT;
use crate::services::face_recognition::parse_boolean_setting;
use crate::services::llama_runtime;
use crate::services::locale_collate::locale_compare;
use crate::validation::{js_boolean, js_string_non_null, js_to_number};

pub const LOCAL_AI_MODEL_ID: &str = "qwen25-1_5b-instruct";
pub const LOCAL_AI_MODEL_FILENAME: &str = "qwen2.5-1.5b-instruct-q4_k_m.gguf";
pub const LOCAL_AI_MODEL_URL: &str =
    "https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/qwen2.5-1.5b-instruct-q4_k_m.gguf";
pub const LOCAL_AI_MODEL_SIZE_MB: u64 = 1066;
pub const LOCAL_AI_ENABLED_OPTION: &str = "localAi.enabled";

const DISABLED_MESSAGE: &str = "Local AI is disabled. Enable it in Settings first.";

// ---------------------------------------------------------------------------
// Process state (`lastError`, `downloadPromise`, `loadingPromise`, `loadedModel`)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct LocalAiState {
    last_error: Option<String>,
    downloading: bool,
    loading: bool,
    loaded_path: Option<PathBuf>,
    loaded_model: Option<Arc<llama_runtime::Model>>,
}

fn state() -> &'static Mutex<LocalAiState> {
    static S: OnceLock<Mutex<LocalAiState>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(LocalAiState::default()))
}

fn lock_state() -> std::sync::MutexGuard<'static, LocalAiState> {
    state().lock().unwrap_or_else(|e| e.into_inner())
}

/// The model URL; `MC_LOCAL_AI_MODEL_URL` overrides it (test hook only).
fn model_url() -> String {
    std::env::var("MC_LOCAL_AI_MODEL_URL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| LOCAL_AI_MODEL_URL.to_string())
}

/// `getWritableModelCacheDir(db)`: `<path_databases>/models/<id>`.
pub fn cache_dir(databases_root: &Path) -> PathBuf {
    model_cache_dir(databases_root).join(LOCAL_AI_MODEL_ID)
}

/// `getModelPath(db)`: the GGUF path when the file exists.
pub fn model_path(databases_root: &Path) -> Option<PathBuf> {
    let p = cache_dir(databases_root).join(LOCAL_AI_MODEL_FILENAME);
    p.exists().then_some(p)
}

fn has_downloaded_model(databases_root: &Path) -> bool {
    model_path(databases_root).is_some()
}

/// `isLocalAiEnabled(db)`.
pub fn is_enabled(conn: &Connection) -> bool {
    let row = settings_repo::find_by_option(conn, LOCAL_AI_ENABLED_OPTION).unwrap_or(Value::Null);
    let value = row.get("value").cloned().unwrap_or(Value::Null);
    parse_boolean_setting(&value, false)
}

/// `setLocalAiEnabled(db, enabled)`.
pub fn set_enabled(conn: &Connection, enabled: bool) -> Result<(), String> {
    settings_repo::upsert_by_option(conn, LOCAL_AI_ENABLED_OPTION, Some(if enabled { "1" } else { "0" }))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// `getLocalAiStatus(db)` (= `resolveLocalAiModelStatus`).
pub fn get_status(conn: &Connection, databases_root: &Path) -> Value {
    let enabled = is_enabled(conn);
    let mut st = lock_state();
    if !enabled {
        st.last_error = None;
    }
    let dir = cache_dir(databases_root);
    let current = model_path(databases_root);
    let downloaded = current.is_some();
    let session_loaded = st.loaded_path.is_some() && st.loaded_path == current;
    let loading = st.loading || st.downloading;

    let mut out = Map::new();
    out.insert("model".into(), json!(LOCAL_AI_MODEL_ID));
    out.insert("path".into(), json!(dir.to_string_lossy()));
    out.insert("enabled".into(), json!(enabled));
    out.insert("sizeMb".into(), json!(LOCAL_AI_MODEL_SIZE_MB));
    out.insert("filename".into(), json!(LOCAL_AI_MODEL_FILENAME));
    if !enabled {
        out.insert("status".into(), json!("disabled"));
        out.insert("downloaded".into(), json!(downloaded));
    } else if session_loaded {
        out.insert("status".into(), json!("loaded"));
        out.insert("downloaded".into(), json!(true));
    } else if loading {
        out.insert("status".into(), json!("loading"));
        out.insert("downloaded".into(), json!(downloaded));
    } else if let Some(err) = &st.last_error {
        out.insert("status".into(), json!("error"));
        out.insert("message".into(), json!(err));
        out.insert("downloaded".into(), json!(downloaded));
    } else {
        out.insert("status".into(), json!(if downloaded { "downloaded" } else { "not_downloaded" }));
        out.insert("downloaded".into(), json!(downloaded));
    }
    Value::Object(out)
}

/// `deleteLocalAiModel(db)`.
pub fn delete_model(databases_root: &Path) -> Value {
    let dir = cache_dir(databases_root);
    {
        let mut st = lock_state();
        st.loaded_path = None;
        st.loaded_model = None;
        st.last_error = None;
    }
    let path = dir.to_string_lossy().to_string();
    if !dir.exists() {
        return json!({"deleted": false, "path": path});
    }
    let _ = std::fs::remove_dir_all(&dir);
    json!({"deleted": true, "path": path})
}

/// Serializes model loads (`loadingPromise`).
fn load_lock() -> &'static Mutex<()> {
    static L: OnceLock<Mutex<()>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(()))
}

/// `ensureModelLoaded(db)`: loads the GGUF with llama.cpp (once per path).
fn ensure_model_loaded(databases_root: &Path) -> Result<Arc<llama_runtime::Model>, String> {
    let Some(path) = model_path(databases_root) else {
        return Err("Local AI model is not downloaded".into());
    };
    let _guard = load_lock().lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut st = lock_state();
        if st.loaded_path.as_ref() == Some(&path) {
            if let Some(m) = &st.loaded_model {
                return Ok(m.clone());
            }
        }
        st.loading = true;
        st.last_error = None;
        st.loaded_model = None;
        st.loaded_path = None;
    }
    let res = llama_runtime::load_model(&path);
    let mut st = lock_state();
    st.loading = false;
    match res {
        Ok(model) => {
            st.loaded_model = Some(model.clone());
            st.loaded_path = Some(path);
            st.last_error = None;
            Ok(model)
        }
        Err(e) => {
            st.last_error = Some(e.clone());
            Err(e)
        }
    }
}

// ---------------------------------------------------------------------------
// Download progress (`downloadProgress.ts` / `localLlmDownload.ts`)
// ---------------------------------------------------------------------------

/// JS `Math.round`.
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// `resolveDownloadPercent`.
pub fn resolve_download_percent(loaded: u64, total: Option<u64>, expected_bytes: u64) -> u64 {
    let total = match total {
        Some(t) if t > 0 => t as f64,
        _ => (expected_bytes.max(1)) as f64,
    };
    (js_round(loaded as f64 / total * 100.0) as u64).min(99)
}

/// `estimateDownloadEtaSeconds`.
pub fn estimate_download_eta_seconds(loaded: u64, total: Option<u64>, expected_bytes: u64, elapsed_ms: f64) -> Option<f64> {
    if loaded < 64 * 1024 || elapsed_ms < 800.0 {
        return None;
    }
    let total = match total {
        Some(t) if t > 0 => t as f64,
        _ => (loaded + 1).max(expected_bytes) as f64,
    };
    let remaining = (total - loaded as f64).max(0.0);
    if remaining <= 0.0 {
        return Some(0.0);
    }
    let bytes_per_ms = loaded as f64 / elapsed_ms;
    if !(bytes_per_ms > 0.0) {
        return None;
    }
    Some(js_round(remaining / bytes_per_ms / 1000.0).max(1.0))
}

/// `formatEtaClock`.
pub fn format_eta_clock(seconds: Option<f64>) -> Option<String> {
    let s = seconds?;
    if !s.is_finite() || s < 0.0 {
        return None;
    }
    let total = js_round(s) as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let sec = total % 60;
    Some(if h > 0 { format!("{h}:{m:02}:{sec:02}") } else { format!("{m}:{sec:02}") })
}

fn download_progress_message(percent: u64, eta: Option<f64>) -> String {
    match format_eta_clock(eta) {
        Some(e) => format!("Downloading Local AI model… {percent}% (~{e} left)"),
        None => format!("Downloading Local AI model… {percent}%"),
    }
}

struct DownloadProgress {
    loaded: AtomicU64,
    /// 0 = unknown (`null`).
    total: AtomicU64,
    done: AtomicBool,
    aborted: AtomicBool,
    error: Mutex<Option<String>>,
}

/// `downloadHttpFile(url, destination, {errorLabel, onProgress, signal})`:
/// follows redirects (max 32), requires HTTP 200, streams to
/// `<destination>.download` then renames.
fn download_with_progress(url: String, destination: PathBuf, error_label: &'static str, progress: Arc<DownloadProgress>) {
    let p = progress.clone();
    let result = (|| -> Result<(), String> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        rt.block_on(async move {
            let client = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|e| e.to_string())?;
            let mut current = url;
            let mut depth = 0u32;
            loop {
                if depth > 32 {
                    return Err(format!("Too many redirects while downloading {error_label}"));
                }
                if p.aborted.load(AtomicOrdering::SeqCst) {
                    return Err("aborted".into());
                }
                let mut resp = client
                    .get(&current)
                    .header(reqwest::header::USER_AGENT, MEDIACHIPS_DOWNLOAD_USER_AGENT)
                    .send()
                    .await
                    .map_err(|e| e.to_string())?;
                let code = resp.status().as_u16();
                if (300..400).contains(&code) {
                    if let Some(loc) = resp.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()) {
                        let base = reqwest::Url::parse(&current).map_err(|e| e.to_string())?;
                        current = base.join(loc).map_err(|e| e.to_string())?.to_string();
                        depth += 1;
                        continue;
                    }
                }
                if code != 200 {
                    return Err(format!("Failed to download {error_label} (HTTP {code})"));
                }
                let total = resp.content_length().unwrap_or(0);
                p.total.store(total, AtomicOrdering::SeqCst);
                let mut tmp = destination.as_os_str().to_owned();
                tmp.push(".download");
                let tmp = PathBuf::from(tmp);
                let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
                let mut loaded = 0u64;
                let outcome: Result<(), String> = async {
                    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
                        if p.aborted.load(AtomicOrdering::SeqCst) {
                            return Err("aborted".into());
                        }
                        file.write_all(&chunk).map_err(|e| e.to_string())?;
                        loaded += chunk.len() as u64;
                        p.loaded.store(loaded, AtomicOrdering::SeqCst);
                    }
                    file.flush().map_err(|e| e.to_string())
                }
                .await;
                drop(file);
                if let Err(e) = outcome {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(e);
                }
                std::fs::rename(&tmp, &destination).map_err(|e| e.to_string())?;
                return Ok(());
            }
        })
    })();
    if let Err(e) = result {
        *progress.error.lock().unwrap_or_else(|x| x.into_inner()) = Some(e);
    }
    progress.done.store(true, AtomicOrdering::SeqCst);
}

/// `iterateDownloadLocalAi(db, {shouldStop})`. `emit` writes one NDJSON event
/// and returns `false` once the client is gone (`shouldStop()`).
pub fn iterate_download(conn: &Connection, databases_root: &Path, emit: &mut dyn FnMut(Value) -> bool) {
    if !is_enabled(conn) {
        emit(json!({"type": "error", "message": DISABLED_MESSAGE}));
        return;
    }
    if has_downloaded_model(databases_root) {
        emit(json!({"type": "status", "phase": "ready", "message": "Model already downloaded.", "percent": 100}));
        match ensure_model_loaded(databases_root) {
            Ok(_) => {
                emit(json!({"type": "done", "text": "", "parsed": {"status": get_status(conn, databases_root)}}));
            }
            Err(e) => {
                emit(json!({"type": "error", "message": e}));
            }
        }
        return;
    }
    {
        let mut st = lock_state();
        if st.downloading {
            drop(st);
            emit(json!({"type": "error", "message": "A download is already in progress."}));
            return;
        }
        st.downloading = true;
    }

    let dir = cache_dir(databases_root);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        lock_state().downloading = false;
        emit(json!({"type": "error", "message": e.to_string()}));
        return;
    }
    let destination = dir.join(LOCAL_AI_MODEL_FILENAME);
    let mut alive = emit(json!({
        "type": "status",
        "phase": "downloading",
        "message": format!("Downloading Local AI model (~{LOCAL_AI_MODEL_SIZE_MB} MB)…"),
        "percent": 0,
    }));

    lock_state().last_error = None;
    let progress = Arc::new(DownloadProgress {
        loaded: AtomicU64::new(0),
        total: AtomicU64::new(0),
        done: AtomicBool::new(false),
        aborted: AtomicBool::new(false),
        error: Mutex::new(None),
    });
    {
        let p = progress.clone();
        let url = model_url();
        std::thread::spawn(move || {
            download_with_progress(url, destination, "local AI model", p);
            lock_state().downloading = false;
        });
    }

    let expected = LOCAL_AI_MODEL_SIZE_MB * 1024 * 1024;
    let started = Instant::now();
    let mut last_percent: i64 = -1;
    while !progress.done.load(AtomicOrdering::SeqCst) {
        if !alive {
            progress.aborted.store(true, AtomicOrdering::SeqCst);
            return;
        }
        let loaded = progress.loaded.load(AtomicOrdering::SeqCst);
        let total = Some(progress.total.load(AtomicOrdering::SeqCst)).filter(|t| *t > 0);
        let percent = resolve_download_percent(loaded, total, expected);
        let eta = estimate_download_eta_seconds(loaded, total, expected, started.elapsed().as_secs_f64() * 1000.0);
        if percent as i64 != last_percent {
            last_percent = percent as i64;
            alive = emit(json!({
                "type": "status",
                "phase": "downloading",
                "message": download_progress_message(percent, eta),
                "percent": percent,
                "etaSeconds": eta,
            }));
        }
        std::thread::sleep(Duration::from_millis(400));
    }

    let error = progress.error.lock().unwrap_or_else(|x| x.into_inner()).take();
    if let Some(err) = error {
        if err == "aborted" || !alive {
            emit(json!({"type": "aborted"}));
            return;
        }
        emit(json!({"type": "error", "message": err}));
        return;
    }
    if !has_downloaded_model(databases_root) {
        emit(json!({"type": "error", "message": "Download finished but model file is missing."}));
        return;
    }
    emit(json!({"type": "status", "phase": "loading", "message": "Loading model into memory…", "percent": 100}));
    match ensure_model_loaded(databases_root) {
        Ok(_) => {
            emit(json!({"type": "done", "text": "", "parsed": {"status": get_status(conn, databases_root)}}));
        }
        Err(e) => {
            emit(json!({"type": "error", "message": e}));
        }
    }
}

/// The `chatReq` the controller builds from the request body.
pub struct ChatRequest {
    pub mode: Option<Value>,
    pub locale: Option<Value>,
    pub messages: Vec<Value>,
    pub context: Value,
    pub system: Option<Value>,
}

/// JS truthiness of an optional JSON value.
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Object(_)) | Some(Value::Array(_)) => true,
        Some(v) => js_boolean(v),
        None => false,
    }
}

fn mode_is(req: &ChatRequest, name: &str) -> bool {
    matches!(&req.mode, Some(Value::String(s)) if s == name)
}

/// `!mode || mode === 'chat'`.
fn is_chat_mode(req: &ChatRequest) -> bool {
    !truthy(req.mode.as_ref()) || mode_is(req, "chat")
}

/// `pickLastUserMessageContent(messages)`: the last `role === 'user'` content, `|| ''`.
pub fn pick_last_user_message_content(messages: &[Value]) -> Value {
    messages
        .iter()
        .rev()
        .find(|m| matches!(m.get("role"), Some(Value::String(r)) if r == "user"))
        .and_then(|m| m.get("content"))
        .filter(|c| truthy(Some(c)))
        .cloned()
        .unwrap_or_else(|| json!(""))
}

/// `String(x)`.
pub fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        other => js_string_non_null(other),
    }
}

/// `languageDisplayName(code)`.
fn language_display_name(code: &str) -> &'static str {
    match code {
        "ru" => "Russian",
        "de" => "German",
        "fr" => "French",
        "es" => "Spanish",
        "pt" => "Portuguese",
        "ja" => "Japanese",
        "cn" => "Simplified Chinese",
        _ => "English",
    }
}

/// `languageInstruction(locale)`.
fn language_instruction(code: &str) -> String {
    let lang = language_display_name(code);
    [
        format!("UI language code: {code}."),
        format!("ALWAYS reply in {lang}."),
        format!("Write the full assistant message in {lang}, including explanations and summaries."),
        format!("If documentation excerpts are in English or another language, translate the answer into {lang}."),
        "Do not answer in English unless the UI language is English.".to_string(),
        format!("For JSON assist modes, keep machine keys in English, but put human-readable summary/explanation text in {lang}."),
    ]
    .join(" ")
}

/// `buildLocalAiSystemPrompt({...req, locale}, docsText)`.
fn build_system_prompt(req: &ChatRequest, code: &str, docs_text: &str) -> String {
    let mut parts: Vec<String> = vec![
        "You are MediaChips Local AI assistant. Stay local-only: never suggest cloud AI services.".into(),
        language_instruction(code),
        "Be concise and practical.".into(),
    ];
    if !docs_text.is_empty() {
        parts.push("Use ONLY the documentation excerpts below for how-to / product questions. If they are insufficient, say you are unsure and suggest opening Documentation.".into());
        parts.push("When you cite a section, mention its id like docs:section.id so the UI can open it.".into());
        parts.push(format!("Answer the user in {} even when excerpts differ in language.", language_display_name(code)));
        parts.push(format!("Documentation excerpts:\n{docs_text}"));
    }
    if let Some(mode) = assist_mode(req) {
        parts.extend(crate::services::local_ai_assist::build_assist_prompt(mode, &req.context));
    } else if mode_is(req, "search") {
        parts.extend(build_search_assist_prompt(&req.context));
    } else {
        parts.push("You can answer product questions from documentation and help with library organization.".into());
        parts.push("Do not invent app features that are not in the documentation excerpts.".into());
    }
    if let Some(system) = req.system.as_ref().filter(|s| truthy(Some(s))) {
        parts.push(value_text(system));
    }
    parts.join("\n\n")
}

/// `regex` / `filter` / `meta` (the `localAiAssistNormalize` modes).
fn assist_mode(req: &ChatRequest) -> Option<&str> {
    match &req.mode {
        Some(Value::String(s)) if s == "regex" || s == "filter" || s == "meta" => Some(s.as_str()),
        _ => None,
    }
}

/// `extractJsonObject(text)`.
pub fn extract_json_object(text: &str) -> Value {
    let trimmed = js_trim(text);
    if trimmed.is_empty() {
        return Value::Null;
    }
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        return v;
    }
    let (Some(a), Some(b)) = (trimmed.find('{'), trimmed.rfind('}')) else { return Value::Null };
    if b < a {
        return Value::Null;
    }
    serde_json::from_str::<Value>(&trimmed[a..=b]).unwrap_or(Value::Null)
}

/// `extractDocIds(text)`: `/docs:([a-z0-9_.-]+)/gi`, unique, in order.
fn extract_doc_ids(text: &str) -> Vec<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"[dD][oO][cC][sS]:([A-Za-z0-9_.\-]+)").unwrap());
    let mut out: Vec<String> = Vec::new();
    for c in re.captures_iter(text) {
        let id = c[1].to_string();
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// `mergeCitedLocalAiDocs(docs, citedIds, 3)`.
fn merge_cited_docs(docs: &[DocChunk], cited: &[String]) -> Value {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |d: &DocChunk| {
        if let Some(e) = out.iter_mut().find(|(id, _)| *id == d.id) {
            e.1 = d.title.clone();
        } else {
            out.push((d.id.clone(), d.title.clone()));
        }
    };
    for d in docs.iter().filter(|d| cited.contains(&d.id)) {
        add(d);
    }
    for d in docs.iter().take(3) {
        add(d);
    }
    Value::Array(out.into_iter().map(|(id, title)| json!({"id": id, "title": title})).collect())
}

// ---------------------------------------------------------------------------
// Search assist (`localAiSearchAssist.ts`)
// ---------------------------------------------------------------------------

/// JS `\s` as a regex class body.
pub const JS_WS: &str = r"\t\n\x0B\x0C\r \u{a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}";

/// `.replace(/^(ai|ии)\s*:\s*/i, '')`.
fn strip_ai_prefix(q: &str) -> &str {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(&format!(r"^(?:[aA][iI]|[иИ][иИ])[{JS_WS}]*:[{JS_WS}]*")).unwrap());
    match re.find(q) {
        Some(m) => &q[m.end()..],
        None => q,
    }
}

/// `tokenizeSearchAssistQuery(q)`.
fn tokenize_search_assist_query(q: &str) -> Vec<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(&format!(r"[{JS_WS},;|/]+")).unwrap());
    re.split(strip_ai_prefix(q))
        .map(|p| js_trim(p).to_string())
        .filter(|p| p.encode_utf16().count() >= 2)
        .collect()
}

/// `buildSearchAssistCandidates(db, q, 30)` as `{id, name, metaId}` objects.
pub fn build_search_assist_candidates(conn: &Connection, q: &str) -> Value {
    const LIMIT: usize = 30;
    let cleaned = js_trim(strip_ai_prefix(q)).to_string();
    if cleaned.is_empty() {
        return json!([]);
    }
    let mut by_id: Vec<(f64, String, Value)> = Vec::new();
    let add_rows = |rows: Vec<(f64, Value, Value)>, by_id: &mut Vec<(f64, String, Value)>| {
        for (id, name, meta_id) in rows {
            if !id.is_finite() || id <= 0.0 || by_id.iter().any(|(i, _, _)| *i == id) {
                continue;
            }
            let name = if truthy(Some(&name)) { js_trim(&value_text(&name)).to_string() } else { String::new() };
            let meta = match meta_id {
                Value::Null => Value::Null,
                v => json!(js_to_number(&v)),
            };
            by_id.push((id, name, meta));
            if by_id.len() >= LIMIT {
                return;
            }
        }
    };
    let rows = crate::services::global_search::search_tags_by_name_basic(conn, &cleaned, LIMIT as i64).unwrap_or_default();
    add_rows(rows, &mut by_id);
    if by_id.len() < LIMIT {
        for token in tokenize_search_assist_query(&cleaned) {
            if by_id.len() >= LIMIT {
                break;
            }
            let lim = 12.min(LIMIT - by_id.len()) as i64;
            let rows = crate::services::global_search::search_tags_by_name_basic(conn, &token, lim).unwrap_or_default();
            add_rows(rows, &mut by_id);
        }
    }
    Value::Array(
        by_id
            .into_iter()
            .filter(|(_, name, _)| !name.is_empty())
            .map(|(id, name, meta)| json!({"id": id, "name": name, "metaId": meta}))
            .collect(),
    )
}

pub fn context_get<'a>(context: &'a Value, key: &str) -> Option<&'a Value> {
    context.as_object().and_then(|m| m.get(key))
}

/// `buildSearchAssistPrompt(context)`.
fn build_search_assist_prompt(context: &Value) -> Vec<String> {
    let q = js_trim(&js_or_string(&[context_get(context, "q"), context_get(context, "goal")])).to_string();
    let candidates: &[Value] = match context_get(context, "candidateTags") {
        Some(Value::Array(a)) => a,
        _ => &[],
    };
    let lines: Vec<String> = candidates
        .iter()
        .take(40)
        .map(|tag| {
            let name = js_or_string(&[tag.get("name")]);
            let id = tag.get("id").map(js_to_number).unwrap_or(f64::NAN);
            let id = if id.is_nan() || id == 0.0 { 0.0 } else { id };
            format!("- {} (id {})", serde_json::to_string(&name).unwrap_or_default(), crate::validation::js_number_to_string(id))
        })
        .collect();
    let mut out = vec![
        "Interpret a MediaChips global-search request.".to_string(),
        "Return ONLY JSON (no markdown) with keys: query, tags, explanation.".into(),
        "- query = residual free-text for FTS (may be empty string).".into(),
        "- tags = array of EXACT tag names chosen ONLY from candidateTags below (0–5 names).".into(),
        "- explanation = one short sentence in the UI language.".into(),
        "Do not invent tag names that are not listed. Prefer pinning specific people/studios/categories; leave descriptive scene words in query.".into(),
        format!("User request: {}", serde_json::to_string(&q).unwrap_or_default()),
        "candidateTags:".into(),
    ];
    if lines.is_empty() {
        out.push("- (none)".into());
    } else {
        out.extend(lines);
    }
    out
}

/// `String(v ?? '')`.
pub fn string_nullish(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(v) => value_text(v),
    }
}

/// `asStringArray(value)`.
pub fn as_string_array(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a
            .iter()
            .map(|item| js_trim(&string_nullish(Some(item))).to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

/// `normalizeSearchAssistParsed(parsed, context)`.
fn normalize_search_assist_parsed(parsed: &Value, context: &Value) -> Value {
    if !matches!(parsed, Value::Object(_) | Value::Array(_)) {
        return Value::Null;
    }
    let candidates: &[Value] = match context_get(context, "candidateTags") {
        Some(Value::Array(a)) => a,
        _ => &[],
    };
    let mut by_name: Vec<(String, f64, String)> = Vec::new();
    for tag in candidates {
        let name = js_trim(&js_or_string(&[tag.get("name")])).to_string();
        if name.is_empty() {
            continue;
        }
        let key = name.to_lowercase();
        let id = tag.get("id").map(js_to_number).unwrap_or(f64::NAN);
        match by_name.iter_mut().find(|(k, _, _)| *k == key) {
            Some(e) => {
                e.1 = id;
                e.2 = name;
            }
            None => by_name.push((key, id, name)),
        }
    }
    let mut names: Vec<String> = Vec::new();
    let mut ids: Vec<f64> = Vec::new();
    for name in as_string_array(parsed.get("tags")) {
        let lower = name.to_lowercase();
        let Some((_, id, hit_name)) = by_name.iter().find(|(k, _, _)| *k == lower) else { continue };
        if !id.is_finite() || *id <= 0.0 || ids.contains(id) {
            continue;
        }
        ids.push(*id);
        names.push(hit_name.clone());
    }
    json!({
        "query": js_trim(&string_nullish(parsed.get("query"))),
        "tags": names,
        "tagIds": ids,
        "explanation": js_trim(&string_nullish(parsed.get("explanation"))),
    })
}

/// `normalizeAssistParsed(mode, parsed, context)`.
fn normalize_assist_parsed(req: &ChatRequest, parsed: Value) -> Value {
    if let Some(mode) = assist_mode(req) {
        return crate::services::local_ai_assist::normalize_assist_parsed(mode, &parsed, &req.context);
    }
    if mode_is(req, "search") {
        return normalize_search_assist_parsed(&parsed, &req.context);
    }
    parsed
}

/// `iterateLocalAiChat(db, req)`.
pub fn iterate_chat(conn: &Connection, databases_root: &Path, req: &ChatRequest, emit: &mut dyn FnMut(Value) -> bool) {
    if !is_enabled(conn) {
        emit(json!({"type": "error", "message": DISABLED_MESSAGE}));
        return;
    }
    if !has_downloaded_model(databases_root) {
        emit(json!({"type": "error", "message": "Local AI model is not downloaded."}));
        return;
    }
    if !emit(json!({"type": "status", "phase": "loading", "message": "Loading model…"})) {
        return;
    }
    let fail = |e: String, emit: &mut dyn FnMut(Value) -> bool| {
        lock_state().last_error = Some(e.clone());
        emit(json!({"type": "error", "message": e}));
    };
    let model = match ensure_model_loaded(databases_root) {
        Ok(m) => m,
        Err(e) => return fail(e, emit),
    };
    let locale_raw = match req.locale.as_ref().filter(|l| truthy(Some(l))) {
        Some(l) => value_text(l),
        None => "en".to_string(),
    };
    let code = normalize_doc_locale(&locale_raw);
    let user_text = value_text(&pick_last_user_message_content(&req.messages));
    let docs = if is_chat_mode(req) { search_docs_for_assistant(&user_text, code, 4) } else { Vec::new() };
    let system_prompt = build_system_prompt(req, code, &format_docs_for_prompt(&docs));
    // `resolveLocalAiPromptText({history, userText})`
    let history_last = req
        .messages
        .iter()
        .filter(|m| matches!(m.get("role"), Some(Value::String(r)) if r == "user" || r == "assistant"))
        .last();
    let prompt = match history_last.and_then(|m| m.get("content")).filter(|c| truthy(Some(c))) {
        Some(c) => value_text(c),
        None if !user_text.is_empty() => user_text.clone(),
        None => "Help me with MediaChips.".to_string(),
    };
    let max_tokens = if is_chat_mode(req) { 768 } else { 640 };
    let mut full: Vec<u16> = Vec::new();
    let mut alive = true;
    let res = llama_runtime::generate_chat(&model, &system_prompt, &prompt, max_tokens, &mut |chunk: &[u16]| {
        full.extend_from_slice(chunk);
        alive = emit(json!({"type": "token", "text": String::from_utf16_lossy(chunk)}));
        alive
    });
    match res {
        Err(e) => fail(e, emit),
        Ok(false) => {
            emit(json!({"type": "aborted"}));
        }
        Ok(true) => {
            if !alive {
                return;
            }
            let text = String::from_utf16_lossy(&full);
            let parsed = if is_chat_mode(req) { Value::Null } else { normalize_assist_parsed(req, extract_json_object(&text)) };
            let docs_out = merge_cited_docs(&docs, &extract_doc_ids(&text));
            emit(json!({"type": "done", "text": text, "docs": docs_out, "parsed": parsed}));
        }
    }
}

// ---------------------------------------------------------------------------
// Tools (`assistantTools.ts` / `assistantToolQueries.ts`)
// ---------------------------------------------------------------------------

/// `ASSISTANT_TOOLS`.
pub fn assistant_tools() -> Value {
    json!([
        {"name": "search_docs", "description": "Search built-in MediaChips documentation", "needsConfirmation": false},
        {"name": "search_media", "description": "Search media items by name/path substring", "needsConfirmation": false},
        {"name": "list_meta", "description": "List metadata categories (chips)", "needsConfirmation": false},
        {"name": "list_tags", "description": "List tags, optionally filtered by name", "needsConfirmation": false},
    ])
}

/// `needsConfirmation` of the named tool (none of the built-in tools needs one).
pub fn tool_needs_confirmation(_name: &Value) -> bool {
    false
}

/// `String(x || y || '')` over JS truthiness.
fn js_or_string(values: &[Option<&Value>]) -> String {
    for v in values.iter().flatten() {
        let truthy = match v {
            Value::Object(_) | Value::Array(_) => true,
            other => js_boolean(other),
        };
        if truthy {
            return js_string_non_null(v);
        }
    }
    String::new()
}

/// `clampAssistantToolLimit(value, {max, fallback})`.
fn clamp_limit(value: Option<&Value>, max: f64, fallback: f64) -> i64 {
    let raw = value.map(js_to_number).unwrap_or(f64::NAN);
    if !raw.is_finite() {
        return fallback as i64;
    }
    let rounded = js_round(raw);
    let r = if rounded == 0.0 { fallback } else { rounded };
    max.min(r.max(1.0)) as i64
}

/// `escapeLikePattern`.
fn escape_like(value: &str) -> String {
    value.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

fn query_rows(conn: &Connection, sql: &str, params: &[&dyn rusqlite::ToSql], cols: &[&str]) -> Result<Vec<Value>, String> {
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params, |row| {
            let mut m = Map::new();
            for (i, c) in cols.iter().enumerate() {
                let v = match row.get_ref(i)? {
                    rusqlite::types::ValueRef::Null => Value::Null,
                    rusqlite::types::ValueRef::Integer(n) => json!(n),
                    rusqlite::types::ValueRef::Real(f) => json!(f),
                    rusqlite::types::ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                    rusqlite::types::ValueRef::Blob(_) => Value::Null,
                };
                m.insert((*c).to_string(), v);
            }
            Ok(Value::Object(m))
        })
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;
    Ok(rows)
}

/// `searchMediaRowsByQuery(db, query, limit)`.
fn search_media_rows(conn: &Connection, query: &str, limit: i64) -> Result<Vec<Value>, String> {
    let trimmed = js_trim(query);
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let pattern = format!("%{}%", escape_like(trimmed));
    query_rows(
        conn,
        "SELECT id, name, path FROM media WHERE name LIKE ?1 ESCAPE '\\' OR path LIKE ?1 ESCAPE '\\' LIMIT ?2",
        &[&pattern, &limit],
        &["id", "name", "path"],
    )
}

/// `searchTagRowsByQuery(db, query, limit)`.
fn search_tag_rows(conn: &Connection, query: &str, limit: i64) -> Result<Vec<Value>, String> {
    let trimmed = js_trim(query);
    if trimmed.is_empty() {
        return query_rows(conn, "SELECT id, name, metaId FROM tags LIMIT ?1", &[&limit], &["id", "name", "metaId"]);
    }
    let pattern = format!("%{}%", escape_like(trimmed));
    query_rows(
        conn,
        "SELECT id, name, metaId FROM tags WHERE name LIKE ?1 ESCAPE '\\' LIMIT ?2",
        &[&pattern, &limit],
        &["id", "name", "metaId"],
    )
}

/// `executeAssistantTool(db, call, {locale})` → `(ok, result)`.
pub fn execute_tool(conn: &Connection, call: &Map<String, Value>, locale: Option<&Value>) -> Result<(bool, Value), String> {
    let name = call.get("name");
    let empty = Map::new();
    // `call.arguments || {}`; property reads on a non-object yield undefined.
    let args = match call.get("arguments") {
        Some(Value::Object(m)) => m,
        _ => &empty,
    };
    let query = js_or_string(&[args.get("query"), args.get("q")]);
    match name.and_then(|n| n.as_str()) {
        Some("search_docs") => {
            let locale = js_or_string(&[locale, Some(&json!("en"))]);
            let limit = clamp_limit(args.get("limit"), 20.0, 5.0) as usize;
            let chunks: Vec<Value> = search_docs(&query, &locale, limit).into_iter().map(chunk_json).collect();
            Ok((true, json!({"chunks": chunks})))
        }
        Some("search_media") => {
            let limit = clamp_limit(args.get("limit"), 20.0, 10.0);
            let items = search_media_rows(conn, &query, limit)?;
            let count = items.len();
            Ok((true, json!({"items": items, "count": count})))
        }
        Some("list_meta") => {
            let rows = meta_repo::find_all(conn).map_err(|e| e.to_string())?;
            let items: Vec<Value> = rows
                .as_array()
                .map(|a| a.as_slice())
                .unwrap_or(&[])
                .iter()
                .take(100)
                .map(|row| {
                    let mut m = Map::new();
                    for k in ["id", "name", "type"] {
                        if let Some(v) = row.get(k) {
                            m.insert(k.into(), v.clone());
                        }
                    }
                    Value::Object(m)
                })
                .collect();
            Ok((true, json!({"items": items})))
        }
        Some("list_tags") => {
            let limit = clamp_limit(args.get("limit"), 50.0, 20.0);
            let items = search_tag_rows(conn, &query, limit)?;
            let count = items.len();
            Ok((true, json!({"items": items, "count": count})))
        }
        _ => {
            let label = match name {
                None => "undefined".to_string(),
                Some(Value::Null) => "null".to_string(),
                Some(v) => js_string_non_null(v),
            };
            Ok((false, json!({"message": format!("Unknown tool: {label}")})))
        }
    }
}

// ---------------------------------------------------------------------------
// Documentation retrieval (`shared/docRetrieval.ts`)
// ---------------------------------------------------------------------------

const FALLBACK_LOCALE: &str = "en";
const MAX_TOTAL_CHARS: usize = 4500;

#[derive(Clone, Debug)]
pub struct DocChunk {
    pub id: String,
    pub title: String,
    pub text: String,
    pub score: i64,
}

fn chunk_json(c: DocChunk) -> Value {
    json!({"id": c.id, "title": c.title, "text": c.text, "score": c.score})
}

/// `buildDocChunks(locale)` per catalog locale, generated from the Node
/// `shared/docRetrieval.ts` by `tools/gen_doc_chunks.cjs`.
fn doc_catalogs() -> &'static HashMap<String, Vec<DocChunk>> {
    static C: OnceLock<HashMap<String, Vec<DocChunk>>> = OnceLock::new();
    C.get_or_init(|| {
        let raw: Value = serde_json::from_str(include_str!("../../data/doc_chunks.json")).unwrap_or(Value::Null);
        let mut out = HashMap::new();
        if let Value::Object(locales) = raw {
            for (locale, list) in locales {
                let chunks = list
                    .as_array()
                    .map(|a| a.as_slice())
                    .unwrap_or(&[])
                    .iter()
                    .map(|c| DocChunk {
                        id: c["id"].as_str().unwrap_or("").to_string(),
                        title: c["title"].as_str().unwrap_or("").to_string(),
                        text: c["text"].as_str().unwrap_or("").to_string(),
                        score: 0,
                    })
                    .collect();
                out.insert(locale, chunks);
            }
        }
        out
    })
}

/// `buildDocChunks(locale)`: an unknown locale uses the English catalog.
fn build_doc_chunks(locale: &str) -> &'static [DocChunk] {
    let c = doc_catalogs();
    c.get(locale).or_else(|| c.get(FALLBACK_LOCALE)).map(|v| v.as_slice()).unwrap_or(&[])
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `tokenizeDocText(text)`.
pub fn tokenize_doc_text(text: &str) -> Vec<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"[^\p{L}\p{N}_.\-]+").expect("doc token regex"));
    re.split(&text.to_lowercase())
        .map(|t| js_trim(t).to_string())
        .filter(|t| utf16_len(t) > 1)
        .collect()
}

/// `scoreDocChunk(queryTokens, chunk)`.
fn score_doc_chunk(query_tokens: &[String], chunk: &DocChunk) -> i64 {
    if query_tokens.is_empty() {
        return 0;
    }
    let hay = tokenize_doc_text(&format!("{} {} {}", chunk.id, chunk.title, chunk.text));
    if hay.is_empty() {
        return 0;
    }
    let set: HashSet<&str> = hay.iter().map(|s| s.as_str()).collect();
    let mut score = 0;
    for token in query_tokens {
        if set.contains(token.as_str()) {
            score += 2;
        } else if hay.iter().any(|h| h.contains(token.as_str()) || token.contains(h.as_str())) {
            score += 1;
        }
    }
    let title_tokens: HashSet<String> = tokenize_doc_text(&chunk.title).into_iter().collect();
    for token in query_tokens {
        if title_tokens.contains(token) {
            score += 3;
        }
    }
    score
}

fn rank_order(a: &DocChunk, b: &DocChunk) -> Ordering {
    b.score.cmp(&a.score).then_with(|| locale_compare(&a.id, &b.id))
}

fn select_within_budget(ranked: Vec<DocChunk>, limit: usize) -> Vec<DocChunk> {
    let mut selected = Vec::new();
    let mut total = 0usize;
    for chunk in ranked {
        if selected.len() >= limit {
            break;
        }
        let size = utf16_len(&chunk.text) + utf16_len(&chunk.title);
        if total + size > MAX_TOTAL_CHARS && !selected.is_empty() {
            break;
        }
        total += size;
        selected.push(chunk);
    }
    selected
}

/// `searchDocs(query, locale, limit)`.
pub fn search_docs(query: &str, locale: &str, limit: usize) -> Vec<DocChunk> {
    let q = js_trim(query);
    if q.is_empty() {
        return Vec::new();
    }
    let query_tokens = tokenize_doc_text(q);
    let mut ranked: Vec<DocChunk> = build_doc_chunks(locale)
        .iter()
        .map(|c| {
            let mut c = c.clone();
            c.score = score_doc_chunk(&query_tokens, &c);
            c
        })
        .filter(|c| c.score > 0)
        .collect();
    ranked.sort_by(rank_order);
    select_within_budget(ranked, limit)
}

/// `normalizeDocLocale(locale)` (same as `normalizeAppUiLocale`).
pub fn normalize_doc_locale(locale: &str) -> &'static str {
    const LOCALES: [&str; 8] = ["en", "ru", "cn", "de", "es", "fr", "ja", "pt"];
    let raw = js_trim(locale).to_lowercase().replace('_', "-");
    if raw.is_empty() {
        return FALLBACK_LOCALE;
    }
    if raw == "cn" || raw == "zh" || raw.starts_with("zh-") {
        return "cn";
    }
    let base = raw.split('-').next().unwrap_or("");
    LOCALES.iter().find(|l| **l == base).copied().unwrap_or(FALLBACK_LOCALE)
}

/// `searchDocsForAssistant(query, locale, limit)`.
pub fn search_docs_for_assistant(query: &str, locale: &str, limit: usize) -> Vec<DocChunk> {
    let code = normalize_doc_locale(locale);
    let locales: Vec<&str> = if code == FALLBACK_LOCALE { vec![FALLBACK_LOCALE] } else { vec![code, FALLBACK_LOCALE] };
    let mut best: Vec<(String, i64)> = Vec::new();
    for loc in locales {
        for chunk in search_docs(query, loc, (limit * 2).max(6)) {
            match best.iter_mut().find(|(id, _)| *id == chunk.id) {
                Some(entry) => {
                    if chunk.score > entry.1 {
                        entry.1 = chunk.score;
                    }
                }
                None => best.push((chunk.id.clone(), chunk.score)),
            }
        }
    }
    if best.is_empty() {
        return Vec::new();
    }
    let localized = build_doc_chunks(code);
    let english = build_doc_chunks(FALLBACK_LOCALE);
    let mut merged: Vec<DocChunk> = best
        .into_iter()
        .filter_map(|(id, score)| {
            let c = localized.iter().find(|c| c.id == id).or_else(|| english.iter().find(|c| c.id == id))?;
            let mut c = c.clone();
            c.score = score;
            Some(c)
        })
        .collect();
    merged.sort_by(rank_order);
    select_within_budget(merged, limit)
}

/// `formatDocsForPrompt(chunks)`.
pub fn format_docs_for_prompt(chunks: &[DocChunk]) -> String {
    chunks
        .iter()
        .enumerate()
        .map(|(i, c)| format!("[{}] id={}\ntitle={}\n{}", i + 1, c.id, c.title, c.text))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// `isModelImportBusy()` (`loadedModel || loadingPromise || downloadPromise`).
pub fn is_model_import_busy() -> bool {
    let st = lock_state();
    st.loaded_model.is_some() || st.loading || st.downloading
}

/// `clearModelImportError()`.
pub fn clear_model_import_error() {
    lock_state().last_error = None;
}
