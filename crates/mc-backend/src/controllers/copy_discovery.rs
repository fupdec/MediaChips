//! Copy discovery routes — port of `api/routes/CopyDiscovery.routes.ts` and
//! `api/services/mediaSources/{copyDiscovery,copyDiscoveryRetention,copyDiscoveryTriggers}.ts`:
//!
//!   GET    /api/copy-discovery/jobs
//!   DELETE /api/copy-discovery/jobs/history
//!   POST   /api/copy-discovery/jobs                          (202 job)
//!   GET    /api/copy-discovery/activity
//!   POST   /api/copy-discovery/jobs/:id/pause
//!   POST   /api/copy-discovery/jobs/:id/resume
//!   GET    /api/copy-discovery/jobs/:id
//!   POST   /api/copy-discovery/jobs/:id/cancel
//!   POST   /api/copy-discovery/jobs/:id/retry                (202 job)
//!   POST   /api/copy-discovery/jobs/:id/items/:itemId/choose (202 job)
//!   POST   /api/copy-discovery/jobs/:id/items/:itemId/undo
//!
//! Every answer carries `Cache-Control: no-store`; failures answer `{code}` with
//! `ZodError ? 400 : status || 500` and `code || 'copy_operation_failed'`.
//!
//! The worker (`service.tick`) runs on a thread per library, started when a job
//! is created, resumed, retried or re-queued and whenever the jobs list is read
//! (so a job left queued by a previous run is picked up). It lists local roots
//! and compares local files with oshash / SHA-256 exactly like Node.
//!
//! Remote roots and copies (NAS, cloud accounts, Drive) are listed, stat'ed and
//! fingerprinted through `services::remote_source` (range-sampled oshash or a
//! streamed SHA-256). Gaps: the shared source writer locks and the Tasks-panel
//! provider are not wired.
//!
//! Automatic discovery (`copyDiscoveryTriggers` + `copyDiscoveryAutomation`):
//! imports (addMedia/addMediaBulk, NAS, Drive), watcher scans/new files and
//! source reconnects queue durable `copyDiscoveryAutoRequests`; a 1 s scheduler
//! thread mirrors configured roots, polls local root availability and turns due
//! requests into jobs; a committed catalog refresh requests discovery too.
//! Local file versions are `0:0:size:mtimeNs:ctimeNs`, not Node's
//! `dev:ino:size:mtimeMs:ctimeMs`, so a copy verified by Node is re-read once.

// Copy playback shares the source snapshot and bounded fingerprint implementation.
#[path = "media_copies.rs"]
pub mod media_copies;

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use axum::body::{Body, Bytes};
use axum::extract::{Path as AxPath, Query};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::controllers::media_copies_bulk::{detach_media_copy_code, js_len, parse_cloud_media_path_full, parse_drive_media_path};
use crate::controllers::media_relink::parse_nas_media_path;
use crate::db;
use crate::http;
use crate::paths::{win32_is_absolute, win32_normalize};
use crate::repositories::watched_folders::{is_path_under_excluded, normalize_excluded_paths};
use crate::runtime;
use crate::services::oshash_backfill::compute_oshash;
use crate::services::remote_source;
use crate::services::video_conversion::random_uuid;

type Query_ = HashMap<String, String>;

const ACTIVE: &[&str] = &["queued", "discovering", "verifying"];
const PRUNABLE: [&str; 2] = ["unmatched", "existing"];
const KEPT_FINISHED_JOBS: i64 = 20;
const LIMIT: usize = 100_000;

/// A `{code, status}` failure (status 500 when absent) or a ZodError (400).
#[derive(Debug)]
struct CdError {
    status: u16,
    code: String,
}

fn err(code: &str, status: u16) -> CdError {
    CdError { status, code: code.to_string() }
}

fn zod() -> CdError {
    err("copy_operation_failed", 400)
}

impl From<rusqlite::Error> for CdError {
    fn from(e: rusqlite::Error) -> Self {
        eprintln!("copy-discovery: {e}");
        err("copy_operation_failed", 500)
    }
}

fn no_store(mut res: Response) -> Response {
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

fn reply(status: StatusCode, r: Result<Value, CdError>) -> Response {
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

/// `db.sqlite.name`, resolved — the library a job belongs to.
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

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn now(conn: &Connection) -> rusqlite::Result<String> {
    crate::timestamps::now_iso(conn)
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, CdError> + Send + 'static) -> Result<T, CdError> {
    tokio::task::spawn_blocking(f).await.unwrap_or_else(|e| {
        eprintln!("copy-discovery: {e}");
        Err(err("copy_operation_failed", 500))
    })
}

fn open(path: &str) -> Result<db::DbConn, CdError> {
    db::open_rw(path).map_err(|e| {
        eprintln!("copy-discovery: {e}");
        err("copy_operation_failed", 500)
    })
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

/// `z.string().uuid()` (zod v3 regex).
fn uuid_param(id: &str) -> Result<String, CdError> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r"(?i)^[0-9a-f]{8}\b-[0-9a-f]{4}\b-[0-9a-f]{4}\b-[0-9a-f]{4}\b-[0-9a-f]{12}$").unwrap()
    });
    if re.is_match(id) { Ok(id.to_string()) } else { Err(zod()) }
}

#[derive(Clone, Debug)]
struct Root {
    connection_id: Option<String>,
    key: String,
    excluded: Option<Vec<String>>,
}

impl Root {
    fn to_json(&self) -> Value {
        let mut m = Map::new();
        if let Some(c) = &self.connection_id {
            m.insert("connectionId".into(), json!(c));
        }
        m.insert("key".into(), json!(self.key));
        if let Some(e) = &self.excluded {
            m.insert("excluded".into(), json!(e));
        }
        Value::Object(m)
    }

    fn from_json(v: &Value) -> Root {
        Root {
            connection_id: v.get("connectionId").and_then(Value::as_str).map(str::to_string),
            key: v.get("key").and_then(Value::as_str).unwrap_or_default().to_string(),
            excluded: v
                .get("excluded")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()),
        }
    }
}

struct Input {
    roots: Vec<Root>,
    media_id: Option<i64>,
}

/// `String.prototype.trim()`.
fn js_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

fn positive_int(v: &Value) -> Option<i64> {
    let n = v.as_f64()?;
    (n.fract() == 0.0 && n > 0.0 && n.is_finite()).then_some(n as i64)
}

/// `CopyDiscoveryInputSchema.parse(body)` (strict).
fn parse_input(body: Option<&Value>) -> Result<Input, CdError> {
    let obj = body.and_then(Value::as_object).ok_or_else(zod)?;
    if obj.keys().any(|k| k != "roots" && k != "mediaId") {
        return Err(zod());
    }
    let list = obj.get("roots").and_then(Value::as_array).ok_or_else(zod)?;
    if list.is_empty() || list.len() > 32 {
        return Err(zod());
    }
    let mut roots = Vec::with_capacity(list.len());
    for item in list {
        let r = item.as_object().ok_or_else(zod)?;
        if r.keys().any(|k| k != "connectionId" && k != "key" && k != "excluded") {
            return Err(zod());
        }
        let connection_id = match r.get("connectionId") {
            None => None,
            Some(Value::String(s)) if js_len(s) >= 1 => Some(s.clone()),
            Some(_) => return Err(zod()),
        };
        let key = match r.get("key") {
            Some(Value::String(s)) => js_trim(s).to_string(),
            _ => return Err(zod()),
        };
        if js_len(&key) > 4096 {
            return Err(zod());
        }
        let excluded = match r.get("excluded") {
            None => None,
            Some(Value::Array(a)) if a.len() <= 256 => {
                let mut out = Vec::with_capacity(a.len());
                for x in a {
                    match x {
                        Value::String(s) if js_len(s) >= 1 => out.push(s.clone()),
                        _ => return Err(zod()),
                    }
                }
                Some(out)
            }
            Some(_) => return Err(zod()),
        };
        roots.push(Root { connection_id, key, excluded });
    }
    let media_id = match obj.get("mediaId") {
        None => None,
        Some(v) => Some(positive_int(v).ok_or_else(zod)?),
    };
    Ok(Input { roots, media_id })
}

/// `localOriginalKey(key)`.
fn local_original_key(key: &str) -> Result<String, CdError> {
    if !win32_is_absolute(key) || key.contains("://") || key.contains("!/") || key.chars().any(|c| (c as u32) < 0x20) {
        return Err(err("invalid_path", 400));
    }
    Ok(win32_normalize(key))
}

/// `normalizeNasRelativePath(value)`.
fn normalize_nas_relative_path(value: &str) -> Result<String, CdError> {
    let bad = js_len(value) > 2048
        || value.chars().any(|c| c == '\\' || (c as u32) < 0x20 || c as u32 == 0x7f)
        || value.starts_with('/')
        || value.split('/').any(|p| p == ".." || p == ".");
    if bad {
        return Err(err("invalid_path", 400));
    }
    Ok(value.split('/').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("/"))
}

/// `CloudKeySchema.parse(value)`.
fn cloud_key(value: &str) -> Result<String, CdError> {
    let len = js_len(value);
    if (1..=2048).contains(&len) && !value.chars().any(|c| (c as u32) < 0x20 || c as u32 == 0x7f) {
        Ok(value.to_string())
    } else {
        Err(zod())
    }
}

/// `DriveFileIdSchema.parse(value)`.
fn drive_file_id(value: &str) -> Result<String, CdError> {
    let ok = !value.is_empty()
        && value.len() <= 256
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if ok { Ok(value.to_string()) } else { Err(zod()) }
}

fn table_exists(conn: &Connection, name: &str) -> rusqlite::Result<bool> {
    Ok(conn
        .query_row("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1", [name], |_| Ok(()))
        .optional()?
        .is_some())
}

/// `isSourceProfileRemoved(sqlite, id)` (main registry).
fn source_profile_removed(conn: &Connection, id: &str) -> rusqlite::Result<bool> {
    if !table_exists(conn, "removedRemoteProfiles")? {
        return Ok(false);
    }
    Ok(conn
        .query_row("SELECT 1 FROM removedRemoteProfiles WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .is_some())
}

fn connection_provider(conn: &Connection, id: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row("SELECT provider FROM sourceConnections WHERE id = ?1", [id], |r| r.get(0)).optional()
}

fn normalize_roots(conn: &Connection, roots: &mut [Root]) -> Result<(), CdError> {
    for root in roots.iter_mut() {
        match root.connection_id.clone() {
            None => root.key = local_original_key(&root.key)?,
            Some(id) => {
                if source_profile_removed(conn, &id)? {
                    return Err(err("connection_not_found", 404));
                }
                let Some(provider) = connection_provider(conn, &id)? else {
                    return Err(err("connection_not_found", 404));
                };
                root.key = if provider == "nas" {
                    normalize_nas_relative_path(&root.key)?
                } else if id == "google-drive" {
                    drive_file_id(&root.key)?
                } else {
                    cloud_key(if root.key.is_empty() { "root" } else { &root.key })?
                };
            }
        }
    }
    Ok(())
}

/// `copyVerificationMethod(db)`.
fn verification_method(conn: &Connection) -> rusqlite::Result<&'static str> {
    let v: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE option = 'copyVerificationSha256'", [], |r| r.get(0))
        .optional()?;
    Ok(if v.as_deref() == Some("1") { "sha256" } else { "oshash" })
}

/// `rememberCopyDiscoveryRoot(db, root, origin, monitor)`; `None` when a local
/// key is not an absolute plain path.
fn remember_root(
    conn: &Connection,
    input: &Root,
    original_excluded: Option<&Vec<String>>,
    origin: &str,
    monitor: bool,
) -> rusqlite::Result<Option<String>> {
    let mut root = input.clone();
    if root.connection_id.is_none() {
        if !win32_is_absolute(&root.key) || root.key.contains("://") || root.key.contains("!/") {
            return Ok(None);
        }
        root.key = win32_normalize(&root.key);
        let all = root.excluded.clone().unwrap_or_default();
        let absolute: Vec<Value> = all.iter().filter(|v| win32_is_absolute(v)).map(|v| json!(v)).collect();
        let mut excluded = normalize_excluded_paths(&root.key, &Value::Array(absolute));
        excluded.extend(all.iter().filter(|v| !win32_is_absolute(v)).cloned());
        root.excluded = Some(excluded);
    }
    let id_payload = serde_json::to_string(&json!([root.connection_id.clone().unwrap_or_default(), root.key])).unwrap_or_default();
    let id = sha256_hex(id_payload.as_bytes());
    let previous: Option<String> = conn
        .query_row("SELECT excluded FROM copyDiscoveryAutoRoots WHERE id = ?1", [&id], |r| r.get(0))
        .optional()?;
    let excluded = match (original_excluded, previous) {
        (None, Some(prev)) => prev,
        _ => serde_json::to_string(&root.excluded.clone().unwrap_or_default()).unwrap_or_else(|_| "[]".into()),
    };
    conn.execute(
        "INSERT INTO copyDiscoveryAutoRoots (id,connectionId,key,excluded,origin,monitor) VALUES (?1,?2,?3,?4,?5,?6)
         ON CONFLICT(id) DO UPDATE SET excluded = excluded.excluded,
           origin = CASE WHEN copyDiscoveryAutoRoots.origin IN ('manual','import') OR (excluded.origin = 'event' AND copyDiscoveryAutoRoots.origin IN ('watched','catalog')) THEN copyDiscoveryAutoRoots.origin ELSE excluded.origin END,
           monitor = MAX(copyDiscoveryAutoRoots.monitor, excluded.monitor)",
        params![id, root.connection_id, root.key, excluded, origin, i64::from(monitor)],
    )?;
    Ok(Some(id))
}

// ---------------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------------

struct JobRow {
    id: String,
    state: String,
    method: String,
    roots: String,
    media_id: Option<i64>,
    listing_complete: bool,
    created_at: String,
    updated_at: String,
    error: Option<String>,
    triggers: String,
    pruned_counts: Option<String>,
}

fn read_job(conn: &Connection, id: &str) -> Result<JobRow, CdError> {
    conn.query_row(
        "SELECT id, state, method, roots, mediaId, listingComplete, createdAt, updatedAt, error, triggers, prunedCounts
         FROM copyDiscoveryJobs WHERE id = ?1",
        [id],
        |r| {
            Ok(JobRow {
                id: r.get(0)?,
                state: r.get(1)?,
                method: r.get(2)?,
                roots: r.get(3)?,
                media_id: r.get(4)?,
                listing_complete: r.get::<_, i64>(5)? != 0,
                created_at: r.get(6)?,
                updated_at: r.get(7)?,
                error: r.get(8)?,
                triggers: r.get(9)?,
                pruned_counts: r.get(10)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| err("job_not_found", 404))
}

fn update_job(conn: &Connection, id: &str, state: &str, error: Option<&str>) -> rusqlite::Result<()> {
    let date = now(conn)?;
    conn.execute(
        "UPDATE copyDiscoveryJobs SET state = ?1, error = ?2, updatedAt = ?3 WHERE id = ?4",
        params![state, error, date, id],
    )?;
    Ok(())
}

fn update_item(
    conn: &Connection,
    id: &str,
    state: &str,
    ids: &[i64],
    media_id: Option<i64>,
    copy_id: Option<&str>,
    error: Option<&str>,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE copyDiscoveryItems SET state = ?1, candidateIds = ?2, mediaId = ?3, copyId = ?4, error = ?5 WHERE id = ?6",
        params![state, serde_json::to_string(ids).unwrap_or_else(|_| "[]".into()), media_id, copy_id, error, id],
    )?;
    Ok(())
}

/// `parsePrunedCopyCounts(value)`.
fn parse_pruned_counts(value: Option<&str>) -> Vec<(&'static str, i64)> {
    let Some(parsed) = value.and_then(|v| serde_json::from_str::<Value>(v).ok()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for state in PRUNABLE {
        let n = match parsed.get(state) {
            Some(Value::Number(n)) => n.as_f64(),
            Some(Value::String(s)) => crate::validation::js_string_to_number(s),
            Some(Value::Bool(b)) => Some(if *b { 1.0 } else { 0.0 }),
            Some(Value::Null) => Some(0.0),
            _ => None,
        };
        if let Some(n) = n.filter(|n| n.is_finite() && *n > 0.0) {
            out.push((state, n.trunc() as i64));
        }
    }
    out
}

fn parse_ids(s: &str) -> Vec<i64> {
    serde_json::from_str::<Vec<Value>>(s)
        .map(|v| v.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default()
}

fn view(conn: &Connection, id: &str) -> Result<Value, CdError> {
    let row = read_job(conn, id)?;
    let mut counts = Map::new();
    let mut total: i64 = 0;
    {
        let mut stmt = conn.prepare("SELECT state, COUNT(*) AS n FROM copyDiscoveryItems WHERE jobId = ?1 GROUP BY state")?;
        let rows = stmt.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        for entry in rows {
            let (state, n) = entry?;
            counts.insert(state, json!(n));
            total += n;
        }
    }
    for (state, n) in parse_pruned_counts(row.pruned_counts.as_deref()) {
        let prev = counts.get(state).and_then(Value::as_i64).unwrap_or(0);
        counts.insert(state.to_string(), json!(prev + n));
        total += n;
    }
    let mut items = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT id, path, name, size, version, state, candidateIds, mediaId, copyId, error FROM copyDiscoveryItems WHERE jobId = ?1
             ORDER BY CASE state WHEN 'ambiguous' THEN 0 WHEN 'failed' THEN 1 WHEN 'attached' THEN 2 WHEN 'checking' THEN 3 WHEN 'candidate' THEN 4 ELSE 5 END, rowid LIMIT 200",
        )?;
        let rows = stmt.query_map([id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, Option<i64>>(7)?,
                r.get::<_, Option<String>>(8)?,
                r.get::<_, Option<String>>(9)?,
            ))
        })?;
        for entry in rows {
            let (iid, path, name, size, version, state, cands, media_id, copy_id, error) = entry?;
            let candidate_ids = parse_ids(&cands);
            let mut m = Map::new();
            m.insert("id".into(), json!(iid));
            m.insert("path".into(), json!(path));
            m.insert("name".into(), json!(name));
            m.insert("size".into(), json!(size));
            m.insert("version".into(), json!(version));
            m.insert("state".into(), json!(state));
            m.insert("candidateIds".into(), json!(candidate_ids));
            m.insert("mediaId".into(), json!(media_id));
            m.insert("copyId".into(), json!(copy_id));
            m.insert("error".into(), json!(error));
            if state == "ambiguous" {
                let mut candidates = Vec::new();
                for cid in &candidate_ids {
                    let found = conn
                        .query_row("SELECT id, name, path FROM media WHERE id = ?1 AND deletedAt IS NULL", [cid], |r| {
                            Ok(json!({"id": r.get::<_, i64>(0)?, "name": r.get::<_, Option<String>>(1)?, "path": r.get::<_, String>(2)?}))
                        })
                        .optional()?;
                    if let Some(c) = found {
                        candidates.push(c);
                    }
                }
                m.insert("candidates".into(), Value::Array(candidates));
            }
            items.push(Value::Object(m));
        }
    }
    let truncated = total > items.len() as i64;
    let triggers: Value = serde_json::from_str(if row.triggers.is_empty() { "[]" } else { &row.triggers }).unwrap_or(json!([]));
    let roots: Value = serde_json::from_str(&row.roots).unwrap_or(json!([]));
    Ok(json!({
        "id": row.id, "state": row.state, "method": row.method, "triggers": triggers, "mediaId": row.media_id, "roots": roots,
        "createdAt": row.created_at, "updatedAt": row.updated_at, "error": row.error, "counts": counts, "total": total,
        "items": items, "truncated": truncated,
    }))
}

// ---------------------------------------------------------------------------
// Retention
// ---------------------------------------------------------------------------

const FINISHED: &str = "('completed','cancelled','failed')";

/// `compactFinishedCopyJob(sqlite, jobId)`.
fn compact_finished_job(conn: &Connection, job_id: &str) -> rusqlite::Result<i64> {
    let tx = conn.unchecked_transaction()?;
    let job: Option<Option<String>> = tx
        .query_row(&format!("SELECT prunedCounts FROM copyDiscoveryJobs WHERE id = ?1 AND state IN {FINISHED}"), [job_id], |r| r.get(0))
        .optional()?;
    let Some(pruned) = job else { return Ok(0) };
    let mut counts: Vec<(&str, i64)> = parse_pruned_counts(pruned.as_deref());
    let mut removed = 0;
    for state in PRUNABLE {
        let changes = tx.execute("DELETE FROM copyDiscoveryItems WHERE jobId = ?1 AND state = ?2", params![job_id, state])? as i64;
        if changes > 0 {
            match counts.iter_mut().find(|(s, _)| *s == state) {
                Some(entry) => entry.1 += changes,
                None => counts.push((state, changes)),
            }
        }
        removed += changes;
    }
    if removed > 0 {
        let mut m = Map::new();
        for (s, n) in &counts {
            m.insert((*s).to_string(), json!(n));
        }
        tx.execute("UPDATE copyDiscoveryJobs SET prunedCounts = ?1 WHERE id = ?2", params![Value::Object(m).to_string(), job_id])?;
    }
    tx.commit()?;
    Ok(removed)
}

/// `listExpiredCopyJobs(sqlite)`.
fn list_expired_jobs(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT id FROM copyDiscoveryJobs WHERE state IN {FINISHED}
         AND id NOT IN (SELECT id FROM copyDiscoveryJobs ORDER BY rowid DESC LIMIT ?1) ORDER BY rowid"
    ))?;
    let rows = stmt.query_map([KEPT_FINISHED_JOBS], |r| r.get(0))?;
    rows.collect()
}

/// `deleteFinishedCopyJob(sqlite, jobId)`.
fn delete_finished_job(conn: &Connection, job_id: &str) -> rusqlite::Result<bool> {
    let tx = conn.unchecked_transaction()?;
    let found = tx
        .query_row(&format!("SELECT 1 FROM copyDiscoveryJobs WHERE id = ?1 AND state IN {FINISHED}"), [job_id], |_| Ok(()))
        .optional()?
        .is_some();
    if found {
        tx.execute("DELETE FROM copyDiscoveryItems WHERE jobId = ?1", [job_id])?;
        tx.execute("DELETE FROM copyDiscoveryJobs WHERE id = ?1", [job_id])?;
    }
    tx.commit()?;
    Ok(found)
}

/// `compactCopyDiscoveryHistory(sqlite)`.
fn compact_history(conn: &Connection) -> rusqlite::Result<()> {
    for id in list_expired_jobs(conn)? {
        delete_finished_job(conn, &id)?;
    }
    let ids: Vec<String> = {
        let mut stmt = conn.prepare(&format!(
            "SELECT j.id FROM copyDiscoveryJobs j WHERE j.state IN {FINISHED}
             AND EXISTS (SELECT 1 FROM copyDiscoveryItems i WHERE i.jobId = j.id AND i.state IN ('unmatched','existing'))
             ORDER BY j.rowid"
        ))?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for id in ids {
        compact_finished_job(conn, &id)?;
    }
    Ok(())
}

/// `keepHistorySmall(current, jobId)`.
fn keep_history_small(conn: &Connection, job_id: &str) {
    let run = || -> rusqlite::Result<()> {
        compact_finished_job(conn, job_id)?;
        for id in list_expired_jobs(conn)? {
            delete_finished_job(conn, &id)?;
        }
        Ok(())
    };
    if let Err(e) = run() {
        eprintln!("Compacting copy check history failed: {e}");
    }
}

// ---------------------------------------------------------------------------
// Worker state
// ---------------------------------------------------------------------------

#[derive(Default)]
struct WorkerState {
    /// Libraries with a worker thread; the value is the job it is running.
    active: HashMap<String, Option<(String, Arc<AtomicBool>)>>,
    compacted: HashSet<String>,
}

fn state() -> &'static Mutex<WorkerState> {
    static S: OnceLock<Mutex<WorkerState>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(WorkerState::default()))
}

fn running_job(ident: &str) -> Option<(String, Arc<AtomicBool>)> {
    state().lock().ok()?.active.get(ident).cloned().flatten()
}

fn is_running(ident: &str, id: &str) -> bool {
    running_job(ident).is_some_and(|(j, _)| j == id)
}

fn abort_if_running(ident: &str, id: &str) {
    if let Some((j, flag)) = running_job(ident) {
        if j == id {
            flag.store(true, Ordering::SeqCst);
        }
    }
}

fn next_active_job(conn: &Connection) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT id FROM copyDiscoveryJobs WHERE state IN ('queued','discovering','verifying') ORDER BY rowid LIMIT 1",
        [],
        |r| r.get(0),
    )
    .optional()
}

/// Starts the library's worker unless one is already running (`service.tick`).
fn kick(path: &str) {
    let ident = identity(path);
    {
        let Ok(mut s) = state().lock() else { return };
        if s.active.contains_key(&ident) {
            return;
        }
        s.active.insert(ident.clone(), None);
    }
    let path = path.to_string();
    std::thread::spawn(move || worker_loop(&path, &ident));
}

fn worker_loop(path: &str, ident: &str) {
    let conn = match db::open_rw(path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("copy-discovery: {e}");
            if let Ok(mut s) = state().lock() {
                s.active.remove(ident);
            }
            return;
        }
    };
    let first = state().lock().map(|mut s| s.compacted.insert(ident.to_string())).unwrap_or(false);
    if first {
        // Once per library: older versions kept every listed file of every check.
        if let Err(e) = compact_history(&conn) {
            eprintln!("Compacting copy check history failed: {e}");
        }
    }
    loop {
        let job = {
            let Ok(mut s) = state().lock() else { return };
            match next_active_job(&conn) {
                Ok(Some(id)) => {
                    let flag = Arc::new(AtomicBool::new(false));
                    s.active.insert(ident.to_string(), Some((id.clone(), flag.clone())));
                    Some((id, flag))
                }
                _ => {
                    s.active.remove(ident);
                    None
                }
            }
        };
        let Some((job_id, flag)) = job else { return };
        run_job(&conn, &job_id, &flag);
        if let Ok(mut s) = state().lock() {
            s.active.insert(ident.to_string(), None);
        }
        keep_history_small(&conn, &job_id);
    }
}

// ---------------------------------------------------------------------------
// Worker: sources, listing and fingerprints
// ---------------------------------------------------------------------------

/// A worker failure: an error code, or the job's abort signal.
#[derive(Debug)]
enum WErr {
    Abort,
    Code(String),
}

fn wcode(code: &str) -> WErr {
    WErr::Code(code.to_string())
}

impl From<rusqlite::Error> for WErr {
    fn from(e: rusqlite::Error) -> Self {
        eprintln!("copy-discovery: {e}");
        wcode("copy_check_failed")
    }
}

impl From<CdError> for WErr {
    fn from(e: CdError) -> Self {
        WErr::Code(e.code)
    }
}

/// `errorCode(err)`.
fn error_code(e: &WErr) -> String {
    match e {
        WErr::Code(c) if !c.is_empty() && c.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') => c.clone(),
        _ => "copy_check_failed".into(),
    }
}

struct Ctx<'a> {
    conn: &'a Connection,
    flag: &'a AtomicBool,
    connections: String,
}

impl Ctx<'_> {
    fn aborted(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }

    /// `assertCurrent()`: the job was not paused/cancelled and no source changed.
    fn assert_current(&self) -> Result<(), WErr> {
        if self.aborted() {
            return Err(WErr::Abort);
        }
        if connections_snapshot(self.conn)? != self.connections {
            return Err(wcode("source_changed"));
        }
        Ok(())
    }
}

fn connections_snapshot(conn: &Connection) -> rusqlite::Result<String> {
    let mut stmt = conn.prepare("SELECT * FROM sourceConnections ORDER BY id")?;
    let n = stmt.column_count();
    let mut out = String::new();
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        for i in 0..n {
            let v: rusqlite::types::Value = r.get(i)?;
            out.push_str(&format!("{v:?}\u{1}"));
        }
        out.push('\u{2}');
    }
    Ok(out)
}

#[derive(Clone, Debug)]
struct SrcFile {
    key: String,
    name: String,
    size: i64,
    is_dir: bool,
    version: String,
    content_type: String,
}

pub(crate) const VIDEO_TYPES: &[(&str, &str)] = &[
    ("mp4", "video/mp4"), ("m4v", "video/mp4"), ("mp4v", "video/mp4"), ("webm", "video/webm"),
    ("mov", "video/quicktime"), ("qt", "video/quicktime"), ("mkv", "video/x-matroska"),
    ("avi", "video/x-msvideo"), ("wmv", "video/x-ms-wmv"), ("asf", "video/x-ms-asf"),
    ("mpeg", "video/mpeg"), ("mpg", "video/mpeg"), ("mpe", "video/mpeg"), ("m1v", "video/mpeg"), ("m2v", "video/mpeg"),
    ("ts", "video/mp2t"), ("mts", "video/mp2t"), ("m2ts", "video/mp2t"), ("m2t", "video/mp2t"),
    ("vob", "video/mpeg"), ("mod", "video/mpeg"), ("tod", "video/mp2t"),
    ("flv", "video/x-flv"), ("f4v", "video/mp4"), ("3gp", "video/3gpp"), ("3gpp", "video/3gpp"), ("3g2", "video/3gpp2"),
    ("ogv", "video/ogg"), ("ogm", "video/ogg"), ("mxf", "video/mxf"), ("rm", "video/vnd.rn-realvideo"), ("rmvb", "video/vnd.rn-realvideo"),
    ("divx", "video/x-msvideo"),
];
const AUDIO_TYPES: &[(&str, &str)] = &[
    ("mp3", "audio/mpeg"), ("m4a", "audio/mp4"), ("aac", "audio/aac"), ("wav", "audio/wav"), ("ogg", "audio/ogg"), ("flac", "audio/flac"),
];
const IMAGE_TYPES: &[(&str, &str)] = &[
    ("jpg", "image/jpeg"), ("jpeg", "image/jpeg"), ("png", "image/png"), ("gif", "image/gif"), ("webp", "image/webp"), ("avif", "image/avif"), ("bmp", "image/bmp"),
];

/// `mediaFileKind(name)`.
pub(crate) fn media_file_kind(name: &str) -> Option<&'static str> {
    let ext = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    [("video", VIDEO_TYPES), ("audio", AUDIO_TYPES), ("image", IMAGE_TYPES)]
        .iter()
        .find(|(_, t)| t.iter().any(|(e, _)| *e == ext))
        .map(|(k, _)| *k)
}

/// `mediaFileContentType(name)` (null when `mediaFileKind(name)` is null).
pub(crate) fn media_file_content_type(name: &str) -> Option<&'static str> {
    let ext = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    [VIDEO_TYPES, AUDIO_TYPES, IMAGE_TYPES]
        .iter()
        .find_map(|t| t.iter().find(|(e, _)| *e == ext).map(|(_, ct)| *ct))
}

fn basename(key: &str) -> String {
    key.rsplit(['\\', '/']).next().unwrap_or(key).to_string()
}

fn nanos(t: std::io::Result<std::time::SystemTime>) -> u128 {
    t.ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// The local adapter's `stat(key)`.
fn local_stat(key: &str) -> Result<SrcFile, WErr> {
    let key = local_original_key(key)?;
    let meta = std::fs::symlink_metadata(&key).map_err(|_| wcode("copy_check_failed"))?;
    if !meta.is_file() && !meta.is_dir() {
        return Err(wcode("invalid_file"));
    }
    let size = meta.len() as i64;
    let version = format!("0:0:{size}:{}:{}", nanos(meta.modified()), nanos(meta.created()));
    let name = basename(&key);
    let content_type = media_file_content_type(&key).unwrap_or("application/octet-stream").to_string();
    Ok(SrcFile { key, name, size, is_dir: meta.is_dir(), version, content_type })
}

/// The local adapter's `list(key)`.
fn local_list(ctx: &Ctx, key: &str) -> Result<Vec<SrcFile>, WErr> {
    let dir = local_original_key(key)?;
    let entries = std::fs::read_dir(&dir).map_err(|_| wcode("copy_check_failed"))?;
    let mut out = Vec::new();
    for entry in entries {
        if ctx.aborted() {
            return Err(WErr::Abort);
        }
        let entry = entry.map_err(|_| wcode("copy_check_failed"))?;
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_file() || kind.is_dir() {
            let name = entry.file_name().to_string_lossy().into_owned();
            out.push(local_stat(&win32_normalize(&format!("{key}\\{name}")))?);
        }
    }
    Ok(out)
}

fn src_of(f: remote_source::RemoteFile) -> SrcFile {
    SrcFile { key: f.key, name: f.name, size: f.size, is_dir: f.is_dir, version: f.version, content_type: f.content_type }
}

type RCheck<'a> = &'a dyn Fn() -> Result<(), remote_source::RemoteErr>;

/// Runs a remote call; `assertCurrent` failures inside it keep their own reason.
fn remote<T>(ctx: &Ctx, f: impl FnOnce(RCheck) -> Result<T, remote_source::RemoteErr>) -> Result<T, WErr> {
    let stopped: std::cell::RefCell<Option<WErr>> = std::cell::RefCell::new(None);
    let check = || {
        ctx.assert_current().map_err(|e| {
            *stopped.borrow_mut() = Some(e);
            remote_source::RemoteErr::Stop
        })
    };
    match f(&check) {
        Ok(v) => Ok(v),
        Err(remote_source::RemoteErr::Code(c)) => Err(WErr::Code(c)),
        Err(remote_source::RemoteErr::Stop) => Err(stopped.into_inner().unwrap_or(WErr::Abort)),
    }
}

fn is_remote_address(value: &str) -> bool {
    parse_nas_media_path(value).is_some() || parse_cloud_media_path_full(value).is_some() || parse_drive_media_path(value).is_some()
}

fn media_changed() -> remote_source::RemoteErr {
    remote_source::RemoteErr::Code("media_changed".into())
}

/// `openCopySource(db, path)` + `stat`.
fn stat_address(ctx: &Ctx, value: &str) -> Result<SrcFile, WErr> {
    match remote_source::open_address(ctx.conn, value) {
        Some(opened) => remote(ctx, |_| {
            let (source, key) = opened?;
            remote_source::block_on(source.stat(&key)).map(src_of)
        }),
        None => local_stat(value),
    }
}

/// `validSource(value)`.
fn valid_source(value: &str) -> bool {
    parse_cloud_media_path_full(value).is_some()
        || parse_nas_media_path(value).is_some()
        || parse_drive_media_path(value).is_some()
        || (win32_is_absolute(value) && !value.contains("!/"))
}

struct Resource {
    id: i64,
    path: String,
}

/// `libraryCopyResources(db, size, mediaId)`.
fn library_copy_resources(conn: &Connection, size: i64, media_id: Option<i64>) -> rusqlite::Result<Vec<Resource>> {
    let mut stmt = conn.prepare_cached(
        "SELECT m.id, m.path FROM media m
         WHERE m.deletedAt IS NULL AND m.filesize = ?1 AND (?2 IS NULL OR m.id = ?2)
         UNION ALL SELECT m.id, c.path FROM verifiedMediaCopies c JOIN media m ON m.id = c.mediaId
         WHERE m.deletedAt IS NULL AND c.size = ?1 AND (?2 IS NULL OR m.id = ?2)",
    )?;
    let rows = stmt.query_map(params![size, media_id], |r| Ok(Resource { id: r.get(0)?, path: r.get(1)? }))?;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for row in rows {
        let row = row?;
        if !valid_source(&row.path) || !seen.insert(format!("{}:{}", row.id, row.path)) {
            continue;
        }
        out.push(row);
    }
    Ok(out)
}

fn unique_ids(rows: &[Resource], except: &str) -> Vec<i64> {
    let mut seen = HashSet::new();
    rows.iter().filter(|r| r.path != except).map(|r| r.id).filter(|id| seen.insert(*id)).collect()
}

/// `existingCopyPathSql`.
fn existing_path(conn: &Connection, path: &str) -> rusqlite::Result<bool> {
    Ok(conn
        .prepare_cached(
            "SELECT 1 FROM media WHERE path = ?1
             UNION ALL SELECT 1 FROM media WHERE trashOriginalPath = ?1
             UNION ALL SELECT 1 FROM verifiedMediaCopies WHERE path = ?1
             LIMIT 1",
        )?
        .query_row([path], |_| Ok(()))
        .optional()?
        .is_some())
}

fn excluded_by(root: &Root, key: &str) -> bool {
    root.excluded.as_ref().is_some_and(|list| {
        list.iter().any(|value| {
            if win32_is_absolute(value) {
                is_path_under_excluded(key, std::slice::from_ref(value))
            } else {
                key.contains(value.as_str())
            }
        })
    })
}

fn skipped_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains(".mediachips-") || lower.ends_with(".part")
}

/// `discover(current, job, signal, assertCurrent)` for local roots.
fn discover(ctx: &Ctx, job: &JobRow) -> Result<(), WErr> {
    let conn = ctx.conn;
    let roots: Vec<Root> = serde_json::from_str::<Vec<Value>>(&job.roots)
        .unwrap_or_default()
        .iter()
        .map(Root::from_json)
        .collect();
    let mut seen: HashSet<String> = HashSet::new();
    let add = |file: &SrcFile, root: &Root, file_path: String| -> Result<(), WErr> {
        ctx.assert_current()?;
        if excluded_by(root, &file.key) {
            return Ok(());
        }
        if media_file_content_type(&file.name).is_none() || file.version.is_empty() || file.size < 0 || skipped_name(&file.name) {
            return Ok(());
        }
        let resources = library_copy_resources(conn, file.size, job.media_id)?;
        let ids = unique_ids(&resources, &file_path);
        let state = if existing_path(conn, &file_path)? {
            "existing"
        } else if !ids.is_empty() {
            "candidate"
        } else {
            "unmatched"
        };
        conn.prepare_cached(
            "INSERT INTO copyDiscoveryItems (id,jobId,path,name,size,version,state,candidateIds)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(jobId,path) DO UPDATE SET name = excluded.name, size = excluded.size,
               version = excluded.version, state = excluded.state, candidateIds = excluded.candidateIds, error = NULL
               WHERE copyDiscoveryItems.state IN ('candidate','checking','failed','unmatched')",
        )?
        .execute(params![
            random_uuid(),
            job.id,
            file_path,
            file.name,
            file.size,
            file.version,
            state,
            serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into())
        ])?;
        Ok(())
    };
    for root in &roots {
        ctx.assert_current()?;
        if let Some(id) = &root.connection_id {
            let source = remote(ctx, |_| remote_source::open(conn, id))?;
            discover_remote(ctx, job, root, id, &source, &mut seen, &add)?;
            continue;
        }
        let first = local_stat(&root.key)?;
        if !first.is_dir {
            add(&first, root, local_original_key(&first.key)?)?;
            continue;
        }
        let mut pending = vec![root.key.clone()];
        while let Some(key) = pending.pop() {
            ctx.assert_current()?;
            if !seen.insert(format!("local:{key}")) {
                continue;
            }
            if seen.len() > LIMIT {
                return Err(wcode("catalog_too_large"));
            }
            for file in local_list(ctx, &key)? {
                if excluded_by(root, &file.key) {
                    continue;
                }
                if file.is_dir {
                    pending.push(file.key.clone());
                } else {
                    add(&file, root, local_original_key(&file.key)?)?;
                }
            }
            let n: i64 = conn.query_row("SELECT COUNT(*) FROM copyDiscoveryItems WHERE jobId = ?1", [&job.id], |r| r.get(0))?;
            if n as usize > LIMIT {
                return Err(wcode("catalog_too_large"));
            }
        }
    }
    ctx.assert_current()?;
    conn.execute("UPDATE copyDiscoveryJobs SET listingComplete = 1 WHERE id = ?1", [&job.id])?;
    Ok(())
}

/// The remote branch of `discover`: stat the root (not for a provider's root
/// folder), then walk its folders page by page.
fn discover_remote(
    ctx: &Ctx,
    job: &JobRow,
    root: &Root,
    connection_id: &str,
    source: &remote_source::Source,
    seen: &mut HashSet<String>,
    add: &dyn Fn(&SrcFile, &Root, String) -> Result<(), WErr>,
) -> Result<(), WErr> {
    let whole = root.key.is_empty() || (source.provider() == "dropbox" && root.key == "root");
    if !whole {
        let first = remote(ctx, |_| remote_source::block_on(source.stat(&root.key)).map(src_of))?;
        if !first.is_dir {
            let address = source.address(connection_id, &first.key);
            return add(&first, root, address);
        }
    }
    let mut pending = vec![root.key.clone()];
    while let Some(key) = pending.pop() {
        ctx.assert_current()?;
        if !seen.insert(format!("{connection_id}:{key}")) {
            continue;
        }
        if seen.len() > LIMIT {
            return Err(wcode("catalog_too_large"));
        }
        let mut token: Option<String> = None;
        let mut tokens: HashSet<String> = HashSet::new();
        loop {
            let (files, next) = remote(ctx, |_| remote_source::block_on(source.list(&key, token.as_deref())))?;
            ctx.assert_current()?;
            for file in files.into_iter().map(src_of) {
                if excluded_by(root, &file.key) {
                    continue;
                }
                if file.is_dir {
                    pending.push(file.key.clone());
                } else {
                    let address = source.address(connection_id, &file.key);
                    add(&file, root, address)?;
                }
            }
            let n: i64 = ctx.conn.query_row("SELECT COUNT(*) FROM copyDiscoveryItems WHERE jobId = ?1", [&job.id], |r| r.get(0))?;
            if n as usize > LIMIT {
                return Err(wcode("catalog_too_large"));
            }
            match next {
                Some(t) => {
                    if !tokens.insert(t.clone()) {
                        return Err(wcode("invalid_pagination"));
                    }
                    token = Some(t);
                }
                None => break,
            }
        }
    }
    Ok(())
}

#[derive(Clone, Debug)]
struct Checked {
    file: SrcFile,
    sha256: String,
    oshash: Option<String>,
    method: &'static str,
}

impl Checked {
    fn key(&self) -> String {
        let hash = self.oshash.clone().filter(|h| !h.is_empty()).unwrap_or_else(|| self.sha256.clone());
        format!("{}:{}:{}", self.file.size, self.method, hash)
    }
}

/// Open + `stat` of a copy address; directories and version-less files fail.
fn stat_copy(ctx: &Ctx, value: &str) -> Result<SrcFile, WErr> {
    let file = stat_address(ctx, value)?;
    ctx.assert_current()?;
    if file.is_dir || file.version.is_empty() {
        return Err(wcode("invalid_file"));
    }
    Ok(file)
}

fn sha256_local(ctx: &Ctx, path: &str) -> Result<String, WErr> {
    let mut f = std::fs::File::open(path).map_err(|_| wcode("copy_check_failed"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut chunks = 0u32;
    loop {
        let n = f.read(&mut buf).map_err(|_| wcode("copy_check_failed"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        chunks += 1;
        if chunks % 64 == 0 {
            ctx.assert_current()?;
        }
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// `fingerprintCopy(db, path, method, signal, assertCurrent, open)`.
fn fingerprint_copy(ctx: &Ctx, value: &str, method: &str) -> Result<Checked, WErr> {
    if is_remote_address(value) {
        return fingerprint_remote(ctx, value, method);
    }
    let before = stat_copy(ctx, value)?;
    ctx.assert_current()?;
    if method == "sha256" || before.size <= 8 {
        let sha256 = sha256_local(ctx, &before.key)?;
        let after = stat_copy(ctx, value)?;
        if after.version != before.version || after.size != before.size {
            return Err(wcode("source_version_changed"));
        }
        return Ok(Checked { file: after, sha256, oshash: None, method: "sha256" });
    }
    let oshash = compute_oshash(&before.key).map_err(|_| wcode("copy_check_failed"))?;
    let after = stat_copy(ctx, value)?;
    if after.version != before.version || after.size != before.size {
        return Err(wcode("source_version_changed"));
    }
    Ok(Checked { file: after, sha256: String::new(), oshash: Some(oshash), method: "oshash" })
}

/// `fingerprintCopy` for a remote copy: `hashCopy` (complete read, then a stat
/// through a fresh source) or `computeSourceOshash` (two range samples).
fn fingerprint_remote(ctx: &Ctx, value: &str, method: &str) -> Result<Checked, WErr> {
    let before = stat_copy(ctx, value)?;
    ctx.assert_current()?;
    if method == "sha256" || before.size <= 8 {
        let mut hasher = Sha256::new();
        let mut size: i64 = 0;
        let mut chunks = 0u32;
        remote(ctx, |check| {
            let (source, key) = remote_source::open_address(ctx.conn, value).ok_or_else(media_changed)??;
            if key != before.key {
                return Err(media_changed());
            }
            let mut on_chunk = |bytes: &[u8]| -> Result<(), remote_source::RemoteErr> {
                size += bytes.len() as i64;
                if size > before.size {
                    return Err(remote_source::RemoteErr::Code("source_version_changed".into()));
                }
                hasher.update(bytes);
                chunks += 1;
                if chunks % 64 == 0 {
                    check()?;
                }
                Ok(())
            };
            remote_source::block_on(source.read_all(&key, before.size.max(0) as u64, &mut on_chunk))
        })?;
        let after = stat_copy(ctx, value)?;
        ctx.assert_current()?;
        if size != before.size || after.size != before.size || after.version != before.version {
            return Err(wcode("source_version_changed"));
        }
        let sha256 = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
        return Ok(Checked { file: after, sha256, oshash: None, method: "sha256" });
    }
    let (oshash, file) = remote(ctx, |check| {
        let (source, key) = remote_source::open_address(ctx.conn, value).ok_or_else(media_changed)??;
        if key != before.key {
            return Err(media_changed());
        }
        let validate = |file: &remote_source::RemoteFile| {
            if file.version != before.version || file.size != before.size {
                return Err(remote_source::RemoteErr::Code("source_version_changed".into()));
            }
            Ok(())
        };
        remote_source::block_on(source.oshash(&key, check, &validate))
    })?;
    Ok(Checked { file: src_of(file), sha256: String::new(), oshash: Some(oshash), method: "oshash" })
}

struct StoredCopy {
    size: i64,
    sha256: String,
    oshash: Option<String>,
    version: String,
    relationship: String,
    verified_at: String,
}

fn stored_copy(conn: &Connection, media_id: i64, path: &str) -> rusqlite::Result<Option<StoredCopy>> {
    conn.query_row(
        "SELECT size, sha256, oshash, version, relationship, verifiedAt FROM verifiedMediaCopies WHERE mediaId = ?1 AND path = ?2",
        params![media_id, path],
        |r| {
            Ok(StoredCopy {
                size: r.get(0)?,
                sha256: r.get(1)?,
                oshash: r.get(2)?,
                version: r.get(3)?,
                relationship: r.get(4)?,
                verified_at: r.get(5)?,
            })
        },
    )
    .optional()
}

struct ItemRow {
    id: String,
    path: String,
    size: i64,
    version: String,
    candidate_ids: String,
    media_id: Option<i64>,
}

/// The cards a match could attach to and all their copies, compared before publishing.
fn snapshot(conn: &Connection, item: &ItemRow, job: &JobRow) -> Result<String, WErr> {
    let resources = library_copy_resources(conn, item.size, item.media_id.or(job.media_id))?;
    let mut out = String::new();
    for id in unique_ids(&resources, &item.path) {
        let card: Option<String> = conn
            .query_row("SELECT id, path, filesize, deletedAt FROM media WHERE id = ?1", [id], |r| {
                Ok(format!(
                    "{:?}|{:?}|{:?}|{:?}",
                    r.get::<_, rusqlite::types::Value>(0)?,
                    r.get::<_, rusqlite::types::Value>(1)?,
                    r.get::<_, rusqlite::types::Value>(2)?,
                    r.get::<_, rusqlite::types::Value>(3)?
                ))
            })
            .optional()?;
        out.push_str(&card.unwrap_or_default());
        let mut stmt = conn.prepare_cached(
            "SELECT id, path, version, size, sha256, oshash, verificationMethod FROM verifiedMediaCopies WHERE mediaId = ?1 ORDER BY id",
        )?;
        let mut rows = stmt.query([id])?;
        while let Some(r) = rows.next()? {
            for i in 0..7 {
                let v: rusqlite::types::Value = r.get(i)?;
                out.push_str(&format!("{v:?}\u{1}"));
            }
        }
        out.push('\u{2}');
    }
    Ok(out)
}

/// `verify(current, job, item, signal, assertCurrent, cache)`.
fn verify(ctx: &Ctx, job: &JobRow, item: &ItemRow, cache: &mut HashMap<String, Checked>) -> Result<(), WErr> {
    let conn = ctx.conn;
    let fingerprint = |cache: &mut HashMap<String, Checked>, value: &str| -> Result<Checked, WErr> {
        let file = stat_copy(ctx, value)?;
        let key = format!("{value}\n{}\n{}", file.version, job.method);
        if let Some(cached) = cache.get(&key) {
            if cached.file.size == file.size {
                return Ok(cached.clone());
            }
        }
        let checked = fingerprint_copy(ctx, value, &job.method)?;
        if file.version != checked.file.version || file.size != checked.file.size {
            return Err(wcode("source_version_changed"));
        }
        cache.insert(key, checked.clone());
        Ok(checked)
    };
    if existing_path(conn, &item.path)? {
        update_item(conn, &item.id, "existing", &[], None, None, None)?;
        return Ok(());
    }
    let initial_resources: Vec<Resource> = library_copy_resources(conn, item.size, item.media_id.or(job.media_id))?
        .into_iter()
        .filter(|r| r.path != item.path)
        .collect();
    let initial = snapshot(conn, item, job)?;
    let checked = fingerprint(cache, &item.path)?;
    if checked.file.version != item.version || checked.file.size != item.size {
        return Err(wcode("source_version_changed"));
    }
    let mut matches: Vec<(i64, String, Checked)> = Vec::new();
    let mut uncertain: Vec<i64> = Vec::new();
    for id in unique_ids(&initial_resources, &item.path) {
        let ignored = conn
            .query_row(
                "SELECT 1 FROM copyDiscoveryIgnored WHERE path = ?1 AND version = ?2 AND mediaId = ?3",
                params![item.path, item.version, id],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if ignored {
            continue;
        }
        let mut read = false;
        for resource in initial_resources.iter().filter(|r| r.id == id) {
            let attempt = (|| -> Result<bool, WErr> {
                let reference = fingerprint(cache, &resource.path)?;
                let stored = stored_copy(conn, id, &resource.path)?;
                if let Some(s) = &stored {
                    let changed = s.size != reference.file.size
                        || (!s.sha256.is_empty() && reference.method == "sha256" && s.sha256 != reference.sha256)
                        || (s.oshash.as_deref().is_some_and(|h| !h.is_empty())
                            && reference.oshash.as_deref().is_some_and(|h| !h.is_empty())
                            && s.oshash != reference.oshash)
                        || (!s.sha256.is_empty() && s.version != reference.file.version && reference.method != "sha256");
                    if changed {
                        return Err(wcode("source_version_changed"));
                    }
                }
                if reference.method == "sha256" {
                    let mut stmt = conn.prepare_cached(
                        "SELECT DISTINCT sha256 FROM verifiedMediaCopies WHERE mediaId = ?1 AND sha256 != '' AND relationship = 'copy'",
                    )?;
                    let baselines: Vec<String> = stmt.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
                    let is_version = stored.as_ref().is_some_and(|s| s.relationship == "version");
                    if !is_version && baselines.iter().any(|b| *b != reference.sha256) {
                        return Err(wcode("copy_content_mismatch"));
                    }
                    // Upgrading a sampled row must also agree with its previous sampled evidence.
                    if let Some(s) = &stored {
                        if s.oshash.as_deref().is_some_and(|h| !h.is_empty()) && s.sha256.is_empty() {
                            let sampled = fingerprint_copy(ctx, &resource.path, "oshash")?;
                            if sampled.file.version != reference.file.version
                                || sampled.file.size != reference.file.size
                                || sampled.oshash != s.oshash
                            {
                                return Err(wcode("source_version_changed"));
                            }
                        }
                    }
                }
                if reference.key() == checked.key() {
                    matches.push((id, resource.path.clone(), reference));
                    return Ok(true);
                }
                Ok(false)
            })();
            match attempt {
                Ok(matched) => {
                    read = true;
                    if matched {
                        break;
                    }
                }
                Err(e) => {
                    ctx.assert_current()?;
                    if matches!(e, WErr::Abort) {
                        return Err(e);
                    }
                }
            }
        }
        if !read {
            uncertain.push(id);
        }
    }
    ctx.assert_current()?;
    if initial != snapshot(conn, item, job)? {
        return Err(wcode("media_changed"));
    }
    let mut ids: Vec<i64> = Vec::new();
    for id in matches.iter().map(|m| m.0).chain(uncertain.iter().copied()) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if matches.len() > 1 || (!matches.is_empty() && !uncertain.is_empty()) {
        update_item(conn, &item.id, "ambiguous", &ids, None, None, None)?;
        return Ok(());
    }
    if matches.is_empty() {
        let (state, error) = if uncertain.is_empty() { ("unmatched", None) } else { ("failed", Some("reference_unavailable")) };
        update_item(conn, &item.id, state, &ids, None, None, error)?;
        return Ok(());
    }
    let (ref_id, ref_path, ref_checked) = matches.remove(0);
    // Recheck both observed versions after comparing all candidate cards.
    for (value, expected) in [(&item.path, &checked), (&ref_path, &ref_checked)] {
        let file = stat_copy(ctx, value)?;
        if file.version != expected.file.version || file.size != expected.file.size {
            return Err(wcode("source_version_changed"));
        }
    }
    let tx = conn.unchecked_transaction()?;
    ctx.assert_current()?;
    if existing_path(&tx, &item.path)? || initial != snapshot(&tx, item, job)? {
        return Err(wcode("media_changed"));
    }
    let copy_id = random_uuid();
    let relationship = stored_copy(&tx, ref_id, &ref_path)?.map(|s| s.relationship).unwrap_or_else(|| "copy".into());
    let date = now(&tx)?;
    for (value, evidence, id) in [(&ref_path, &ref_checked, random_uuid()), (&item.path, &checked, copy_id.clone())] {
        let previous = stored_copy(&tx, ref_id, value)?;
        let same_version = previous.as_ref().is_some_and(|p| p.version == evidence.file.version);
        let sha256 = if !evidence.sha256.is_empty() {
            evidence.sha256.clone()
        } else if same_version {
            previous.as_ref().map(|p| p.sha256.clone()).unwrap_or_default()
        } else {
            String::new()
        };
        let oshash = evidence
            .oshash
            .clone()
            .filter(|h| !h.is_empty())
            .or_else(|| if same_version { previous.as_ref().and_then(|p| p.oshash.clone()) } else { None });
        let method = if sha256.is_empty() { evidence.method } else { "sha256" };
        let content_type = media_file_content_type(&evidence.file.name).map(str::to_string).unwrap_or_else(|| evidence.file.content_type.clone());
        let verified_at = match &previous {
            Some(p) if evidence.sha256.is_empty() && !sha256.is_empty() => p.verified_at.clone(),
            _ => date.clone(),
        };
        tx.execute(
            "INSERT INTO verifiedMediaCopies (id, mediaId, relationship, path, version, size, sha256, oshash, verificationMethod, contentType, availability, verifiedAt)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'available', ?11)
             ON CONFLICT(mediaId, path) DO UPDATE SET mediaId = excluded.mediaId, relationship = excluded.relationship, path = excluded.path,
               version = excluded.version, size = excluded.size, sha256 = excluded.sha256, oshash = excluded.oshash,
               verificationMethod = excluded.verificationMethod, contentType = excluded.contentType,
               availability = excluded.availability, verifiedAt = excluded.verifiedAt",
            params![id, ref_id, relationship, value, evidence.file.version, evidence.file.size, sha256, oshash, method, content_type, verified_at],
        )?;
    }
    // Persist the successful attachment and its queue checkpoint together.
    update_item(&tx, &item.id, "attached", &[ref_id], Some(ref_id), Some(&copy_id), None)?;
    tx.commit()?;
    Ok(())
}

fn run_job(conn: &Connection, job_id: &str, flag: &AtomicBool) {
    let Ok(job) = read_job(conn, job_id) else { return };
    let connections = match connections_snapshot(conn) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("copy-discovery: {e}");
            return;
        }
    };
    let ctx = Ctx { conn, flag, connections };
    let run = || -> Result<(), WErr> {
        conn.execute("UPDATE copyDiscoveryItems SET state = 'candidate' WHERE jobId = ?1 AND state = 'checking'", [job_id])?;
        if !job.listing_complete {
            update_job(conn, job_id, "discovering", None)?;
            discover(&ctx, &job)?;
        }
        ctx.assert_current()?;
        update_job(conn, job_id, "verifying", None)?;
        let mut cache = HashMap::new();
        loop {
            ctx.assert_current()?;
            let item = conn
                .query_row(
                    "SELECT id, path, size, version, candidateIds, mediaId FROM copyDiscoveryItems WHERE jobId = ?1 AND state = 'candidate' ORDER BY rowid LIMIT 1",
                    [job_id],
                    |r| {
                        Ok(ItemRow {
                            id: r.get(0)?,
                            path: r.get(1)?,
                            size: r.get(2)?,
                            version: r.get(3)?,
                            candidate_ids: r.get(4)?,
                            media_id: r.get(5)?,
                        })
                    },
                )
                .optional()?;
            let Some(item) = item else { break };
            let ids = parse_ids(&item.candidate_ids);
            update_item(conn, &item.id, "checking", &ids, None, None, None)?;
            if let Err(e) = verify(&ctx, &job, &item, &mut cache) {
                ctx.assert_current()?;
                update_item(conn, &item.id, "failed", &ids, None, None, Some(&error_code(&e)))?;
            }
        }
        ctx.assert_current()?;
        update_job(conn, job_id, "completed", None)?;
        Ok(())
    };
    if let Err(e) = run() {
        if !ctx.aborted() {
            let _ = update_job(conn, job_id, "failed", Some(&error_code(&e)));
        }
    }
}

// ---------------------------------------------------------------------------
// Service
// ---------------------------------------------------------------------------

fn jobs(conn: &Connection) -> Result<Value, CdError> {
    let ids: Vec<String> = {
        let mut stmt = conn.prepare("SELECT id FROM copyDiscoveryJobs ORDER BY rowid DESC LIMIT 20")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        out.push(view(conn, &id)?);
    }
    Ok(Value::Array(out))
}

fn create(conn: &Connection, mut input: Input) -> Result<Value, CdError> {
    if let Some(mid) = input.media_id {
        let found = conn
            .query_row("SELECT 1 FROM media WHERE id = ?1 AND deletedAt IS NULL", [mid], |_| Ok(()))
            .optional()?
            .is_some();
        if !found {
            return Err(err("media_not_found", 404));
        }
    }
    let id = random_uuid();
    let tx = conn.unchecked_transaction()?;
    let date = now(&tx)?;
    let original: Vec<Option<Vec<String>>> = input.roots.iter().map(|r| r.excluded.clone()).collect();
    normalize_roots(&tx, &mut input.roots)?;
    let roots_json = serde_json::to_string(&input.roots.iter().map(Root::to_json).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into());
    tx.execute(
        "INSERT INTO copyDiscoveryJobs (id,state,method,roots,mediaId,createdAt,updatedAt,triggers) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![id, "queued", verification_method(&tx)?, roots_json, input.media_id, date, date, "[]"],
    )?;
    for (root, excluded) in input.roots.iter().zip(original.iter()) {
        remember_root(&tx, root, excluded.as_ref(), "manual", true)?;
    }
    tx.commit()?;
    view(conn, &id)
}

fn activity(conn: &Connection) -> Result<Value, CdError> {
    let mut stmt = conn.prepare(
        "SELECT id, state FROM copyDiscoveryJobs WHERE state IN ('queued','discovering','verifying','paused') ORDER BY rowid",
    )?;
    let rows = stmt.query_map([], |r| Ok(json!({"id": r.get::<_, String>(0)?, "state": r.get::<_, String>(1)?})))?;
    Ok(Value::Array(rows.collect::<rusqlite::Result<_>>()?))
}

fn pause(conn: &Connection, ident: &str, id: &str) -> Result<Value, CdError> {
    let job = read_job(conn, id)?;
    if ACTIVE.contains(&job.state.as_str()) {
        update_job(conn, id, "paused", None)?;
        abort_if_running(ident, id);
    }
    view(conn, id)
}

fn resume(conn: &Connection, id: &str) -> Result<Value, CdError> {
    if read_job(conn, id)?.state == "paused" {
        update_job(conn, id, "queued", None)?;
    }
    view(conn, id)
}

fn clear_history(conn: &Connection, ident: &str) -> Result<Value, CdError> {
    let running = running_job(ident).map(|(j, _)| j).unwrap_or_default();
    conn.execute(
        "DELETE FROM copyDiscoveryJobs WHERE state IN ('completed','cancelled','failed') AND id != ?1",
        [running],
    )?;
    jobs(conn)
}

fn cancel(conn: &Connection, ident: &str, id: &str) -> Result<Value, CdError> {
    let job = read_job(conn, id)?;
    if !ACTIVE.contains(&job.state.as_str()) && job.state != "paused" {
        return view(conn, id);
    }
    update_job(conn, id, "cancelled", None)?;
    abort_if_running(ident, id);
    view(conn, id)
}

fn busy(job: &JobRow, ident: &str) -> bool {
    ACTIVE.contains(&job.state.as_str()) || job.state == "paused" || is_running(ident, &job.id)
}

fn retry(conn: &Connection, ident: &str, id: &str) -> Result<Value, CdError> {
    let job = read_job(conn, id)?;
    if busy(&job, ident) {
        return Err(err("source_busy", 500));
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE copyDiscoveryItems SET state = 'candidate', error = NULL WHERE jobId = ?1 AND state IN ('failed','checking')",
        [id],
    )?;
    // The listing runs again and recreates the rows that were reduced to counts.
    tx.execute("UPDATE copyDiscoveryJobs SET listingComplete = 0, prunedCounts = NULL WHERE id = ?1", [id])?;
    update_job(&tx, id, "queued", None)?;
    tx.commit()?;
    view(conn, id)
}

fn choose(conn: &Connection, ident: &str, id: &str, item_id: &str, media_id: i64) -> Result<Value, CdError> {
    let job = read_job(conn, id)?;
    if busy(&job, ident) {
        return Err(err("source_busy", 500));
    }
    let item: Option<(String, String)> = conn
        .query_row(
            "SELECT state, candidateIds FROM copyDiscoveryItems WHERE jobId = ?1 AND id = ?2",
            params![id, item_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    match item {
        Some((state, cands)) if state == "ambiguous" && parse_ids(&cands).contains(&media_id) => {}
        _ => return Err(err("copy_not_found", 404)),
    }
    let tx = conn.unchecked_transaction()?;
    update_item(&tx, item_id, "candidate", &[media_id], Some(media_id), None, None)?;
    update_job(&tx, id, "queued", None)?;
    tx.commit()?;
    view(conn, id)
}

fn undo(conn: &Connection, id: &str, item_id: &str) -> Result<Value, CdError> {
    read_job(conn, id)?;
    let item: Option<(String, String, String, Option<i64>, Option<String>)> = conn
        .query_row(
            "SELECT path, version, state, mediaId, copyId FROM copyDiscoveryItems WHERE jobId = ?1 AND id = ?2",
            params![id, item_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?;
    let Some((path, version, state, Some(media_id), Some(copy_id))) = item else {
        return Err(err("copy_not_found", 404));
    };
    if state != "attached" || media_id == 0 || copy_id.is_empty() {
        return Err(err("copy_not_found", 404));
    }
    let tx = conn.unchecked_transaction()?;
    detach_media_copy_code(&tx, media_id, &copy_id).map_err(|(status, code)| {
        if status == 500 {
            eprintln!("copy-discovery: {code}");
            err("copy_operation_failed", 500)
        } else {
            err(&code, status)
        }
    })?;
    tx.execute(
        "INSERT OR IGNORE INTO copyDiscoveryIgnored (path,version,mediaId) VALUES (?1,?2,?3)",
        params![path, version, media_id],
    )?;
    update_item(&tx, item_id, "dismissed", &[media_id], Some(media_id), None, None)?;
    tx.commit()?;
    view(conn, id)
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

async fn run(
    q: Query_,
    status: StatusCode,
    wake: bool,
    f: impl FnOnce(&Connection, &str) -> Result<Value, CdError> + Send + 'static,
) -> Response {
    let path = db_path(&q);
    let res = blocking(move || {
        let conn = open(&path)?;
        let ident = identity(&path);
        let out = f(&conn, &ident)?;
        if wake {
            kick(&path);
        }
        Ok(out)
    })
    .await;
    reply(status, res)
}

pub async fn list_jobs(Query(q): Query<Query_>) -> Response {
    run(q, StatusCode::OK, true, |c, _| jobs(c)).await
}

pub async fn clear_jobs_history(Query(q): Query<Query_>) -> Response {
    run(q, StatusCode::OK, false, clear_history).await
}

pub async fn create_job(Query(q): Query<Query_>, body: Bytes) -> Response {
    let input = match parse_input(parse_body(&body).as_ref()) {
        Ok(i) => i,
        Err(e) => return reply(StatusCode::OK, Err(e)),
    };
    run(q, StatusCode::ACCEPTED, true, move |c, _| create(c, input)).await
}

pub async fn get_activity(Query(q): Query<Query_>) -> Response {
    run(q, StatusCode::OK, true, |c, _| activity(c)).await
}

pub async fn pause_job(Query(q): Query<Query_>, AxPath(id): AxPath<String>) -> Response {
    let id = match uuid_param(&id) {
        Ok(v) => v,
        Err(e) => return reply(StatusCode::OK, Err(e)),
    };
    run(q, StatusCode::OK, false, move |c, ident| pause(c, ident, &id)).await
}

pub async fn resume_job(Query(q): Query<Query_>, AxPath(id): AxPath<String>) -> Response {
    let id = match uuid_param(&id) {
        Ok(v) => v,
        Err(e) => return reply(StatusCode::OK, Err(e)),
    };
    run(q, StatusCode::OK, true, move |c, _| resume(c, &id)).await
}

pub async fn get_job(Query(q): Query<Query_>, AxPath(id): AxPath<String>) -> Response {
    let id = match uuid_param(&id) {
        Ok(v) => v,
        Err(e) => return reply(StatusCode::OK, Err(e)),
    };
    run(q, StatusCode::OK, false, move |c, _| view(c, &id)).await
}

pub async fn cancel_job(Query(q): Query<Query_>, AxPath(id): AxPath<String>) -> Response {
    let id = match uuid_param(&id) {
        Ok(v) => v,
        Err(e) => return reply(StatusCode::OK, Err(e)),
    };
    run(q, StatusCode::OK, false, move |c, ident| cancel(c, ident, &id)).await
}

pub async fn retry_job(Query(q): Query<Query_>, AxPath(id): AxPath<String>) -> Response {
    let id = match uuid_param(&id) {
        Ok(v) => v,
        Err(e) => return reply(StatusCode::OK, Err(e)),
    };
    run(q, StatusCode::ACCEPTED, true, move |c, ident| retry(c, ident, &id)).await
}

pub async fn choose_item(Query(q): Query<Query_>, AxPath((id, item_id)): AxPath<(String, String)>, body: Bytes) -> Response {
    let parsed = (|| -> Result<(String, String, i64), CdError> {
        let id = uuid_param(&id)?;
        let item_id = uuid_param(&item_id)?;
        let body = parse_body(&body);
        let obj = body.as_ref().and_then(Value::as_object).ok_or_else(zod)?;
        if obj.keys().any(|k| k != "mediaId") {
            return Err(zod());
        }
        let media_id = obj.get("mediaId").and_then(positive_int).ok_or_else(zod)?;
        Ok((id, item_id, media_id))
    })();
    let (id, item_id, media_id) = match parsed {
        Ok(v) => v,
        Err(e) => return reply(StatusCode::OK, Err(e)),
    };
    run(q, StatusCode::ACCEPTED, true, move |c, ident| choose(c, ident, &id, &item_id, media_id)).await
}

pub async fn undo_item(Query(q): Query<Query_>, AxPath((id, item_id)): AxPath<(String, String)>) -> Response {
    let ids = uuid_param(&id).and_then(|id| Ok((id, uuid_param(&item_id)?)));
    let (id, item_id) = match ids {
        Ok(v) => v,
        Err(e) => return reply(StatusCode::OK, Err(e)),
    };
    run(q, StatusCode::OK, false, move |c, _| undo(c, &id, &item_id)).await
}

/// `service.backgroundTasks()`: copy searches still discovering or verifying,
/// for the Tasks panel.
pub(crate) fn background_tasks(conn: &Connection) -> rusqlite::Result<Vec<Value>> {
    conn.prepare(
        "SELECT j.id AS id,
            (SELECT COUNT(*) FROM copyDiscoveryItems i WHERE i.jobId = j.id) AS total,
            (SELECT COUNT(*) FROM copyDiscoveryItems i WHERE i.jobId = j.id AND i.state NOT IN ('candidate','checking')) AS done
          FROM copyDiscoveryJobs j WHERE j.state IN ('discovering','verifying') ORDER BY j.rowid",
    )?
    .query_map([], |r| {
        let (id, total, done): (String, i64, i64) = (r.get(0)?, r.get(1)?, r.get(2)?);
        Ok(json!({
            "id": format!("copyDiscovery:{id}"),
            "kind": "copyDiscovery",
            "processed": done,
            "total": if total > 0 { json!(total) } else { Value::Null },
            "unit": "items",
        }))
    })?
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_validation() {
        let ok = parse_input(Some(&json!({"roots": [{"key": "  C:\\Videos  ", "excluded": ["tmp"]}], "mediaId": 3}))).unwrap();
        assert_eq!(ok.roots[0].key, "C:\\Videos");
        assert_eq!(ok.media_id, Some(3));
        assert!(parse_input(Some(&json!({"roots": []}))).is_err());
        assert!(parse_input(Some(&json!({"roots": [{"key": "x", "extra": 1}]}))).is_err());
        assert!(parse_input(Some(&json!({"roots": [{"key": "x"}], "mediaId": 1.5}))).is_err());
        assert!(parse_input(Some(&json!({"roots": [{"key": "x", "connectionId": ""}]}))).is_err());
        assert!(parse_input(None).is_err());
    }

    #[test]
    fn pruned_counts_and_names() {
        assert_eq!(parse_pruned_counts(Some(r#"{"existing":2.7,"unmatched":"3","x":1}"#)), vec![("unmatched", 3), ("existing", 2)]);
        assert!(parse_pruned_counts(Some("nope")).is_empty());
        assert_eq!(media_file_content_type("A.MKV"), Some("video/x-matroska"));
        assert_eq!(media_file_content_type("a.txt"), None);
        assert!(skipped_name("clip.mp4.PART"));
        assert!(skipped_name("x.mediachips-tmp.mp4"));
        assert_eq!(error_code(&wcode("ENOENT")), "copy_check_failed");
        assert_eq!(error_code(&wcode("media_changed")), "media_changed");
    }

    // Windows path semantics (`C:\\` keys).
    #[cfg(windows)]
    #[test]
    fn local_keys() {
        assert!(local_original_key("relative\\x").is_err());
        assert!(local_original_key("C:\\a\\..\\b").is_ok_and(|k| k == "C:\\b"));
        assert!(local_original_key("C:\\a!/b").is_err());
    }
}

// ---------------------------------------------------------------------------
// Automatic triggers (`copyDiscoveryTriggers.ts`) and the scheduler
// (`copyDiscoveryAutomation.ts`)
// ---------------------------------------------------------------------------

/// An automatic root as the triggers receive it: `{connectionId?, key, excluded?}`.
pub(crate) struct AutoRootInput {
    pub connection_id: Option<String>,
    pub key: String,
    pub excluded: Option<Vec<String>>,
}

impl AutoRootInput {
    pub(crate) fn remote(connection_id: &str, key: &str) -> Self {
        AutoRootInput { connection_id: Some(connection_id.to_string()), key: key.to_string(), excluded: None }
    }
    pub(crate) fn local(key: &str, excluded: Option<Vec<String>>) -> Self {
        AutoRootInput { connection_id: None, key: key.to_string(), excluded }
    }
    fn root(&self) -> Root {
        Root { connection_id: self.connection_id.clone(), key: self.key.clone(), excluded: self.excluded.clone() }
    }
}

fn wall_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// `copyTriggerEnabled(db, reason)`.
fn copy_trigger_enabled(conn: &Connection, reason: &str) -> rusqlite::Result<bool> {
    let option = match reason {
        "import" => "copyDiscoveryOnImport",
        "folder_update" => "copyDiscoveryOnFolderUpdate",
        "reconnect" => "copyDiscoveryOnReconnect",
        _ => return Ok(false),
    };
    let v: Option<String> =
        conn.query_row("SELECT value FROM settings WHERE option = ?1", [option], |r| r.get(0)).optional()?;
    Ok(v.as_deref() != Some("0"))
}

fn json_strings(s: &str) -> Vec<String> {
    serde_json::from_str::<Vec<Value>>(s)
        .map(|v| v.into_iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

fn request_inner(conn: &Connection, roots: &[AutoRootInput], reason: &str, monitor: bool, now: i64, expanded: bool) -> rusqlite::Result<()> {
    if !copy_trigger_enabled(conn, reason)? {
        return Ok(());
    }
    let origin = if reason == "import" { "import" } else { "event" };
    let tx = conn.unchecked_transaction()?;
    for input in roots {
        let Some(root_id) = remember_root(&tx, &input.root(), input.excluded.as_ref(), origin, monitor)? else { continue };
        let old: Option<(String, i64)> = tx
            .query_row("SELECT reasons, firstAt FROM copyDiscoveryAutoRequests WHERE rootId = ?1", [&root_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let mut reasons = old.as_ref().map(|o| json_strings(&o.0)).unwrap_or_default();
        if !reasons.iter().any(|r| r == reason) {
            reasons.push(reason.to_string());
        }
        let first_at = old.as_ref().map_or(now, |o| o.1);
        tx.execute(
            "INSERT INTO copyDiscoveryAutoRequests (rootId,reasons,firstAt,dueAt,expanded) VALUES (?1,?2,?3,?4,?5)
             ON CONFLICT(rootId) DO UPDATE SET reasons = excluded.reasons, generation = generation + 1,
               dueAt = excluded.dueAt, expanded = MIN(copyDiscoveryAutoRequests.expanded, excluded.expanded)",
            params![root_id, serde_json::to_string(&reasons).unwrap_or_default(), first_at, (now + 2000).min(first_at + 10_000), i64::from(expanded)],
        )?;
    }
    tx.commit()
}

fn log_trigger_error(e: &rusqlite::Error, what: &str) {
    if !e.to_string().contains("no such table") {
        eprintln!("[copy-discovery] {what}: {e}");
    }
}

/// `requestAutomaticCopyDiscovery(db, roots, reason, {monitor})` — a durable
/// notification only; failures are logged, never raised.
pub(crate) fn request_automatic_copy_discovery(conn: &Connection, roots: &[AutoRootInput], reason: &str, monitor: bool) {
    if let Err(e) = request_inner(conn, roots, reason, monitor, wall_ms(), false) {
        log_trigger_error(&e, "Could not save automatic request");
    }
}

/// `notifyCopySourceConnected(db, connectionId)` — reauthentication only checks
/// already selected roots of this connection.
pub(crate) fn notify_copy_source_connected(conn: &Connection, connection_id: &str) {
    let run = || -> rusqlite::Result<()> {
        let keys: Vec<String> = query_all(
            conn,
            "SELECT rootKey AS key FROM sourceCatalogRoots WHERE connectionId = ?1
             UNION SELECT key FROM copyDiscoveryAutoRoots WHERE connectionId = ?1 AND monitor = 1",
            [connection_id],
            |r| r.get(0),
        )?;
        let roots: Vec<AutoRootInput> = keys.iter().map(|k| AutoRootInput::remote(connection_id, k)).collect();
        request_inner(conn, &roots, "reconnect", false, wall_ms(), false)
    };
    if let Err(e) = run() {
        log_trigger_error(&e, "Could not queue restored source");
    }
}

/// [`request_automatic_copy_discovery`] on a library opened fresh, skipped when
/// it is no longer the active one (`autoTarget.assertCurrent()`).
pub(crate) fn request_on_library(expected_db: &str, roots: &[AutoRootInput], reason: &str, monitor: bool) {
    if runtime::active_db().as_deref() != Some(expected_db) {
        return;
    }
    if let Ok(conn) = db::open_rw(expected_db) {
        request_automatic_copy_discovery(&conn, roots, reason, monitor);
    }
}

/// `MONITORED_ROOT_RESCAN_INTERVAL_MS`.
const MONITORED_ROOT_RESCAN_INTERVAL_MS: i64 = 10 * 60_000;
const LIVE_STATES: [&str; 4] = ["queued", "discovering", "verifying", "paused"];

#[derive(Clone)]
struct AutoRoot {
    id: String,
    connection_id: Option<String>,
    key: String,
    excluded: String,
    monitor: bool,
    available: Option<i64>,
    identity: Option<String>,
}

impl AutoRoot {
    fn from_row(r: &rusqlite::Row) -> rusqlite::Result<Self> {
        Ok(AutoRoot {
            id: r.get("id")?,
            connection_id: r.get("connectionId")?,
            key: r.get("key")?,
            excluded: r.get("excluded")?,
            monitor: r.get::<_, i64>("monitor")? != 0,
            available: r.get("available")?,
            identity: r.get("identity")?,
        })
    }
    /// `rootInput(root)`.
    fn input(&self) -> AutoRootInput {
        let excluded = json_strings(&self.excluded);
        AutoRootInput {
            connection_id: self.connection_id.clone(),
            key: self.key.clone(),
            excluded: if excluded.is_empty() { None } else { Some(excluded) },
        }
    }
}

struct AutoRequest {
    root_id: String,
    reasons: String,
    generation: i64,
    job_id: Option<String>,
    submitted_generation: Option<i64>,
}

impl AutoRequest {
    fn from_row(r: &rusqlite::Row) -> rusqlite::Result<Self> {
        Ok(AutoRequest {
            root_id: r.get("rootId")?,
            reasons: r.get("reasons")?,
            generation: r.get("generation")?,
            job_id: r.get("jobId")?,
            submitted_generation: r.get("submittedGeneration")?,
        })
    }
}

#[derive(Default)]
struct AutomationState {
    seeded: HashSet<String>,
    /// When each selected folder of a library was last handed to a scan.
    last_scan: HashMap<String, HashMap<String, i64>>,
    last_poll: Option<i64>,
    probing: HashSet<String>,
}

fn automation() -> &'static Mutex<AutomationState> {
    static S: OnceLock<Mutex<AutomationState>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(AutomationState::default()))
}

fn query_all<T>(
    conn: &Connection,
    sql: &str,
    p: impl rusqlite::Params,
    f: impl FnMut(&rusqlite::Row) -> rusqlite::Result<T>,
) -> rusqlite::Result<Vec<T>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(p, f)?;
    rows.collect()
}

/// `configured(current)`: mirrors watched folders and catalog roots into the
/// automatic roots, once seeding manual roots from older jobs.
fn auto_configured(conn: &Connection, ident: &str) -> rusqlite::Result<()> {
    let first = automation().lock().map(|mut s| s.seeded.insert(ident.to_string())).unwrap_or(false);
    if first {
        for roots in query_all(conn, "SELECT roots FROM copyDiscoveryJobs WHERE triggers = '[]'", [], |r| r.get::<_, String>(0))? {
            for v in serde_json::from_str::<Vec<Value>>(&roots).unwrap_or_default() {
                let root = Root::from_json(&v);
                remember_root(conn, &root, root.excluded.as_ref(), "manual", true)?;
            }
        }
    }
    let mut selected = HashSet::new();
    let watched = query_all(
        conn,
        "SELECT path, excludedPaths FROM watchedFolders WHERE watch = 1 AND path IS NOT NULL",
        [],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)),
    )?;
    for (path, excluded) in watched {
        let excluded = Some(excluded.as_deref().map(json_strings).unwrap_or_default());
        let root = Root { connection_id: None, key: path, excluded };
        if let Some(id) = remember_root(conn, &root, root.excluded.as_ref(), "watched", true)? {
            selected.insert(id);
        }
    }
    let catalog = query_all(conn, "SELECT connectionId, rootKey FROM sourceCatalogRoots", [], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    for (connection_id, key) in catalog {
        let root = Root { connection_id: Some(connection_id), key, excluded: None };
        if let Some(id) = remember_root(conn, &root, None, "catalog", true)? {
            selected.insert(id);
        }
    }
    for id in query_all(conn, "SELECT id FROM copyDiscoveryAutoRoots WHERE origin IN ('watched','catalog')", [], |r| r.get::<_, String>(0))? {
        if !selected.contains(&id) {
            conn.execute("DELETE FROM copyDiscoveryAutoRoots WHERE id = ?1", [&id])?;
        }
    }
    Ok(())
}

fn enabled_reasons(conn: &Connection, raw: &str) -> rusqlite::Result<Vec<String>> {
    let mut out = Vec::new();
    for reason in json_strings(raw) {
        if copy_trigger_enabled(conn, &reason)? && !out.contains(&reason) {
            out.push(reason);
        }
    }
    Ok(out)
}

fn push_unique(into: &mut Vec<String>, items: &[String]) {
    for item in items {
        if !into.contains(item) {
            into.push(item.clone());
        }
    }
}

/// `discovery.appendToQueued(input, triggers)` inside the caller's transaction.
fn append_to_queued(conn: &Connection, input: &[Root], triggers: &[String]) -> Result<Option<String>, CdError> {
    if triggers.is_empty() || input.is_empty() {
        return Ok(None);
    }
    let source = |r: &Root| r.connection_id.clone().unwrap_or_else(|| "local".into());
    let source_key = source(&input[0]);
    if input.iter().any(|r| source(r) != source_key) {
        return Ok(None);
    }
    let mut roots = input.to_vec();
    let queued = query_all(
        conn,
        "SELECT id, roots, triggers FROM copyDiscoveryJobs WHERE state = 'queued' AND mediaId IS NULL AND triggers != '[]' ORDER BY rowid",
        [],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
    )?;
    for (id, job_roots, job_triggers) in queued {
        let job_roots: Vec<Root> = serde_json::from_str::<Vec<Value>>(&job_roots).unwrap_or_default().iter().map(Root::from_json).collect();
        if job_roots.iter().any(|r| source(r) != source_key) {
            continue;
        }
        normalize_roots(conn, &mut roots)?;
        let mut by_key: Vec<(String, Root)> = Vec::new();
        for root in job_roots.into_iter().chain(roots.iter().cloned()) {
            let k = format!("{}\0{}", root.connection_id.clone().unwrap_or_default(), root.key);
            match by_key.iter_mut().find(|(key, _)| *key == k) {
                Some(slot) => slot.1 = root,
                None => by_key.push((k, root)),
            }
        }
        if by_key.len() > 32 {
            continue;
        }
        let mut merged = json_strings(&job_triggers);
        push_unique(&mut merged, triggers);
        let roots_json = serde_json::to_string(&by_key.iter().map(|(_, r)| r.to_json()).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into());
        let date = now(conn)?;
        conn.execute(
            "UPDATE copyDiscoveryJobs SET roots = ?1, triggers = ?2, updatedAt = ?3 WHERE id = ?4 AND state = 'queued'",
            params![roots_json, serde_json::to_string(&merged).unwrap_or_default(), date, id],
        )?;
        return Ok(Some(id));
    }
    Ok(None)
}

/// `discovery.create(input, triggers)` for an automatic job, inside the
/// caller's transaction (automatic jobs never remember roots as manual).
fn create_automatic(conn: &Connection, input: &[Root], triggers: &[String]) -> Result<String, CdError> {
    let mut roots = input.to_vec();
    let id = random_uuid();
    let date = now(conn)?;
    normalize_roots(conn, &mut roots)?;
    let roots_json = serde_json::to_string(&roots.iter().map(Root::to_json).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into());
    conn.execute(
        "INSERT INTO copyDiscoveryJobs (id,state,method,roots,mediaId,createdAt,updatedAt,triggers) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![
            id,
            "queued",
            verification_method(conn)?,
            roots_json,
            Option::<i64>::None,
            date,
            date,
            serde_json::to_string(triggers).unwrap_or_default()
        ],
    )?;
    Ok(id)
}

/// `flush(current)`: settles finished requests, expands due events to every
/// monitored root and hands ready roots to (possibly merged) jobs. Returns
/// whether a job was queued.
fn auto_flush(conn: &Connection, ident: &str, now_ms: i64) -> Result<bool, CdError> {
    for request in query_all(conn, "SELECT * FROM copyDiscoveryAutoRequests WHERE jobId IS NOT NULL", [], AutoRequest::from_row)? {
        let state: Option<String> = conn
            .query_row("SELECT state FROM copyDiscoveryJobs WHERE id = ?1", [&request.job_id], |r| r.get(0))
            .optional()?;
        if state.as_deref().is_some_and(|s| LIVE_STATES.contains(&s)) {
            continue;
        }
        if Some(request.generation) == request.submitted_generation {
            conn.execute("DELETE FROM copyDiscoveryAutoRequests WHERE rootId = ?1", [&request.root_id])?;
            conn.execute("DELETE FROM copyDiscoveryAutoRoots WHERE id = ?1 AND monitor = 0", [&request.root_id])?;
        } else {
            conn.execute(
                "UPDATE copyDiscoveryAutoRequests SET jobId = NULL, firstAt = ?1, dueAt = ?1 WHERE rootId = ?2",
                params![now_ms, request.root_id],
            )?;
        }
    }
    let due = query_all(
        conn,
        "SELECT * FROM copyDiscoveryAutoRequests WHERE jobId IS NULL AND expanded = 0 AND dueAt <= ?1 ORDER BY dueAt LIMIT 32",
        [now_ms],
        AutoRequest::from_row,
    )?;
    let mut expansion: Vec<String> = Vec::new();
    for request in &due {
        push_unique(&mut expansion, &enabled_reasons(conn, &request.reasons)?);
    }
    if !expansion.is_empty() {
        // A returned or changed reference can reveal copies in other selected folders.
        let known: Vec<AutoRootInput> = query_all(conn, "SELECT * FROM copyDiscoveryAutoRoots WHERE monitor = 1", [], AutoRoot::from_row)?
            .iter()
            .map(AutoRoot::input)
            .collect();
        for reason in &expansion {
            request_inner(conn, &known, reason, false, now_ms - 2000, true)?;
        }
        for request in &due {
            conn.execute("UPDATE copyDiscoveryAutoRequests SET expanded = 1 WHERE rootId = ?1", [&request.root_id])?;
        }
    }
    // Refresh after expansion because another event may have incremented a generation.
    let ready = query_all(
        conn,
        "SELECT q.* FROM copyDiscoveryAutoRequests q JOIN copyDiscoveryAutoRoots r ON r.id = q.rootId
         WHERE q.jobId IS NULL AND q.dueAt <= ?1 AND NOT(r.connectionId IS NULL AND r.monitor = 1 AND COALESCE(r.available,0) = 0) ORDER BY q.dueAt LIMIT 32",
        [now_ms],
        AutoRequest::from_row,
    )?;
    let mut batch: Vec<(AutoRequest, AutoRoot, Vec<String>)> = Vec::new();
    for request in ready {
        let reasons = enabled_reasons(conn, &request.reasons)?;
        if reasons.is_empty() {
            conn.execute("DELETE FROM copyDiscoveryAutoRequests WHERE rootId = ?1", [&request.root_id])?;
            conn.execute("DELETE FROM copyDiscoveryAutoRoots WHERE id = ?1 AND monitor = 0", [&request.root_id])?;
            continue;
        }
        let Some(root) = conn
            .query_row("SELECT * FROM copyDiscoveryAutoRoots WHERE id = ?1", [&request.root_id], AutoRoot::from_row)
            .optional()?
        else {
            continue;
        };
        if root.connection_id.is_none() && root.monitor && root.available == Some(0) {
            continue;
        }
        let previous = automation().lock().ok().and_then(|s| s.last_scan.get(ident).and_then(|m| m.get(&root.id).copied()));
        if let Some(previous) = previous.filter(|p| root.monitor && now_ms - p < MONITORED_ROOT_RESCAN_INTERVAL_MS) {
            conn.execute(
                "UPDATE copyDiscoveryAutoRequests SET dueAt = ?1 WHERE rootId = ?2",
                params![previous + MONITORED_ROOT_RESCAN_INTERVAL_MS, request.root_id],
            )?;
            continue;
        }
        batch.push((request, root, reasons));
    }
    if batch.is_empty() {
        return Ok(false);
    }
    // Only local roots reach here, so they form the single `local` group.
    let roots: Vec<Root> = batch.iter().map(|(_, root, _)| root.input().root()).collect();
    let mut triggers: Vec<String> = Vec::new();
    for (_, _, reasons) in &batch {
        push_unique(&mut triggers, reasons);
    }
    let tx = conn.unchecked_transaction()?;
    let job_id = match append_to_queued(&tx, &roots, &triggers)? {
        Some(id) => id,
        None => create_automatic(&tx, &roots, &triggers)?,
    };
    for (request, _, _) in &batch {
        tx.execute(
            "UPDATE copyDiscoveryAutoRequests SET jobId = ?1, submittedGeneration = ?2 WHERE rootId = ?3",
            params![job_id, request.generation, request.root_id],
        )?;
    }
    tx.commit()?;
    if let Ok(mut s) = automation().lock() {
        let scans = s.last_scan.entry(ident.to_string()).or_default();
        for (_, root, _) in batch.iter().filter(|(_, root, _)| root.monitor) {
            scans.insert(root.id.clone(), now_ms);
        }
    }
    Ok(true)
}

/// The default probe: `lstat` with a 1.5 s limit. `Ok(None)` = disconnected,
/// `Err` = unknown (a hang or permission failure is not proof of disconnect).
fn probe_local(key: &str) -> Result<Option<String>, ()> {
    {
        let Ok(mut s) = automation().lock() else { return Err(()) };
        // Leave a hanging filesystem request alone rather than issuing another one.
        if !s.probing.insert(key.to_string()) {
            return Err(());
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let owned = key.to_string();
    std::thread::spawn(move || {
        let result = std::fs::symlink_metadata(&owned);
        if let Ok(mut s) = automation().lock() {
            s.probing.remove(&owned);
        }
        let _ = tx.send(result);
    });
    match rx.recv_timeout(std::time::Duration::from_millis(1500)) {
        Ok(Ok(meta)) if meta.is_dir() || meta.is_file() => Ok(Some(file_identity(&meta))),
        Ok(Ok(_)) => Ok(None),
        Ok(Err(e)) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => Ok(None),
        _ => Err(()),
    }
}

/// Node's `${dev}:${ino}`. Windows exposes neither on stable Rust, so the
/// creation time stands in: a replaced folder still reads as changed.
fn file_identity(meta: &std::fs::Metadata) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        format!("{}:{}", meta.dev(), meta.ino())
    }
    #[cfg(not(unix))]
    {
        format!("0:{}", nanos(meta.created()))
    }
}

fn live_job_has_local_root(conn: &Connection, key: &str) -> rusqlite::Result<bool> {
    let jobs = query_all(
        conn,
        "SELECT roots FROM copyDiscoveryJobs WHERE mediaId IS NULL AND state IN ('queued','discovering','verifying','paused')",
        [],
        |r| r.get::<_, String>(0),
    )?;
    Ok(jobs.iter().any(|roots| {
        serde_json::from_str::<Vec<Value>>(roots)
            .unwrap_or_default()
            .iter()
            .map(Root::from_json)
            .any(|s| s.connection_id.is_none() && s.key == key)
    }))
}

/// Reconnect probes of monitored local roots (`tick`'s polling half).
fn auto_poll(conn: &Connection, db_path: &str, now_ms: i64) -> rusqlite::Result<()> {
    let roots = query_all(conn, "SELECT * FROM copyDiscoveryAutoRoots WHERE monitor = 1 AND connectionId IS NULL", [], AutoRoot::from_row)?;
    for chunk in roots.chunks(8) {
        let handles: Vec<_> = chunk
            .iter()
            .map(|root| {
                let key = root.key.clone();
                std::thread::spawn(move || probe_local(&key))
            })
            .collect();
        for (root, handle) in chunk.iter().zip(handles) {
            let Ok(Ok(observation)) = handle.join() else { continue };
            if runtime::active_db().as_deref() != Some(db_path) {
                return Ok(());
            }
            // Skip a root whose configuration changed while its request was pending.
            let latest = conn
                .query_row("SELECT * FROM copyDiscoveryAutoRoots WHERE id = ?1", [&root.id], AutoRoot::from_row)
                .optional()?;
            if !latest.is_some_and(|l| l.excluded == root.excluded && l.monitor) {
                continue;
            }
            conn.execute(
                "UPDATE copyDiscoveryAutoRoots SET available = ?1, identity = ?2, observedAt = ?3 WHERE id = ?4",
                params![i64::from(observation.is_some()), observation, now_ms, root.id],
            )?;
            let Some(identity) = &observation else { continue };
            if root.available == Some(1) && root.identity.as_deref() == Some(identity) {
                continue;
            }
            let already_checking = root.available.is_none() && live_job_has_local_root(conn, &root.key)?;
            if !already_checking {
                request_inner(conn, &[root.input()], "reconnect", false, now_ms, false)?;
            }
        }
    }
    Ok(())
}

/// One scheduler tick on the active library (`automation.tick()`).
fn automation_tick() {
    let Some(db_path) = runtime::active_db() else { return };
    let ident = identity(&db_path);
    let Ok(conn) = db::open_rw(&db_path) else { return };
    let now_ms = wall_ms();
    let queued = auto_configured(&conn, &ident).map_err(CdError::from).and_then(|_| auto_flush(&conn, &ident, now_ms));
    match queued {
        Ok(true) => kick(&db_path),
        Ok(false) => {}
        Err(e) => {
            if !e.code.contains("no such table") {
                eprintln!("[copy-discovery] automation: {}", e.code);
            }
        }
    }
    {
        let Ok(mut s) = automation().lock() else { return };
        if s.last_poll.is_some_and(|last| now_ms - last < 5000) {
            return;
        }
        s.last_poll = Some(now_ms);
    }
    if let Err(e) = auto_poll(&conn, &db_path, now_ms) {
        log_trigger_error(&e, "automation probe");
    }
}

/// Starts the once-a-second scheduler (`setInterval(automation.tick, 1000)`).
/// Ticks run on one thread, so a slow probe round delays the next tick instead
/// of overlapping it (Node's `polling` flag).
pub(crate) fn start_automation() {
    static STARTED: OnceLock<()> = OnceLock::new();
    if STARTED.set(()).is_err() {
        return;
    }
    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
        automation_tick();
    });
}

#[cfg(test)]
mod automation_tests {
    use super::*;

    fn auto_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE settings (option TEXT PRIMARY KEY, value TEXT);
             CREATE TABLE copyDiscoveryAutoRoots (
               id TEXT PRIMARY KEY NOT NULL, connectionId TEXT, key TEXT NOT NULL,
               excluded TEXT NOT NULL DEFAULT '[]', origin TEXT NOT NULL, monitor INTEGER NOT NULL DEFAULT 1,
               available INTEGER, identity TEXT, observedAt INTEGER);
             CREATE TABLE copyDiscoveryAutoRequests (
               rootId TEXT PRIMARY KEY NOT NULL REFERENCES copyDiscoveryAutoRoots(id) ON DELETE CASCADE,
               reasons TEXT NOT NULL, generation INTEGER NOT NULL DEFAULT 1,
               firstAt INTEGER NOT NULL, dueAt INTEGER NOT NULL, expanded INTEGER NOT NULL DEFAULT 0,
               jobId TEXT, submittedGeneration INTEGER);",
        )
        .unwrap();
        conn
    }

    fn requests(conn: &Connection) -> Vec<(String, i64, i64, i64)> {
        let mut st = conn.prepare("SELECT reasons, generation, firstAt, dueAt FROM copyDiscoveryAutoRequests").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap().map(Result::unwrap).collect()
    }

    #[test]
    fn requests_are_debounced_and_merge_reasons() {
        let conn = auto_db();
        let root = [AutoRootInput::remote("nas-1", "/share/videos")];
        request_inner(&conn, &root, "import", false, 1_000, false).unwrap();
        assert_eq!(requests(&conn), vec![(r#"["import"]"#.to_string(), 1, 1_000, 3_000)]);
        // A burst keeps postponing by 2 s but never past firstAt + 10 s.
        request_inner(&conn, &root, "folder_update", false, 9_500, false).unwrap();
        assert_eq!(requests(&conn), vec![(r#"["import","folder_update"]"#.to_string(), 2, 1_000, 11_000)]);
        let origin: String = conn.query_row("SELECT origin FROM copyDiscoveryAutoRoots", [], |r| r.get(0)).unwrap();
        assert_eq!(origin, "import");
    }

    #[test]
    fn disabled_trigger_and_relative_local_key_are_ignored() {
        let conn = auto_db();
        conn.execute("INSERT INTO settings (option, value) VALUES ('copyDiscoveryOnImport', '0')", []).unwrap();
        request_inner(&conn, &[AutoRootInput::remote("nas-1", "/a")], "import", false, 1_000, false).unwrap();
        assert!(requests(&conn).is_empty());
        request_inner(&conn, &[AutoRootInput::local("relative/dir", None)], "folder_update", false, 1_000, false).unwrap();
        assert!(requests(&conn).is_empty());
    }

    #[test]
    fn reconnect_only_touches_known_roots_of_that_connection() {
        let conn = auto_db();
        conn.execute_batch(
            "CREATE TABLE sourceCatalogRoots (id TEXT PRIMARY KEY, connectionId TEXT, rootKey TEXT);
             INSERT INTO sourceCatalogRoots VALUES ('c1', 'google-drive', 'folderA');",
        )
        .unwrap();
        notify_copy_source_connected(&conn, "nas-9");
        assert!(requests(&conn).is_empty());
        notify_copy_source_connected(&conn, "google-drive");
        let rows = requests(&conn);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, r#"["reconnect"]"#);
    }
}
