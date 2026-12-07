//! Face ORT model runtime (`faceOrtRuntime.ts` + `faceModelStatus.ts` +
//! the model halves of `faceDetector.ts` / `faceEmbedRuntime.ts`):
//! cached model files under `<path_databases>/models/<modelId>/`, the
//! per-model `session` / `loadingPromise` / `lastError` singletons, status
//! payloads, first-time download (NDJSON events) and session loading.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::repositories::{face_enrollments, faces, settings};
use crate::services::clip_runtime::OrtModel;

pub const FACE_MODEL_ID: &str = "scrfd-10g";
pub const EMBED_MODEL_ID: &str = "insightface-r50";
/// Bump when preprocess/ranking/model changes so stale enrollments are wiped.
pub const EMBED_SPACE_ID: &str = "insightface-r50-scrfd-kps-v1";
pub const EMBED_MODEL_SETTING: &str = "faceMatch.embedModelId";

pub const MEDIACHIPS_DOWNLOAD_USER_AGENT: &str = "mediachips/1.0 (+https://github.com/fupdec/MediaChips)";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FaceModelKind {
    Detect,
    Embed,
    /// `faceGender.ts` (InsightFace genderage).
    Gender,
    /// `faceAlign.ts` 2d106 landmarks (used only when already cached).
    Landmark,
}

struct Spec {
    id: &'static str,
    file: &'static str,
    url: &'static str,
    error_label: &'static str,
    size_mb: f64,
    /// `label` for the download status messages.
    label: &'static str,
    phase_download: &'static str,
    phase_ready: &'static str,
}

fn spec(kind: FaceModelKind) -> Spec {
    match kind {
        FaceModelKind::Detect => Spec {
            id: FACE_MODEL_ID,
            file: "det_10g.onnx",
            url: "https://huggingface.co/deepghs/insightface/resolve/main/buffalo_l/det_10g.onnx",
            error_label: "face model",
            size_mb: 16.0,
            label: "face detection",
            phase_download: "downloading_detect",
            phase_ready: "detect_ready",
        },
        FaceModelKind::Embed => Spec {
            id: EMBED_MODEL_ID,
            file: "w600k_r50.onnx",
            url: "https://huggingface.co/deepghs/insightface/resolve/main/buffalo_l/w600k_r50.onnx",
            error_label: "face embed model",
            size_mb: 170.0,
            label: "face recognition",
            phase_download: "downloading_embed",
            phase_ready: "embed_ready",
        },
        FaceModelKind::Gender => Spec {
            id: "insightface-genderage",
            file: "genderage.onnx",
            url: "https://huggingface.co/deepghs/insightface/resolve/main/buffalo_l/genderage.onnx",
            error_label: "face gender model",
            size_mb: 1.3,
            label: "face gender",
            phase_download: "downloading_gender",
            phase_ready: "gender_ready",
        },
        FaceModelKind::Landmark => Spec {
            id: "insightface-2d106",
            file: "2d106det.onnx",
            url: "https://huggingface.co/deepghs/insightface/resolve/main/buffalo_l/2d106det.onnx",
            error_label: "face landmark model",
            size_mb: 0.0,
            label: "face landmark",
            phase_download: "downloading_align",
            phase_ready: "align_ready",
        },
    }
}

/// JS number → JSON (16 stays `16`, 1.3 stays `1.3`).
fn size_mb_json(mb: f64) -> Value {
    if mb.fract() == 0.0 {
        json!(mb as i64)
    } else {
        json!(mb)
    }
}

/// Session already loaded (no load attempt), e.g. `genderSession` checks.
pub fn loaded_session(kind: FaceModelKind) -> Option<Arc<OrtModel>> {
    lock_state(kind).session.clone()
}

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

/// `getFaceModelCacheDir(db, modelId)` = `<path_databases>/models/<modelId>`.
pub fn cache_dir(databases_root: &Path, kind: FaceModelKind) -> PathBuf {
    databases_root.join("models").join(spec(kind).id)
}

/// `resolveCachedModelPath(db, modelId, filename)`: the file only if it exists.
pub fn cached_model_path(databases_root: &Path, kind: FaceModelKind) -> Option<PathBuf> {
    let p = cache_dir(databases_root, kind).join(spec(kind).file);
    p.exists().then_some(p)
}

pub fn has_downloaded(databases_root: &Path, kind: FaceModelKind) -> bool {
    cached_model_path(databases_root, kind).is_some()
}

// ---------------------------------------------------------------------------
// Singletons
// ---------------------------------------------------------------------------

#[derive(Default)]
struct ModelState {
    session: Option<Arc<OrtModel>>,
    loading: bool,
    last_error: Option<String>,
}

fn state(kind: FaceModelKind) -> &'static Mutex<ModelState> {
    static DETECT: OnceLock<Mutex<ModelState>> = OnceLock::new();
    static EMBED: OnceLock<Mutex<ModelState>> = OnceLock::new();
    static GENDER: OnceLock<Mutex<ModelState>> = OnceLock::new();
    static LANDMARK: OnceLock<Mutex<ModelState>> = OnceLock::new();
    match kind {
        FaceModelKind::Detect => DETECT.get_or_init(|| Mutex::new(ModelState::default())),
        FaceModelKind::Embed => EMBED.get_or_init(|| Mutex::new(ModelState::default())),
        FaceModelKind::Gender => GENDER.get_or_init(|| Mutex::new(ModelState::default())),
        FaceModelKind::Landmark => LANDMARK.get_or_init(|| Mutex::new(ModelState::default())),
    }
}

/// Serializes loads per model (the shared `loadingPromise`).
fn load_lock(kind: FaceModelKind) -> &'static Mutex<()> {
    static DETECT: OnceLock<Mutex<()>> = OnceLock::new();
    static EMBED: OnceLock<Mutex<()>> = OnceLock::new();
    static GENDER: OnceLock<Mutex<()>> = OnceLock::new();
    static LANDMARK: OnceLock<Mutex<()>> = OnceLock::new();
    match kind {
        FaceModelKind::Detect => DETECT.get_or_init(|| Mutex::new(())),
        FaceModelKind::Embed => EMBED.get_or_init(|| Mutex::new(())),
        FaceModelKind::Gender => GENDER.get_or_init(|| Mutex::new(())),
        FaceModelKind::Landmark => LANDMARK.get_or_init(|| Mutex::new(())),
    }
}

fn lock_state(kind: FaceModelKind) -> std::sync::MutexGuard<'static, ModelState> {
    state(kind).lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------
// Status
// ---------------------------------------------------------------------------

/// `resolveCachedModelStatus({...})` (enabled is always true here).
fn resolve_status(databases_root: &Path, kind: FaceModelKind) -> Value {
    let model = spec(kind).id;
    let path = cache_dir(databases_root, kind).to_string_lossy().to_string();
    let st = lock_state(kind);
    if st.session.is_some() {
        return json!({"status": "loaded", "model": model, "path": path});
    }
    if st.loading {
        return json!({"status": "loading", "model": model, "path": path});
    }
    if let Some(msg) = &st.last_error {
        return json!({"status": "error", "model": model, "path": path, "message": msg});
    }
    let downloaded = has_downloaded(databases_root, kind);
    json!({
        "status": if downloaded { "downloaded" } else { "not_downloaded" },
        "model": model,
        "path": path,
    })
}

/// `faceDetector.getStatus(db)`.
pub fn get_detect_status(databases_root: &Path) -> Value {
    resolve_status(databases_root, FaceModelKind::Detect)
}

/// `getEmbedStatus(db)`: migrates the embedding space first.
pub fn get_embed_status(conn: &Connection, databases_root: &Path) -> Result<Value, String> {
    migrate_embed_model_if_needed(conn)?;
    Ok(resolve_status(databases_root, FaceModelKind::Embed))
}

pub fn get_status(conn: &Connection, databases_root: &Path, kind: FaceModelKind) -> Result<Value, String> {
    match kind {
        FaceModelKind::Detect => Ok(get_detect_status(databases_root)),
        FaceModelKind::Embed => get_embed_status(conn, databases_root),
        other => Ok(resolve_status(databases_root, other)),
    }
}

/// `migrateEmbedModelIfNeeded(db)`.
pub fn migrate_embed_model_if_needed(conn: &Connection) -> Result<(), String> {
    let row = settings::find_by_option(conn, EMBED_MODEL_SETTING).map_err(|e| e.to_string())?;
    let current = match row.get("value") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(Value::Bool(b)) => if *b { "true".into() } else { String::new() },
        Some(Value::Number(n)) => {
            let f = n.as_f64().unwrap_or(0.0);
            if f == 0.0 { String::new() } else { crate::validation::js_number_to_string(f) }
        }
        Some(other) => other.to_string(),
    };
    if current == EMBED_SPACE_ID {
        return Ok(());
    }
    face_enrollments::delete_all(conn).map_err(|e| e.to_string())?;
    faces::clear_all_matches(conn).map_err(|e| e.to_string())?;
    settings::upsert_by_option(conn, EMBED_MODEL_SETTING, Some(EMBED_SPACE_ID)).map_err(|e| e.to_string())?;
    let mut st = lock_state(FaceModelKind::Embed);
    st.session = None;
    st.last_error = None;
    Ok(())
}

// ---------------------------------------------------------------------------
// Download (`downloadHttpFile`)
// ---------------------------------------------------------------------------

/// Atomic HTTP(S) download to `destination` via `<destination>.download` +
/// rename, following up to 32 redirects. Returns `(loaded, total)` where
/// `total` is the Content-Length (null when absent / 0).
pub fn download_http_file(url: &str, destination: &Path, error_label: &str) -> Result<(u64, Option<u64>), String> {
    let url = url.to_string();
    let destination = destination.to_path_buf();
    let error_label = error_label.to_string();
    std::thread::spawn(move || -> Result<(u64, Option<u64>), String> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        rt.block_on(async move {
            let client = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|e| e.to_string())?;
            let mut current = url.clone();
            let mut depth = 0u32;
            loop {
                if depth > 32 {
                    return Err(format!("Too many redirects while downloading {error_label}"));
                }
                let resp = client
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
                let total = resp.content_length().filter(|n| *n > 0);
                let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
                if let Some(parent) = destination.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let mut tmp = destination.as_os_str().to_owned();
                tmp.push(".download");
                let tmp = PathBuf::from(tmp);
                if let Err(e) = std::fs::write(&tmp, &bytes) {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(e.to_string());
                }
                std::fs::rename(&tmp, &destination).map_err(|e| e.to_string())?;
                return Ok((bytes.len() as u64, total));
            }
        })
    })
    .join()
    .map_err(|_| "model download thread panicked".to_string())?
}

/// `ensureCachedModelFile(db, …)`.
fn ensure_model_file(databases_root: &Path, kind: FaceModelKind) -> Result<PathBuf, String> {
    if let Some(p) = cached_model_path(databases_root, kind) {
        return Ok(p);
    }
    let s = spec(kind);
    let dir = cache_dir(databases_root, kind);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(s.file);
    download_http_file(s.url, &dest, s.error_label)?;
    Ok(dest)
}

// ---------------------------------------------------------------------------
// Load
// ---------------------------------------------------------------------------

/// `loadModel(db)` / `loadEmbedModel(db)`: shared session, loaded once. The
/// embed variant migrates the embedding space inside the load (needs `conn`).
pub fn load_model(conn: Option<&Connection>, databases_root: &Path, kind: FaceModelKind) -> Result<Arc<OrtModel>, String> {
    if let Some(s) = &lock_state(kind).session {
        return Ok(s.clone());
    }
    let _load = load_lock(kind).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = &lock_state(kind).session {
        return Ok(s.clone());
    }
    lock_state(kind).loading = true;
    let result = (|| -> Result<Arc<OrtModel>, String> {
        if kind == FaceModelKind::Embed {
            if let Some(c) = conn {
                migrate_embed_model_if_needed(c)?;
            }
        }
        let path = ensure_model_file(databases_root, kind)?;
        Ok(Arc::new(OrtModel::open(&path)?))
    })();
    let mut st = lock_state(kind);
    st.loading = false;
    match result {
        Ok(session) => {
            st.session = Some(session.clone());
            st.last_error = None;
            Ok(session)
        }
        Err(msg) => {
            st.last_error = Some(msg.clone());
            Err(msg)
        }
    }
}

// ---------------------------------------------------------------------------
// Prepare (NDJSON events)
// ---------------------------------------------------------------------------

/// `prepareDetectModel` / `prepareEmbedModel`: when the file is missing, the
/// tracked-download events (`{...event, phase}` + `sizeMb`), then the session
/// load, then the ready event. Intermediate byte-progress events are not
/// emitted (only the first and the 100% one). On error, the events so far and
/// the error message.
pub fn prepare_model(conn: &Connection, databases_root: &Path, kind: FaceModelKind) -> (Vec<Value>, Option<String>) {
    let s = spec(kind);
    let mut events = Vec::new();
    if kind == FaceModelKind::Embed {
        if let Err(e) = migrate_embed_model_if_needed(conn) {
            return (events, Some(e));
        }
    }
    let needs_download = !has_downloaded(databases_root, kind);
    if needs_download {
        let expected_bytes = (s.size_mb * 1024.0 * 1024.0).round() as u64;
        let dir = cache_dir(databases_root, kind);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return (events, Some(e.to_string()));
        }
        let dest = dir.join(s.file);
        let mut first = Map::new();
        first.insert("type".into(), json!("status"));
        first.insert("phase".into(), json!(s.phase_download));
        first.insert("message".into(), json!(format!("Downloading {}…", s.label)));
        first.insert("percent".into(), json!(0));
        first.insert("loaded".into(), json!(0));
        first.insert("total".into(), Value::Null);
        first.insert("etaSeconds".into(), Value::Null);
        first.insert("sizeMb".into(), size_mb_json(s.size_mb));
        events.push(Value::Object(first));
        match download_http_file(s.url, &dest, s.error_label) {
            Ok((loaded, total)) => {
                let loaded = if loaded > 0 { loaded } else { expected_bytes };
                let total = total.unwrap_or(expected_bytes);
                let mut last = Map::new();
                last.insert("type".into(), json!("status"));
                last.insert("phase".into(), json!(s.phase_download));
                last.insert("message".into(), json!(format!("Downloading {}… 100%", s.label)));
                last.insert("percent".into(), json!(100));
                last.insert("loaded".into(), json!(loaded));
                last.insert("total".into(), json!(total));
                last.insert("etaSeconds".into(), json!(0));
                last.insert("sizeMb".into(), size_mb_json(s.size_mb));
                events.push(Value::Object(last));
            }
            Err(e) => return (events, Some(e)),
        }
    }
    if let Err(e) = load_model(Some(conn), databases_root, kind) {
        return (events, Some(e));
    }
    if needs_download {
        let label = {
            let mut c = s.label.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        };
        events.push(json!({
            "type": "status",
            "phase": s.phase_ready,
            "message": format!("{label} model downloaded."),
            "sizeMb": size_mb_json(s.size_mb),
        }));
    }
    (events, None)
}

/// `iteratePreparedModelDownload(prepare, getStatus, db)`: the prepare events,
/// then `{type:'done', percent:100, parsed:{status}}`; a failure ends with
/// `{type:'error', message}` (or `{type:'aborted'}` for an 'aborted' error).
pub fn iterate_prepared_model_download(conn: &Connection, databases_root: &Path, kind: FaceModelKind) -> Vec<Value> {
    let (mut events, err) = prepare_model(conn, databases_root, kind);
    if let Some(msg) = err {
        if msg == "aborted" {
            events.push(json!({"type": "aborted"}));
        } else {
            events.push(json!({"type": "error", "message": msg}));
        }
        return events;
    }
    match get_status(conn, databases_root, kind) {
        Ok(status) => events.push(json!({"type": "done", "percent": 100, "parsed": {"status": status}})),
        Err(msg) => events.push(json!({"type": "error", "message": msg})),
    }
    events
}

/// `isModelImportBusy()` (`session || loadingPromise`).
pub fn is_model_import_busy(kind: FaceModelKind) -> bool {
    let st = lock_state(kind);
    st.session.is_some() || st.loading || load_lock(kind).try_lock().is_err()
}

/// `clearModelImportError()`.
pub fn clear_model_import_error(kind: FaceModelKind) {
    lock_state(kind).last_error = None;
}
