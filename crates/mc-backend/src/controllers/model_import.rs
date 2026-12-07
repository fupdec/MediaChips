//! `POST /api/Task/importModel` — port of the manual model import route in
//! `api/routes/Task.routes.ts` plus `api/services/manualModelImport.ts` and
//! `shared/manualModels.ts`.
//!
//! Differences from Node: ONNX files are validated by opening an onnxruntime
//! session through the shared `OrtModel` loader (same check, different
//! runtime); error texts from the filesystem/zip layers are Rust's.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use axum::body::Body;
use axum::extract::Query;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::Response;
use futures_util::StreamExt;
use serde_json::{json, Value};

use crate::runtime;
use crate::services::{clip_runtime, face_models, face_models::FaceModelKind, local_ai};

const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const CLIP_FILES: [&str; 6] = [
    "config.json",
    "tokenizer.json",
    "tokenizer_config.json",
    "preprocessor_config.json",
    "onnx/text_model_quantized.onnx",
    "onnx/vision_model_quantized.onnx",
];

/// `MANUAL_MODELS[kind]` → (directory, files).
fn model(kind: &str) -> Option<(&'static str, &'static [&'static str])> {
    Some(match kind {
        "localAi" => ("qwen25-1_5b-instruct", &["qwen2.5-1.5b-instruct-q4_k_m.gguf"][..]),
        "clip" => ("Xenova/clip-vit-base-patch32", &CLIP_FILES[..]),
        "faceDetect" => ("scrfd-10g", &["det_10g.onnx"][..]),
        "faceEmbed" => ("insightface-r50", &["w600k_r50.onnx"][..]),
        "faceAlign" => ("insightface-2d106", &["2d106det.onnx"][..]),
        "faceGender" => ("insightface-genderage", &["genderage.onnx"][..]),
        _ => return None,
    })
}

fn face_kind(kind: &str) -> Option<FaceModelKind> {
    match kind {
        "faceDetect" => Some(FaceModelKind::Detect),
        "faceEmbed" => Some(FaceModelKind::Embed),
        "faceAlign" => Some(FaceModelKind::Landmark),
        "faceGender" => Some(FaceModelKind::Gender),
        _ => None,
    }
}

fn is_busy(kind: &str) -> bool {
    match kind {
        "localAi" => local_ai::is_model_import_busy(),
        "clip" => clip_runtime::is_model_import_busy(),
        k => face_kind(k).map(face_models::is_model_import_busy).unwrap_or(false),
    }
}

fn clear_error(kind: &str) {
    match kind {
        "localAi" => local_ai::clear_model_import_error(),
        "clip" => clip_runtime::clear_model_import_error(),
        "faceDetect" => face_models::clear_model_import_error(FaceModelKind::Detect),
        "faceEmbed" => face_models::clear_model_import_error(FaceModelKind::Embed),
        _ => {}
    }
}

fn importing() -> &'static Mutex<HashSet<String>> {
    static S: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashSet::new()))
}

fn json_res(status: u16, body: Value) -> Response {
    Response::builder()
        .status(StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_REQUEST))
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .body(Body::from(body.to_string()))
        .unwrap_or_default()
}

/// `req.is(type)`: media type of Content-Type, parameters ignored.
fn content_type_is(headers: &HeaderMap, wanted: &str) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(';').next().unwrap_or("").trim().eq_ignore_ascii_case(wanted))
        .unwrap_or(false)
}

/// `getFaceModelsRoot(db)` = `<path_databases>/models`.
fn models_root(q: &HashMap<String, String>) -> PathBuf {
    let db = q.get("path").cloned().filter(|p| !p.is_empty()).or_else(runtime::active_db).unwrap_or_default();
    let base = Path::new(&db).parent().and_then(|p| p.parent()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("app_storage"));
    base.join("models")
}

fn random_suffix() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let mixed = nanos ^ ((std::process::id() as u128) << 64) ^ (&nanos as *const u128 as u128);
    let chars: Vec<char> = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789".chars().collect();
    let mut n = mixed;
    (0..6)
        .map(|_| {
            let c = chars[(n % chars.len() as u128) as usize];
            n /= chars.len() as u128;
            c
        })
        .collect()
}

/// `fs.mkdtemp(prefix)`.
fn mkdtemp(prefix: &Path) -> std::io::Result<PathBuf> {
    for _ in 0..16 {
        let p = PathBuf::from(format!("{}{}", prefix.display(), random_suffix()));
        match std::fs::create_dir(&p) {
            Ok(()) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "mkdtemp failed"))
}

/// `resolveModelEntries(kind, names)`.
pub(crate) fn resolve_model_entries(files: &[&str], names: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for required in files {
        let matches: Vec<&String> = names
            .iter()
            .filter(|n| !n.contains("..") && !n.contains('\\') && (n.as_str() == *required || n.ends_with(&format!("/{required}"))))
            .collect();
        if matches.len() != 1 {
            return Err(format!("ZIP must contain exactly one {required}"));
        }
        out.push((required.to_string(), matches[0].clone()));
    }
    Ok(out)
}

/// `validateModelFile(file)`.
fn validate_model_file(file: &Path) -> Result<(), String> {
    let size = std::fs::metadata(file).map_err(|e| e.to_string())?.len();
    let name = file.to_string_lossy();
    if name.ends_with(".json") {
        if size > 32 * 1024 * 1024 {
            return Err("Model JSON is too large".into());
        }
        let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
        serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())?;
        return Ok(());
    }
    if size < 1024 * 1024 {
        return Err("Model file is incomplete or invalid".into());
    }
    let mut header = [0u8; 4];
    let mut f = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let n = f.read(&mut header).map_err(|e| e.to_string())?;
    drop(f);
    if name.ends_with(".gguf") {
        if &header[..n] != b"GGUF" {
            return Err("Expected a GGUF model".into());
        }
        if size < 900_000_000 {
            return Err("Local AI model is incomplete; download the full Qwen2.5 1.5B Q4_K_M file".into());
        }
    }
    if name.ends_with(".onnx") {
        clip_runtime::OrtModel::open(file)?;
    }
    Ok(())
}

fn join_relative(base: &Path, relative: &str) -> PathBuf {
    relative.split('/').fold(base.to_path_buf(), |p, part| p.join(part))
}

/// `installManualModel(upload, zip, kind, modelsRoot)`.
fn install_manual_model(upload: &Path, zip: bool, kind: &str, models_root: &Path) -> Result<(), String> {
    let (directory, files) = model(kind).ok_or("Invalid model")?;
    let staging = mkdtemp(&models_root.join(".import-")).map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        if zip {
            let file = std::fs::File::open(upload).map_err(|e| e.to_string())?;
            let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
            let mut names = Vec::new();
            for i in 0..archive.len() {
                let entry = archive.by_index(i).map_err(|e| e.to_string())?;
                if !entry.is_dir() {
                    names.push(entry.name().to_string());
                }
            }
            for (relative, name) in resolve_model_entries(files, &names)? {
                let mut entry = archive.by_name(&name).map_err(|e| e.to_string())?;
                if entry.size() > MAX_BYTES {
                    return Err("Model file is too large".into());
                }
                let destination = join_relative(&staging, &relative);
                if let Some(parent) = destination.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let mut out = std::fs::File::create(&destination).map_err(|e| e.to_string())?;
                let mut buf = vec![0u8; 1 << 16];
                let mut extracted: u64 = 0;
                loop {
                    let n = entry.read(&mut buf).map_err(|e| e.to_string())?;
                    if n == 0 {
                        break;
                    }
                    extracted += n as u64;
                    if extracted > MAX_BYTES {
                        return Err("Model file is too large".into());
                    }
                    out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                }
                drop(out);
                validate_model_file(&destination)?;
            }
        } else {
            if files.len() != 1 {
                return Err("CLIP requires a ZIP containing all model files".into());
            }
            let destination = staging.join(files[0]);
            std::fs::copy(upload, &destination).map_err(|e| e.to_string())?;
            validate_model_file(&destination)?;
        }
        let destination = join_relative(models_root, directory);
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let backup = PathBuf::from(format!("{}-previous", staging.display()));
        let exists = destination.exists();
        if exists {
            std::fs::rename(&destination, &backup).map_err(|e| e.to_string())?;
        }
        if let Err(e) = std::fs::rename(&staging, &destination) {
            if exists {
                std::fs::rename(&backup, &destination).map_err(|e| e.to_string())?;
            }
            return Err(e.to_string());
        }
        let _ = std::fs::remove_dir_all(&backup);
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&staging);
    result
}

/// `path.extname(p).toLowerCase()`.
fn extname_lower(p: &Path) -> String {
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match name.rfind('.') {
        Some(i) if i > 0 => name[i..].to_lowercase(),
        _ => String::new(),
    }
}

async fn import_inner(kind: &str, q: &HashMap<String, String>, headers: &HeaderMap, body: Body, models_root: &Path, temporary: &mut Option<PathBuf>) -> Result<(), String> {
    if is_busy(kind) {
        return Err("Model is in use or loading. Stop the task or restart the app before importing.".into());
    }
    std::fs::create_dir_all(models_root).map_err(|e| e.to_string())?;
    let (upload, zipped) = if content_type_is(headers, "application/json") {
        let bytes = axum::body::to_bytes(body, 100 * 1024 * 1024).await.map_err(|e| e.to_string())?;
        let parsed: Option<Value> = if bytes.is_empty() { None } else { serde_json::from_slice(&bytes).map_err(|e| e.to_string())? };
        let source = parsed.as_ref().and_then(|v| v.get("path")).and_then(|v| v.as_str()).map(str::to_string);
        let Some(source) = source.filter(|s| crate::paths::win32_is_absolute(s)) else {
            return Err("Expected an absolute model file path".into());
        };
        let upload = std::fs::canonicalize(&source).map_err(|e| e.to_string())?;
        let upload = PathBuf::from(upload.to_string_lossy().trim_start_matches(r"\\?\").to_string());
        let info = std::fs::metadata(&upload).map_err(|e| e.to_string())?;
        if !info.is_file() || info.len() > MAX_BYTES {
            return Err("Invalid model file or file exceeds 2 GB".into());
        }
        let extension = extname_lower(&upload);
        let allowed: &[&str] = match kind {
            "clip" => &[".zip"],
            "localAi" => &[".gguf", ".zip"],
            _ => &[".onnx", ".zip"],
        };
        if !allowed.contains(&extension.as_str()) {
            return Err("Unsupported model file format".into());
        }
        (upload, extension == ".zip")
    } else {
        let dir = mkdtemp(&models_root.join(".upload-")).map_err(|e| e.to_string())?;
        *temporary = Some(dir.clone());
        let upload = dir.join("model");
        let mut file = std::fs::File::create(&upload).map_err(|e| e.to_string())?;
        let mut stream = body.into_data_stream();
        let mut bytes: u64 = 0;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| e.to_string())?;
            bytes += chunk.len() as u64;
            if bytes > MAX_BYTES {
                return Err("Upload exceeds 2 GB".into());
            }
            file.write_all(&chunk).map_err(|e| e.to_string())?;
        }
        drop(file);
        (upload, q.get("zip").map(String::as_str) == Some("1"))
    };
    if is_busy(kind) {
        return Err("Model is in use or loading. Stop the task before importing.".into());
    }
    let kind_owned = kind.to_string();
    let root = models_root.to_path_buf();
    tokio::task::spawn_blocking(move || install_manual_model(&upload, zipped, &kind_owned, &root))
        .await
        .map_err(|e| e.to_string())??;
    clear_error(kind);
    Ok(())
}

/// POST /api/Task/importModel
pub async fn import_model(Query(q): Query<HashMap<String, String>>, headers: HeaderMap, body: Body) -> Response {
    let kind = q.get("kind").cloned().unwrap_or_default();
    if model(&kind).is_none() || (!content_type_is(&headers, "application/octet-stream") && !content_type_is(&headers, "application/json")) {
        return json_res(400, json!({"message": "Invalid model or upload type"}));
    }
    {
        let mut set = importing().lock().unwrap_or_else(|e| e.into_inner());
        if set.contains(&kind) {
            return json_res(409, json!({"message": "A model import is already in progress"}));
        }
        set.insert(kind.clone());
    }
    let root = models_root(&q);
    let mut temporary = None;
    let result = import_inner(&kind, &q, &headers, body, &root, &mut temporary).await;
    importing().lock().unwrap_or_else(|e| e.into_inner()).remove(&kind);
    if let Some(t) = temporary {
        let _ = std::fs::remove_dir_all(t);
    }
    match result {
        Ok(()) => json_res(200, json!({"installed": true})),
        Err(message) => json_res(400, json!({"message": message})),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_zip_entries() {
        let names: Vec<String> = ["pkg/det_10g.onnx", "readme.txt"].iter().map(|s| s.to_string()).collect();
        assert_eq!(resolve_model_entries(&["det_10g.onnx"], &names).unwrap(), vec![("det_10g.onnx".to_string(), "pkg/det_10g.onnx".to_string())]);
        let dup: Vec<String> = ["a/det_10g.onnx", "b/det_10g.onnx"].iter().map(|s| s.to_string()).collect();
        assert_eq!(resolve_model_entries(&["det_10g.onnx"], &dup).unwrap_err(), "ZIP must contain exactly one det_10g.onnx");
        let evil: Vec<String> = ["../det_10g.onnx"].iter().map(|s| s.to_string()).collect();
        assert!(resolve_model_entries(&["det_10g.onnx"], &evil).is_err());
    }

    #[test]
    fn validates_small_and_gguf_files() {
        let dir = std::env::temp_dir().join(format!("mc-model-import-{}", random_suffix()));
        std::fs::create_dir_all(&dir).unwrap();
        let small = dir.join("x.onnx");
        std::fs::write(&small, b"abc").unwrap();
        assert_eq!(validate_model_file(&small).unwrap_err(), "Model file is incomplete or invalid");
        let gguf = dir.join("m.gguf");
        std::fs::write(&gguf, vec![0u8; 1024 * 1024 + 1]).unwrap();
        assert_eq!(validate_model_file(&gguf).unwrap_err(), "Expected a GGUF model");
        let cfg = dir.join("config.json");
        std::fs::write(&cfg, b"{\"a\":1}").unwrap();
        assert!(validate_model_file(&cfg).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
