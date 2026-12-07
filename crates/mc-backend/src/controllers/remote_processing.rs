//! `/api/remote-processing` — bounded server-side ffmpeg jobs over remote originals
//! (`api/routes/RemoteProcessing.routes.ts` + `api/services/remoteProcessing`).
//!
//! One process-wide queue (concurrency 1, 16 waiting), jobs addressable per library for 30 minutes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use axum::{
    body::{Body, Bytes},
    extract::Path as AxPath,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::Response,
};
use serde_json::{json, Map, Value};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

use crate::controllers::source_catalog::{processing_location, ProcessingLocation};
use crate::services::source_profiles;

const CONCURRENCY: usize = 1;
const MAX_QUEUED: usize = 16;
const THREADS: u64 = 2;
const TIMEOUT_MS: u64 = 600_000;
const MAX_INPUT_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_OUTPUT_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ALLOCATION_BYTES: u64 = 128 * 1024 * 1024;
const MAX_MEMORY_BYTES: u64 = 768 * 1024 * 1024;
const MAX_JOBS: usize = 32;
const RETAIN: Duration = Duration::from_secs(30 * 60);

// ---------------------------------------------------------------- errors

/// `sourceError(code, status)` / a ZodError (400 `processing_failed`).
#[derive(Debug, Clone, PartialEq)]
struct ProcError {
    code: String,
    status: u16,
}

fn err(code: &str, status: u16) -> ProcError {
    ProcError { code: code.to_string(), status }
}

fn zod() -> ProcError {
    err("processing_failed", 400)
}

fn json_reply(status: StatusCode, body: &Value) -> Response {
    let mut res = crate::http::send_json(status, body);
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    res
}

fn fail_reply(e: ProcError) -> Response {
    json_reply(StatusCode::from_u16(e.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR), &json!({ "code": e.code }))
}

fn reply(status: StatusCode, r: Result<Value, ProcError>) -> Response {
    match r {
        Ok(v) => json_reply(status, &v),
        Err(e) => fail_reply(e),
    }
}

/// `err.code || err.message` matching `^[a-z_]+$`, else `processing_failed`.
fn job_error_code(code: &str) -> String {
    if !code.is_empty() && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') {
        code.to_string()
    } else {
        "processing_failed".to_string()
    }
}

// ---------------------------------------------------------------- input

#[derive(Debug, Clone, PartialEq)]
struct Input {
    media_id: Value,
    kind: String,
    seconds: f64,
    interval_seconds: f64,
}

/// `RemoteProcessingInputSchema` (strict).
fn parse_input(raw: &Value) -> Result<Input, ProcError> {
    let Value::Object(o) = raw else { return Err(zod()) };
    if o.keys().any(|k| !matches!(k.as_str(), "mediaId" | "kind" | "seconds" | "intervalSeconds")) {
        return Err(zod());
    }
    let media = o.get("mediaId").filter(|v| v.as_f64().is_some_and(|n| n.fract() == 0.0 && n > 0.0)).ok_or_else(zod)?;
    let kind = o
        .get("kind")
        .and_then(Value::as_str)
        .filter(|k| matches!(*k, "transcode" | "storyboard" | "frame"))
        .ok_or_else(zod)?;
    let bounded = |key: &str, min: f64, max: f64, default: f64| -> Result<f64, ProcError> {
        match o.get(key) {
            None => Ok(default),
            Some(v) => v.as_f64().filter(|n| *n >= min && *n <= max).ok_or_else(zod),
        }
    };
    Ok(Input {
        media_id: media.clone(),
        kind: kind.to_string(),
        seconds: bounded("seconds", 0.0, 86400.0, 0.0)?,
        interval_seconds: bounded("intervalSeconds", 1.0, 3600.0, 10.0)?,
    })
}

/// `z.string().uuid()` (zod v3: any version nibble).
fn valid_uuid(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { *c == b'-' } else { c.is_ascii_hexdigit() })
}

fn job_id(id: &str) -> Result<(), ProcError> {
    if valid_uuid(id) {
        Ok(())
    } else {
        Err(zod())
    }
}

// ---------------------------------------------------------------- state

#[derive(Debug, Clone)]
struct Job {
    id: String,
    media_id: Value,
    kind: String,
    state: String,
    error: Option<String>,
    result_url: Option<String>,
}

impl Job {
    fn to_json(&self) -> Value {
        let mut o = Map::new();
        o.insert("id".into(), json!(self.id));
        o.insert("mediaId".into(), self.media_id.clone());
        o.insert("kind".into(), json!(self.kind));
        o.insert("state".into(), json!(self.state));
        if let Some(url) = &self.result_url {
            o.insert("resultUrl".into(), json!(url));
        }
        if let Some(e) = &self.error {
            o.insert("error".into(), json!(e));
        }
        Value::Object(o)
    }

    fn busy(&self) -> bool {
        self.state == "queued" || self.state == "running"
    }
}

/// What `assertCurrent` re-checks.
#[derive(Clone)]
struct Pin {
    db: String,
    media_id: i64,
    path: String,
    version: String,
}

struct Entry {
    job: Job,
    cancel: CancellationToken,
    pin: Pin,
    directory: Option<PathBuf>,
    file: Option<PathBuf>,
    expires: Instant,
}

#[derive(Default)]
struct State {
    jobs: HashMap<String, Entry>,
    active: usize,
    waiting: usize,
}

fn state() -> &'static Mutex<State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(State::default()))
}

fn lock() -> std::sync::MutexGuard<'static, State> {
    state().lock().unwrap_or_else(|p| p.into_inner())
}

fn semaphore() -> &'static Semaphore {
    static Q: OnceLock<Semaphore> = OnceLock::new();
    Q.get_or_init(|| Semaphore::new(CONCURRENCY))
}

/// The base directory; artifacts of a previous process older than an hour are reclaimed once.
fn base() -> PathBuf {
    static BASE: OnceLock<PathBuf> = OnceLock::new();
    BASE.get_or_init(|| {
        let dir = crate::services::config_file::app_folder_base().join("remote-processing");
        let _ = create_private_dir(&dir);
        if let Ok(entries) = std::fs::read_dir(&dir) {
            let cutoff = SystemTime::now() - Duration::from_secs(3600);
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                let ours = name.strip_prefix("mc-processing-").is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_alphanumeric()));
                let old = std::fs::symlink_metadata(e.path()).and_then(|m| m.modified()).is_ok_and(|m| m < cutoff);
                if ours && old {
                    let _ = std::fs::remove_dir_all(e.path());
                }
            }
        }
        dir
    })
    .clone()
}

fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir)
    }
}

/// `fs.mkdtempSync(base/mc-processing-)`.
fn make_temp_dir(base: &Path) -> Result<PathBuf, ProcError> {
    create_private_dir(base).map_err(|_| err("processing_failed", 500))?;
    for _ in 0..16 {
        let suffix: String = crate::services::change_history::random_uuid().replace('-', "").chars().take(6).collect();
        let dir = base.join(format!("mc-processing-{suffix}"));
        if std::fs::create_dir(&dir).is_ok() {
            return Ok(dir);
        }
    }
    Err(err("processing_failed", 500))
}

fn cleanup(s: &mut State) {
    let now = Instant::now();
    s.jobs.retain(|_, e| {
        let keep = e.expires >= now || e.job.busy();
        if !keep {
            if let Some(d) = &e.directory {
                let _ = std::fs::remove_dir_all(d);
            }
        }
        keep
    });
}

fn library() -> Result<String, ProcError> {
    crate::runtime::active_db().ok_or_else(|| err("library_changed", 409))
}

fn find<'a>(s: &'a mut State, db: &str, id: &str) -> Result<&'a mut Entry, ProcError> {
    cleanup(s);
    s.jobs.get_mut(id).filter(|e| e.pin.db == db).ok_or_else(|| err("processing_job_not_found", 404))
}

/// `pinned.assertCurrent()` + the location still matches the submitted one.
fn assert_current(pin: &Pin) -> Result<(), ProcError> {
    if crate::runtime::active_db().as_deref() != Some(pin.db.as_str()) {
        return Err(err("library_changed", 409));
    }
    let conn = source_profiles::open_library(&pin.db).map_err(|_| err("processing_failed", 500))?;
    let current = processing_location(&conn, pin.media_id).map_err(|status| err("processing_failed", status))?;
    match current {
        Some(l) if l.path == pin.path && l.version == pin.version => Ok(()),
        _ => Err(err("source_changed", 409)),
    }
}

// ---------------------------------------------------------------- sources

enum Source {
    Cloud(crate::services::cloud_adapter::CloudAdapter),
    Drive(crate::controllers::cloud_drive::DriveConfig),
    Nas(crate::controllers::nas::Ctx),
}

fn nas_err(e: crate::services::nas_transport::NasError) -> ProcError {
    err(&e.code, e.status)
}

fn cloud_err(e: crate::controllers::cloud_accounts::Fail) -> ProcError {
    err(&e.code, e.status)
}

fn drive_err(e: crate::services::drive_transport::DriveErr) -> ProcError {
    let code = e.code.or(e.oauth).unwrap_or_else(|| "processing_failed".into());
    err(&code, e.status.unwrap_or(500))
}

/// `openSource(db, connectionId)`.
fn open_source(db: &str, connection_id: &str) -> Result<Source, ProcError> {
    let conn = source_profiles::open_library(db).map_err(|_| err("processing_failed", 500))?;
    let row: Option<(String, String)> = conn
        .query_row("SELECT provider, credentialRef FROM sourceConnections WHERE id = ?1", [connection_id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .ok();
    let Some((provider, credential_ref)) = row else { return Err(err("connection_not_found", 404)) };
    if provider != "nas" && credential_ref == connection_id {
        return crate::services::cloud_adapter::adapter(&conn, connection_id).map(Source::Cloud).map_err(cloud_err);
    }
    if provider == "gdrive" {
        let config = crate::controllers::cloud_drive::drive_config();
        let status = crate::controllers::cloud_drive::service_status(&config);
        if status.get("authenticated").and_then(Value::as_bool) != Some(true) {
            return Err(err("auth_required", 409));
        }
        return Ok(Source::Drive(config));
    }
    drop(conn);
    crate::controllers::nas::context(connection_id).map(Source::Nas).map_err(nas_err)
}

/// The adapter object's `{isDirectory, contentType, version, size}`.
struct Stat {
    is_directory: bool,
    content_type: String,
    version: String,
    size: f64,
}

fn stat_of(v: &Value) -> Stat {
    Stat {
        is_directory: v.get("isDirectory").and_then(Value::as_bool).unwrap_or(false),
        content_type: v.get("contentType").and_then(Value::as_str).unwrap_or("").to_string(),
        version: v.get("version").and_then(Value::as_str).unwrap_or("").to_string(),
        size: v.get("size").and_then(Value::as_f64).unwrap_or(f64::NAN),
    }
}

async fn source_stat(source: &Source, key: &str) -> Result<Stat, ProcError> {
    match source {
        Source::Cloud(a) => a.stat(key).await.map(|v| stat_of(&v)).map_err(cloud_err),
        Source::Drive(c) => crate::services::drive_transport::stat(c, key).await.map(|v| stat_of(&v)).map_err(drive_err),
        Source::Nas(ctx) => {
            let mut t = crate::controllers::nas::open(ctx).await.map_err(nas_err)?;
            let file = crate::services::nas_transport::adapter_stat(&mut t, key).await.map_err(nas_err)?;
            Ok(stat_of(&Value::Object(file.object_json())))
        }
    }
}

/// Streams the whole original into `target`, bounded by `limit`; returns the byte count.
async fn download_to(source: &Source, key: &str, size: u64, target: &Path) -> Result<u64, ProcError> {
    use tokio::io::AsyncWriteExt;
    let mut opts = tokio::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    opts.mode(0o600);
    let mut file = opts.open(target).await.map_err(|_| err("processing_failed", 500))?;
    let limit = size.min(MAX_INPUT_BYTES);
    let mut written: u64 = 0;
    let push = |chunk: &[u8], written: &mut u64| -> Result<(), ProcError> {
        *written += chunk.len() as u64;
        if *written > limit {
            return Err(err("processing_input_limit", 413));
        }
        Ok(())
    };
    let io = |_| err("processing_failed", 500);
    let download_failed = || err("processing_download_failed", 409);
    match source {
        Source::Cloud(a) => {
            let mut resp = a.read(key, None).await.map_err(cloud_err)?;
            if resp.status().as_u16() != 200 {
                return Err(download_failed());
            }
            while let Some(chunk) = resp.chunk().await.map_err(|_| err("network_error", 502))? {
                push(&chunk, &mut written)?;
                file.write_all(&chunk).await.map_err(io)?;
            }
        }
        Source::Drive(c) => match crate::services::drive_transport::download(c, key, None).await.map_err(drive_err)? {
            crate::services::drive_transport::Download::Live(mut resp) => {
                if resp.status().as_u16() != 200 {
                    return Err(download_failed());
                }
                while let Some(chunk) = resp.chunk().await.map_err(|_| err("network_error", 502))? {
                    push(&chunk, &mut written)?;
                    file.write_all(&chunk).await.map_err(io)?;
                }
            }
            crate::services::drive_transport::Download::Mock { status, body, .. } => {
                if status != 200 {
                    return Err(download_failed());
                }
                push(&body, &mut written)?;
                file.write_all(&body).await.map_err(io)?;
            }
        },
        Source::Nas(ctx) => {
            use futures_util::StreamExt;
            let t = crate::controllers::nas::open(ctx).await.map_err(nas_err)?;
            let mut body = t.read(key, 0, size.saturating_sub(1)).await.map_err(nas_err)?;
            while let Some(chunk) = body.next().await {
                let chunk = chunk.map_err(nas_err)?;
                push(&chunk, &mut written)?;
                file.write_all(&chunk).await.map_err(io)?;
            }
        }
    }
    file.flush().await.map_err(io)?;
    Ok(written)
}

// ---------------------------------------------------------------- ffmpeg

/// The kind-specific arguments and output file name (`transcodeRemote` / `createBackgroundStoryboard` / `extractFrame`).
fn kind_args(input: &Input, source: &str) -> (Vec<String>, &'static str) {
    let num = crate::validation::js_number_to_string;
    let s = |v: &str| v.to_string();
    match input.kind.as_str() {
        "transcode" => (
            vec![
                s("-i"), s(source), s("-map"), s("0:V:0"), s("-map"), s("0:a:0?"), s("-vf"), s("scale='min(1280,iw)':-2"),
                s("-c:v"), s("libx264"), s("-preset"), s("veryfast"), s("-crf"), s("24"), s("-c:a"), s("aac"), s("-b:a"), s("128k"),
                s("-movflags"), s("+faststart"),
            ],
            "playback.mp4",
        ),
        "storyboard" => (
            vec![
                s("-i"), s(source), s("-an"), s("-vf"), format!("fps=1/{},scale=320:-2,tile=4x3", num(input.interval_seconds)),
                s("-frames:v"), s("1"), s("-q:v"), s("3"),
            ],
            "storyboard.jpg",
        ),
        _ => (
            vec![
                s("-ss"), num(input.seconds), s("-i"), s(source), s("-an"), s("-vf"), s("scale='min(1280,iw)':-2"),
                s("-frames:v"), s("1"), s("-q:v"), s("2"),
            ],
            "frame.jpg",
        ),
    }
}

/// `runFfmpeg(context, args, output)` — the shared bounded invocation.
fn ffmpeg_args(args: Vec<String>, output: &Path) -> Vec<String> {
    let mut all: Vec<String> = ["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-max_alloc"].iter().map(|s| s.to_string()).collect();
    all.push(MAX_ALLOCATION_BYTES.to_string());
    all.extend(["-protocol_whitelist", "file,pipe", "-max_pixels", "16777216", "-threads"].iter().map(|s| s.to_string()));
    all.push(THREADS.to_string());
    all.push("-filter_threads".into());
    all.push(THREADS.to_string());
    all.extend(args);
    all.push("-threads".into());
    all.push(THREADS.to_string());
    all.push("-fs".into());
    all.push(MAX_OUTPUT_BYTES.to_string());
    all.push(output.to_string_lossy().to_string());
    all
}

fn file_size(p: &Path) -> Option<u64> {
    std::fs::metadata(p).ok().map(|m| m.len())
}

#[derive(Default)]
struct MemoryWatch {
    checking: AtomicBool,
    exceeded: AtomicBool,
}

/// The child's resident memory in bytes, as Node samples it (`Get-Process` / `ps -o rss=`), 2 s timeout.
async fn working_set(pid: u32) -> Option<f64> {
    #[cfg(windows)]
    let (program, args, scale) = (
        "powershell.exe",
        vec!["-NoProfile".to_string(), "-NonInteractive".into(), "-Command".into(), format!("(Get-Process -Id {pid}).WorkingSet64")],
        1.0,
    );
    #[cfg(not(windows))]
    let (program, args, scale) = ("/bin/ps", vec!["-o".to_string(), "rss=".into(), "-p".into(), pid.to_string()], 1024.0);
    let mut cmd = tokio::process::Command::new(program);
    cmd.args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = tokio::time::timeout(Duration::from_secs(2), cmd.output()).await.ok()?.ok()?;
    if !out.status.success() {
        return None;
    }
    let n: f64 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
    n.is_finite().then_some(n * scale)
}

async fn run_ffmpeg(args: Vec<String>, output: &Path) -> Result<PathBuf, ProcError> {
    let mut cmd = tokio::process::Command::new(crate::services::ffmpeg::ffmpeg_binary());
    cmd.args(ffmpeg_args(args, output))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let mut child = cmd.spawn().map_err(|_| err("processing_failed", 500))?;
    let pid = child.id();
    let mut limit_exceeded = false;
    let memory = Arc::new(MemoryWatch::default());
    let mut checks: u64 = 0;
    let status = loop {
        tokio::select! {
            status = child.wait() => break status.ok(),
            _ = tokio::time::sleep(Duration::from_millis(100)) => {
                if file_size(output).is_some_and(|n| n >= MAX_OUTPUT_BYTES) {
                    limit_exceeded = true;
                    let _ = child.start_kill();
                }
                checks += 1;
                if let Some(pid) = pid.filter(|_| checks % 5 == 0 && !memory.checking.swap(true, Ordering::SeqCst)) {
                    let watch = memory.clone();
                    tokio::spawn(async move {
                        if working_set(pid).await.is_some_and(|bytes| bytes > MAX_MEMORY_BYTES as f64) {
                            watch.exceeded.store(true, Ordering::SeqCst);
                        }
                        watch.checking.store(false, Ordering::SeqCst);
                    });
                }
                if memory.exceeded.load(Ordering::SeqCst) {
                    let _ = child.start_kill();
                }
            }
        }
    };
    if memory.exceeded.load(Ordering::SeqCst) {
        return Err(err("processing_memory_limit", 500));
    }
    let size = file_size(output);
    if limit_exceeded || size.is_some_and(|n| n >= MAX_OUTPUT_BYTES) {
        return Err(err("processing_output_limit", 500));
    }
    if !status.is_some_and(|s| s.success()) {
        return Err(err("processing_failed", 500));
    }
    if size.unwrap_or(0) == 0 {
        return Err(err("processing_empty_result", 500));
    }
    Ok(std::path::absolute(output).unwrap_or_else(|_| output.to_path_buf()))
}

// ---------------------------------------------------------------- job run

fn set_directory(id: &str, dir: &Path) {
    if let Some(e) = lock().jobs.get_mut(id) {
        e.directory = Some(dir.to_path_buf());
    }
}

async fn run_job(id: &str, input: &Input, pin: &Pin, connection_id: &str, key: &str) -> Result<PathBuf, ProcError> {
    if let Some(e) = lock().jobs.get_mut(id) {
        e.job.state = "running".into();
    }
    assert_current(pin)?;
    let source = open_source(&pin.db, connection_id)?;
    let before = source_stat(&source, key).await?;
    if before.is_directory || !before.content_type.starts_with("video/") || before.version != pin.version {
        return Err(err("source_changed", 409));
    }
    if !(before.size.fract() == 0.0 && before.size > 0.0 && before.size <= MAX_INPUT_BYTES as f64) {
        return Err(err("processing_input_limit", 413));
    }
    let size = before.size as u64;
    let directory = make_temp_dir(&base())?;
    set_directory(id, &directory);
    let input_file = directory.join("input.media");
    let written = download_to(&source, key, size, &input_file).await?;
    let after = source_stat(&source, key).await?;
    assert_current(pin)?;
    if written != size || after.version != before.version || after.size != written as f64 {
        return Err(err("source_changed", 409));
    }
    let (args, name) = kind_args(input, &input_file.to_string_lossy());
    let file = run_ffmpeg(args, &directory.join(name)).await?;
    assert_current(pin)?;
    let _ = std::fs::remove_file(&input_file);
    Ok(file)
}

/// The settled job: `completed` with a result, or `cancelled`/`failed` with its directory removed.
fn finish(id: &str, result: Result<PathBuf, ProcError>, cancelled: bool) {
    let mut s = lock();
    let Some(e) = s.jobs.get_mut(id) else { return };
    e.expires = Instant::now() + RETAIN;
    match result {
        Ok(file) if !cancelled => {
            e.file = Some(file);
            e.job.state = "completed".into();
            e.job.result_url = Some(format!("/api/remote-processing/jobs/{id}/result"));
        }
        other => {
            if let Some(d) = &e.directory {
                let _ = std::fs::remove_dir_all(d);
            }
            e.job.state = if cancelled { "cancelled" } else { "failed" }.into();
            // An abort reason carries no lowercase code.
            let code = match other {
                Err(err) if !cancelled => err.code,
                _ => String::new(),
            };
            e.job.error = Some(job_error_code(&code));
        }
    }
}

async fn queued_run(id: String, input: Input, pin: Pin, connection_id: String, key: String, cancel: CancellationToken) {
    let permit = tokio::select! {
        p = semaphore().acquire() => p.ok(),
        _ = cancel.cancelled() => None,
    };
    lock().waiting -= 1;
    let Some(permit) = permit else {
        finish(&id, Err(err("processing_failed", 500)), true);
        return;
    };
    lock().active += 1;
    let result = tokio::select! {
        r = tokio::time::timeout(Duration::from_millis(TIMEOUT_MS), run_job(&id, &input, &pin, &connection_id, &key)) => {
            Some(r.unwrap_or_else(|_| Err(err("processing_timeout", 500))))
        }
        _ = cancel.cancelled() => None,
    };
    lock().active -= 1;
    drop(permit);
    match result {
        Some(r) => finish(&id, r, false),
        None => finish(&id, Err(err("processing_failed", 500)), true),
    }
}

// ---------------------------------------------------------------- service

fn submit(raw: &Value) -> Result<Value, ProcError> {
    {
        let mut s = lock();
        cleanup(&mut s);
        if s.jobs.len() >= MAX_JOBS {
            return Err(err("processing_storage_full", 429));
        }
    }
    let input = parse_input(raw)?;
    let db = library()?;
    let media_id = input.media_id.as_i64().unwrap_or(i64::MAX);
    let conn = source_profiles::open_library(&db).map_err(|_| err("processing_failed", 500))?;
    let location: ProcessingLocation = processing_location(&conn, media_id)
        .map_err(|status| err("processing_failed", status))?
        .ok_or_else(|| err("unsupported_source", 400))?;
    drop(conn);
    let pin = Pin { db, media_id, path: location.path, version: location.version };
    let job = Job {
        id: crate::services::change_history::random_uuid(),
        media_id: input.media_id.clone(),
        kind: input.kind.clone(),
        state: "queued".into(),
        error: None,
        result_url: None,
    };
    let copy = job.to_json();
    let cancel = CancellationToken::new();
    let mut s = lock();
    let full = s.active >= CONCURRENCY && s.waiting >= MAX_QUEUED;
    s.jobs.insert(
        job.id.clone(),
        Entry { job: job.clone(), cancel: cancel.clone(), pin: pin.clone(), directory: None, file: None, expires: Instant::now() + RETAIN },
    );
    if full {
        drop(s);
        finish(&job.id, Err(err("processing_queue_full", 500)), false);
    } else {
        s.waiting += 1;
        drop(s);
        tokio::spawn(queued_run(job.id, input, pin, location.connection_id, location.resource_key, cancel));
    }
    Ok(copy)
}

fn list() -> Result<Value, ProcError> {
    let db = library()?;
    let mut s = lock();
    cleanup(&mut s);
    Ok(Value::Array(s.jobs.values().filter(|e| e.pin.db == db).map(|e| e.job.to_json()).collect()))
}

fn job(id: &str) -> Result<Value, ProcError> {
    job_id(id)?;
    let db = library()?;
    let mut s = lock();
    Ok(find(&mut s, &db, id)?.job.to_json())
}

fn cancel(id: &str) -> Result<Value, ProcError> {
    job_id(id)?;
    let db = library()?;
    let mut s = lock();
    let e = find(&mut s, &db, id)?;
    if e.job.busy() {
        e.cancel.cancel();
    }
    Ok(json!({ "ok": true }))
}

fn remove(id: &str) -> Result<Value, ProcError> {
    job_id(id)?;
    let db = library()?;
    let mut s = lock();
    let e = find(&mut s, &db, id)?;
    if e.job.busy() {
        return Err(err("processing_busy", 409));
    }
    if let Some(d) = &e.directory {
        let _ = std::fs::remove_dir_all(d);
    }
    s.jobs.remove(id);
    Ok(json!({ "ok": true }))
}

fn result_file(id: &str) -> Result<PathBuf, ProcError> {
    job_id(id)?;
    let db = library()?;
    let (pin, state, file) = {
        let mut s = lock();
        let e = find(&mut s, &db, id)?;
        (e.pin.clone(), e.job.state.clone(), e.file.clone())
    };
    assert_current(&pin)?;
    match file {
        Some(f) if state == "completed" && f.exists() => Ok(f),
        _ => Err(err("processing_result_unavailable", 409)),
    }
}

// ---------------------------------------------------------------- handlers

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, ProcError> + Send + 'static) -> Result<T, ProcError> {
    tokio::task::spawn_blocking(f).await.unwrap_or_else(|_| Err(err("processing_failed", 500)))
}

pub async fn limits() -> Response {
    json_reply(
        StatusCode::OK,
        &json!({
            "concurrency": CONCURRENCY,
            "maxQueued": MAX_QUEUED,
            "threads": THREADS,
            "timeoutMs": TIMEOUT_MS,
            "maxInputBytes": MAX_INPUT_BYTES,
            "maxOutputBytes": MAX_OUTPUT_BYTES,
            "maxAllocationBytes": MAX_ALLOCATION_BYTES,
            "maxMemoryBytes": MAX_MEMORY_BYTES,
        }),
    )
}

pub async fn jobs() -> Response {
    reply(StatusCode::OK, blocking(list).await)
}

pub async fn create_job(body: Bytes) -> Response {
    let raw: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    // `submit` spawns the runner, so it stays on the runtime; its DB reads are short.
    reply(StatusCode::ACCEPTED, submit(&raw))
}

pub async fn get_job(AxPath(id): AxPath<String>) -> Response {
    reply(StatusCode::OK, blocking(move || job(&id)).await)
}

pub async fn cancel_job(AxPath(id): AxPath<String>) -> Response {
    reply(StatusCode::OK, blocking(move || cancel(&id)).await)
}

pub async fn delete_job(AxPath(id): AxPath<String>) -> Response {
    reply(StatusCode::OK, blocking(move || remove(&id)).await)
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("mp4") => "video/mp4",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        _ => "application/octet-stream",
    }
}

#[derive(Debug, PartialEq)]
enum SendRange {
    Full,
    Partial(u64, u64),
    Unsatisfiable,
}

/// JS `parseInt(s, 10)`; `None` is NaN.
fn js_parse_int(s: &str) -> Option<i128> {
    let t = s.trim_start();
    let (neg, digits) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let end = digits.bytes().position(|b| !b.is_ascii_digit()).unwrap_or(digits.len());
    let n: i128 = digits[..end.min(30)].parse().ok()?;
    Some(if neg { -n } else { n })
}

/// `send`'s Range handling: `range-parser` with `combine`; malformed or multiple ranges serve the whole file.
fn send_range(value: &str, size: u64) -> SendRange {
    if !value.trim_start_matches(' ').starts_with("bytes=") {
        return SendRange::Full;
    }
    let Some((_, spec)) = value.split_once('=') else { return SendRange::Full };
    let size = size as i128;
    let mut ranges: Vec<(i128, i128)> = Vec::new();
    for part in spec.split(',') {
        let mut pieces = part.split('-');
        let start = js_parse_int(pieces.next().unwrap_or(""));
        let end = pieces.next().and_then(js_parse_int);
        let (start, mut end) = match (start, end) {
            (None, Some(e)) => (size - e, size - 1),
            (None, None) => continue,
            (Some(s), None) => (s, size - 1),
            (Some(s), Some(e)) => (s, e),
        };
        end = end.min(size - 1);
        if start > end || start < 0 {
            continue;
        }
        ranges.push((start, end));
    }
    if ranges.is_empty() {
        return SendRange::Unsatisfiable;
    }
    ranges.sort_by_key(|r| r.0);
    let mut merged: Vec<(i128, i128)> = Vec::new();
    for r in ranges {
        match merged.last_mut() {
            Some(cur) if r.0 <= cur.1 + 1 => cur.1 = cur.1.max(r.1),
            _ => merged.push(r),
        }
    }
    match merged.as_slice() {
        [(s, e)] => SendRange::Partial(*s as u64, *e as u64),
        _ => SendRange::Full,
    }
}

/// `res.sendFile(file)` with ranges; `Cache-Control` stays `private, no-store`.
pub async fn job_result(AxPath(id): AxPath<String>, headers: HeaderMap) -> Response {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let filename = match blocking(move || result_file(&id)).await {
        Ok(f) => f,
        Err(e) => {
            let mut res = fail_reply(e);
            res.headers_mut().insert("X-Content-Type-Options", HeaderValue::from_static("nosniff"));
            return res;
        }
    };
    let Ok(mut file) = tokio::fs::File::open(&filename).await else {
        return fail_reply(err("processing_result_unavailable", 409));
    };
    let size = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok()).map_or(SendRange::Full, |v| send_range(v, size));
    let builder = Response::builder()
        .header(header::CACHE_CONTROL, "private, no-store")
        .header("X-Content-Type-Options", "nosniff")
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_TYPE, content_type(&filename));
    let res = match range {
        SendRange::Unsatisfiable => builder
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(header::CONTENT_RANGE, format!("bytes */{size}"))
            .body(Body::empty()),
        SendRange::Partial(start, end) => {
            if file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
                return fail_reply(err("processing_failed", 500));
            }
            let len = end - start + 1;
            builder
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{size}"))
                .header(header::CONTENT_LENGTH, len)
                .body(Body::from_stream(tokio_util::io::ReaderStream::new(file.take(len))))
        }
        SendRange::Full => builder
            .status(StatusCode::OK)
            .header(header::CONTENT_LENGTH, size)
            .body(Body::from_stream(tokio_util::io::ReaderStream::new(file))),
    };
    res.unwrap_or_else(|_| fail_reply(err("processing_failed", 500)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_schema_is_strict_with_defaults() {
        let ok = parse_input(&json!({ "mediaId": 3, "kind": "frame" })).unwrap();
        assert_eq!((ok.seconds, ok.interval_seconds), (0.0, 10.0));
        assert_eq!(parse_input(&json!({ "mediaId": 3, "kind": "storyboard", "intervalSeconds": 1.5 })).unwrap().interval_seconds, 1.5);
        for bad in [
            json!(null),
            json!([]),
            json!({ "mediaId": 0, "kind": "frame" }),
            json!({ "mediaId": 1.5, "kind": "frame" }),
            json!({ "mediaId": "1", "kind": "frame" }),
            json!({ "mediaId": 1, "kind": "audio" }),
            json!({ "mediaId": 1, "kind": "frame", "seconds": -1 }),
            json!({ "mediaId": 1, "kind": "frame", "seconds": 86401 }),
            json!({ "mediaId": 1, "kind": "frame", "seconds": null }),
            json!({ "mediaId": 1, "kind": "storyboard", "intervalSeconds": 0.5 }),
            json!({ "mediaId": 1, "kind": "frame", "extra": true }),
        ] {
            assert_eq!(parse_input(&bad), Err(zod()), "{bad}");
        }
    }

    #[test]
    fn range_follows_send() {
        assert_eq!(send_range("bytes=0-9", 100), SendRange::Partial(0, 9));
        assert_eq!(send_range("bytes=-10", 100), SendRange::Partial(90, 99));
        assert_eq!(send_range("bytes=90-", 100), SendRange::Partial(90, 99));
        assert_eq!(send_range("bytes=0-500", 100), SendRange::Partial(0, 99));
        assert_eq!(send_range("bytes=0-4,5-9", 100), SendRange::Partial(0, 9));
        assert_eq!(send_range("bytes=0-1,50-60", 100), SendRange::Full);
        assert_eq!(send_range("items=0-1", 100), SendRange::Full);
        assert_eq!(send_range("bytes=200-300", 100), SendRange::Unsatisfiable);
        assert_eq!(send_range("bytes=abc", 100), SendRange::Unsatisfiable);
        assert_eq!(send_range(" bytes=1-2", 100), SendRange::Partial(1, 2));
    }

    #[test]
    fn uuid_check_matches_zod() {
        assert!(valid_uuid("123e4567-e89b-12d3-a456-426614174000"));
        assert!(valid_uuid("00000000-0000-0000-0000-000000000000"));
        assert!(!valid_uuid("123e4567e89b12d3a456426614174000"));
        assert!(!valid_uuid("123e4567-e89b-12d3-a456-42661417400g"));
        assert!(!valid_uuid("x"));
    }

    #[test]
    fn job_json_and_error_codes() {
        let job = Job {
            id: "i".into(),
            media_id: json!(7),
            kind: "frame".into(),
            state: "failed".into(),
            error: Some("source_changed".into()),
            result_url: None,
        };
        assert_eq!(job.to_json().to_string(), r#"{"id":"i","mediaId":7,"kind":"frame","state":"failed","error":"source_changed"}"#);
        assert_eq!(job_error_code("processing_timeout"), "processing_timeout");
        assert_eq!(job_error_code("ERR_BAD"), "processing_failed");
        assert_eq!(job_error_code(""), "processing_failed");
    }

    #[test]
    fn ffmpeg_arguments_follow_the_packages() {
        let frame = Input { media_id: json!(1), kind: "frame".into(), seconds: 2.5, interval_seconds: 10.0 };
        let (args, name) = kind_args(&frame, "in");
        assert_eq!(name, "frame.jpg");
        assert_eq!(args[..4], ["-ss", "2.5", "-i", "in"]);
        let board = Input { kind: "storyboard".into(), ..frame.clone() };
        assert_eq!(kind_args(&board, "in").0[4], "fps=1/10,scale=320:-2,tile=4x3");
        let all = ffmpeg_args(vec!["-i".into(), "in".into()], Path::new("out.mp4"));
        assert_eq!(all[..7], ["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-max_alloc", "134217728"]);
        assert_eq!(all[all.len() - 5..], ["-threads", "2", "-fs", "536870912", "out.mp4"]);
    }
}
