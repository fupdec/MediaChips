//! Source catalog routes — port of `api/routes/SourceCatalog.routes.ts` and
//! `api/services/mediaSources/{catalogService,offline,locations}.ts`:
//!
//!   GET    /api/source-catalog/roots
//!   POST   /api/source-catalog/roots
//!   DELETE /api/source-catalog/roots/:id
//!   POST   /api/source-catalog/roots/:id/refresh        (202 job)
//!   GET    /api/source-catalog/jobs
//!   GET    /api/source-catalog/jobs/:id
//!   POST   /api/source-catalog/jobs/:id/cancel
//!   GET    /api/source-catalog/cache
//!   PUT    /api/source-catalog/cache
//!   GET    /api/source-catalog/media/:id/offline
//!   POST   /api/source-catalog/media/:id/offline         (202 job)
//!   DELETE /api/source-catalog/media/:id/offline
//!   GET    /api/source-catalog/media/:id/offline/stream
//!
//! Every answer carries `Cache-Control: no-store`; failures answer `{code}` with
//! `ZodError ? 400 : status || 500` and `code || 'invalid_request'`.
//!
//! Catalog refresh (`collectCatalog` + `commitCatalog`) and offline saves
//! (`saveOfflineFile`) read the source through `services::remote_source`.
//! Gaps: the free-disk-space check before an offline download (`statfs`), the
//! 2 h job timeout (each listing/stat is still bounded to 30 s), the 30 s
//! interval `tick` and the Tasks-panel provider are not wired.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use axum::body::{Body, Bytes};
use axum::extract::{Path as AxPath, Query};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::controllers::media_copies_bulk::{js_len, parse_cloud_media_path_full, parse_drive_media_path};
use crate::controllers::media_relink::parse_nas_media_path;
use crate::db;
use crate::http;
use crate::services::remote_source;
use crate::runtime;
use crate::validation::js_string_to_number;

type Query_ = HashMap<String, String>;

const DEFAULT_OFFLINE_LIMIT: i64 = 5 * 1024 * 1024 * 1024;
const DEFAULT_DRIVE_CONNECTION_ID: &str = "google-drive";
const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// A `{code, status}` failure (status `None` → 500), or a ZodError (400).
#[derive(Debug)]
struct SrcError {
    status: u16,
    code: String,
}

fn src_err(code: &str, status: Option<u16>) -> SrcError {
    SrcError { status: status.unwrap_or(500), code: code.to_string() }
}

/// A ZodError or a plain `{status}` error without a code.
fn invalid(status: u16) -> SrcError {
    src_err("invalid_request", Some(status))
}

impl From<rusqlite::Error> for SrcError {
    fn from(e: rusqlite::Error) -> Self {
        eprintln!("source-catalog: {e}");
        invalid(500)
    }
}

fn no_store(mut res: Response) -> Response {
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

fn send_err(e: SrcError) -> Response {
    no_store(http::send_json(
        StatusCode::from_u16(e.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        &json!({ "code": e.code }),
    ))
}

fn reply(status: StatusCode, r: Result<Value, SrcError>) -> Response {
    match r {
        Ok(v) => no_store(http::send_json(status, &v)),
        Err(e) => send_err(e),
    }
}

/// Router fallback: `res.sendStatus(404)`.
pub async fn not_found() -> Response {
    no_store(
        Response::builder()
            .status(StatusCode::NOT_FOUND)
            .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
            .body(Body::from("Not Found"))
            .unwrap_or_default(),
    )
}

fn db_path(q: &Query_) -> String {
    q.get("path").cloned().filter(|p| !p.is_empty()).or_else(runtime::active_db).unwrap_or_default()
}

/// `path.resolve(db.sqlite.name)` — the library identity used for locks/jobs.
fn identity(path: &str) -> String {
    let p = PathBuf::from(path);
    std::path::absolute(&p).unwrap_or(p).to_string_lossy().into_owned()
}

fn parse_body(bytes: &Bytes) -> Option<Value> {
    if bytes.is_empty() {
        return None;
    }
    serde_json::from_slice(bytes).ok()
}

fn sha256_hex(s: &str) -> String {
    Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, SrcError> + Send + 'static) -> Result<T, SrcError> {
    tokio::task::spawn_blocking(f).await.unwrap_or_else(|e| {
        eprintln!("source-catalog: {e}");
        Err(invalid(500))
    })
}

// ---------------------------------------------------------------------------
// Params and bodies
// ---------------------------------------------------------------------------

/// `z.string().uuid()` (zod v3 regex).
fn uuid_param(id: &str) -> Result<String, SrcError> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r"(?i)^[0-9a-f]{8}\b-[0-9a-f]{4}\b-[0-9a-f]{4}\b-[0-9a-f]{4}\b-[0-9a-f]{12}$").expect("regex")
    });
    if re.is_match(id) { Ok(id.to_string()) } else { Err(invalid(400)) }
}

/// `z.coerce.number().int().positive()`.
fn media_id_param(id: &str) -> Result<i64, SrcError> {
    let n = js_string_to_number(id).unwrap_or(f64::NAN);
    if n.is_finite() && n.fract() == 0.0 && n > 0.0 { Ok(n as i64) } else { Err(invalid(400)) }
}

struct RootInput {
    name: String,
    connection_id: String,
    root_key: String,
    interval_minutes: i64,
}

fn is_int(v: &Value) -> Option<f64> {
    v.as_f64().filter(|n| n.is_finite() && n.fract() == 0.0)
}

/// `CatalogRootInputSchema.parse(body)` (strict).
fn parse_root_input(body: Option<Value>) -> Result<RootInput, SrcError> {
    let Some(Value::Object(m)) = body else { return Err(invalid(400)) };
    if m.keys().any(|k| !matches!(k.as_str(), "name" | "connectionId" | "rootKey" | "intervalMinutes")) {
        return Err(invalid(400));
    }
    let name = match m.get("name") {
        None => String::new(),
        Some(Value::String(s)) if js_len(s) <= 256 => s.clone(),
        _ => return Err(invalid(400)),
    };
    let connection_id = match m.get("connectionId") {
        Some(Value::String(s)) if (1..=100).contains(&js_len(s)) => s.clone(),
        _ => return Err(invalid(400)),
    };
    let root_key = match m.get("rootKey") {
        Some(Value::String(s)) if js_len(s) <= 8192 => s.clone(),
        _ => return Err(invalid(400)),
    };
    let interval_minutes = match m.get("intervalMinutes") {
        None => 0,
        Some(v) => match is_int(v) {
            Some(n) if (0.0..=525_600.0).contains(&n) && (n == 0.0 || n >= 15.0) => n as i64,
            _ => return Err(invalid(400)),
        },
    };
    Ok(RootInput { name, connection_id, root_key, interval_minutes })
}

/// `normalizeNasRelativePath(value)`.
fn normalize_nas_relative_path(value: &str) -> Result<String, SrcError> {
    let bad = js_len(value) > 2048
        || value.chars().any(|c| c == '\\' || (c as u32) < 0x20 || c as u32 == 0x7f)
        || value.starts_with('/')
        || value.split('/').any(|p| p == ".." || p == ".");
    if bad {
        return Err(src_err("invalid_path", Some(400)));
    }
    Ok(value.split('/').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("/"))
}

/// `CloudKeySchema.parse(value)`.
fn cloud_key(value: &str) -> Result<String, SrcError> {
    let len = js_len(value);
    if (1..=2048).contains(&len) && !value.chars().any(|c| (c as u32) < 0x20 || c as u32 == 0x7f) {
        Ok(value.to_string())
    } else {
        Err(invalid(400))
    }
}

/// `DriveFileIdSchema.parse(value)`.
fn drive_file_id(value: &str) -> Result<String, SrcError> {
    let ok = !value.is_empty() && value.len() <= 256 && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if ok { Ok(value.to_string()) } else { Err(invalid(400)) }
}

// ---------------------------------------------------------------------------
// Roots
// ---------------------------------------------------------------------------

fn root_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let last_result: Option<String> = row.get("lastResult")?;
    let mut m = Map::new();
    m.insert("id".into(), Value::String(row.get("id")?));
    m.insert("name".into(), Value::String(row.get("name")?));
    m.insert("connectionId".into(), Value::String(row.get("connectionId")?));
    m.insert("rootKey".into(), Value::String(row.get("rootKey")?));
    m.insert("intervalMinutes".into(), json!(row.get::<_, i64>("intervalMinutes")?));
    m.insert("nextRunAt".into(), json!(row.get::<_, Option<i64>>("nextRunAt")?));
    m.insert("lastCompletedAt".into(), json!(row.get::<_, Option<String>>("lastCompletedAt")?));
    m.insert(
        "lastResult".into(),
        last_result.filter(|s| !s.is_empty()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null),
    );
    m.insert("lastError".into(), json!(row.get::<_, Option<String>>("lastError")?));
    Ok(Value::Object(m))
}

const ROOT_COLUMNS: &str = "id, name, connectionId, rootKey, intervalMinutes, nextRunAt, lastCompletedAt, lastResult, lastError";

fn root_row(conn: &Connection, id: &str) -> Result<Value, SrcError> {
    conn.query_row(&format!("SELECT {ROOT_COLUMNS} FROM sourceCatalogRoots WHERE id = ?1"), [id], root_json)
        .optional()?
        .ok_or_else(|| src_err("root_not_found", Some(404)))
}

fn list_roots(conn: &Connection) -> Result<Value, SrcError> {
    let mut stmt = conn.prepare(&format!("SELECT {ROOT_COLUMNS} FROM sourceCatalogRoots"))?;
    let rows = stmt.query_map([], root_json)?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Value::Array(rows))
}

struct ConnectionRow {
    id: String,
    provider: String,
}

fn connection_row(conn: &Connection, id: &str) -> Result<Option<ConnectionRow>, SrcError> {
    Ok(conn
        .query_row(
            "SELECT id, provider FROM sourceConnections WHERE id = ?1",
            [id],
            |r| Ok(ConnectionRow { id: r.get(0)?, provider: r.get(1)? }),
        )
        .optional()?)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn save_root(conn: &Connection, input: RootInput) -> Result<Value, SrcError> {
    let connection = connection_row(conn, &input.connection_id)?.ok_or_else(|| src_err("connection_not_found", Some(404)))?;
    let fallback = if input.root_key.is_empty() { "root" } else { input.root_key.as_str() };
    let root_key = if connection.provider == "nas" {
        normalize_nas_relative_path(&input.root_key)?
    } else if connection.id != DEFAULT_DRIVE_CONNECTION_ID {
        cloud_key(fallback)?
    } else {
        drive_file_id(fallback)?
    };
    let existing: Option<String> = conn
        .query_row(
            "SELECT id FROM sourceCatalogRoots WHERE connectionId = ?1 AND rootKey = ?2",
            params![input.connection_id, root_key],
            |r| r.get(0),
        )
        .optional()?;
    let id = existing.unwrap_or_else(crate::services::video_conversion::random_uuid);
    let next_run_at = (input.interval_minutes != 0).then(|| now_ms() + input.interval_minutes * 60_000);
    conn.execute(
        "INSERT INTO sourceCatalogRoots (id, name, connectionId, rootKey, intervalMinutes, nextRunAt) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (connectionId, rootKey) DO UPDATE SET name = excluded.name, intervalMinutes = excluded.intervalMinutes, nextRunAt = excluded.nextRunAt",
        params![id, input.name, input.connection_id, root_key, input.interval_minutes, next_run_at],
    )?;
    root_row(conn, &id)
}

// ---------------------------------------------------------------------------
// Jobs (process-lifetime, like the Node service's closure state)
// ---------------------------------------------------------------------------

struct JobEntry {
    id: String,
    job: Value,
    identity: String,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
struct JobState {
    jobs: Vec<JobEntry>,
    locks: HashSet<String>,
    cache_busy: bool,
}

fn state() -> &'static Mutex<JobState> {
    static S: OnceLock<Mutex<JobState>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(JobState::default()))
}

fn lock_state() -> std::sync::MutexGuard<'static, JobState> {
    state().lock().unwrap_or_else(|e| e.into_inner())
}

fn is_running(job: &Value) -> bool {
    job.get("state").and_then(Value::as_str) == Some("running")
}

/// `safeError(err)`.
fn safe_error(code: &str) -> &str {
    const KNOWN: [&str; 13] = [
        "library_changed", "auth_required", "credentials_required", "connection_not_found", "source_version_changed",
        "offline_limit_exceeded", "offline_disk_full", "offline_download_failed", "media_type_unavailable",
        "catalog_too_large", "invalid_inventory", "invalid_pagination", "source_changed",
    ];
    if KNOWN.contains(&code) { code } else { "source_update_failed" }
}

/// `launch(kind, targetId, connectionId, action)`.
fn launch(db_file: &str, kind: &str, target_id: &str, connection_id: &str) -> Result<Value, SrcError> {
    let ident = identity(db_file);
    let lock = format!("{ident}:{connection_id}");
    let cancel = Arc::new(AtomicBool::new(false));
    let job_id = crate::services::video_conversion::random_uuid();
    let job = {
        let mut st = lock_state();
        if st.locks.contains(&lock) || (kind == "offline" && st.cache_busy) {
            return Err(src_err("source_busy", None));
        }
        st.locks.insert(lock.clone());
        if kind == "offline" {
            st.cache_busy = true;
        }
        // `for (...) if (jobs.size >= 100 && entry.job.state !== 'running') jobs.delete(id)`.
        let mut i = 0;
        while i < st.jobs.len() {
            if st.jobs.len() >= 100 && !is_running(&st.jobs[i].job) {
                st.jobs.remove(i);
            } else {
                i += 1;
            }
        }
        let job = json!({ "id": job_id, "kind": kind, "targetId": target_id, "state": "running", "processed": 0 });
        st.jobs.push(JobEntry { id: job_id.clone(), job: job.clone(), identity: ident.clone(), cancel: cancel.clone() });
        job
    };
    let (db_file, kind, target_id, connection_id) =
        (db_file.to_string(), kind.to_string(), target_id.to_string(), connection_id.to_string());
    std::thread::spawn(move || {
        let outcome: JobResult<Option<Value>> = match db::open_rw(&db_file) {
            Err(_) => Err(JobErr::Code("library_changed".into())),
            Ok(conn) => {
                let ctx = JobCtx::new(&conn, &connection_id, &job_id, cancel.clone());
                let run = || -> JobResult<Option<Value>> {
                    let source = ctx.remote(|_| remote_source::open(&conn, &connection_id))?;
                    ctx.assert_current()?;
                    if kind == "catalog" {
                        run_catalog(&ctx, &source, &target_id).map(Some)
                    } else {
                        let media_id = target_id.parse::<i64>().map_err(|_| JobErr::Code("invalid_request".into()))?;
                        save_offline_file(&ctx, &source, &db_file, media_id).map(|_| None)
                    }
                };
                let outcome = run();
                if kind == "catalog" {
                    if let Err(e) = &outcome {
                        let last = match e {
                            JobErr::Code(c) => safe_error(c).to_string(),
                            JobErr::Cancelled => "cancelled".to_string(),
                        };
                        let _ = conn.execute("UPDATE sourceCatalogRoots SET lastError = ?1 WHERE id = ?2", params![last, target_id]);
                    }
                }
                outcome
            }
        };
        let mut st = lock_state();
        if let Some(entry) = st.jobs.iter_mut().find(|e| e.id == job_id) {
            if let Value::Object(m) = &mut entry.job {
                match outcome {
                    Ok(result) => {
                        m.insert("state".into(), json!("completed"));
                        if let Some(r) = result {
                            m.insert("result".into(), r);
                        }
                    }
                    Err(JobErr::Code(code)) => {
                        m.insert("state".into(), json!("failed"));
                        m.insert("error".into(), json!(safe_error(&code)));
                    }
                    Err(JobErr::Cancelled) => {
                        m.insert("state".into(), json!("cancelled"));
                    }
                }
            }
        }
        st.locks.remove(&lock);
        if kind == "offline" {
            st.cache_busy = false;
        }
    });
    Ok(job)
}

// ---------------------------------------------------------------------------
// Job work: catalog refresh and offline copies
// ---------------------------------------------------------------------------

/// A job failure: a `{code}` error, or the user's cancel (`AbortError`).
#[derive(Debug)]
enum JobErr {
    Code(String),
    Cancelled,
}

type JobResult<T> = Result<T, JobErr>;

fn jcode(code: &str) -> JobErr {
    JobErr::Code(code.to_string())
}

impl From<SrcError> for JobErr {
    fn from(e: SrcError) -> Self {
        JobErr::Code(e.code)
    }
}

impl From<rusqlite::Error> for JobErr {
    fn from(_: rusqlite::Error) -> Self {
        jcode("source_update_failed")
    }
}

fn set_job(job_id: &str, f: impl FnOnce(&mut Map<String, Value>)) {
    let mut st = lock_state();
    if let Some(Value::Object(m)) = st.jobs.iter_mut().find(|e| e.id == job_id).map(|e| &mut e.job) {
        f(m);
    }
}

/// The job's `assertCurrent` and progress reporting.
struct JobCtx<'a> {
    conn: &'a Connection,
    connection_id: String,
    job_id: String,
    cancel: Arc<AtomicBool>,
    /// `config` / `credentialRef` of the connection when the job started.
    snapshot: Option<(Option<String>, Option<String>)>,
}

impl<'a> JobCtx<'a> {
    fn new(conn: &'a Connection, connection_id: &str, job_id: &str, cancel: Arc<AtomicBool>) -> Self {
        let mut ctx = JobCtx { conn, connection_id: connection_id.to_string(), job_id: job_id.to_string(), cancel, snapshot: None };
        ctx.snapshot = ctx.connection_state();
        ctx
    }

    fn connection_state(&self) -> Option<(Option<String>, Option<String>)> {
        self.conn
            .query_row("SELECT config, credentialRef FROM sourceConnections WHERE id = ?1", [&self.connection_id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .ok()
            .flatten()
    }

    fn check_cancel(&self) -> JobResult<()> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err(JobErr::Cancelled);
        }
        Ok(())
    }

    fn assert_current(&self) -> JobResult<()> {
        self.check_cancel()?;
        let current = self.connection_state();
        if current.is_none() || current != self.snapshot {
            return Err(jcode("source_changed"));
        }
        Ok(())
    }

    fn progress(&self, n: i64) {
        set_job(&self.job_id, |m| {
            m.insert("processed".into(), json!(n));
        });
    }

    /// Runs a remote call; an `assertCurrent` failure inside it keeps its reason.
    fn remote<T>(
        &self,
        f: impl FnOnce(&dyn Fn() -> Result<(), remote_source::RemoteErr>) -> Result<T, remote_source::RemoteErr>,
    ) -> JobResult<T> {
        let stopped: std::cell::RefCell<Option<JobErr>> = std::cell::RefCell::new(None);
        let check = || {
            self.assert_current().map_err(|e| {
                *stopped.borrow_mut() = Some(e);
                remote_source::RemoteErr::Stop
            })
        };
        match f(&check) {
            Ok(v) => Ok(v),
            Err(remote_source::RemoteErr::Code(c)) => Err(JobErr::Code(c)),
            Err(remote_source::RemoteErr::Stop) => Err(stopped.into_inner().unwrap_or(JobErr::Cancelled)),
        }
    }
}

/// The `refresh(id)` action: walk, commit, then ask copy discovery to look.
fn run_catalog(ctx: &JobCtx, source: &remote_source::Source, root_id: &str) -> JobResult<Value> {
    let (connection_id, root_key): (String, String) = ctx
        .conn
        .query_row("SELECT connectionId, rootKey FROM sourceCatalogRoots WHERE id = ?1", [root_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| jcode("root_not_found"))?;
    let files = collect_catalog(ctx, source, &root_key)?;
    ctx.assert_current()?;
    let result = commit_catalog(ctx.conn, root_id, &files, &ctx.cancel)?;
    crate::controllers::copy_discovery::request_automatic_copy_discovery(
        ctx.conn,
        &[crate::controllers::copy_discovery::AutoRootInput::remote(&connection_id, &root_key)],
        "folder_update",
        false,
    );
    Ok(result)
}

/// `collectCatalog(adapter, rootKey, signal, progress)`: a failed page, repeated
/// continuation or aborted walk produces no catalog writes. Files keep the
/// first-seen order of Node's `Map`.
fn collect_catalog(ctx: &JobCtx, source: &remote_source::Source, root_key: &str) -> JobResult<Vec<remote_source::RemoteFile>> {
    let nas = source.provider() == "nas";
    let mut files: Vec<remote_source::RemoteFile> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut pending = vec![root_key.to_string()];
    let mut directories: HashSet<String> = HashSet::new();
    let mut count: i64 = 0;
    while let Some(key) = pending.pop() {
        ctx.check_cancel()?;
        if !directories.insert(key.clone()) {
            continue;
        }
        let mut token: Option<String> = None;
        let mut tokens: HashSet<String> = HashSet::new();
        loop {
            ctx.check_cancel()?;
            let (entries, next) = ctx.remote(|_| remote_source::block_on(source.list(&key, token.as_deref())))?;
            ctx.check_cancel()?;
            for entry in entries {
                count += 1;
                if count > 500_000 {
                    return Err(jcode("catalog_too_large"));
                }
                if nas {
                    let normalized = normalize_nas_relative_path(&entry.key)?;
                    if normalized != entry.key || (!root_key.is_empty() && !normalized.starts_with(&format!("{root_key}/"))) {
                        return Err(jcode("invalid_inventory"));
                    }
                }
                if entry.is_dir {
                    pending.push(entry.key);
                } else {
                    if entry.size < 0 || entry.version.is_empty() {
                        return Err(jcode("invalid_inventory"));
                    }
                    match index.get(&entry.key) {
                        Some(&i) => {
                            if files[i].version != entry.version || files[i].size != entry.size {
                                return Err(jcode("source_changed"));
                            }
                            files[i] = entry;
                        }
                        None => {
                            index.insert(entry.key.clone(), files.len());
                            files.push(entry);
                        }
                    }
                }
            }
            ctx.progress(count);
            ctx.assert_current()?;
            match next.filter(|t| !t.is_empty()) {
                Some(t) => {
                    if !tokens.insert(t.clone()) {
                        return Err(jcode("invalid_pagination"));
                    }
                    token = Some(t);
                }
                None => break,
            }
        }
    }
    ctx.check_cancel()?;
    Ok(files)
}

/// `nasMediaPath` / `cloudMediaPath` / `driveMediaPath` of a catalog entry.
fn catalog_media_path(provider: &str, connection_id: &str, key: &str) -> String {
    let enc = crate::services::scraper::encode_uri_component;
    if provider == "nas" {
        format!("nas://{connection_id}/{}", key.split('/').map(enc).collect::<Vec<_>>().join("/"))
    } else if connection_id != DEFAULT_DRIVE_CONNECTION_ID {
        format!("{provider}://{connection_id}/{}", enc(key))
    } else {
        format!("gdrive://{key}")
    }
}

/// `path.posix.extname(name).slice(1).toLowerCase()`.
fn posix_ext(name: &str) -> String {
    let base = name.rsplit('/').next().unwrap_or(name);
    match base.rfind('.') {
        Some(i) if i > 0 && base[..i].chars().any(|c| c != '.') => base[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

struct CatalogLocation {
    id: String,
    media_id: i64,
    resource_key: String,
    version: String,
    availability: String,
}

fn is_deleted(card: &Value) -> bool {
    !card.get("deletedAt").is_none_or(Value::is_null)
}

/// `commitCatalog(db, rootId, files, signal)`: one transaction; only source
/// observations and the technical file size may change on existing cards.
fn commit_catalog(conn: &Connection, root_id: &str, files: &[remote_source::RemoteFile], cancel: &AtomicBool) -> JobResult<Value> {
    use crate::repositories::{media, media_types, video_metadata};
    let aborted = || if cancel.load(Ordering::SeqCst) { Err(JobErr::Cancelled) } else { Ok(()) };
    aborted()?;
    let (connection_id, root_key): (String, String) = conn
        .query_row("SELECT connectionId, rootKey FROM sourceCatalogRoots WHERE id = ?1", [root_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| jcode("root_not_found"))?;
    let provider: String = conn
        .query_row("SELECT provider FROM sourceConnections WHERE id = ?1", [&connection_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| jcode("connection_not_found"))?;
    let nas = provider == "nas";
    let (mut new, mut changed, mut missing) = (0i64, 0i64, 0i64);
    let mut changes: Vec<Value> = Vec::new();
    let mut truncated = false;
    let mut report = |kind: &str, key: &str, name: &str, media_id: i64| {
        match kind {
            "new" => new += 1,
            "changed" => changed += 1,
            _ => missing += 1,
        }
        if changes.len() < 500 {
            changes.push(json!({ "kind": kind, "resourceKey": key, "name": name, "mediaId": media_id }));
        } else {
            truncated = true;
        }
    };
    let tx = conn.unchecked_transaction()?;
    let locations: Vec<CatalogLocation> = {
        let mut stmt = tx.prepare("SELECT id, mediaId, resourceKey, version, availability FROM mediaLocations WHERE connectionId = ?1")?;
        let rows = stmt
            .query_map([&connection_id], |r| {
                Ok(CatalogLocation {
                    id: r.get(0)?,
                    media_id: r.get(1)?,
                    resource_key: r.get(2)?,
                    version: r.get(3)?,
                    availability: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    // Most recent import is the current card when a legacy source has multiple versions.
    let mut by_key: HashMap<&str, usize> = HashMap::new();
    let mut all_by_key: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, row) in locations.iter().enumerate() {
        let current_available = by_key.get(row.resource_key.as_str()).is_some_and(|&j| locations[j].availability == "available");
        if row.availability == "available" || !current_available {
            by_key.insert(&row.resource_key, i);
        }
        all_by_key.entry(&row.resource_key).or_default().push(i);
    }
    let mut known: Vec<(String, String)> = Vec::new();
    let mut known_index: HashMap<String, usize> = HashMap::new();
    let mut set_known = |known: &mut Vec<(String, String)>, key: String, name: String| match known_index.get(&key) {
        Some(&i) => known[i].1 = name,
        None => {
            known_index.insert(key.clone(), known.len());
            known.push((key, name));
        }
    };
    {
        let mut stmt = tx.prepare("SELECT resourceKey, name FROM sourceCatalogEntries WHERE rootId = ?1")?;
        let rows = stmt.query_map([root_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        for (key, name) in rows {
            set_known(&mut known, key, name);
        }
    }
    // NAS paths allow an initial baseline. Drive IDs acquire root membership on the first complete walk.
    if nas {
        for row in &locations {
            if root_key.is_empty() || row.resource_key.starts_with(&format!("{root_key}/")) {
                let base = row.resource_key.rsplit('/').next().unwrap_or_default().to_string();
                set_known(&mut known, row.resource_key.clone(), base);
            }
        }
    }
    let verified_at = crate::timestamps::now_iso(&tx)?;
    let seen: HashSet<&str> = files.iter().map(|f| f.key.as_str()).collect();
    for file in files {
        let key = file.key.as_str();
        let previous = by_key.get(key).map(|&i| &locations[i]);
        let matches = |version: &str| {
            if nas { crate::services::nas_transport::version_matches(version, &file.version) } else { version == file.version }
        };
        let group: Vec<&CatalogLocation> = all_by_key.get(key).map(|g| g.iter().map(|&i| &locations[i]).collect()).unwrap_or_default();
        let location = group
            .iter()
            .copied()
            .find(|row| row.version == file.version)
            .or_else(|| group.iter().copied().find(|row| matches(&row.version)))
            .or(previous);
        let mut card = match location {
            Some(l) => media::find_by_id(&tx, l.media_id)?,
            None => None,
        };
        let media_path = catalog_media_path(&provider, &connection_id, key);
        if card.is_none() {
            card = media::find_by_path_variants(&tx, std::slice::from_ref(&media_path))?;
        }
        // A complete refresh must never resurrect something the user put in Trash.
        let trashed = tx
            .query_row("SELECT 1 FROM media WHERE trashOriginalPath = ?1", [&media_path], |_| Ok(()))
            .optional()?
            .is_some();
        if card.as_ref().is_some_and(is_deleted) || trashed {
            continue;
        }
        let card = match card {
            Some(card) => {
                if previous.is_some_and(|p| !matches(&p.version)) {
                    report("changed", key, &file.name, card["id"].as_i64().unwrap_or_default());
                }
                card
            }
            None => {
                let Some(kind) = crate::controllers::copy_discovery::media_file_kind(&file.name) else { continue };
                if file.size == 0 {
                    continue;
                }
                let type_id = media_types::find_by_type(&tx, kind)?
                    .get("id")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| jcode("media_type_unavailable"))?;
                let ext = posix_ext(&file.name);
                let (row, _) = media::find_or_create_by_path(
                    &tx,
                    &media_path,
                    Some(&file.name),
                    Some(&file.name),
                    Some(&ext),
                    Some(file.size as f64),
                    None,
                    Some(type_id),
                )?;
                let id = row["id"].as_i64().unwrap_or_default();
                if kind != "image" {
                    let mut meta = Map::new();
                    meta.insert("mediaId".into(), json!(id));
                    meta.insert("duration".into(), json!(0));
                    video_metadata::upsert(&tx, &meta)?;
                }
                report("new", key, &file.name, id);
                row
            }
        };
        let card_id = card["id"].as_i64().unwrap_or_default();
        if !nas {
            let kind = card
                .get("mediaTypeId")
                .and_then(Value::as_i64)
                .map(|t| media_types::find_by_id(&tx, t))
                .transpose()?
                .and_then(|t| t.get("type").and_then(Value::as_str).map(str::to_string))
                .unwrap_or_default();
            crate::controllers::cloud_accounts::fill_cloud_media_metadata(&tx, card_id, &kind, &file.raw)
                .map_err(|_| jcode("source_update_failed"))?;
        }
        for alternative in &group {
            if Some(alternative.id.as_str()) != location.map(|l| l.id.as_str()) && !matches(&alternative.version) {
                tx.execute(
                    "UPDATE mediaLocations SET availability = 'unavailable', lastVerifiedAt = ?1 WHERE id = ?2",
                    params![verified_at, alternative.id],
                )?;
            }
        }
        match location {
            Some(l) => {
                tx.execute(
                    "UPDATE mediaLocations SET version = ?1, availability = 'available', lastVerifiedAt = ?2 WHERE id = ?3",
                    params![file.version, verified_at, l.id],
                )?;
            }
            None => {
                tx.execute(
                    "INSERT INTO mediaLocations (id, mediaId, connectionId, resourceKey, version, availability, lastVerifiedAt)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'available', ?6)",
                    params![crate::services::video_conversion::random_uuid(), card_id, connection_id, key, file.version, verified_at],
                )?;
            }
        }
        // User name, chips, values, ratings, marks and membership are deliberately never patched.
        if card.get("filesize").and_then(Value::as_f64) != Some(file.size as f64) {
            let mut patch = Map::new();
            patch.insert("filesize".into(), json!(file.size));
            media::update_by_id(&tx, card_id, &patch, false).map_err(|_| jcode("source_update_failed"))?;
        }
        tx.execute(
            "INSERT INTO sourceCatalogEntries (rootId, resourceKey, version, name) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (rootId, resourceKey) DO UPDATE SET version = excluded.version, name = excluded.name",
            params![root_id, key, file.version, file.name],
        )?;
    }
    for (key, name) in &known {
        if seen.contains(key.as_str()) {
            continue;
        }
        let mut reported = false;
        for &i in all_by_key.get(key.as_str()).map(Vec::as_slice).unwrap_or_default() {
            let location = &locations[i];
            if media::find_by_id(&tx, location.media_id)?.as_ref().is_some_and(is_deleted) {
                continue;
            }
            if !reported {
                report("missing", key, name, location.media_id);
                reported = true;
            }
            tx.execute(
                "UPDATE mediaLocations SET availability = 'unavailable', lastVerifiedAt = ?1 WHERE id = ?2",
                params![verified_at, location.id],
            )?;
        }
    }
    aborted()?;
    let result = json!({
        "new": new, "changed": changed, "missing": missing, "scanned": files.len(),
        "changes": changes, "truncated": truncated,
    });
    tx.execute(
        "UPDATE sourceCatalogRoots SET lastCompletedAt = ?1, lastError = NULL, lastResult = ?2 WHERE id = ?3",
        params![verified_at, result.to_string(), root_id],
    )?;
    tx.commit()?;
    Ok(result)
}

/// `saveOfflineFile(...)`: download to `<id>.part`, verify the source did not
/// change, then publish as `<id>.media` and point `offlineCopies` at it.
fn save_offline_file(ctx: &JobCtx, source: &remote_source::Source, db_file: &str, media_id: i64) -> JobResult<()> {
    use std::io::Write;
    let conn = ctx.conn;
    let directory = offline_directory(db_file);
    let initial = get_offline_file(conn, media_id, &directory)?;
    let resolved = resolve_media_location(conn, media_id)?;
    let location = resolved.location.ok_or_else(|| jcode("unsupported_source"))?;
    let expected_path = resolved.path;
    std::fs::create_dir_all(&directory).map_err(|_| jcode("source_update_failed"))?;
    prune_offline_files(conn, &directory)?;
    let before = ctx.remote(|_| remote_source::block_on(source.stat(&location.resource_key)))?;
    ctx.assert_current()?;
    let invalidate = || {
        if initial.copy.is_some() {
            let _ = conn.execute("UPDATE offlineCopies SET invalidated = 1 WHERE locationId = ?1", [&location.id]);
        }
    };
    let version_ok = !before.version.is_empty()
        && if resolved.provider == "nas" {
            crate::services::nas_transport::version_matches(&location.version, &before.version)
        } else {
            before.version == location.version
        };
    if !version_ok || before.is_dir || before.size <= 0 {
        invalidate();
        return Err(jcode("source_version_changed"));
    }
    if initial.ready {
        return Ok(());
    }
    let used = offline_usage(&directory);
    // Replacement also needs temporary space: old complete copy stays until verification succeeds.
    let limit = offline_limit(conn)?;
    if used + before.size > limit {
        return Err(jcode("offline_limit_exceeded"));
    }
    let id = crate::services::video_conversion::random_uuid();
    let temporary = directory.join(format!("{id}.part"));
    let file_name = format!("{id}.media");
    let final_path = cache_path(&directory, &file_name)?;
    let mut published = false;
    let result = (|| -> JobResult<()> {
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|_| jcode("source_update_failed"))?;
        let mut bytes: i64 = 0;
        let mut chunks = 0u32;
        ctx.remote(|check| {
            let mut on_chunk = |chunk: &[u8]| -> Result<(), remote_source::RemoteErr> {
                chunks += 1;
                if ctx.cancel.load(Ordering::SeqCst) || chunks % 64 == 0 {
                    check()?;
                }
                bytes += chunk.len() as i64;
                if bytes > before.size || used + bytes > limit {
                    return Err(remote_source::RemoteErr::Code("offline_limit_exceeded".into()));
                }
                out.write_all(chunk).map_err(|_| remote_source::RemoteErr::Code("source_update_failed".into()))?;
                ctx.progress(bytes);
                Ok(())
            };
            remote_source::block_on(source.read_all(&location.resource_key, before.size as u64, &mut on_chunk)).map_err(|e| match e {
                remote_source::RemoteErr::Code(c) if c == "copy_read_failed" => remote_source::RemoteErr::Code("offline_download_failed".into()),
                other => other,
            })
        })?;
        out.flush().map_err(|_| jcode("source_update_failed"))?;
        drop(out);
        let after = ctx.remote(|_| remote_source::block_on(source.stat(&location.resource_key)))?;
        ctx.assert_current()?;
        let current = resolve_media_location(conn, media_id)?;
        let same_location = current.location.as_ref().is_some_and(|l| l.id == location.id && l.version == location.version);
        if after.version != before.version || after.size != before.size || bytes != before.size || current.path != expected_path || !same_location {
            invalidate();
            return Err(jcode("source_version_changed"));
        }
        std::fs::rename(&temporary, &final_path).map_err(|_| jcode("source_update_failed"))?;
        conn.execute(
            "INSERT INTO offlineCopies (locationId, version, invalidated, size, fileName, contentType) VALUES (?1, ?2, 0, ?3, ?4, ?5)
             ON CONFLICT (locationId) DO UPDATE SET version = excluded.version, invalidated = 0, size = excluded.size,
               fileName = excluded.fileName, contentType = excluded.contentType",
            params![location.id, location.version, bytes, file_name, before.content_type],
        )?;
        published = true;
        if let Some(copy) = &initial.copy {
            if let Ok(old) = cache_path(&directory, &copy.file_name) {
                let _ = std::fs::remove_file(old);
            }
        }
        Ok(())
    })();
    let _ = std::fs::remove_file(&temporary);
    if !published {
        let _ = std::fs::remove_file(&final_path);
    }
    result
}

fn cache_busy() -> bool {
    lock_state().cache_busy
}

// ---------------------------------------------------------------------------
// Locations + offline copies
// ---------------------------------------------------------------------------

pub(crate) struct Location {
    pub(crate) id: String,
    pub(crate) connection_id: String,
    pub(crate) resource_key: String,
    pub(crate) version: String,
}

pub(crate) struct Resolved {
    pub(crate) provider: String,
    pub(crate) location: Option<Location>,
    /// The card's `path`.
    pub(crate) path: String,
}

pub(crate) type ResolvedLocation = Resolved;

/// `resolveMediaLocation(db, mediaId)` for other modules: the error is the
/// source code, or the HTTP status of a plain error.
pub(crate) fn resolve_location(conn: &Connection, media_id: i64) -> Result<Resolved, String> {
    resolve_media_location(conn, media_id).map_err(|e| if e.code.is_empty() { e.status.to_string() } else { e.code })
}

/// `resolveMediaLocation(db, mediaId)`.
fn resolve_media_location(conn: &Connection, media_id: i64) -> Result<Resolved, SrcError> {
    let card: Option<(String, Option<String>)> = conn
        .query_row("SELECT path, deletedAt FROM media WHERE id = ?1", [media_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    let Some((path, _)) = card.filter(|(_, d)| d.is_none()) else {
        return Err(invalid(404));
    };
    let cloud = parse_cloud_media_path_full(&path);
    let nas = parse_nas_media_path(&path);
    let drive = parse_drive_media_path(&path);
    if nas.is_none() && drive.is_none() && cloud.is_none() {
        return Ok(Resolved { provider: "local".into(), location: None, path });
    }
    let provider = cloud.as_ref().map(|c| c.0.clone()).unwrap_or_else(|| if nas.is_some() { "nas".into() } else { "gdrive".into() });
    let connection_id = cloud
        .as_ref()
        .map(|c| c.1.clone())
        .or_else(|| nas.as_ref().map(|n| n.0.clone()))
        .unwrap_or_else(|| DEFAULT_DRIVE_CONNECTION_ID.to_string());
    let resource_key = cloud
        .as_ref()
        .map(|c| c.2.clone())
        .or_else(|| nas.as_ref().map(|n| n.1.clone()))
        .or(drive)
        .unwrap_or_default();
    let mut stmt = conn.prepare(
        "SELECT ml.id, ml.connectionId, ml.resourceKey, ml.version FROM mediaLocations ml
         INNER JOIN sourceConnections sc ON sc.id = ml.connectionId WHERE ml.mediaId = ?1 AND sc.provider = ?2",
    )?;
    let candidates = stmt
        .query_map(params![media_id, provider], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    static REV: OnceLock<regex::Regex> = OnceLock::new();
    let rev_re = REV.get_or_init(|| regex::Regex::new(r"(?i)\?v=([0-9a-f]{64})$").expect("regex"));
    let revision = if nas.is_some() { rev_re.captures(&path).map(|c| c[1].to_string()) } else { None };
    let matched = candidates.iter().find(|(_, conn_id, key, version)| {
        conn_id == &connection_id
            && key == &resource_key
            && revision.as_ref().is_none_or(|rev| version == &format!("sha256:{rev}") || &sha256_hex(version) == rev)
    });
    let chosen = matched.or_else(|| (candidates.len() == 1).then(|| &candidates[0]));
    let Some((id, conn_id, key, version)) = chosen else { return Err(invalid(409)) };
    Ok(Resolved {
        provider,
        path: path.clone(),
        location: Some(Location {
            id: id.clone(),
            connection_id: conn_id.clone(),
            resource_key: key.clone(),
            version: version.clone(),
        }),
    })
}

/// A remote card's location for RemoteProcessing: `Ok(None)` for a local card, `Err` the HTTP status
/// of a plain (code-less) error.
pub(crate) struct ProcessingLocation {
    pub path: String,
    pub connection_id: String,
    pub resource_key: String,
    pub version: String,
}

pub(crate) fn processing_location(conn: &Connection, media_id: i64) -> Result<Option<ProcessingLocation>, u16> {
    let resolved = resolve_media_location(conn, media_id).map_err(|e| e.status)?;
    let Some(location) = resolved.location.filter(|_| resolved.provider != "local") else { return Ok(None) };
    let path: String = conn.query_row("SELECT path FROM media WHERE id = ?1", [media_id], |r| r.get(0)).map_err(|_| 500u16)?;
    Ok(Some(ProcessingLocation {
        path,
        connection_id: location.connection_id,
        resource_key: location.resource_key,
        version: location.version,
    }))
}

/// A cloud card's resolved location (CloudAccounts `resolve(req)`); `Err` is the HTTP status.
#[derive(Clone, PartialEq)]
pub(crate) struct CloudTarget {
    pub connection_id: String,
    pub location_id: String,
    pub resource_key: String,
    pub version: String,
    pub name: String,
    pub path: String,
    pub connection: (Option<String>, Option<String>),
}

pub(crate) fn cloud_target(conn: &Connection, media_id: i64) -> Result<CloudTarget, u16> {
    let resolved = resolve_media_location(conn, media_id).map_err(|e| e.status)?;
    let (path, name): (String, Option<String>) = conn
        .query_row("SELECT path, name FROM media WHERE id = ?1", [media_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| 404u16)?;
    let Some(location) = resolved.location.filter(|_| resolved.provider != "local" && parse_cloud_media_path_full(&path).is_some())
    else {
        return Err(404);
    };
    let connection = conn
        .query_row("SELECT config, credentialRef FROM sourceConnections WHERE id = ?1", [&location.connection_id], |r| {
            Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?))
        })
        .optional()
        .ok()
        .flatten()
        .unwrap_or_default();
    Ok(CloudTarget {
        connection_id: location.connection_id,
        location_id: location.id,
        resource_key: location.resource_key,
        version: location.version,
        name: name.unwrap_or_default(),
        path,
        connection,
    })
}

/// `driveLibraryFile(db, id)` — a live `gdrive://` card and its Drive location.
/// `Err` is `(status, message)` like the plain Node errors it mirrors.
pub(crate) fn drive_target(conn: &Connection, media_id: i64) -> Result<CloudTarget, (u16, &'static str)> {
    const NOT_FOUND: &str = "Google Drive media not found.";
    let card: Option<(String, Option<String>, Option<String>)> = conn
        .query_row("SELECT path, name, deletedAt FROM media WHERE id = ?1", [media_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()
        .map_err(|_| (500, "Database error."))?;
    let Some((path, name, None)) = card else { return Err((404, NOT_FOUND)) };
    if parse_drive_media_path(&path).is_none() {
        return Err((404, NOT_FOUND));
    }
    let resolved = resolve_media_location(conn, media_id).map_err(|e| match e.status {
        404 => (404, "Media not found."),
        409 => (409, "Source location is unavailable. Reconnect the source."),
        s => (s, "Database error."),
    })?;
    let Some(location) = resolved.location.filter(|_| resolved.provider == "gdrive") else { return Err((404, NOT_FOUND)) };
    let connection = conn
        .query_row("SELECT config, credentialRef FROM sourceConnections WHERE id = ?1", [&location.connection_id], |r| {
            Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?))
        })
        .optional()
        .ok()
        .flatten()
        .unwrap_or_default();
    Ok(CloudTarget {
        connection_id: location.connection_id,
        location_id: location.id,
        resource_key: location.resource_key,
        version: location.version,
        name: name.unwrap_or_default(),
        path,
        connection,
    })
}

/// `offlinePlayback(db, mediaId)` — the ready offline copy's player payload.
pub(crate) fn offline_playback(conn: &Connection, db_file: &str, media_id: i64, title: &str) -> Option<Value> {
    let file = get_offline_file(conn, media_id, &offline_directory(db_file)).ok()?;
    file.ready.then(|| {
        json!({ "url": format!("/api/source-catalog/media/{media_id}/offline/stream"), "kind": "mp4", "title": title,
                "qualities": [], "quality": null, "adaptive": false })
    })
}

/// `offlineDirectory(db)` = `<app folder>/offline-media/<sha256(path.resolve(db))>`.
fn offline_directory(db_file: &str) -> PathBuf {
    let base = crate::services::config_file::app_folder_base().join("offline-media");
    let base = std::path::absolute(&base).unwrap_or(base);
    base.join(sha256_hex(&identity(db_file)))
}

fn offline_usage(dir: &Path) -> i64 {
    let Ok(read) = std::fs::read_dir(dir) else { return 0 };
    read.flatten().map(|e| std::fs::symlink_metadata(e.path()).map(|m| m.len() as i64).unwrap_or(0)).sum()
}

fn offline_name_re(part_too: bool) -> &'static regex::Regex {
    static MEDIA: OnceLock<regex::Regex> = OnceLock::new();
    static BOTH: OnceLock<regex::Regex> = OnceLock::new();
    if part_too {
        BOTH.get_or_init(|| regex::Regex::new(r"^[a-f0-9-]{36}\.(media|part)$").expect("regex"))
    } else {
        MEDIA.get_or_init(|| regex::Regex::new(r"^[a-f0-9-]{36}\.media$").expect("regex"))
    }
}

/// `pruneOfflineFiles(db, directory)`.
fn prune_offline_files(conn: &Connection, dir: &Path) -> Result<(), SrcError> {
    if !dir.exists() {
        return Ok(());
    }
    let mut stmt = conn.prepare("SELECT fileName FROM offlineCopies")?;
    let referenced: HashSet<String> = stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    if let Ok(read) = std::fs::read_dir(dir) {
        for e in read.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if offline_name_re(true).is_match(&name) && !referenced.contains(&name) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    Ok(())
}

fn offline_limit(conn: &Connection) -> Result<i64, SrcError> {
    Ok(conn
        .query_row("SELECT limitBytes FROM sourceCacheSettings WHERE id = 1", [], |r| r.get::<_, i64>(0))
        .optional()?
        .unwrap_or(DEFAULT_OFFLINE_LIMIT))
}

fn cache_path(dir: &Path, file_name: &str) -> Result<PathBuf, SrcError> {
    if !offline_name_re(false).is_match(file_name) {
        return Err(src_err("invalid_offline_copy", None));
    }
    Ok(dir.join(file_name))
}

struct OfflineCopy {
    location_id: String,
    version: String,
    size: i64,
    file_name: String,
    invalidated: bool,
    content_type: String,
}

struct OfflineFile {
    copy: Option<OfflineCopy>,
    filename: Option<PathBuf>,
    ready: bool,
}

/// `getOfflineFile(db, mediaId, directory)`.
fn get_offline_file(conn: &Connection, media_id: i64, dir: &Path) -> Result<OfflineFile, SrcError> {
    let resolved = resolve_media_location(conn, media_id)?;
    let Some(location) = resolved.location.filter(|_| resolved.provider != "local") else {
        return Err(src_err("unsupported_source", Some(400)));
    };
    let copy = conn
        .query_row(
            "SELECT locationId, version, size, fileName, invalidated, contentType FROM offlineCopies WHERE locationId = ?1",
            [&location.id],
            |r| {
                Ok(OfflineCopy {
                    location_id: r.get(0)?,
                    version: r.get(1)?,
                    size: r.get(2)?,
                    file_name: r.get(3)?,
                    invalidated: r.get::<_, i64>(4)? != 0,
                    content_type: r.get(5)?,
                })
            },
        )
        .optional()?;
    let Some(copy) = copy else { return Ok(OfflineFile { copy: None, filename: None, ready: false }) };
    let filename = cache_path(dir, &copy.file_name)?;
    let stat = std::fs::symlink_metadata(&filename).ok();
    let ready = !copy.invalidated
        && copy.version == location.version
        && stat.as_ref().is_some_and(|m| m.is_file() && m.len() as i64 == copy.size);
    Ok(OfflineFile { copy: Some(copy), filename: Some(filename), ready })
}

/// `offlineStatus(db, mediaId, directory)`.
fn offline_status(conn: &Connection, media_id: i64, dir: &Path) -> Result<Value, SrcError> {
    let file = get_offline_file(conn, media_id, dir)?;
    let state = match (&file.copy, file.ready) {
        (None, _) => "absent",
        (Some(_), true) => "ready",
        _ => "stale",
    };
    let mut m = Map::new();
    m.insert("state".into(), json!(state));
    m.insert("size".into(), json!(file.copy.as_ref().map(|c| c.size).filter(|s| *s != 0).unwrap_or(0)));
    if let Some(c) = &file.copy {
        m.insert("version".into(), json!(c.version));
    }
    m.insert("usedBytes".into(), json!(offline_usage(dir)));
    m.insert("limitBytes".into(), json!(offline_limit(conn)?));
    Ok(Value::Object(m))
}

fn cache_json(conn: &Connection, dir: &Path) -> Result<Value, SrcError> {
    Ok(json!({ "usedBytes": offline_usage(dir), "limitBytes": offline_limit(conn)? }))
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

pub async fn roots(Query(q): Query<Query_>) -> Response {
    let path = db_path(&q);
    reply(StatusCode::OK, blocking(move || list_roots(&*db::open_rw(&path)?)).await)
}

pub async fn save_root_handler(Query(q): Query<Query_>, body: Bytes) -> Response {
    let input = match parse_root_input(parse_body(&body)) {
        Ok(i) => i,
        Err(e) => return send_err(e),
    };
    let path = db_path(&q);
    reply(StatusCode::OK, blocking(move || save_root(&*db::open_rw(&path)?, input)).await)
}

pub async fn delete_root(AxPath(id): AxPath<String>, Query(q): Query<Query_>) -> Response {
    let path = db_path(&q);
    let r = blocking(move || {
        let id = uuid_param(&id)?;
        let conn = db::open_rw(&path)?;
        let root = root_row(&conn, &id)?;
        let lock = format!("{}:{}", identity(&path), root["connectionId"].as_str().unwrap_or_default());
        if lock_state().locks.contains(&lock) {
            return Err(src_err("source_busy", None));
        }
        conn.execute("DELETE FROM sourceCatalogRoots WHERE id = ?1", [&id])?;
        Ok(json!({ "ok": true }))
    })
    .await;
    reply(StatusCode::OK, r)
}

pub async fn refresh(AxPath(id): AxPath<String>, Query(q): Query<Query_>) -> Response {
    let path = db_path(&q);
    let r = blocking(move || {
        let id = uuid_param(&id)?;
        let conn = db::open_rw(&path)?;
        let root = root_row(&conn, &id)?;
        let connection_id = root["connectionId"].as_str().unwrap_or_default().to_string();
        drop(conn);
        launch(&path, "catalog", &id, &connection_id)
    })
    .await;
    reply(StatusCode::ACCEPTED, r)
}

pub async fn jobs(Query(q): Query<Query_>) -> Response {
    let ident = identity(&db_path(&q));
    let st = lock_state();
    let list: Vec<Value> = st.jobs.iter().filter(|e| e.identity == ident).map(|e| e.job.clone()).collect();
    drop(st);
    no_store(http::send_ok(&Value::Array(list)))
}

fn find_job<T>(q: &Query_, id: &str, f: impl FnOnce(&JobEntry) -> T) -> Result<T, SrcError> {
    let id = uuid_param(id)?;
    let ident = identity(&db_path(q));
    let st = lock_state();
    st.jobs
        .iter()
        .find(|e| e.id == id && e.identity == ident)
        .map(f)
        .ok_or_else(|| src_err("job_not_found", Some(404)))
}

pub async fn job(AxPath(id): AxPath<String>, Query(q): Query<Query_>) -> Response {
    reply(StatusCode::OK, find_job(&q, &id, |e| e.job.clone()))
}

pub async fn cancel(AxPath(id): AxPath<String>, Query(q): Query<Query_>) -> Response {
    let r = find_job(&q, &id, |e| {
        if is_running(&e.job) {
            e.cancel.store(true, Ordering::SeqCst);
        }
        json!({ "ok": true })
    });
    reply(StatusCode::OK, r)
}

pub async fn get_cache(Query(q): Query<Query_>) -> Response {
    let path = db_path(&q);
    let r = blocking(move || {
        let conn = db::open_rw(&path)?;
        let dir = offline_directory(&path);
        if !cache_busy() {
            prune_offline_files(&conn, &dir)?;
        }
        cache_json(&conn, &dir)
    })
    .await;
    reply(StatusCode::OK, r)
}

/// `OfflineLimitSchema.parse(body).limitBytes` (strict).
fn parse_limit(body: Option<Value>) -> Result<i64, SrcError> {
    let Some(Value::Object(m)) = body else { return Err(invalid(400)) };
    if m.len() != 1 {
        return Err(invalid(400));
    }
    match m.get("limitBytes").and_then(is_int) {
        Some(n) if (0.0..=MAX_SAFE_INTEGER).contains(&n) => Ok(n as i64),
        _ => Err(invalid(400)),
    }
}

pub async fn put_cache(Query(q): Query<Query_>, body: Bytes) -> Response {
    let limit = match parse_limit(parse_body(&body)) {
        Ok(l) => l,
        Err(e) => return send_err(e),
    };
    let path = db_path(&q);
    let r = blocking(move || {
        if cache_busy() {
            return Err(src_err("source_busy", None));
        }
        let conn = db::open_rw(&path)?;
        let dir = offline_directory(&path);
        prune_offline_files(&conn, &dir)?;
        if limit < offline_usage(&dir) {
            return Err(src_err("offline_limit_below_usage", Some(400)));
        }
        conn.execute(
            "INSERT INTO sourceCacheSettings (id, limitBytes) VALUES (1, ?1) ON CONFLICT (id) DO UPDATE SET limitBytes = excluded.limitBytes",
            [limit],
        )?;
        if !cache_busy() {
            prune_offline_files(&conn, &dir)?;
        }
        cache_json(&conn, &dir)
    })
    .await;
    reply(StatusCode::OK, r)
}

pub async fn offline_status_handler(AxPath(id): AxPath<String>, Query(q): Query<Query_>) -> Response {
    let path = db_path(&q);
    let r = blocking(move || {
        let media_id = media_id_param(&id)?;
        let conn = db::open_rw(&path)?;
        offline_status(&conn, media_id, &offline_directory(&path))
    })
    .await;
    reply(StatusCode::OK, r)
}

pub async fn save_offline(AxPath(id): AxPath<String>, Query(q): Query<Query_>) -> Response {
    let path = db_path(&q);
    let r = blocking(move || {
        let media_id = media_id_param(&id)?;
        let conn = db::open_rw(&path)?;
        let resolved = resolve_media_location(&conn, media_id)?;
        let Some(location) = resolved.location.filter(|_| resolved.provider != "local") else {
            return Err(src_err("unsupported_source", Some(400)));
        };
        drop(conn);
        launch(&path, "offline", &media_id.to_string(), &location.connection_id)
    })
    .await;
    reply(StatusCode::ACCEPTED, r)
}

pub async fn remove_offline(AxPath(id): AxPath<String>, Query(q): Query<Query_>) -> Response {
    let path = db_path(&q);
    let r = blocking(move || {
        let media_id = media_id_param(&id)?;
        if cache_busy() {
            return Err(src_err("source_busy", None));
        }
        let conn = db::open_rw(&path)?;
        let dir = offline_directory(&path);
        let file = get_offline_file(&conn, media_id, &dir)?;
        if let Some(copy) = file.copy {
            let _ = std::fs::remove_file(cache_path(&dir, &copy.file_name)?);
            conn.execute("DELETE FROM offlineCopies WHERE locationId = ?1", [&copy.location_id])?;
        }
        Ok(json!({ "ok": true }))
    })
    .await;
    reply(StatusCode::OK, r)
}

/// `bytes=a-b` against `size` → inclusive range (single range only).
fn parse_range(value: &str, size: u64) -> Option<(u64, u64)> {
    let spec = value.trim().strip_prefix("bytes=")?;
    if spec.contains(',') || size == 0 {
        return None;
    }
    let (a, b) = spec.split_once('-')?;
    let (start, end) = if a.trim().is_empty() {
        let n: u64 = b.trim().parse().ok()?;
        (size.saturating_sub(n), size - 1)
    } else {
        let s: u64 = a.trim().parse().ok()?;
        let e = if b.trim().is_empty() { size - 1 } else { b.trim().parse::<u64>().ok()?.min(size - 1) };
        (s, e)
    };
    (start <= end && start < size).then_some((start, end))
}

/// `sendOfflineFile` → `res.sendFile` with the copy's content type, `nosniff`
/// and `Cache-Control: no-store` (Range requests honoured like `send`).
pub async fn stream_offline(AxPath(id): AxPath<String>, Query(q): Query<Query_>, headers: HeaderMap) -> Response {
    match media_id_param(&id) {
        Ok(media_id) => send_offline_file(db_path(&q), media_id, headers).await,
        Err(e) => send_err(e),
    }
}

/// `sendOfflineFile(db, mediaId, res)` for library `path`.
pub(crate) async fn send_offline_file(path: String, media_id: i64, headers: HeaderMap) -> Response {
    let r = blocking(move || {
        let conn = db::open_rw(&path)?;
        let file = get_offline_file(&conn, media_id, &offline_directory(&path))?;
        match (file.ready, file.filename, file.copy) {
            (true, Some(f), Some(c)) => Ok((f, c.content_type)),
            _ => Err(src_err("offline_copy_stale", None)),
        }
    })
    .await;
    let (filename, content_type) = match r {
        Ok(v) => v,
        Err(e) => return send_err(e),
    };
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let Ok(mut file) = tokio::fs::File::open(&filename).await else { return send_err(src_err("offline_copy_stale", None)) };
    let size = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok()).map(|v| parse_range(v, size));
    let builder = Response::builder()
        .header(header::CONTENT_TYPE, content_type)
        .header(header::ACCEPT_RANGES, "bytes")
        .header("X-Content-Type-Options", "nosniff")
        .header(header::CACHE_CONTROL, "no-store");
    let res = match range {
        Some(None) => builder
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(header::CONTENT_RANGE, format!("bytes */{size}"))
            .body(Body::empty()),
        Some(Some((start, end))) => {
            if file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
                return send_err(invalid(500));
            }
            let len = end - start + 1;
            builder
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{size}"))
                .header(header::CONTENT_LENGTH, len)
                .body(Body::from_stream(tokio_util::io::ReaderStream::new(file.take(len))))
        }
        None => builder
            .status(StatusCode::OK)
            .header(header::CONTENT_LENGTH, size)
            .body(Body::from_stream(tokio_util::io::ReaderStream::new(file))),
    };
    res.unwrap_or_else(|_| send_err(invalid(500)))
}

// ---------------------------------------------------------------------------
// Scheduled refreshes and the Tasks panel
// ---------------------------------------------------------------------------

/// `service.tick()`: starts the refresh of every root whose interval is due.
/// The next attempt is persisted before starting, so failures retry at the
/// configured interval.
fn tick_at(db_file: &str, now: i64, start: impl Fn(&str, &str) -> Result<Value, SrcError>) -> Result<(), SrcError> {
    let conn = db::open_rw(db_file)?;
    let ident = identity(db_file);
    let due: Vec<(String, String, i64)> = conn
        .prepare("SELECT id, connectionId, intervalMinutes FROM sourceCatalogRoots WHERE intervalMinutes > 0 AND nextRunAt <= ?1")?
        .query_map(params![now], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, connection_id, interval) in due {
        if lock_state().locks.contains(&format!("{ident}:{connection_id}")) {
            continue;
        }
        conn.execute("UPDATE sourceCatalogRoots SET nextRunAt = ?1 WHERE id = ?2", params![now + interval * 60_000, id])?;
        if let Err(e) = start(&id, &connection_id) {
            conn.execute("UPDATE sourceCatalogRoots SET lastError = ?1 WHERE id = ?2", params![safe_error(&e.code), id])?;
        }
    }
    Ok(())
}

/// Runs the 30 s refresh tick against the active library (the
/// `setInterval(service.tick, 30_000)` of `SourceCatalog.routes`).
pub fn spawn_worker() {
    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_secs(30));
        if crate::services::library_compat::is_library_blocked() {
            continue;
        }
        if !crate::services::pro_access::can_use_pro_feature("nas_sources") {
            continue;
        }
        let Some(db_file) = runtime::active_db() else { continue };
        // The library can be closing or switching; the next tick tries again.
        let _ = tick_at(&db_file, now_ms(), |id, connection_id| launch(&db_file, "catalog", id, connection_id));
    });
}

/// `service.backgroundTasks()`: running catalog refreshes and offline copies
/// of the library, for the Tasks panel.
pub(crate) fn background_tasks(db_file: &str) -> Vec<Value> {
    let ident = identity(db_file);
    let running: Vec<Value> = lock_state()
        .jobs
        .iter()
        .filter(|e| e.identity == ident && is_running(&e.job))
        .map(|e| e.job.clone())
        .collect();
    if running.is_empty() {
        return Vec::new();
    }
    let conn = db::open_readonly(db_file).ok();
    running
        .iter()
        .map(|job| {
            let id = job["id"].as_str().unwrap_or_default();
            let processed = job["processed"].clone();
            if job["kind"] == "offline" {
                let size = conn
                    .as_ref()
                    .zip(job["targetId"].as_str().and_then(|t| t.parse::<i64>().ok()))
                    .and_then(|(c, media_id)| c.query_row("SELECT filesize FROM media WHERE id = ?1", params![media_id], |r| r.get::<_, Option<f64>>(0)).ok().flatten())
                    .filter(|s| *s > 0.0);
                json!({ "id": format!("offlineCopy:{id}"), "kind": "offlineCopy", "processed": processed, "total": size, "unit": "bytes" })
            } else {
                json!({ "id": format!("sourceCatalog:{id}"), "kind": "sourceCatalog", "processed": processed, "total": null, "unit": "items" })
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_starts_due_roots_and_schedules_the_next_run() {
        let Some((dir, conn)) = scratch_library("tick") else { return };
        conn.execute_batch(
            "INSERT INTO sourceConnections (id, provider, config, credentialRef, createdAt)
               VALUES ('c1', 'nas', '{}', 'c1', '2026-01-01T00:00:00.000Z'), ('c2', 'nas', '{}', 'c2', '2026-01-01T00:00:00.000Z');
             INSERT INTO sourceCatalogRoots (id, connectionId, rootKey, intervalMinutes, nextRunAt) VALUES
               ('due', 'c1', 'a', 5, 1000), ('later', 'c1', 'b', 5, 9000), ('manual', 'c1', 'c', 0, 0), ('fails', 'c2', 'd', 10, 0);",
        )
        .unwrap();
        let db_file = dir.join("library.db").to_string_lossy().into_owned();
        let started = Mutex::new(Vec::new());
        tick_at(&db_file, 2000, |id, _| {
            started.lock().unwrap().push(id.to_string());
            if id == "fails" { Err(src_err("auth_required", None)) } else { Ok(json!({})) }
        })
        .unwrap();
        let mut ids = started.into_inner().unwrap();
        ids.sort();
        assert_eq!(ids, ["due", "fails"]);
        let row = |id: &str| -> (Option<i64>, Option<String>) {
            conn.query_row("SELECT nextRunAt, lastError FROM sourceCatalogRoots WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap()
        };
        assert_eq!(row("due"), (Some(2000 + 5 * 60_000), None));
        assert_eq!(row("fails"), (Some(2000 + 10 * 60_000), Some("auth_required".into())));
        assert_eq!(row("later").0, Some(9000));
        // A connection with a running job is skipped and keeps its schedule.
        let lock = format!("{}:c1", identity(&db_file));
        lock_state().locks.insert(lock.clone());
        conn.execute("UPDATE sourceCatalogRoots SET nextRunAt = 0 WHERE id = 'due'", []).unwrap();
        tick_at(&db_file, 3000, |id, _| panic!("{id} must wait for the running job")).ok();
        lock_state().locks.remove(&lock);
        assert_eq!(row("due").0, Some(0));
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A migrated scratch library, or `None` when the migrations folder is absent.
    fn scratch_library(name: &str) -> Option<(PathBuf, Connection)> {
        let migrations = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../api/db/migrations-drizzle");
        if !migrations.exists() {
            return None;
        }
        let dir = std::env::temp_dir().join(format!("mc-catalog-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).ok()?;
        let db_file = dir.join("library.db");
        if let Err(e) = crate::bootstrap::bootstrap(&db_file, &migrations, &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/configs/default-settings.ts"), false) {
            panic!("bootstrap failed: {e}");
        }
        let conn = Connection::open(&db_file).ok()?;
        Some((dir, conn))
    }

    fn mock_drive() -> remote_source::Source {
        remote_source::Source::Drive(crate::controllers::cloud_drive::DriveConfig {
            client_id: String::new(),
            client_secret: String::new(),
            redirect_uri: String::new(),
            mock: true,
            configured: true,
            token_store_path: PathBuf::new(),
        })
    }

    #[test]
    fn refresh_commits_a_mock_drive_catalog() {
        let Some((dir, conn)) = scratch_library("drive") else { return };
        conn.execute_batch(
            "INSERT INTO sourceConnections (id, provider, config, credentialRef, createdAt)
               VALUES ('google-drive', 'gdrive', '{}', 'google-drive', '2026-01-01T00:00:00.000Z');
             INSERT INTO sourceCatalogRoots (id, connectionId, rootKey) VALUES ('r1', 'google-drive', 'root');",
        )
        .unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let ctx = JobCtx::new(&conn, "google-drive", "job", cancel.clone());
        let source = mock_drive();
        let files = collect_catalog(&ctx, &source, "root").ok().unwrap();
        assert!(files.iter().any(|f| f.key == "mock-video-sample"));
        let first = commit_catalog(&conn, "r1", &files, &cancel).ok().unwrap();
        let created = first["new"].as_i64().unwrap();
        assert!(created >= 1);
        assert_eq!(first["scanned"], json!(files.len()));
        let path: String = conn
            .query_row("SELECT m.path FROM media m JOIN mediaLocations l ON l.mediaId = m.id WHERE l.resourceKey = 'mock-video-sample'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(path, "gdrive://mock-video-sample");
        // A second complete walk changes nothing and records the result.
        let second = commit_catalog(&conn, "r1", &files, &cancel).ok().unwrap();
        assert_eq!((second["new"].as_i64(), second["changed"].as_i64(), second["missing"].as_i64()), (Some(0), Some(0), Some(0)));
        let last: Option<String> = conn.query_row("SELECT lastResult FROM sourceCatalogRoots WHERE id = 'r1'", [], |r| r.get(0)).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&last.unwrap()).unwrap(), second);
        // A file that disappears from the walk becomes unavailable.
        let rest: Vec<_> = files.iter().filter(|f| f.key != "mock-video-sample").cloned().collect();
        let third = commit_catalog(&conn, "r1", &rest, &cancel).ok().unwrap();
        assert_eq!(third["missing"].as_i64(), Some(1));
        let availability: String = conn
            .query_row("SELECT availability FROM mediaLocations WHERE resourceKey = 'mock-video-sample'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(availability, "unavailable");
        // A changed connection stops the job.
        conn.execute("UPDATE sourceConnections SET config = '{\"x\":1}' WHERE id = 'google-drive'", []).unwrap();
        assert!(matches!(ctx.assert_current(), Err(JobErr::Code(c)) if c == "source_changed"));
        cancel.store(true, Ordering::SeqCst);
        assert!(matches!(commit_catalog(&conn, "r1", &files, &cancel), Err(JobErr::Cancelled)));
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn root_input_validation() {
        let ok = parse_root_input(Some(json!({ "connectionId": "c", "rootKey": "" }))).ok().unwrap();
        assert_eq!((ok.name.as_str(), ok.interval_minutes), ("", 0));
        assert!(parse_root_input(Some(json!({ "connectionId": "c", "rootKey": "", "x": 1 }))).is_err());
        assert!(parse_root_input(Some(json!({ "connectionId": "c", "rootKey": "", "intervalMinutes": 10 }))).is_err());
        assert!(parse_root_input(Some(json!({ "connectionId": "c", "rootKey": "", "intervalMinutes": 15 }))).is_ok());
        assert!(parse_root_input(Some(json!({ "connectionId": "", "rootKey": "" }))).is_err());
        assert!(parse_root_input(None).is_err());
    }

    #[test]
    fn nas_path_and_params() {
        assert_eq!(normalize_nas_relative_path("a//b/").ok().unwrap(), "a/b");
        assert_eq!(normalize_nas_relative_path("a/../b").err().unwrap().code, "invalid_path");
        assert!(normalize_nas_relative_path("/a").is_err());
        assert!(uuid_param("123e4567-e89b-12d3-a456-426614174000").is_ok());
        assert!(uuid_param("nope").is_err());
        assert_eq!(media_id_param("7").ok(), Some(7));
        assert!(media_id_param("0").is_err() && media_id_param("1.5").is_err());
        assert_eq!(parse_limit(Some(json!({ "limitBytes": 10 }))).ok(), Some(10));
        assert!(parse_limit(Some(json!({ "limitBytes": -1 }))).is_err());
        assert!(parse_limit(Some(json!({ "limitBytes": 1, "x": 2 }))).is_err());
    }

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-9", 100), Some((0, 9)));
        assert_eq!(parse_range("bytes=90-", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=200-", 100), None);
    }
}
