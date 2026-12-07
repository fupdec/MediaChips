//! Original operations routes — port of `api/routes/OriginalOperations.routes.ts`,
//! `api/services/originals/{service,transfer}.ts` and `shared/originalOperations.ts`:
//!
//!   GET  /api/original-operations/destinations
//!   GET  /api/original-operations/media/:id
//!   GET  /api/original-operations/jobs
//!   GET  /api/original-operations/jobs/:id
//!   POST /api/original-operations/jobs                      (202 job)
//!   POST /api/original-operations/jobs/:id/retry            (202 job)
//!   POST /api/original-operations/jobs/:id/cancel           ({ok:true})
//!   PUT  /api/original-operations/jobs/:id/uploads/:itemId  (202 job, raw body to the spool)
//!
//! Every answer carries `Cache-Control: no-store`; failures answer `{code}` with
//! `ZodError ? 400 'invalid_request' : status || 500` and `code || 'operation_failed'`.
//! Jobs are journaled as JSON in `originalOperationJobs` exactly like Node.
//!
//! The worker (`service.tick`) runs on a thread per library, started when a job is
//! created, retried, an upload completes or the jobs list is read. Local originals
//! are handled like Node: delete, mkdir, rename/move (same-volume hard link, staged
//! copy otherwise), download (local copy), upload (spool) and transfer between local
//! paths with verified-copy bookkeeping.
//!
//! NAS and Google Drive originals go through `original_remote.rs`: NAS items use the
//! same journaled phases with the transport's stat/read/write/move/remove, copies
//! resume verified 8 MiB blocks, and Drive items follow `runDriveOriginal` (reserved
//! ids, resumable uploads from the spool, rename/move by metadata update).
//!
//! Transfers run between local paths, NAS connections and Google Drive through a
//! local spool and a child upload. Gaps: the free-space precheck of uploads is skipped, local versions are
//! `0:0:size:mtimeNs:ctimeNs` (no dev/inode) and the shared source writer locks and
//! per-step connection-version checks are not wired.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use axum::body::{Body, Bytes};
use axum::extract::{Path as AxPath, Query};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use futures_util::StreamExt;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::controllers::copy_discovery::media_file_content_type;
use crate::controllers::media_copies_bulk::{js_len, parse_cloud_media_path_full, parse_drive_media_path};
use crate::controllers::media_ops::is_remote_media_path;
use crate::controllers::media_relink::{canonical_copy_path, parse_nas_media_path};
use crate::db;
use crate::http;
use crate::paths::{win32_is_absolute, win32_normalize};
use crate::runtime;
use crate::services::media_items_loader::load_inherited_folder_tags_for_media_rows;
use crate::services::video_conversion::random_uuid;
use crate::validation::js_string_to_number;

#[path = "original_remote.rs"]
mod remote;
use crate::services::drive_transport as dt;
use crate::services::nas_transport as nt;
use remote::{remote_ext, Remote, Tgt};

type Query_ = HashMap<String, String>;

const DRIVE: &str = "google-drive";

/// A `{code, status}` failure (status 500 when absent) or a ZodError (400).
#[derive(Debug)]
struct OpError {
    status: u16,
    code: String,
}

fn err(code: &str, status: u16) -> OpError {
    OpError { status, code: code.to_string() }
}

/// `sourceError(code)` (status 409).
fn src(code: &str) -> OpError {
    err(code, 409)
}

fn zod() -> OpError {
    err("invalid_request", 400)
}

impl From<rusqlite::Error> for OpError {
    fn from(e: rusqlite::Error) -> Self {
        eprintln!("original-operations: {e}");
        err("operation_failed", 500)
    }
}

fn no_store(mut res: Response) -> Response {
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

fn reply(status: StatusCode, r: Result<Value, OpError>) -> Response {
    match r {
        Ok(v) => no_store(http::send_json(status, &v)),
        Err(e) => no_store(http::send_json(
            StatusCode::from_u16(e.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            &json!({ "code": e.code }),
        )),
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

fn identity(path: &str) -> String {
    let p = PathBuf::from(path);
    std::path::absolute(&p).unwrap_or(p).to_string_lossy().into_owned()
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, OpError> + Send + 'static) -> Result<T, OpError> {
    tokio::task::spawn_blocking(f).await.unwrap_or_else(|e| {
        eprintln!("original-operations: {e}");
        Err(err("operation_failed", 500))
    })
}

fn open(path: &str) -> Result<db::DbConn, OpError> {
    db::open_rw(path).map_err(|e| {
        eprintln!("original-operations: {e}");
        err("operation_failed", 500)
    })
}

// ---------------------------------------------------------------------------
// Validation (`shared/originalOperations.ts`)
// ---------------------------------------------------------------------------

fn is_uuid(id: &str) -> bool {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| {
        regex::Regex::new(r"(?i)^[0-9a-f]{8}\b-[0-9a-f]{4}\b-[0-9a-f]{4}\b-[0-9a-f]{4}\b-[0-9a-f]{12}$").unwrap()
    })
    .is_match(id)
}

/// `z.string().uuid()`.
fn uuid_param(id: &str) -> Result<String, OpError> {
    if is_uuid(id) { Ok(id.to_string()) } else { Err(zod()) }
}

/// `z.number().int()` within `[min, max]`.
fn js_int(v: &Value, min: f64, max: f64) -> Option<i64> {
    let n = v.as_f64()?;
    (n.is_finite() && n.fract() == 0.0 && n >= min && n <= max && n.abs() <= 9_007_199_254_740_991.0).then_some(n as i64)
}

/// `OriginalTargetSchema` (strict).
fn parse_target(v: &Value) -> Option<Value> {
    let obj = v.as_object()?;
    if obj.keys().any(|k| !matches!(k.as_str(), "connectionId" | "key" | "name")) {
        return None;
    }
    let mut out = Map::new();
    if let Some(c) = obj.get("connectionId") {
        let c = c.as_str()?;
        if !(is_uuid(c) || c == DRIVE) {
            return None;
        }
        out.insert("connectionId".into(), json!(c));
    }
    let key = obj.get("key")?.as_str()?;
    if !(1..=4096).contains(&js_len(key)) {
        return None;
    }
    out.insert("key".into(), json!(key));
    if let Some(n) = obj.get("name") {
        let n = n.as_str()?;
        let bad = n.chars().any(|c| c == '/' || c == '\\' || (c as u32) < 0x20) || n == "." || n == "..";
        if !(1..=255).contains(&js_len(n)) || bad {
            return None;
        }
        out.insert("name".into(), json!(n));
    }
    Some(Value::Object(out))
}

/// `OriginalOperationSchema` (strict, with its superRefine).
fn parse_item(v: &Value) -> Option<Map<String, Value>> {
    let obj = v.as_object()?;
    const KEYS: [&str; 7] = ["kind", "mediaId", "target", "conflict", "uploadSize", "confirmDelete", "removeSource"];
    if obj.keys().any(|k| !KEYS.contains(&k.as_str())) {
        return None;
    }
    let kind = obj.get("kind")?.as_str()?;
    if !matches!(kind, "download" | "transfer" | "rename" | "mkdir" | "upload" | "move" | "delete") {
        return None;
    }
    let mut out = Map::new();
    out.insert("kind".into(), json!(kind));
    let media_id = match obj.get("mediaId") {
        Some(m) => Some(js_int(m, 1.0, f64::MAX)?),
        None => None,
    };
    if let Some(m) = media_id {
        out.insert("mediaId".into(), json!(m));
    }
    let target = match obj.get("target") {
        Some(t) => Some(parse_target(t)?),
        None => None,
    };
    if let Some(t) = &target {
        out.insert("target".into(), t.clone());
    }
    let conflict = match obj.get("conflict") {
        Some(c) => {
            let c = c.as_str()?;
            if !matches!(c, "fail" | "skip" | "keep-both") {
                return None;
            }
            c
        }
        None => "fail",
    };
    out.insert("conflict".into(), json!(conflict));
    let upload_size = match obj.get("uploadSize") {
        Some(s) => Some(js_int(s, 0.0, 1024f64.powi(4))?),
        None => None,
    };
    if let Some(s) = upload_size {
        out.insert("uploadSize".into(), json!(s));
    }
    let confirm = match obj.get("confirmDelete") {
        Some(Value::Bool(true)) => true,
        Some(_) => return None,
        None => false,
    };
    if confirm {
        out.insert("confirmDelete".into(), json!(true));
    }
    let remove_source = match obj.get("removeSource") {
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => return None,
        None => None,
    };
    if let Some(b) = remove_source {
        out.insert("removeSource".into(), json!(b));
    }
    let remove = remove_source == Some(true);
    let bad = (!matches!(kind, "mkdir" | "upload") && media_id.is_none())
        || (kind != "delete" && target.is_none())
        || (kind == "delete" && !confirm)
        || (kind == "upload" && upload_size.is_none())
        || (kind == "download" && target.as_ref().is_some_and(|t| t.get("connectionId").is_some()))
        || (remove && kind != "transfer")
        || (remove && !confirm);
    (!bad).then_some(out)
}

/// `OriginalBatchSchema.parse(body)`.
fn parse_batch(body: Option<&Value>) -> Result<Vec<Map<String, Value>>, OpError> {
    let obj = body.and_then(Value::as_object).ok_or_else(zod)?;
    if obj.keys().any(|k| k != "items") {
        return Err(zod());
    }
    let items = obj.get("items").and_then(Value::as_array).ok_or_else(zod)?;
    if items.is_empty() || items.len() > 500 {
        return Err(zod());
    }
    items.iter().map(|i| parse_item(i).ok_or_else(zod)).collect()
}

// ---------------------------------------------------------------------------
// Journal
// ---------------------------------------------------------------------------

fn persist(conn: &Connection, job: &Value) -> rusqlite::Result<()> {
    let id = job.get("id").and_then(Value::as_str).unwrap_or_default();
    conn.execute(
        "INSERT INTO originalOperationJobs (id, payload) VALUES (?1, ?2) ON CONFLICT(id) DO UPDATE SET payload = excluded.payload",
        params![id, job.to_string()],
    )?;
    Ok(())
}

fn read_jobs(conn: &Connection) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = conn.prepare("SELECT payload FROM originalOperationJobs ORDER BY rowid")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.iter().filter_map(|p| serde_json::from_str(p).ok()).collect())
}

fn load(conn: &Connection, id: &str) -> Result<Value, OpError> {
    let row: Option<String> =
        conn.query_row("SELECT payload FROM originalOperationJobs WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    row.and_then(|p| serde_json::from_str(&p).ok()).ok_or_else(|| err("not_found", 404))
}

/// `publicJob(job)`: drops resume block lists and Drive session URLs.
fn public_job(job: &Value) -> Value {
    fn redact(item: &mut Value) {
        let Some(obj) = item.as_object_mut() else { return };
        if let Some(Value::Object(d)) = obj.get_mut("drive") {
            d.remove("uploadSession");
        }
        obj.remove("resume");
        if let Some(child) = obj.get_mut("transfer").and_then(|t| t.get_mut("upload")) {
            redact(child);
        }
    }
    let mut out = job.clone();
    if let Some(items) = out.get_mut("items").and_then(Value::as_array_mut) {
        items.iter_mut().for_each(redact);
    }
    out
}

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn terminal(item: &Value) -> bool {
    matches!(str_of(item, "state"), Some("completed" | "skipped"))
}

fn items(job: &Value) -> &[Value] {
    job.get("items").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn items_mut(job: &mut Value) -> &mut Vec<Value> {
    if !job.get("items").is_some_and(Value::is_array) {
        job["items"] = json!([]);
    }
    job.get_mut("items").and_then(Value::as_array_mut).expect("items")
}

fn uploads_ready(job: &Value) -> bool {
    items(job).iter().all(|i| str_of(i, "kind") != Some("upload") || i.get("readyUpload") == Some(&Value::Bool(true)))
}

// ---------------------------------------------------------------------------
// Process state
// ---------------------------------------------------------------------------

#[derive(Default)]
struct State {
    /// Library -> running job (id, abort flag), `None` while the worker idles.
    active: HashMap<String, Option<(String, Arc<AtomicBool>)>>,
    initialized: HashSet<String>,
    uploads: HashSet<String>,
}

fn state() -> &'static Mutex<State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(Default::default)
}

fn owned(ident: &str, job_id: &str) -> bool {
    state()
        .lock()
        .map(|s| matches!(s.active.get(ident), Some(Some((id, _))) if id == job_id))
        .unwrap_or(false)
}

#[cfg(test)]
thread_local! {
    // Keeps tests' spool files out of the real app folder.
    static TEST_SPOOL_BASE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// `offlineDirectory(db) + '-uploads'`.
fn spool_dir(db_file: &str) -> PathBuf {
    #[cfg(test)]
    if let Some(base) = TEST_SPOOL_BASE.with(|b| b.borrow().clone()) {
        return base.join(format!("{}-uploads", sha256_hex(identity(db_file).as_bytes())));
    }
    let base = crate::services::config_file::app_folder_base().join("offline-media");
    let base = std::path::absolute(&base).unwrap_or(base);
    base.join(format!("{}-uploads", sha256_hex(identity(db_file).as_bytes())))
}

fn spool(db_file: &str, item_id: &str) -> PathBuf {
    spool_dir(db_file).join(format!("{item_id}.upload"))
}

/// `initialize(db)`: once per library and process.
fn initialize(conn: &Connection, db_file: &str, ident: &str) -> rusqlite::Result<()> {
    {
        let Ok(mut s) = state().lock() else { return Ok(()) };
        if !s.initialized.insert(ident.to_string()) {
            return Ok(());
        }
    }
    for mut job in read_jobs(conn)? {
        let mut changed = false;
        let job_id = str_of(&job, "id").unwrap_or_default().to_string();
        if str_of(&job, "state") == Some("running") && !owned(ident, &job_id) {
            job["state"] = json!("interrupted");
            changed = true;
            for item in items_mut(&mut job) {
                if str_of(item, "state") == Some("running") {
                    item["state"] = json!("failed");
                }
            }
        }
        let awaiting = str_of(&job, "state") == Some("awaiting_upload");
        for item in items_mut(&mut job).iter_mut().filter(|i| str_of(i, "kind") == Some("upload")) {
            let file = spool(db_file, str_of(item, "id").unwrap_or_default());
            if terminal(item) {
                let _ = std::fs::remove_file(&file);
            } else if awaiting && item.get("readyUpload") != Some(&Value::Bool(true)) {
                let size = std::fs::metadata(&file).ok().filter(|m| m.is_file()).map(|m| m.len() as i64);
                if size.is_some() && size == item.get("uploadSize").and_then(Value::as_i64) {
                    item["readyUpload"] = json!(true);
                    changed = true;
                }
            }
        }
        for item in items(&job).iter().filter(|i| str_of(i, "kind") == Some("transfer") && terminal(i)) {
            if let Some(child) = item.get("transfer").and_then(|t| str_of(&t["upload"], "id")) {
                let _ = std::fs::remove_file(spool(db_file, child));
            }
        }
        if str_of(&job, "state") == Some("awaiting_upload") && uploads_ready(&job) {
            job["state"] = json!("queued");
            changed = true;
        }
        if changed {
            persist(conn, &job)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Media location and local paths
// ---------------------------------------------------------------------------

struct Resolved {
    provider: String,
    path: String,
    ext: Value,
    basename: Option<String>,
    name: Option<String>,
    connection_id: String,
    resource_key: String,
    version: String,
}

/// `resolveMediaLocation(db, mediaId)`.
fn resolve_media_location(conn: &Connection, media_id: i64) -> Result<Resolved, OpError> {
    type Card = (String, Option<String>, Value, Option<String>, Option<String>);
    let card: Option<Card> = conn
        .query_row("SELECT path, deletedAt, ext, basename, name FROM media WHERE id = ?1", [media_id], |r| {
            let ext: Option<String> = r.get(2)?;
            Ok((r.get(0)?, r.get(1)?, ext.map(Value::String).unwrap_or(Value::Null), r.get(3)?, r.get(4)?))
        })
        .optional()?;
    let Some((path, _, ext, basename, name)) = card.filter(|c| c.1.is_none()) else {
        return Err(err("operation_failed", 404));
    };
    let base = |provider: &str| Resolved {
        provider: provider.to_string(),
        path: path.clone(),
        ext: ext.clone(),
        basename: basename.clone(),
        name: name.clone(),
        connection_id: String::new(),
        resource_key: String::new(),
        version: String::new(),
    };
    let cloud = parse_cloud_media_path_full(&path);
    let nas = parse_nas_media_path(&path);
    let drive = parse_drive_media_path(&path);
    if nas.is_none() && drive.is_none() && cloud.is_none() {
        return Ok(base("local"));
    }
    let provider = cloud.as_ref().map(|c| c.0.clone()).unwrap_or_else(|| if nas.is_some() { "nas".into() } else { "gdrive".into() });
    let connection_id = cloud
        .as_ref()
        .map(|c| c.1.clone())
        .or_else(|| nas.as_ref().map(|n| n.0.clone()))
        .unwrap_or_else(|| DRIVE.to_string());
    let resource_key = cloud
        .as_ref()
        .map(|c| c.2.clone())
        .or_else(|| nas.as_ref().map(|n| n.1.clone()))
        .or(drive)
        .unwrap_or_default();
    let mut stmt = conn.prepare(
        "SELECT ml.connectionId, ml.resourceKey, ml.version FROM mediaLocations ml
         INNER JOIN sourceConnections sc ON sc.id = ml.connectionId WHERE ml.mediaId = ?1 AND sc.provider = ?2",
    )?;
    let candidates = stmt
        .query_map(params![media_id, provider], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    static REV: OnceLock<regex::Regex> = OnceLock::new();
    let rev_re = REV.get_or_init(|| regex::Regex::new(r"(?i)\?v=([0-9a-f]{64})$").expect("regex"));
    let revision = if nas.is_some() { rev_re.captures(&path).map(|c| c[1].to_string()) } else { None };
    let matched = candidates.iter().find(|(conn_id, key, version)| {
        conn_id == &connection_id
            && key == &resource_key
            && revision
                .as_ref()
                .is_none_or(|rev| version == &format!("sha256:{rev}") || &sha256_hex(version.as_bytes()) == rev)
    });
    let chosen = matched.or_else(|| (candidates.len() == 1).then(|| &candidates[0]));
    let Some((conn_id, key, version)) = chosen else { return Err(err("operation_failed", 409)) };
    let mut out = base(&provider);
    out.connection_id = conn_id.clone();
    out.resource_key = key.clone();
    out.version = version.clone();
    Ok(out)
}

/// `localOriginalKey(key)`.
fn local_original_key(key: &str) -> Result<String, OpError> {
    if !win32_is_absolute(key) || key.contains("://") || key.contains("!/") || key.chars().any(|c| (c as u32) < 0x20) {
        return Err(err("invalid_path", 400));
    }
    Ok(win32_normalize(key))
}

/// `snapshot(db, item)`: the card's original reference, path and version.
fn snapshot(conn: &Connection, media_id: i64) -> Result<(Value, String, String), OpError> {
    let r = resolve_media_location(conn, media_id)?;
    if r.provider == "local" {
        if is_remote_media_path(&r.path) {
            return Err(src("read_only"));
        }
        return Ok((json!({ "key": local_original_key(&r.path)? }), r.path, String::new()));
    }
    Ok((json!({ "connectionId": r.connection_id, "key": r.resource_key }), r.path, r.version))
}

fn basename(key: &str) -> String {
    key.rsplit(['\\', '/']).next().unwrap_or(key).to_string()
}

/// `path.win32.dirname(key)` for a normalized absolute key.
fn dirname(key: &str) -> String {
    match key.rfind(['\\', '/']) {
        None => ".".into(),
        Some(i) => {
            let head = &key[..i];
            if head.is_empty() || head.ends_with(':') || head.trim_start_matches(['\\', '/']).is_empty() {
                key[..=i].to_string()
            } else {
                head.to_string()
            }
        }
    }
}

/// `path.extname(name)`.
fn extname(name: &str) -> String {
    let base = basename(name);
    match base.rfind('.') {
        Some(i) if i > 0 && !base[..i].chars().all(|c| c == '.') => base[i..].to_string(),
        _ => String::new(),
    }
}

fn join(dir: &str, name: &str) -> String {
    if dir.ends_with(['\\', '/']) { format!("{dir}{name}") } else { format!("{dir}\\{name}") }
}

/// The volume a local path lives on (its drive or UNC share).
fn volume(key: &str) -> String {
    match std::path::Path::new(key).components().next() {
        Some(std::path::Component::Prefix(p)) => p.as_os_str().to_string_lossy().to_lowercase(),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------------
// Worker
// ---------------------------------------------------------------------------

/// A worker failure: an error code, or the job's abort signal.
#[derive(Debug)]
enum OErr {
    Abort,
    Code(String),
}

fn code(c: &str) -> OErr {
    OErr::Code(c.to_string())
}

impl From<rusqlite::Error> for OErr {
    fn from(e: rusqlite::Error) -> Self {
        eprintln!("original-operations: {e}");
        code("operation_failed")
    }
}

impl From<OpError> for OErr {
    fn from(e: OpError) -> Self {
        OErr::Code(e.code)
    }
}

/// `errorCode(err)` for a filesystem failure.
fn io_err(e: std::io::Error) -> OErr {
    use std::io::ErrorKind::*;
    let c = match (e.kind(), e.raw_os_error()) {
        (_, Some(112 | 39)) => "no_space",
        (NotFound, _) => "not_found",
        (AlreadyExists, _) => "conflict",
        (PermissionDenied, _) => "permission_denied",
        (StorageFull | QuotaExceeded, _) => "no_space",
        _ => "operation_failed",
    };
    code(c)
}

struct Stat {
    size: i64,
    is_dir: bool,
    version: String,
    content_type: String,
}

fn nanos(t: std::io::Result<std::time::SystemTime>) -> u128 {
    t.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0)
}

/// The local adapter's `stat(key)`, `None` when absent.
fn maybe_stat(key: &str) -> Result<Option<Stat>, OErr> {
    let key = local_original_key(key)?;
    let meta = match std::fs::symlink_metadata(&key) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_err(e)),
    };
    if !meta.is_file() && !meta.is_dir() {
        return Err(code("invalid_file"));
    }
    let size = if meta.is_dir() { 0 } else { meta.len() as i64 };
    Ok(Some(Stat {
        size,
        is_dir: meta.is_dir(),
        version: format!("0:0:{size}:{}:{}", nanos(meta.modified()), nanos(meta.created())),
        content_type: media_file_content_type(&key).unwrap_or("application/octet-stream").to_string(),
    }))
}

fn stat(key: &str) -> Result<Stat, OErr> {
    maybe_stat(key)?.ok_or_else(|| code("not_found"))
}

/// `dev:ino:size:mtime` — the part a hard link does not change.
fn link_identity(version: &str) -> String {
    version.split(':').take(4).collect::<Vec<_>>().join(":")
}

const BLOCK: usize = 1 << 20;

/// SHA-256 of a file (`hash(db, ref)`).
fn hash_file(path: &str, abort: &AtomicBool) -> Result<String, OErr> {
    let mut file = std::fs::File::open(path).map_err(io_err)?;
    let mut digest = Sha256::new();
    let mut buf = vec![0u8; BLOCK];
    loop {
        if abort.load(Ordering::Relaxed) {
            return Err(OErr::Abort);
        }
        let n = file.read(&mut buf).map_err(io_err)?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n]);
    }
    Ok(digest.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn link_unsupported(e: &std::io::Error) -> bool {
    use std::io::ErrorKind::*;
    matches!(e.kind(), Unsupported | CrossesDevices | PermissionDenied) || matches!(e.raw_os_error(), Some(1 | 5 | 17 | 50))
}

/// The local adapter's `move(from, to)`: link, then unlink (refuses an existing target).
fn local_move(from: &str, to: &str) -> Result<(), OErr> {
    match std::fs::hard_link(from, to) {
        Ok(()) => std::fs::remove_file(from).map_err(io_err),
        Err(e) if link_unsupported(&e) => {
            if std::fs::symlink_metadata(to).is_ok() {
                return Err(code("conflict"));
            }
            std::fs::rename(from, to).map_err(io_err)
        }
        Err(e) => Err(io_err(e)),
    }
}

#[derive(Clone, Copy)]
enum Ref {
    Top(usize),
    Child(usize),
}

struct Run<'a> {
    conn: &'a Connection,
    db_file: &'a str,
    job: Value,
    abort: Arc<AtomicBool>,
    last_progress: Instant,
    remote: Remote,
}

impl Run<'_> {
    fn item(&self, r: Ref) -> &Value {
        match r {
            Ref::Top(i) => &items(&self.job)[i],
            Ref::Child(i) => &items(&self.job)[i]["transfer"]["upload"],
        }
    }

    fn item_mut(&mut self, r: Ref) -> &mut Value {
        match r {
            Ref::Top(i) => &mut items_mut(&mut self.job)[i],
            Ref::Child(i) => &mut items_mut(&mut self.job)[i]["transfer"]["upload"],
        }
    }

    fn s(&self, r: Ref, key: &str) -> Option<String> {
        str_of(self.item(r), key).map(str::to_string)
    }

    fn n(&self, r: Ref, key: &str) -> Option<i64> {
        self.item(r).get(key).and_then(Value::as_i64)
    }

    fn set(&mut self, r: Ref, key: &str, v: Value) {
        self.item_mut(r)[key] = v;
    }

    fn del(&mut self, r: Ref, key: &str) {
        if let Some(o) = self.item_mut(r).as_object_mut() {
            o.remove(key);
        }
    }

    fn target_key(&self, r: Ref) -> String {
        str_of(&self.item(r)["target"], "key").unwrap_or_default().to_string()
    }

    fn source_key(&self, r: Ref) -> Option<String> {
        self.item(r).get("source").and_then(|s| str_of(s, "key")).map(str::to_string)
    }

    fn save(&self) -> Result<(), OErr> {
        persist(self.conn, &self.job)?;
        Ok(())
    }

    fn check_abort(&self) -> Result<(), OErr> {
        if self.abort.load(Ordering::Relaxed) { Err(OErr::Abort) } else { Ok(()) }
    }

    fn progress(&mut self, r: Ref, bytes: i64) -> Result<(), OErr> {
        self.check_abort()?;
        self.set(r, "bytes", json!(bytes));
        if self.last_progress.elapsed().as_millis() > 250 {
            self.last_progress = Instant::now();
            self.save()?;
        }
        Ok(())
    }

    fn hash(&self, key: &str) -> Result<String, OErr> {
        hash_file(key, &self.abort)
    }

    fn source_ref(&self, r: Ref) -> Option<Tgt> {
        self.item(r).get("source").filter(|s| s.is_object()).map(Tgt::of)
    }

    fn target_ref(&self, r: Ref) -> Option<Tgt> {
        self.item(r).get("target").filter(|t| t.is_object()).map(Tgt::of)
    }

    /// `cleanTarget(item)`: Drive ids, NAS relative keys or local absolute keys.
    fn clean_target(&mut self, r: Ref) -> Result<(), OErr> {
        let Some(target) = self.target_ref(r) else { return Ok(()) };
        let key = match target.conn.as_deref() {
            None => local_original_key(&target.key)?,
            Some(DRIVE) => {
                if !dt::valid_file_id(&target.key) {
                    return Err(code("invalid_path"));
                }
                target.key
            }
            Some(_) => nt::normalize_rel(&target.key).map_err(|_| code("invalid_path"))?,
        };
        self.item_mut(r)["target"]["key"] = json!(key);
        Ok(())
    }

    fn card(&self, media_id: i64) -> rusqlite::Result<Option<(String, Option<String>)>> {
        self.conn
            .query_row("SELECT path, deletedAt FROM media WHERE id = ?1", [media_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
    }

    /// `assertCard(db, item, allowTarget)`.
    fn assert_card(&self, r: Ref, allow_target: bool) -> Result<(), OErr> {
        let Some(mid) = self.n(r, "mediaId") else { return Ok(()) };
        let next = self.target_ref(r).map(|t| t.media_path());
        let source_path = self.s(r, "sourcePath");
        match self.card(mid)? {
            Some((path, None))
                if Some(&path) == source_path.as_ref() || (allow_target && Some(&path) == next.as_ref()) =>
            {
                Ok(())
            }
            _ => Err(code("card_changed")),
        }
    }

    /// `assertLinkedCard(db, item)`.
    fn assert_linked_card(&self, r: Ref) -> Result<(), OErr> {
        let mid = self.n(r, "mediaId").unwrap_or_default();
        let next = self.target_ref(r).map(|t| t.media_path());
        match self.card(mid)? {
            Some((path, None)) if Some(&path) == next.as_ref() => Ok(()),
            _ => Err(code("card_changed")),
        }
    }

    fn check_version(&mut self, r: Ref) -> Result<(), OErr> {
        let source = self.source_ref(r).unwrap_or_else(|| Tgt::local(""));
        let current = self.stat_req(&source)?;
        if Some(current.version.as_str()) != self.s(r, "version").as_deref()
            || current.is_dir
            || Some(current.size) != self.n(r, "total")
        {
            return Err(code("source_changed"));
        }
        Ok(())
    }

    /// `linkCard(db, item, object)`: points every card of the moved original at the target.
    fn link_card(&mut self, r: Ref, version: Option<&str>) -> Result<(), OErr> {
        let Some(mid) = self.n(r, "mediaId") else { return Ok(()) };
        self.assert_card(r, true)?;
        let source_path = self.s(r, "sourcePath").unwrap_or_default();
        let target = self.target_ref(r).unwrap_or_else(|| Tgt::local(""));
        let next = target.media_path();
        let base = basename(&target.key);
        let ext = if target.remote() { remote_ext(&base) } else { extname(&base) };
        let inherited = load_inherited_folder_tags_for_media_rows(self.conn, &[json!({ "id": mid, "path": source_path })])?;
        self.assert_card(r, true)?;
        let tx = self.conn.unchecked_transaction()?;
        let linked: Vec<i64> = {
            let mut stmt = tx.prepare("SELECT id FROM media WHERE path = ?1")?;
            let rows = stmt.query_map([&source_path], |row| row.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        if source_path != next {
            for id in linked {
                tx.execute(
                    "UPDATE OR IGNORE verifiedMediaCopies SET path = ?1, availability = 'unknown' WHERE mediaId = ?2 AND path = ?3",
                    params![canonical_copy_path(&next), id, canonical_copy_path(&source_path)],
                )?;
            }
        }
        tx.execute("UPDATE media SET path = ?1, basename = ?2, ext = ?3 WHERE path = ?4", params![next, base, ext, source_path])?;
        for (media_id, tag_id, meta_id) in inherited {
            tx.execute(
                "INSERT OR IGNORE INTO tagsInMedia (mediaId, tagId, metaId) VALUES (?1, ?2, ?3)",
                params![media_id, tag_id, meta_id],
            )?;
        }
        tx.commit()?;
        if let (Some(source), Some(version)) = (self.source_ref(r).filter(|s| s.remote()), version) {
            self.relink_remote_location(r, &source, &target, version)?;
        }
        Ok(())
    }

    fn preceding_move_path(&self, r: Ref, media_id: i64) -> Option<String> {
        let Ref::Top(i) = r else { return None };
        items(&self.job)[..i]
            .iter()
            .rev()
            .find(|p| {
                p.get("mediaId").and_then(Value::as_i64) == Some(media_id)
                    && str_of(p, "state") == Some("completed")
                    && matches!(str_of(p, "kind"), Some("rename" | "move"))
            })
            .and_then(|p| p.get("target").filter(|t| t.is_object()).map(|t| Tgt::of(t).media_path()))
    }

    /// `runItem(db, job, item)`.
    fn run_item(&mut self, r: Ref) -> Result<(), OErr> {
        let kind = self.s(r, "kind").unwrap_or_default();
        if kind == "transfer" {
            self.clean_target(r)?;
            return self.run_transfer(r);
        }
        let moving = matches!(kind.as_str(), "rename" | "move");
        let id = self.s(r, "id").unwrap_or_default();
        let source_conn = self.source_ref(r).and_then(|s| s.conn);
        let target_conn = self.target_ref(r).and_then(|t| t.conn);
        if (source_conn.as_deref() == Some(DRIVE) && kind != "download") || target_conn.as_deref() == Some(DRIVE) {
            if self.source_ref(r).is_some() && self.target_ref(r).is_some() && moving && source_conn != target_conn {
                return Err(code("cross_connection_move"));
            }
            self.assert_card(r, false)?;
            self.clean_target(r)?;
            if let Some(mid) = self.n(r, "mediaId") {
                if self.s(r, "phase").as_deref() == Some("pending") && self.preceding_move_path(r, mid).is_some() {
                    let (_, _, version) = snapshot(self.conn, mid)?;
                    self.set(r, "version", json!(version));
                }
            }
            return self.run_drive(r);
        }
        if self.s(r, "phase").as_deref() == Some("pending") {
            self.clean_target(r)?;
            if let Some(mid) = self.n(r, "mediaId") {
                let (source, path, version) = snapshot(self.conn, mid)?;
                if self.preceding_move_path(r, mid).as_ref() == Some(&path) {
                    self.set(r, "sourcePath", json!(path));
                }
                if self.s(r, "sourcePath").is_some_and(|p| p != path) {
                    return Err(code("card_changed"));
                }
                let src = Tgt::of(&source);
                self.set(r, "source", source);
                self.set(r, "sourcePath", json!(path));
                let info = self.stat_req(&src)?;
                if info.is_dir {
                    return Err(code("invalid_file"));
                }
                if !version.is_empty() && !nt::version_matches(&version, &info.version) {
                    return Err(code("source_changed"));
                }
                if let Some(resume) = self.item(r).get("resume").filter(|v| v.is_object()) {
                    if str_of(resume, "sourceVersion") != Some(info.version.as_str())
                        || resume.get("sourceSize").and_then(Value::as_i64) != Some(info.size)
                    {
                        return Err(code("source_changed"));
                    }
                }
                self.set(r, "version", json!(info.version));
                self.set(r, "total", json!(info.size));
                if moving {
                    let target = self.target_ref(r).unwrap_or_else(|| Tgt::local(""));
                    if target.conn != src.conn {
                        return Err(code("cross_connection_move"));
                    }
                    if kind == "rename" && src.dirname() != target.dirname() {
                        return Err(code("invalid_path"));
                    }
                    if src.key == target.key {
                        self.set(r, "state", json!("skipped"));
                        return self.save();
                    }
                }
            }
            if kind == "upload" {
                if self.item(r).get("readyUpload") != Some(&Value::Bool(true)) {
                    return Err(code("upload_required"));
                }
                let size = self.n(r, "uploadSize").unwrap_or_default();
                self.set(r, "total", json!(size));
                let digest = self.hash(&spool(self.db_file, &id).to_string_lossy())?;
                self.set(r, "digest", json!(digest));
            }
            if let Some(target) = self.target_ref(r) {
                if self.st(&target)?.is_some() {
                    let conflict = self.s(r, "conflict").unwrap_or_default();
                    if conflict == "skip" {
                        let local_copy = self.source_ref(r).is_some_and(|s| !s.remote())
                            && self.item(r).get("localLink") == Some(&Value::Bool(false));
                        if matches!(kind.as_str(), "download" | "upload") || local_copy {
                            let stage = target.sibling(&format!(".mediachips-{id}.part"));
                            if self.st(&stage)?.is_some() {
                                self.remove_t(&stage)?;
                            }
                        }
                        self.set(r, "state", json!("skipped"));
                        return self.save();
                    }
                    if conflict != "keep-both" {
                        return Err(code("conflict"));
                    }
                    let ext = if kind == "mkdir" { String::new() } else { extname(&target.key) };
                    let stem = target.key[..target.key.len() - ext.len()].to_string();
                    let mut found = None;
                    for n in 1..=10000 {
                        let candidate = target.with_key(format!("{stem} ({n}){ext}"));
                        if self.st(&candidate)?.is_none() {
                            found = Some(candidate.key);
                            break;
                        }
                    }
                    let Some(key) = found else { return Err(code("conflict")) };
                    self.item_mut(r)["target"]["key"] = json!(key);
                }
                // Do not publish into another card's location, even when its original is missing.
                if moving {
                    let next = self.target_ref(r).map(|t| t.media_path()).unwrap_or_default();
                    let taken: Option<i64> =
                        self.conn.query_row("SELECT id FROM media WHERE path = ?1 LIMIT 1", [&next], |row| row.get(0)).optional()?;
                    if taken.is_some() {
                        return Err(code("conflict"));
                    }
                }
            }
            self.set(r, "phase", json!("prepared"));
            self.save()?;
        }
        let phase = self.s(r, "phase").unwrap_or_default();
        self.assert_card(r, matches!(phase.as_str(), "published" | "linked" | "removed") && moving)?;
        let source = self.source_ref(r);
        let target = self.target_ref(r);
        let remote_source = source.as_ref().is_some_and(|s| s.remote());
        if moving && !remote_source && self.item(r).get("localLink").is_none() {
            let same = volume(&self.source_key(r).unwrap_or_default()) == volume(&dirname(&self.target_key(r)));
            self.set(r, "localLink", json!(same));
            self.save()?;
        }
        let source = source.unwrap_or_else(|| Tgt::local(""));
        let target = target.unwrap_or_else(|| Tgt::local(""));
        let source_key = source.key.clone();
        let target_key = target.key.clone();
        if kind == "delete" {
            if self.s(r, "phase").as_deref() == Some("prepared") {
                self.check_version(r)?;
                self.set(r, "phase", json!("mutating"));
                self.save()?;
            }
            if self.st(&source)?.is_some() {
                self.check_version(r)?;
                self.assert_card(r, false)?;
                if Some(self.stat_req(&source)?.version) != self.s(r, "version") {
                    return Err(code("source_changed"));
                }
                self.remove_t(&source)?;
            }
            // Deleting bytes never trashes/purges the card.
            self.conn.execute("UPDATE verifiedMediaCopies SET availability = 'unavailable' WHERE path = ?1", [source.media_path()])?;
            if let Some(conn) = source.conn.as_deref() {
                self.conn.execute(
                    "UPDATE mediaLocations SET availability = 'unavailable' WHERE connectionId = ?1 AND resourceKey = ?2",
                    params![conn, source_key],
                )?;
            }
            self.set(r, "phase", json!("removed"));
            self.save()?;
        } else if kind == "mkdir" {
            if self.s(r, "phase").as_deref() == Some("prepared") {
                self.set(r, "phase", json!("mutating"));
                self.save()?;
                self.mkdir_t(&target)?;
            }
            if !self.stat_req(&target)?.is_dir {
                return Err(code("conflict"));
            }
            self.set(r, "phase", json!("published"));
            self.save()?;
        } else if moving && remote_source {
            // NAS moves stay on their connection: the transport renames, a hash proves the result.
            if matches!(self.s(r, "phase").as_deref(), Some("prepared" | "mutating")) {
                let from = self.st(&source)?;
                let to = self.st(&target)?;
                if from.is_some() {
                    self.check_version(r)?;
                    if to.is_some() {
                        return Err(code("conflict"));
                    }
                    if self.s(r, "digest").is_none() {
                        let digest = self.hash_t(&source)?;
                        self.check_version(r)?;
                        self.set(r, "digest", json!(digest));
                        self.save()?;
                    }
                    self.set(r, "phase", json!("mutating"));
                    self.save()?;
                    self.assert_card(r, false)?;
                    if Some(self.stat_req(&source)?.version) != self.s(r, "version") {
                        return Err(code("source_changed"));
                    }
                    self.move_t(&source, &target)?;
                } else {
                    let digest = self.s(r, "digest");
                    let ok = match (&to, &digest) {
                        (Some(t), Some(d)) => Some(t.size) == self.n(r, "total") && self.hash_t(&target)? == *d,
                        _ => false,
                    };
                    if !ok {
                        return Err(code("ambiguous_result"));
                    }
                }
                self.set(r, "phase", json!("published"));
                self.save()?;
            }
            let published = self.stat_req(&target)?;
            let digest = self.s(r, "digest");
            if digest.is_none() || Some(published.size) != self.n(r, "total") || Some(self.hash_t(&target)?) != digest {
                return Err(code("source_changed"));
            }
            if self.s(r, "phase").as_deref() == Some("published") {
                self.link_card(r, Some(&published.version))?;
                self.set(r, "phase", json!("linked"));
                self.save()?;
            }
        } else if moving && self.item(r).get("localLink") == Some(&Value::Bool(true)) {
            // Same-volume moves publish a hard link to the complete original.
            let expected = link_identity(&self.s(r, "version").unwrap_or_default());
            let source = maybe_stat(&source_key)?;
            let mut target = maybe_stat(&target_key)?;
            let phase = self.s(r, "phase").unwrap_or_default();
            if source.as_ref().is_some_and(|s| link_identity(&s.version) != expected) {
                return Err(code("source_changed"));
            }
            if target.is_some() && phase == "prepared" {
                return Err(code("conflict"));
            }
            if target.as_ref().is_some_and(|t| link_identity(&t.version) != expected) {
                return Err(code(if matches!(phase.as_str(), "published" | "linked" | "removed") { "source_changed" } else { "conflict" }));
            }
            if target.is_none() {
                self.check_version(r)?;
                self.set(r, "phase", json!("mutating"));
                self.save()?;
                self.assert_card(r, false)?;
                if let Err(e) = std::fs::hard_link(&source_key, &target_key) {
                    if link_unsupported(&e) {
                        self.set(r, "localLink", json!(false));
                        self.set(r, "phase", json!("prepared"));
                        self.save()?;
                        return self.run_item(r);
                    }
                    return Err(io_err(e));
                }
                target = Some(stat(&target_key)?);
            }
            if target.as_ref().map(|t| link_identity(&t.version)) != Some(expected.clone()) {
                return Err(code("source_changed"));
            }
            let source = maybe_stat(&source_key)?;
            if let Some(s) = &source {
                if link_identity(&s.version) != expected {
                    return Err(code("source_changed"));
                }
                self.set(r, "version", json!(s.version));
            }
            if !matches!(self.s(r, "phase").as_deref(), Some("linked" | "removed")) {
                self.set(r, "phase", json!("published"));
                self.save()?;
                self.link_card(r, None)?;
                self.set(r, "phase", json!("linked"));
                self.save()?;
            }
            if source.is_some() {
                if link_identity(&stat(&target_key)?.version) != expected {
                    return Err(code("source_changed"));
                }
                self.check_version(r)?;
                self.assert_linked_card(r)?;
                self.check_abort()?;
                std::fs::remove_file(&source_key).map_err(io_err)?;
            }
            self.set(r, "phase", json!("removed"));
            self.save()?;
        } else {
            // Copies publish only from a verified, uniquely owned staging file.
            let stage = target.sibling(&format!(".mediachips-{id}.part"));
            let has_source = self.item(r).get("source").is_some();
            if self.s(r, "phase").as_deref() == Some("prepared") {
                if has_source {
                    self.check_version(r)?;
                }
                let from = if has_source { source.clone() } else { Tgt::local(spool(self.db_file, &id).to_string_lossy()) };
                let expected = if has_source { self.s(r, "version") } else { None };
                let digest = self.copy_to_stage(r, &from, &stage, expected)?;
                if has_source {
                    self.check_version(r)?;
                }
                if !has_source && self.s(r, "digest").is_some_and(|d| d != digest) {
                    return Err(code("size_mismatch"));
                }
                if Some(self.hash_t(&stage)?) != Some(digest.clone()) {
                    return Err(code("size_mismatch"));
                }
                self.set(r, "digest", json!(digest));
                self.del(r, "resume");
                self.set(r, "phase", json!("mutating"));
                self.save()?;
            }
            let total = self.n(r, "total");
            let digest = self.s(r, "digest");
            if self.s(r, "phase").as_deref() == Some("mutating") {
                if let Some(t) = self.st(&target)? {
                    if stage.remote() && self.st(&stage)?.is_some() {
                        return Err(code("conflict"));
                    }
                    if t.is_dir || Some(t.size) != total || Some(self.hash_t(&target)?) != digest {
                        return Err(code("conflict"));
                    }
                } else {
                    if Some(self.stat_req(&stage)?.size) != total || Some(self.hash_t(&stage)?) != digest {
                        return Err(code("size_mismatch"));
                    }
                    self.assert_card(r, false)?;
                    self.move_t(&stage, &target)?;
                }
                self.set(r, "phase", json!("published"));
                self.save()?;
            }
            if moving {
                let published = stat(&target_key)?;
                if published.is_dir || Some(published.size) != total || Some(self.hash(&target_key)?) != digest {
                    return Err(code("source_changed"));
                }
                if self.s(r, "phase").as_deref() == Some("published") {
                    self.link_card(r, None)?;
                    self.set(r, "phase", json!("linked"));
                    self.save()?;
                }
                // The card already points to a complete target. A failed unlink is retryable.
                if maybe_stat(&source_key)?.is_some() {
                    let before = stat(&target_key)?;
                    if Some(before.size) != total
                        || Some(self.hash(&target_key)?) != digest
                        || stat(&target_key)?.version != before.version
                    {
                        return Err(code("source_changed"));
                    }
                    self.check_version(r)?;
                    self.assert_linked_card(r)?;
                    std::fs::remove_file(&source_key).map_err(io_err)?;
                }
                self.set(r, "phase", json!("removed"));
                self.save()?;
            }
            if self.st(&stage)?.is_some() {
                self.remove_t(&stage)?;
            }
        }
        self.set(r, "state", json!("completed"));
        let total = self.item(r).get("total").cloned().unwrap_or(json!(0));
        self.set(r, "bytes", total);
        self.del(r, "error");
        self.save()?;
        if kind == "upload" {
            let _ = std::fs::remove_file(spool(self.db_file, &id));
        }
        Ok(())
    }

    /// `runOriginalTransfer`: copy to a spool, upload it as a child item, verify and link.
    /// Source and destination may be local, NAS or Google Drive originals.
    fn run_transfer(&mut self, r: Ref) -> Result<(), OErr> {
        let Ref::Top(i) = r else { return Err(code("operation_failed")) };
        let child = Ref::Child(i);
        let mid = self.n(r, "mediaId").unwrap_or_default();
        let source = self.source_ref(r).ok_or_else(|| code("operation_failed"))?;
        let remove_source = self.item(r).get("removeSource") == Some(&Value::Bool(true));
        let destination_ref = |run: &Self| -> Tgt { Tgt::of(&run.item(r)["transfer"]["destination"]) };
        let assert_card = |run: &Self| -> Result<(), OErr> {
            run.check_abort()?;
            let expected = if remove_source && matches!(run.s(r, "phase").as_deref(), Some("linked" | "removed")) {
                Some(destination_ref(run).media_path())
            } else {
                run.s(r, "sourcePath")
            };
            match run.card(mid)? {
                Some((path, None)) if Some(&path) == expected.as_ref() => Ok(()),
                _ => Err(code("card_changed")),
            }
        };
        assert_card(self)?;
        if self.target_ref(r).is_some_and(|t| t.conn == source.conn && t.key == source.key) {
            return Err(code("invalid_path"));
        }
        if self.s(r, "phase").as_deref() == Some("pending") {
            if source.conn.as_deref() == Some(DRIVE) {
                let cfg = crate::controllers::cloud_drive::drive_config();
                let file = self.drive_stat(&cfg, &source.key)?.ok_or_else(|| code("not_found"))?;
                if file.mime_type.starts_with("application/vnd.google-apps.") {
                    return Err(code("invalid_file"));
                }
            }
            let original = self.stat_req(&source)?;
            if original.is_dir || original.version.is_empty() || original.size < 0 || original.size > 9_007_199_254_740_991 {
                return Err(code("invalid_file"));
            }
            if self.item(r).get("transfer").is_some() {
                if Some(&original.version) != self.s(r, "version").as_ref() || Some(original.size) != self.n(r, "total") {
                    return Err(code("source_changed"));
                }
            } else {
                if self.s(r, "version").is_some_and(|v| !v.is_empty() && !nt::version_matches(&v, &original.version)) {
                    return Err(code("source_changed"));
                }
                self.set(r, "version", json!(original.version));
                self.set(r, "total", json!(original.size));
                let total = original.size;
                let upload = json!({
                    "id": random_uuid(), "kind": "upload", "target": self.item(r)["target"].clone(),
                    "conflict": self.item(r)["conflict"].clone(), "uploadSize": total,
                    "state": "pending", "phase": "pending", "bytes": 0, "total": total,
                });
                self.set(r, "transfer", json!({ "upload": upload }));
                self.save()?;
            }
            let filename = spool(self.db_file, &self.s(child, "id").unwrap_or_default());
            if let Some(parent) = filename.parent() {
                std::fs::create_dir_all(parent).map_err(io_err)?;
            }
            if remove_source && !self.writable(&source) {
                return Err(code("read_only"));
            }
            let filename_s = filename.to_string_lossy().into_owned();
            if filename.exists() {
                // The rename may have committed immediately before the process stopped.
                let size = std::fs::metadata(&filename).map_err(io_err)?.len() as i64;
                let sha = self.hash(&filename_s)?;
                if Some(size) != self.n(r, "total") || self.s(r, "digest").is_some_and(|d| d != sha) {
                    return Err(code("size_mismatch"));
                }
                self.set(r, "digest", json!(sha));
            } else {
                let temporary = Tgt::local(format!("{filename_s}.part"));
                let expected = self.s(r, "version");
                let sha = self.copy_to_stage(r, &source, &temporary, expected)?;
                if self.s(r, "digest").is_some_and(|d| d != sha) {
                    return Err(code("size_mismatch"));
                }
                self.set(r, "digest", json!(sha));
                assert_card(self)?;
                std::fs::rename(&temporary.key, &filename).map_err(io_err)?;
            }
            self.del(r, "resume");
            self.set(child, "readyUpload", json!(true));
            self.set(r, "phase", json!("prepared"));
            self.save()?;
        }
        // `hashCopy` of a reference, checked against the journaled size, digest and version.
        let verify = |run: &mut Self, t: &Tgt, check_version: bool| -> Result<Stat, OErr> {
            let file = run.stat_req(t)?;
            assert_card(run)?;
            let sha = run.hash_t(t)?;
            assert_card(run)?;
            let version_ok = !check_version || Some(&file.version) == run.s(r, "version").as_ref();
            if file.is_dir || !version_ok || Some(file.size) != run.n(r, "total") || Some(sha) != run.s(r, "digest") {
                return Err(code("source_changed"));
            }
            Ok(file)
        };
        if self.s(r, "phase").as_deref() == Some("prepared") {
            verify(self, &source, true)?;
            let target = self.target_ref(child).ok_or_else(|| code("operation_failed"))?;
            if !self.writable(&target) {
                return Err(code("read_only"));
            }
            let conflict = self.item(r)["conflict"].clone();
            self.set(child, "conflict", conflict);
            self.run_item(child)?;
            if self.s(child, "state").as_deref() == Some("skipped") {
                self.set(r, "state", json!("skipped"));
                self.save()?;
                let _ = std::fs::remove_file(spool(self.db_file, &self.s(child, "id").unwrap_or_default()));
                return Ok(());
            }
            let destination = if target.conn.as_deref() == Some(DRIVE) {
                let drive = &self.item(child)["drive"];
                json!({ "connectionId": DRIVE, "key": drive.get("fileId").cloned().unwrap_or(Value::Null),
                    "name": drive.get("name").cloned().unwrap_or(Value::Null) })
            } else {
                self.item(child)["target"].clone()
            };
            self.item_mut(r)["transfer"]["destination"] = destination;
            self.set(r, "phase", json!("published"));
            self.save()?;
        }
        let destination = destination_ref(self);
        let verify_destination = |run: &mut Self| -> Result<Stat, OErr> {
            let file = verify(run, &destination, false)?;
            let pinned = run.item(r)["transfer"].get("destinationVersion").and_then(Value::as_str).map(str::to_string);
            if pinned.is_some_and(|v| v != file.version) {
                return Err(code("source_changed"));
            }
            Ok(file)
        };
        let published = verify_destination(self)?;
        if self.s(r, "phase").as_deref() == Some("published") {
            let original = verify(self, &source, true)?;
            let source_path = self.s(r, "sourcePath").unwrap_or_default();
            let inherited = if remove_source {
                load_inherited_folder_tags_for_media_rows(self.conn, &[json!({ "id": mid, "path": source_path })])?
            } else {
                Vec::new()
            };
            // Re-reading a large source can take minutes after the destination hash.
            // Do not register that hash if the destination changed in the meantime.
            let current = self.stat_req(&destination)?;
            if current.is_dir || current.version != published.version || current.size != published.size {
                return Err(code("source_changed"));
            }
            assert_card(self)?;
            let digest = self.s(r, "digest").unwrap_or_default();
            let tx = self.conn.unchecked_transaction()?;
            let now = crate::timestamps::now_iso(&tx)?;
            let retain = |t: &Tgt, file: &Stat| -> rusqlite::Result<String> {
                let copy_path = t.media_path();
                let previous: Option<String> = tx
                    .query_row(
                        "SELECT id FROM verifiedMediaCopies WHERE mediaId = ?1 AND path = ?2",
                        params![mid, copy_path],
                        |row| row.get(0),
                    )
                    .optional()?;
                let id = previous.unwrap_or_else(random_uuid);
                tx.execute(
                    "INSERT INTO verifiedMediaCopies (id, mediaId, path, version, sha256, oshash, verificationMethod, size, contentType, availability, verifiedAt)
                     VALUES (?1, ?2, ?3, ?4, ?5, NULL, 'sha256', ?6, ?7, 'available', ?8)
                     ON CONFLICT(mediaId, path) DO UPDATE SET mediaId = excluded.mediaId, path = excluded.path, version = excluded.version,
                       sha256 = excluded.sha256, oshash = NULL, verificationMethod = 'sha256', size = excluded.size,
                       contentType = excluded.contentType, availability = 'available', verifiedAt = excluded.verifiedAt",
                    params![id, mid, copy_path, file.version, digest, file.size, file.content_type, now],
                )?;
                if let Some(conn) = t.conn.as_deref() {
                    let location: Option<String> = tx
                        .query_row(
                            "SELECT id FROM mediaLocations WHERE mediaId = ?1 AND connectionId = ?2 AND resourceKey = ?3",
                            params![mid, conn, t.key],
                            |row| row.get(0),
                        )
                        .optional()?;
                    match location {
                        Some(lid) => tx.execute(
                            "UPDATE mediaLocations SET mediaId = ?1, connectionId = ?2, resourceKey = ?3, version = ?4, availability = 'available', lastVerifiedAt = ?5 WHERE id = ?6",
                            params![mid, conn, t.key, file.version, now, lid],
                        )?,
                        None => tx.execute(
                            "INSERT INTO mediaLocations (id, mediaId, connectionId, resourceKey, version, availability, lastVerifiedAt) VALUES (?1, ?2, ?3, ?4, ?5, 'available', ?6)",
                            params![random_uuid(), mid, conn, t.key, file.version, now],
                        )?,
                    };
                }
                Ok(id)
            };
            let old_id = retain(&source, &original)?;
            let new_id = retain(&destination, &published)?;
            if remove_source {
                let name = self.item(r)["transfer"]["destination"]
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|n| !n.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| basename(&destination.key));
                let ext = if destination.remote() { remote_ext(&name) } else { extname(&name) };
                tx.execute(
                    "UPDATE media SET path = ?1, basename = ?2, ext = ?3 WHERE id = ?4",
                    params![destination.media_path(), name, ext, mid],
                )?;
                for (media_id, tag_id, meta_id) in inherited {
                    tx.execute(
                        "INSERT OR IGNORE INTO tagsInMedia (mediaId, tagId, metaId) VALUES (?1, ?2, ?3)",
                        params![media_id, tag_id, meta_id],
                    )?;
                }
                tx.execute(
                    "UPDATE mediaCopyPreferences SET copyId = ?1 WHERE mediaId = ?2 AND copyId = ?3",
                    params![new_id, mid, old_id],
                )?;
            }
            // The link and its journal checkpoint commit together.
            self.item_mut(r)["transfer"]["destinationVersion"] = json!(published.version);
            self.set(r, "phase", json!("linked"));
            persist(&tx, &self.job)?;
            tx.commit()?;
        }
        if remove_source && self.s(r, "phase").as_deref() == Some("linked") {
            verify_destination(self)?;
            if self.st(&source)?.is_some() {
                if !self.writable(&source) {
                    return Err(code("read_only"));
                }
                verify(self, &source, true)?;
                verify_destination(self)?;
                assert_card(self)?;
                if source.conn.as_deref() == Some(DRIVE) {
                    let cfg = crate::controllers::cloud_drive::drive_config();
                    let file = self.drive_stat(&cfg, &source.key)?.ok_or_else(|| code("not_found"))?;
                    if Some(file.version()) != self.s(r, "version") {
                        return Err(code("source_changed"));
                    }
                    self.drive_call(dt::remove(&cfg, &source.key, file.etag.as_deref()))?;
                } else {
                    if Some(self.stat_req(&source)?.version) != self.s(r, "version") {
                        return Err(code("source_changed"));
                    }
                    self.remove_t(&source)?;
                }
            }
            assert_card(self)?;
            let tx = self.conn.unchecked_transaction()?;
            tx.execute("UPDATE verifiedMediaCopies SET availability = 'unavailable' WHERE path = ?1", [source.media_path()])?;
            if let Some(conn) = source.conn.as_deref() {
                tx.execute(
                    "UPDATE mediaLocations SET availability = 'unavailable' WHERE connectionId = ?1 AND resourceKey = ?2",
                    params![conn, source.key],
                )?;
            }
            self.set(r, "phase", json!("removed"));
            persist(&tx, &self.job)?;
            tx.commit()?;
        }
        self.set(r, "state", json!("completed"));
        let total = self.item(r).get("total").cloned().unwrap_or(json!(0));
        self.set(r, "bytes", total);
        self.del(r, "error");
        self.save()?;
        let _ = std::fs::remove_file(spool(self.db_file, &self.s(child, "id").unwrap_or_default()));
        Ok(())
    }
}

/// Starts the library's worker unless one is already running (`service.tick`).
fn kick(db_file: &str) {
    let ident = identity(db_file);
    {
        let Ok(mut s) = state().lock() else { return };
        if s.active.contains_key(&ident) {
            return;
        }
        s.active.insert(ident.clone(), None);
    }
    let db_file = db_file.to_string();
    std::thread::spawn(move || worker_loop(&db_file, &ident));
}

fn worker_loop(db_file: &str, ident: &str) {
    let release = || {
        if let Ok(mut s) = state().lock() {
            s.active.remove(ident);
        }
    };
    let conn = match db::open_rw(db_file) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("original-operations: {e}");
            return release();
        }
    };
    if let Err(e) = initialize(&conn, db_file, ident) {
        eprintln!("original-operations: {e}");
    }
    loop {
        let next = {
            let Ok(mut s) = state().lock() else { return };
            let job = read_jobs(&conn).ok().and_then(|jobs| jobs.into_iter().find(|j| str_of(j, "state") == Some("queued")));
            match job {
                Some(job) => {
                    let flag = Arc::new(AtomicBool::new(false));
                    let id = str_of(&job, "id").unwrap_or_default().to_string();
                    s.active.insert(ident.to_string(), Some((id, flag.clone())));
                    Some((job, flag))
                }
                None => {
                    s.active.remove(ident);
                    None
                }
            }
        };
        let Some((job, flag)) = next else { return };
        run_job(&conn, db_file, job, flag);
        if let Ok(mut s) = state().lock() {
            s.active.insert(ident.to_string(), None);
        }
    }
}

/// `tickWork()` for one queued job.
fn run_job(conn: &Connection, db_file: &str, job: Value, abort: Arc<AtomicBool>) {
    let mut run = Run { conn, db_file, job, abort, last_progress: Instant::now(), remote: Remote::default() };
    run.job["state"] = json!("running");
    let _ = run.save();
    let count = items(&run.job).len();
    for i in 0..count {
        if terminal(&items(&run.job)[i]) {
            continue;
        }
        run.set(Ref::Top(i), "state", json!("running"));
        let _ = run.save();
        match run.run_item(Ref::Top(i)) {
            Ok(()) => {
                let item = &items(&run.job)[i];
                if str_of(item, "kind") == Some("upload") && terminal(item) {
                    let _ = std::fs::remove_file(spool(db_file, str_of(item, "id").unwrap_or_default()));
                }
            }
            Err(e) => {
                let c = if run.abort.load(Ordering::Relaxed) {
                    "cancelled".to_string()
                } else {
                    match e {
                        OErr::Abort => "cancelled".to_string(),
                        OErr::Code(c) => c,
                    }
                };
                run.set(Ref::Top(i), "state", json!("failed"));
                run.set(Ref::Top(i), "error", json!(c));
                let _ = run.save();
                break;
            }
        }
        if run.abort.load(Ordering::Relaxed) {
            break;
        }
    }
    let done = items(&run.job).iter().all(terminal);
    run.job["state"] = json!(if done { "completed" } else { "failed" });
    let _ = run.save();
}

// ---------------------------------------------------------------------------
// Service operations
// ---------------------------------------------------------------------------

/// `connectionVersion(db, id)`.
fn connection_version(conn: &Connection, id: &str) -> Result<String, OpError> {
    let row: Option<(String, Option<String>)> = conn
        .query_row("SELECT config, credentialRef FROM sourceConnections WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    let (config, credential) = row.ok_or_else(|| err("not_found", 404))?;
    Ok(sha256_hex(format!("{config}\n{}", credential.as_deref().unwrap_or("null")).as_bytes()))
}

fn create(conn: &Connection, db_file: &str, ident: &str, parsed: Vec<Map<String, Value>>) -> Result<Value, OpError> {
    initialize(conn, db_file, ident)?;
    if parsed.iter().any(|i| i.get("target").and_then(|t| str_of(t, "connectionId")) == Some(DRIVE)) {
        crate::controllers::cloud_drive::ensure_drive_connection(conn).map_err(|e| {
            err(e.code.as_deref().unwrap_or("operation_failed"), e.status.unwrap_or(500))
        })?;
    }
    let awaiting = parsed.iter().any(|i| i.get("kind").and_then(Value::as_str) == Some("upload"));
    let mut job_items = Vec::with_capacity(parsed.len());
    for mut item in parsed {
        let total = item.get("uploadSize").and_then(Value::as_i64).unwrap_or(0);
        item.insert("id".into(), json!(random_uuid()));
        item.insert("state".into(), json!("pending"));
        item.insert("phase".into(), json!("pending"));
        item.insert("bytes".into(), json!(0));
        item.insert("total".into(), json!(total));
        job_items.push(Value::Object(item));
    }
    // Capture identity at submission; queued operations cannot silently act on a relinked card.
    for item in job_items.iter_mut() {
        if let Some(mid) = item.get("mediaId").and_then(Value::as_i64) {
            let (source, path, version) = snapshot(conn, mid)?;
            item["sourcePath"] = json!(path);
            item["source"] = source;
            item["version"] = json!(version);
        }
    }
    let mut ids: Vec<String> = Vec::new();
    for item in &job_items {
        for side in ["source", "target"] {
            if let Some(c) = item.get(side).and_then(|s| str_of(s, "connectionId")) {
                if !ids.iter().any(|x| x == c) {
                    ids.push(c.to_string());
                }
            }
        }
    }
    let mut versions = Map::new();
    for id in ids {
        let v = connection_version(conn, &id)?;
        versions.insert(id, json!(v));
    }
    let job = json!({
        "id": random_uuid(),
        "createdAt": crate::timestamps::now_iso(conn)?,
        "state": if awaiting { "awaiting_upload" } else { "queued" },
        "items": job_items,
        "connectionVersions": versions,
    });
    persist(conn, &job)?;
    Ok(public_job(&job))
}

fn retry(conn: &Connection, db_file: &str, ident: &str, id: &str, conflict: Option<String>) -> Result<Value, OpError> {
    initialize(conn, db_file, ident)?;
    let mut job = load(conn, id)?;
    if !matches!(str_of(&job, "state"), Some("failed" | "interrupted")) {
        return Err(src("conflict"));
    }
    for item in items_mut(&mut job).iter_mut().filter(|i| !terminal(i)) {
        // A refused publication has not changed the original: re-plan only those destinations.
        let refused = str_of(item, "error") == Some("conflict") && conflict.is_some();
        let replan = |v: &Value| matches!(str_of(v, "phase"), Some("prepared" | "mutating"));
        if refused && item.get("transfer").is_some() {
            let child = &mut item["transfer"]["upload"];
            if child.get("drive").is_none() && replan(child) {
                child["phase"] = json!("pending");
            }
        } else if refused && item.get("drive").is_none() && replan(item) {
            item["phase"] = json!("pending");
        }
        item["state"] = json!("pending");
        if let Some(o) = item.as_object_mut() {
            o.remove("error");
        }
        if let Some(c) = &conflict {
            item["conflict"] = json!(c);
        }
    }
    job["state"] = json!(if uploads_ready(&job) { "queued" } else { "awaiting_upload" });
    persist(conn, &job)?;
    Ok(public_job(&job))
}

fn cancel(conn: &Connection, ident: &str, id: &str) -> Result<Value, OpError> {
    let mut job = load(conn, id)?;
    match str_of(&job, "state") {
        Some("running") => {
            if let Ok(s) = state().lock() {
                if let Some(Some((running, flag))) = s.active.get(ident) {
                    if running == id {
                        flag.store(true, Ordering::Relaxed);
                    }
                }
            }
        }
        Some("queued") => {
            job["state"] = json!("interrupted");
            persist(conn, &job)?;
        }
        _ => {}
    }
    Ok(json!({ "ok": true }))
}

/// `GET /destinations`: local plus every NAS connection (Drive is not ported).
fn destinations(conn: &Connection) -> Result<Value, OpError> {
    let mut out = vec![json!({ "id": "local", "provider": "local", "name": "", "writable": true })];
    let mut stmt = conn.prepare("SELECT id, provider, config FROM sourceConnections ORDER BY rowid")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (id, provider, config) in rows.into_iter().filter(|r| r.1 == "nas") {
        let parsed: Value = serde_json::from_str(&config).map_err(|_| err("operation_failed", 500))?;
        let name = match parsed.get("name") {
            None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::Bool(true)) => "true".into(),
            Some(Value::Array(_)) | Some(Value::Object(_)) => "[object Object]".into(),
        };
        out.push(json!({ "id": id, "provider": provider, "name": name, "writable": true }));
    }
    let drive = crate::controllers::cloud_drive::service_status(&crate::controllers::cloud_drive::drive_config());
    if drive.get("authenticated").and_then(Value::as_bool) == Some(true) {
        let writable = drive.get("capabilities").and_then(|c| c.get("move")).and_then(Value::as_bool).unwrap_or(false);
        out.push(json!({ "id": DRIVE, "provider": "gdrive", "name": "", "writable": writable }));
    }
    Ok(Value::Array(out))
}

/// `GET /media/:id`.
fn media_info(conn: &Connection, media_id: i64) -> Result<Value, OpError> {
    let r = resolve_media_location(conn, media_id)?;
    let (name, writable, source) = match r.provider.as_str() {
        "local" => (basename(&r.path), !r.path.contains("://") && !r.path.contains("!/"), json!({ "key": r.path })),
        provider => {
            let name = if provider == "nas" {
                r.resource_key.rsplit('/').next().unwrap_or_default().to_string()
            } else {
                r.basename.clone().filter(|s| !s.is_empty()).or_else(|| r.name.clone().filter(|s| !s.is_empty())).unwrap_or_default()
            };
            (name, provider == "nas", json!({ "connectionId": r.connection_id, "key": r.resource_key }))
        }
    };
    let (mut name, mut writable, mut parent_key) = (name, writable, None::<String>);
    if r.provider == "gdrive" {
        let config = crate::controllers::cloud_drive::drive_config();
        let status = crate::controllers::cloud_drive::service_status(&config);
        writable = status.get("capabilities").and_then(|c| c.get("move")).and_then(Value::as_bool).unwrap_or(false);
        match tokio::runtime::Handle::current().block_on(crate::services::drive_transport::get_file_meta(&config, &r.resource_key)) {
            Ok(file) => {
                parent_key = Some(file.parents.as_ref().and_then(|p| p.first().cloned()).unwrap_or_else(|| "root".into()));
                name = file.name;
            }
            Err(_) => writable = false,
        }
    }
    let mut out = Map::new();
    out.insert("provider".into(), json!(r.provider));
    out.insert("path".into(), json!(r.path));
    out.insert("name".into(), json!(name));
    out.insert("ext".into(), json!(r.ext));
    if let Some(p) = parent_key {
        out.insert("parentKey".into(), json!(p));
    }
    out.insert("source".into(), source);
    out.insert("writable".into(), json!(writable));
    Ok(Value::Object(out))
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

async fn run(
    q: Query_,
    status: StatusCode,
    wake: bool,
    f: impl FnOnce(&Connection, &str, &str) -> Result<Value, OpError> + Send + 'static,
) -> Response {
    let path = db_path(&q);
    let res = blocking(move || {
        let conn = open(&path)?;
        let ident = identity(&path);
        let out = f(&conn, &path, &ident)?;
        if wake {
            kick(&path);
        }
        Ok(out)
    })
    .await;
    reply(status, res)
}

pub async fn get_destinations(Query(q): Query<Query_>) -> Response {
    run(q, StatusCode::OK, false, |c, _, _| destinations(c)).await
}

pub async fn get_media(Query(q): Query<Query_>, AxPath(id): AxPath<String>) -> Response {
    let n = js_string_to_number(&id).unwrap_or(f64::NAN);
    if !(n.is_finite() && n.fract() == 0.0 && n > 0.0) {
        return reply(StatusCode::OK, Err(zod()));
    }
    run(q, StatusCode::OK, false, move |c, _, _| media_info(c, n as i64)).await
}

pub async fn list_jobs(Query(q): Query<Query_>) -> Response {
    run(q, StatusCode::OK, true, |c, path, ident| {
        initialize(c, path, ident)?;
        Ok(Value::Array(read_jobs(c)?.iter().map(public_job).collect()))
    })
    .await
}

pub async fn get_job(Query(q): Query<Query_>, AxPath(id): AxPath<String>) -> Response {
    let id = match uuid_param(&id) {
        Ok(v) => v,
        Err(e) => return reply(StatusCode::OK, Err(e)),
    };
    run(q, StatusCode::OK, false, move |c, path, ident| {
        initialize(c, path, ident)?;
        Ok(public_job(&load(c, &id)?))
    })
    .await
}

pub async fn create_job(Query(q): Query<Query_>, body: Bytes) -> Response {
    let parsed_body = if body.is_empty() { None } else { serde_json::from_slice::<Value>(&body).ok() };
    let parsed = match parse_batch(parsed_body.as_ref()) {
        Ok(p) => p,
        Err(e) => return reply(StatusCode::OK, Err(e)),
    };
    run(q, StatusCode::ACCEPTED, true, move |c, path, ident| create(c, path, ident, parsed)).await
}

pub async fn retry_job(Query(q): Query<Query_>, AxPath(id): AxPath<String>, body: Bytes) -> Response {
    let parsed = (|| -> Result<(String, Option<String>), OpError> {
        let id = uuid_param(&id)?;
        let body: Option<Value> = if body.is_empty() { None } else { serde_json::from_slice(&body).ok() };
        let conflict = match body.as_ref().and_then(|b| b.as_object()).and_then(|o| o.get("conflict")) {
            None => None,
            Some(Value::String(s)) if matches!(s.as_str(), "fail" | "skip" | "keep-both") => Some(s.clone()),
            Some(_) => return Err(zod()),
        };
        Ok((id, conflict))
    })();
    let (id, conflict) = match parsed {
        Ok(v) => v,
        Err(e) => return reply(StatusCode::OK, Err(e)),
    };
    run(q, StatusCode::ACCEPTED, true, move |c, path, ident| retry(c, path, ident, &id, conflict)).await
}

pub async fn cancel_job(Query(q): Query<Query_>, AxPath(id): AxPath<String>) -> Response {
    let id = match uuid_param(&id) {
        Ok(v) => v,
        Err(e) => return reply(StatusCode::OK, Err(e)),
    };
    run(q, StatusCode::OK, false, move |c, _, ident| cancel(c, ident, &id)).await
}

/// `PUT /jobs/:id/uploads/:itemId`: streams the raw body into the item's spool.
pub async fn upload_item(Query(q): Query<Query_>, AxPath((id, item_id)): AxPath<(String, String)>, body: Body) -> Response {
    let (id, item_id) = match (uuid_param(&id), uuid_param(&item_id)) {
        (Ok(a), Ok(b)) => (a, b),
        _ => return reply(StatusCode::OK, Err(zod())),
    };
    let path = db_path(&q);
    let ident = identity(&path);
    let res = upload(&path, &ident, &id, &item_id, body).await;
    if res.is_ok() {
        kick(&path);
    }
    reply(StatusCode::ACCEPTED, res)
}

async fn upload(db_file: &str, ident: &str, id: &str, item_id: &str, body: Body) -> Result<Value, OpError> {
    let conn = Mutex::new(open(db_file)?);
    let db = || conn.lock().map_err(|_| err("operation_failed", 500));
    initialize(&*db()?, db_file, ident)?;
    let mut job = load(&*db()?, id)?;
    let index = items(&job)
        .iter()
        .position(|i| str_of(i, "id") == Some(item_id) && str_of(i, "kind") == Some("upload"));
    let Some(index) = index else { return Err(src("conflict")) };
    {
        let Ok(mut s) = state().lock() else { return Err(err("operation_failed", 500)) };
        let item = &items(&job)[index];
        if str_of(&job, "state") != Some("awaiting_upload")
            || item.get("readyUpload") == Some(&Value::Bool(true))
            || !s.uploads.is_empty()
        {
            return Err(src("conflict"));
        }
        s.uploads.insert(item_id.to_string());
    }
    let size = items(&job)[index].get("uploadSize").and_then(Value::as_i64).unwrap_or(0);
    let filename = spool(db_file, item_id);
    let temporary = PathBuf::from(format!("{}.part", filename.to_string_lossy()));
    let result: Result<(), OpError> = async {
        let fs_err = |e: std::io::Error| match io_err(e) {
            OErr::Code(c) => err(&c, 500),
            OErr::Abort => err("operation_failed", 500),
        };
        std::fs::create_dir_all(spool_dir(db_file)).map_err(fs_err)?;
        let _ = std::fs::remove_file(&temporary);
        let _ = std::fs::remove_file(&filename);
        let mut file = std::fs::File::create(&temporary).map_err(fs_err)?;
        let mut stream = body.into_data_stream();
        let mut bytes: i64 = 0;
        let mut last = Instant::now();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|_| err("operation_failed", 500))?;
            bytes += chunk.len() as i64;
            if bytes > size {
                return Err(src("size_mismatch"));
            }
            file.write_all(&chunk).map_err(fs_err)?;
            items_mut(&mut job)[index]["bytes"] = json!(bytes);
            if last.elapsed().as_millis() > 250 {
                last = Instant::now();
                persist(&*db()?, &job)?;
            }
        }
        file.sync_all().map_err(fs_err)?;
        drop(file);
        if bytes != size {
            return Err(src("size_mismatch"));
        }
        std::fs::rename(&temporary, &filename).map_err(fs_err)?;
        Ok(())
    }
    .await;
    if let Ok(mut s) = state().lock() {
        s.uploads.remove(item_id);
    }
    let _ = std::fs::remove_file(&temporary);
    match result {
        Ok(()) => {
            let item = &mut items_mut(&mut job)[index];
            item["readyUpload"] = json!(true);
            item["bytes"] = json!(0);
            if let Some(o) = item.as_object_mut() {
                o.remove("error");
            }
            if uploads_ready(&job) {
                job["state"] = json!("queued");
            }
            persist(&*db()?, &job)?;
            Ok(public_job(&job))
        }
        Err(e) => {
            items_mut(&mut job)[index]["error"] = json!(e.code);
            persist(&*db()?, &job)?;
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn batch_schema_matches_zod() {
        let ok = json!({ "items": [{ "kind": "rename", "mediaId": 3, "target": { "key": "C:\\a\\b.mp4" } }] });
        let items = parse_batch(Some(&ok)).unwrap();
        assert_eq!(Value::Object(items[0].clone()), json!({ "kind": "rename", "mediaId": 3, "target": { "key": "C:\\a\\b.mp4" }, "conflict": "fail" }));
        for bad in [
            json!({ "items": [] }),
            json!({ "items": [{ "kind": "delete", "mediaId": 1 }] }),
            json!({ "items": [{ "kind": "upload", "target": { "key": "C:\\x" } }] }),
            json!({ "items": [{ "kind": "rename", "target": { "key": "C:\\x" } }] }),
            json!({ "items": [{ "kind": "move", "mediaId": 1, "target": { "key": "C:\\x", "extra": 1 } }] }),
            json!({ "items": [{ "kind": "transfer", "mediaId": 1, "target": { "key": "C:\\x" }, "removeSource": true }] }),
            json!({ "items": [{ "kind": "download", "mediaId": 1, "target": { "connectionId": "google-drive", "key": "x" } }] }),
            json!({ "items": [{ "kind": "mkdir", "target": { "key": "C:\\x", "name": ".." } }] }),
            json!({ "items": [], "x": 1 }),
        ] {
            assert!(parse_batch(Some(&bad)).is_err(), "{bad}");
        }
        let del = json!({ "items": [{ "kind": "delete", "mediaId": 1, "confirmDelete": true }] });
        assert!(parse_batch(Some(&del)).is_ok());
    }

    #[test]
    fn path_helpers_follow_node_win32() {
        assert_eq!(dirname("C:\\a\\b.txt"), "C:\\a");
        assert_eq!(dirname("C:\\b.txt"), "C:\\");
        assert_eq!(extname("C:\\a\\b.tar.gz"), ".gz");
        assert_eq!(extname("C:\\a\\.hidden"), "");
        assert_eq!(join("C:\\", "x"), "C:\\x");
        assert_eq!(link_identity("0:0:10:20:30"), "0:0:10:20");
        assert_eq!(volume("C:\\a\\b"), volume("c:\\z"));
    }

    fn scratch_library(dir: &Path) -> (Connection, String) {
        let db_file = dir.join("library.db");
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        crate::bootstrap::bootstrap(
            &db_file,
            &root.join("api/db/migrations-drizzle"),
            &root.join("app/configs/default-settings.ts"),
            false,
        )
        .unwrap();
        let conn = Connection::open(&db_file).unwrap();
        (conn, db_file.to_string_lossy().into_owned())
    }

    fn transfer_job(conn: &Connection, db_file: &str, media: i64, dest: &Path, remove: bool) -> Value {
        let mut body = json!({ "items": [{ "kind": "transfer", "mediaId": media,
            "target": { "key": dest.to_string_lossy() } }] });
        if remove {
            body["items"][0]["removeSource"] = json!(true);
            body["items"][0]["confirmDelete"] = json!(true);
        }
        let public = create(conn, db_file, &identity(db_file), parse_batch(Some(&body)).unwrap()).unwrap();
        load(conn, str_of(&public, "id").unwrap()).unwrap()
    }

    #[test]
    fn local_transfer_copies_links_and_moves_the_card() {
        let dir = std::env::temp_dir().join(format!("mc-orig-transfer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::create_dir_all(dir.join("b")).unwrap();
        TEST_SPOOL_BASE.with(|b| *b.borrow_mut() = Some(dir.join("spool")));
        let (conn, db_file) = scratch_library(&dir);
        let src = std::path::absolute(dir.join("a").join("clip.mp4")).unwrap();
        std::fs::write(&src, b"original bytes").unwrap();
        conn.execute(
            "INSERT INTO media (id, path, basename, ext, name, createdAt, updatedAt) VALUES (1, ?1, 'clip.mp4', '.mp4', 'clip', 'now', 'now')",
            [src.to_string_lossy()],
        )
        .unwrap();

        // Keep the source: a verified copy appears, the card stays where it was.
        let copy = std::path::absolute(dir.join("b").join("copy.mp4")).unwrap();
        let job = transfer_job(&conn, &db_file, 1, &copy, false);
        let id = str_of(&job, "id").unwrap().to_string();
        run_job(&conn, &db_file, job, Arc::new(AtomicBool::new(false)));
        let done = load(&conn, &id).unwrap();
        assert_eq!(str_of(&done, "state"), Some("completed"), "{done}");
        assert_eq!(std::fs::read(&copy).unwrap(), b"original bytes");
        assert!(src.exists());
        let path: String = conn.query_row("SELECT path FROM media WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(path, src.to_string_lossy());
        let copies: i64 = conn.query_row("SELECT COUNT(*) FROM verifiedMediaCopies WHERE mediaId = 1", [], |r| r.get(0)).unwrap();
        assert!(copies >= 1);

        // Remove the source: the card follows the new copy and the original is gone.
        let moved = std::path::absolute(dir.join("b").join("moved.mp4")).unwrap();
        let job = transfer_job(&conn, &db_file, 1, &moved, true);
        let id = str_of(&job, "id").unwrap().to_string();
        run_job(&conn, &db_file, job, Arc::new(AtomicBool::new(false)));
        let done = load(&conn, &id).unwrap();
        assert_eq!(str_of(&done, "state"), Some("completed"), "{done}");
        assert!(!src.exists());
        assert_eq!(std::fs::read(&moved).unwrap(), b"original bytes");
        let (path, basename): (String, String) =
            conn.query_row("SELECT path, basename FROM media WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((path.as_str(), basename.as_str()), (&*moved.to_string_lossy(), "moved.mp4"));
        let spooled = std::fs::read_dir(spool_dir(&db_file)).map(|d| d.count()).unwrap_or(0);
        assert_eq!(spooled, 0);

        TEST_SPOOL_BASE.with(|b| *b.borrow_mut() = None);
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn public_job_redacts_resume_and_sessions() {
        let job = json!({ "items": [{ "resume": [1], "drive": { "uploadSession": "u", "x": 1 },
            "transfer": { "upload": { "resume": [2], "id": "c" } } }] });
        assert_eq!(public_job(&job), json!({ "items": [{ "drive": { "x": 1 }, "transfer": { "upload": { "id": "c" } } }] }));
    }
}
