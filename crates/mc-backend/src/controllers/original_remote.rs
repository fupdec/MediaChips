//! NAS and Google Drive adapters for the original-operations worker.
//!
//! Ports the remote half of `api/services/originals/service.ts` (`open`, `stat`,
//! `hash`, `staged`), `resumableCopy.ts` and `driveOperation.ts`. The worker
//! runs on a plain thread, so every remote call is driven by a small tokio
//! runtime owned by the job; NAS uploads run as a task fed through a channel.

use std::future::Future;
use std::io::{Seek, SeekFrom};
use std::pin::Pin;

use futures_util::Stream;

use super::*;
use crate::controllers::cloud_drive::{drive_config, DriveConfig};
use crate::controllers::nas;
use crate::services::drive_transport::{self as dt, DriveErr, DriveFileMeta, DriveUploadRecovery, UploadReader};
use crate::services::nas_transport::{ByteStream, NasError, Transport};
use crate::services::scraper::encode_uri_component;

/// `RESUME_BLOCK_SIZE`.
pub(super) const RESUME_BLOCK: u64 = 8 * 1024 * 1024;
const FOLDER_MIME: &str = "application/vnd.google-apps.folder";

// ---------------------------------------------------------------- references

/// An `OriginalTarget`: a local key, a NAS key or a Drive file id.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Tgt {
    pub conn: Option<String>,
    pub key: String,
}

impl Tgt {
    pub(super) fn local(key: impl Into<String>) -> Tgt {
        Tgt { conn: None, key: key.into() }
    }

    pub(super) fn of(v: &Value) -> Tgt {
        Tgt { conn: str_of(v, "connectionId").map(str::to_string), key: str_of(v, "key").unwrap_or_default().to_string() }
    }

    pub(super) fn remote(&self) -> bool {
        self.conn.is_some()
    }

    pub(super) fn with_key(&self, key: impl Into<String>) -> Tgt {
        Tgt { conn: self.conn.clone(), key: key.into() }
    }

    /// The card path that refers to this original (`nasMediaPath` / `driveMediaPath`).
    pub(super) fn media_path(&self) -> String {
        match self.conn.as_deref() {
            None => self.key.clone(),
            Some(DRIVE) => format!("gdrive://{}", self.key),
            Some(c) => nas_media_path(c, &self.key),
        }
    }

    /// `path.dirname` (posix for remote keys).
    pub(super) fn dirname(&self) -> String {
        if self.remote() { posix_dirname(&self.key) } else { dirname(&self.key) }
    }

    /// A file next to this one (`staged(item)` uses it for `.mediachips-<id>.part`).
    pub(super) fn sibling(&self, name: &str) -> Tgt {
        let key = if self.remote() { posix_join(&posix_dirname(&self.key), name) } else { join(&dirname(&self.key), name) };
        self.with_key(key)
    }
}

/// `nasMediaPath(connectionId, key)`.
pub(super) fn nas_media_path(conn: &str, key: &str) -> String {
    format!("nas://{conn}/{}", key.split('/').map(encode_uri_component).collect::<Vec<_>>().join("/"))
}

fn posix_dirname(key: &str) -> String {
    match key.rfind('/') {
        None => ".".into(),
        Some(0) => "/".into(),
        Some(i) => key[..i].to_string(),
    }
}

fn posix_join(dir: &str, name: &str) -> String {
    if dir == "." || dir.is_empty() {
        name.to_string()
    } else if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

/// The `ext` column of a remote card: `extname(name).slice(1).toLowerCase()`.
pub(super) fn remote_ext(name: &str) -> String {
    extname(name).trim_start_matches('.').to_lowercase()
}

// ---------------------------------------------------------------- errors

const PASSED: &[&str] = &[
    "invalid_path", "invalid_file", "source_changed", "card_changed", "size_mismatch", "read_only", "library_changed",
    "cross_connection_move", "ambiguous_result", "upload_required", "no_space", "cancelled", "auth_required",
    "drive_write_authorization",
];
const AUTH: &[&str] = &["auth_required", "credentials_required", "credentials_missing", "invalid_grant", "expired", "authentication_failed"];
const DENIED: &[&str] = &["permission_denied", "access_denied", "outside_root", "EACCES", "EPERM"];
const NETWORK: &[&str] = &[
    "network_error", "ERR_NETWORK", "ECONNABORTED", "ETIMEDOUT", "ECONNREFUSED", "ECONNRESET", "ENOTFOUND", "EAI_AGAIN",
    "EHOSTUNREACH", "ENETUNREACH", "connection_closed",
];

/// `errorCode(err)` once `sourceFailure(err)` gave `failure`.
pub(super) fn error_code(code: &str, status: Option<u16>, failure: Option<&str>) -> String {
    if let Some(f) = failure {
        return f.to_string();
    }
    let c = match code {
        "EEXIST" | "EXISTS" | "conflict" => "conflict",
        "file_changed" | "source_version_changed" => "source_changed",
        "ENOSPC" | "EDQUOT" => "no_space",
        "EACCES" | "EPERM" | "permission_denied" => "permission_denied",
        "ENOENT" | "not_found" | "2" => "not_found",
        _ if status == Some(404) => "not_found",
        c if PASSED.contains(&c) => c,
        _ => "operation_failed",
    };
    c.to_string()
}

/// `sourceFailure(err)` for a NAS transport error.
pub(super) fn nas_failure(e: &NasError) -> Option<&'static str> {
    let c = e.code.as_str();
    if AUTH.contains(&c) || e.status == 401 || c == "530" {
        return Some("auth_required");
    }
    if e.status == 429 || c == "rate_limited" {
        return None;
    }
    if DENIED.contains(&c) || e.status == 403 || c == "3" {
        return Some("permission_denied");
    }
    if NETWORK.contains(&c) {
        return Some("network_error");
    }
    None
}

pub(super) fn nas_err(e: NasError) -> OErr {
    let status = Some(e.status).filter(|s| *s > 0);
    code(&error_code(&e.code, status, nas_failure(&e)))
}

pub(super) fn drive_err(e: DriveErr) -> OErr {
    code(&error_code(e.code.as_deref().unwrap_or(""), e.status, dt::source_failure(&e)))
}

/// `missing(err)` in `resumableCopy`.
fn nas_absent(e: &NasError) -> bool {
    matches!(e.code.as_str(), "ENOENT" | "not_found" | "2") || e.status == 404
}

// ---------------------------------------------------------------- md5 (Drive checksums)

/// MD5, only to compare a spool with Drive's `md5Checksum`.
pub(super) struct Md5 {
    state: [u32; 4],
    buf: Vec<u8>,
    len: u64,
}

const MD5_S: [u32; 64] = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16,
    23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
];

impl Md5 {
    pub(super) fn new() -> Md5 {
        Md5 { state: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476], buf: Vec::with_capacity(64), len: 0 }
    }

    fn block(&mut self, chunk: &[u8]) {
        let m: Vec<u32> = chunk.chunks(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect();
        let [mut a, mut b, mut c, mut d] = self.state;
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let k = ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32;
            let f = f.wrapping_add(a).wrapping_add(k).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(MD5_S[i]));
        }
        for (s, v) in self.state.iter_mut().zip([a, b, c, d]) {
            *s = s.wrapping_add(v);
        }
    }

    pub(super) fn update(&mut self, mut data: &[u8]) {
        self.len += data.len() as u64;
        if !self.buf.is_empty() {
            let take = (64 - self.buf.len()).min(data.len());
            self.buf.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.buf.len() == 64 {
                let full = std::mem::take(&mut self.buf);
                self.block(&full);
            }
        }
        while data.len() >= 64 {
            self.block(&data[..64]);
            data = &data[64..];
        }
        self.buf.extend_from_slice(data);
    }

    pub(super) fn hex(mut self) -> String {
        let bits = self.len.wrapping_mul(8);
        let mut tail = std::mem::take(&mut self.buf);
        tail.push(0x80);
        while tail.len() % 64 != 56 {
            tail.push(0);
        }
        tail.extend_from_slice(&bits.to_le_bytes());
        for chunk in tail.chunks(64) {
            self.block(chunk);
        }
        self.state.iter().flat_map(|s| s.to_le_bytes()).map(|b| format!("{b:02x}")).collect()
    }
}

/// `fileChecksum(filename)`.
fn md5_file(path: &std::path::Path, abort: &AtomicBool) -> Result<String, OErr> {
    let mut file = std::fs::File::open(path).map_err(io_err)?;
    let mut digest = Md5::new();
    let mut buf = vec![0u8; BLOCK];
    loop {
        if abort.load(Ordering::Relaxed) {
            return Err(OErr::Abort);
        }
        let n = file.read(&mut buf).map_err(io_err)?;
        if n == 0 {
            return Ok(digest.hex());
        }
        digest.update(&buf[..n]);
    }
}

fn hex(d: Sha256) -> String {
    d.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

// ---------------------------------------------------------------- adapters

type Chunks = Pin<Box<dyn Stream<Item = Result<Bytes, OErr>> + Send>>;
type NasFut<'t, T> = Pin<Box<dyn Future<Output = Result<T, NasError>> + Send + 't>>;

/// A byte range being read from an original.
pub(super) enum Reader {
    File(std::fs::File, u64),
    Stream(Chunks),
    Empty,
}

/// A destination being written (`adapter.write` / `adapter.resumeWrite`).
pub(super) enum Writer {
    File(std::fs::File),
    Nas { tx: Option<tokio::sync::mpsc::Sender<Result<Bytes, NasError>>>, task: tokio::task::JoinHandle<Result<(), NasError>> },
}

/// Per-job remote state: the runtime and the NAS connection contexts.
#[derive(Default)]
pub(super) struct Remote {
    rt: Option<tokio::runtime::Runtime>,
    nas: HashMap<String, nas::Ctx>,
}

/// `item.resume`.
#[derive(Clone)]
struct Checkpoint {
    source_version: String,
    source_size: i64,
    bytes: i64,
    blocks: Vec<String>,
}

impl Run<'_> {
    fn ensure_rt(&mut self) -> Result<(), OErr> {
        if self.remote.rt.is_none() {
            let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().map_err(io_err)?;
            self.remote.rt = Some(rt);
        }
        Ok(())
    }

    fn ensure_ctx(&mut self, conn: &str) -> Result<(), OErr> {
        self.ensure_rt()?;
        if !self.remote.nas.contains_key(conn) {
            let ctx = nas::context_for(self.db_file, conn).map_err(nas_err)?;
            self.remote.nas.insert(conn.to_string(), ctx);
        }
        Ok(())
    }

    /// Opens a transport for one adapter call (`using(db, ref, run)`).
    fn nas_raw<T>(&mut self, conn: &str, op: impl for<'t> FnOnce(&'t mut Transport) -> NasFut<'t, T>) -> Result<Result<T, NasError>, OErr> {
        self.check_abort()?;
        self.ensure_ctx(conn)?;
        let (Some(rt), Some(ctx)) = (self.remote.rt.as_ref(), self.remote.nas.get(conn)) else { return Err(code("operation_failed")) };
        Ok(rt.block_on(async move {
            let mut t = nas::open(ctx).await?;
            op(&mut t).await
        }))
    }

    fn nas_call<T>(&mut self, conn: &str, op: impl for<'t> FnOnce(&'t mut Transport) -> NasFut<'t, T>) -> Result<T, OErr> {
        self.nas_raw(conn, op)?.map_err(nas_err)
    }

    fn drive_raw<T>(&mut self, fut: impl Future<Output = Result<T, DriveErr>>) -> Result<Result<T, DriveErr>, OErr> {
        self.check_abort()?;
        self.ensure_rt()?;
        let rt = self.remote.rt.as_ref().ok_or_else(|| code("operation_failed"))?;
        Ok(rt.block_on(fut))
    }

    pub(super) fn drive_call<T>(&mut self, fut: impl Future<Output = Result<T, DriveErr>>) -> Result<T, OErr> {
        self.drive_raw(fut)?.map_err(drive_err)
    }

    /// `getFileMeta`, `None` when Drive answers 404.
    pub(super) fn drive_stat(&mut self, cfg: &DriveConfig, id: &str) -> Result<Option<DriveFileMeta>, OErr> {
        if !dt::valid_file_id(id) {
            return Err(code("operation_failed"));
        }
        match self.drive_raw(dt::get_file_meta(cfg, id))? {
            Ok(m) => Ok(Some(m)),
            Err(e) if e.is_not_found() => Ok(None),
            Err(e) => Err(drive_err(e)),
        }
    }

    /// `maybeStat(db, ref)`.
    pub(super) fn st(&mut self, t: &Tgt) -> Result<Option<Stat>, OErr> {
        match t.conn.clone().as_deref() {
            None => maybe_stat(&t.key),
            Some(DRIVE) => {
                let cfg = drive_config();
                Ok(self.drive_stat(&cfg, &t.key)?.map(|m| Stat {
                    size: m.size as i64,
                    is_dir: m.is_folder(),
                    version: m.version(),
                    content_type: m.mime_type.clone(),
                }))
            }
            Some(c) => {
                let key = t.key.clone();
                match self.nas_raw(c, move |tr| Box::pin(async move { tr.stat(&key).await }))? {
                    Ok(f) => Ok(Some(Stat {
                        size: f.size as i64,
                        is_dir: f.is_directory,
                        version: f.version(),
                        content_type: media_file_content_type(&f.name).unwrap_or("application/octet-stream").to_string(),
                    })),
                    Err(e) if nas_absent(&e) => Ok(None),
                    Err(e) => Err(nas_err(e)),
                }
            }
        }
    }

    pub(super) fn stat_req(&mut self, t: &Tgt) -> Result<Stat, OErr> {
        self.st(t)?.ok_or_else(|| code("not_found"))
    }

    /// Bytes `start..total` of an original. A ranged read the source cannot serve
    /// fails with `range_not_supported`.
    fn open_read(&mut self, t: &Tgt, start: u64, total: u64) -> Result<Reader, OErr> {
        if start >= total {
            return Ok(Reader::Empty);
        }
        match t.conn.clone().as_deref() {
            None => {
                let mut f = std::fs::File::open(local_original_key(&t.key)?).map_err(io_err)?;
                f.seek(SeekFrom::Start(start)).map_err(io_err)?;
                Ok(Reader::File(f, total - start))
            }
            Some(DRIVE) => {
                let cfg = drive_config();
                let range = (start > 0).then(|| format!("bytes={start}-{}", total - 1));
                let download = self.drive_call(dt::download(&cfg, &t.key, range.as_deref()))?;
                let (status, content_range, chunks): (u16, Option<String>, Chunks) = match download {
                    dt::Download::Live(resp) => {
                        let status = resp.status().as_u16();
                        let cr = resp.headers().get("content-range").and_then(|v| v.to_str().ok()).map(str::to_string);
                        let chunks = futures_util::stream::unfold(Some(resp), |resp| async move {
                            let mut resp = resp?;
                            match resp.chunk().await {
                                Ok(Some(b)) => Some((Ok(b), Some(resp))),
                                Ok(None) => None,
                                Err(_) => Some((Err(code("network_error")), None)),
                            }
                        });
                        (status, cr, Box::pin(chunks))
                    }
                    dt::Download::Mock { status, headers, body } => {
                        let cr = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-range")).map(|(_, v)| v.clone());
                        (status, cr, Box::pin(futures_util::stream::iter([Ok(Bytes::from(body))])))
                    }
                };
                if start > 0 && !(status == 206 && content_range.as_deref() == Some(&format!("bytes {start}-{}/{total}", total - 1))) {
                    return Err(code(if status == 200 { "range_not_supported" } else { "size_mismatch" }));
                }
                if start == 0 && status != 200 {
                    return Err(code("size_mismatch"));
                }
                Ok(Reader::Stream(chunks))
            }
            Some(c) => {
                self.check_abort()?;
                self.ensure_ctx(c)?;
                let (Some(rt), Some(ctx)) = (self.remote.rt.as_ref(), self.remote.nas.get(c)) else { return Err(code("operation_failed")) };
                let key = t.key.clone();
                let stream = rt.block_on(async {
                    let tr = nas::open(ctx).await?;
                    tr.read(&key, start, total - 1).await
                });
                match stream {
                    Ok(s) => Ok(Reader::Stream(Box::pin(s.map(|r| r.map_err(nas_err))))),
                    Err(e) if matches!(e.code.as_str(), "range_not_supported" | "invalid_range") && start > 0 => {
                        Err(code("range_not_supported"))
                    }
                    Err(e) => Err(nas_err(e)),
                }
            }
        }
    }

    fn next_chunk(&mut self, reader: &mut Reader) -> Result<Option<Bytes>, OErr> {
        self.check_abort()?;
        match reader {
            Reader::Empty => Ok(None),
            Reader::File(f, remaining) => {
                if *remaining == 0 {
                    return Ok(None);
                }
                let mut buf = vec![0u8; (*remaining).min(BLOCK as u64) as usize];
                let n = f.read(&mut buf).map_err(io_err)?;
                if n == 0 {
                    return Ok(None);
                }
                buf.truncate(n);
                *remaining -= n as u64;
                Ok(Some(Bytes::from(buf)))
            }
            Reader::Stream(s) => {
                self.ensure_rt()?;
                let rt = self.remote.rt.as_ref().ok_or_else(|| code("operation_failed"))?;
                rt.block_on(s.next()).transpose()
            }
        }
    }

    /// `hash(db, ref)`.
    pub(super) fn hash_t(&mut self, t: &Tgt) -> Result<String, OErr> {
        if !t.remote() {
            return self.hash(&local_original_key(&t.key)?);
        }
        let size = self.stat_req(t)?.size as u64;
        let mut reader = self.open_read(t, 0, size)?;
        let mut digest = Sha256::new();
        while let Some(chunk) = self.next_chunk(&mut reader)? {
            digest.update(&chunk);
        }
        Ok(hex(digest))
    }

    pub(super) fn remove_t(&mut self, t: &Tgt) -> Result<(), OErr> {
        match t.conn.clone().as_deref() {
            None => std::fs::remove_file(local_original_key(&t.key)?).map_err(io_err),
            Some(DRIVE) => Err(code("read_only")),
            Some(c) => {
                let key = t.key.clone();
                self.nas_call(c, move |tr| Box::pin(async move { tr.remove(&key).await }))
            }
        }
    }

    pub(super) fn move_t(&mut self, from: &Tgt, to: &Tgt) -> Result<(), OErr> {
        if from.conn != to.conn {
            return Err(code("cross_connection_move"));
        }
        match from.conn.clone().as_deref() {
            None => local_move(&from.key, &to.key),
            Some(DRIVE) => Err(code("read_only")),
            Some(c) => {
                let (a, b) = (from.key.clone(), to.key.clone());
                self.nas_call(c, move |tr| Box::pin(async move { tr.move_to(&a, &b).await }))
            }
        }
    }

    pub(super) fn mkdir_t(&mut self, t: &Tgt) -> Result<(), OErr> {
        match t.conn.clone().as_deref() {
            None => std::fs::create_dir(local_original_key(&t.key)?).map_err(io_err),
            Some(DRIVE) => Err(code("read_only")),
            Some(c) => {
                let key = t.key.clone();
                self.nas_call(c, move |tr| Box::pin(async move { tr.mkdir(&key).await }))
            }
        }
    }

    /// `adapter.capabilities.move` / `.delete`: local and NAS originals are always
    /// writable; Drive needs a write authorization.
    pub(super) fn writable(&self, t: &Tgt) -> bool {
        t.conn.as_deref() != Some(DRIVE)
            || crate::controllers::cloud_drive::service_status(&drive_config())
                .get("capabilities")
                .and_then(|c| c.get("move"))
                .and_then(Value::as_bool)
                .unwrap_or(false)
    }

    /// Whether a destination can continue a partial file (`adapter.resumeWrite`).
    fn resumable(&mut self, t: &Tgt) -> Result<bool, OErr> {
        match t.conn.clone().as_deref() {
            None => Ok(true),
            Some(DRIVE) => Ok(false),
            Some(c) => self.nas_call(c, |tr| Box::pin(async move { Ok(tr.supports_resume()) })),
        }
    }

    fn open_write(&mut self, t: &Tgt, total: u64, offset: u64) -> Result<Writer, OErr> {
        match t.conn.clone().as_deref() {
            None => {
                let key = local_original_key(&t.key)?;
                let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(offset == 0).open(&key).map_err(io_err)?;
                if offset > 0 {
                    f.set_len(offset).map_err(io_err)?;
                    f.seek(SeekFrom::Start(offset)).map_err(io_err)?;
                }
                Ok(Writer::File(f))
            }
            Some(DRIVE) => Err(code("read_only")),
            Some(c) => {
                self.check_abort()?;
                self.ensure_ctx(c)?;
                let (Some(rt), Some(ctx)) = (self.remote.rt.as_ref(), self.remote.nas.get(c)) else { return Err(code("operation_failed")) };
                let ctx = ctx.clone();
                let key = t.key.clone();
                let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, NasError>>(4);
                let input: ByteStream = Box::pin(futures_util::stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|v| (v, rx)) }));
                let task = rt.spawn(async move {
                    let mut tr = nas::open(&ctx).await?;
                    let mut progress = |_: u64| {};
                    if offset > 0 {
                        tr.resume_write(&key, input, total, offset, &mut progress).await
                    } else {
                        tr.write(&key, input, total, &mut progress).await
                    }
                });
                Ok(Writer::Nas { tx: Some(tx), task })
            }
        }
    }

    fn write_chunk(&mut self, w: &mut Writer, chunk: Bytes) -> Result<(), OErr> {
        match w {
            Writer::File(f) => f.write_all(&chunk).map_err(io_err),
            Writer::Nas { tx, .. } => {
                let sent = tx.as_ref().map(|tx| tx.blocking_send(Ok(chunk)).is_ok()).unwrap_or(false);
                if sent { Ok(()) } else { Err(code("connection_closed")) }
            }
        }
    }

    fn finish_write(&mut self, w: Writer) -> Result<(), OErr> {
        match w {
            Writer::File(f) => f.sync_all().map_err(io_err),
            Writer::Nas { tx, task } => {
                drop(tx);
                let rt = self.remote.rt.as_ref().ok_or_else(|| code("operation_failed"))?;
                match rt.block_on(task) {
                    Ok(r) => r.map_err(nas_err),
                    Err(_) => Err(code("operation_failed")),
                }
            }
        }
    }

    fn checkpoint(&self, r: Ref) -> Option<Checkpoint> {
        let v = self.item(r).get("resume")?;
        Some(Checkpoint {
            source_version: str_of(v, "sourceVersion").unwrap_or_default().to_string(),
            source_size: v.get("sourceSize").and_then(Value::as_i64).unwrap_or(-1),
            bytes: v.get("bytes").and_then(Value::as_i64).unwrap_or(0),
            blocks: v.get("blocks").and_then(Value::as_array).map(|a| a.iter().filter_map(|b| b.as_str().map(str::to_string)).collect()).unwrap_or_default(),
        })
    }

    fn set_checkpoint(&mut self, r: Ref, c: &Checkpoint) {
        self.set(
            r,
            "resume",
            json!({ "sourceVersion": c.source_version, "sourceSize": c.source_size, "bytes": c.bytes, "blocks": c.blocks }),
        );
    }

    /// `resumableCopy`: copies `source` to `destination` in journaled 8 MiB blocks and
    /// returns the SHA-256 of the copied bytes. A restart only trusts blocks that are on
    /// the destination and still hash to the journal.
    pub(super) fn copy_to_stage(&mut self, r: Ref, source: &Tgt, destination: &Tgt, mut expected: Option<String>) -> Result<String, OErr> {
        loop {
            self.check_abort()?;
            self.assert_card(r, false)?;
            let total = self.n(r, "total").unwrap_or_default();
            let before = self.stat_req(source)?;
            let resume = self.checkpoint(r);
            if before.is_dir
                || before.version.is_empty()
                || before.size != total
                || expected.as_ref().is_some_and(|v| *v != before.version)
                || resume.as_ref().is_some_and(|c| c.source_version != before.version || c.source_size != before.size)
            {
                return Err(code("source_changed"));
            }
            let mut cp = match resume {
                Some(c) => c,
                None => {
                    let c = Checkpoint { source_version: before.version.clone(), source_size: before.size, bytes: 0, blocks: vec![] };
                    self.set_checkpoint(r, &c);
                    self.save()?;
                    c
                }
            };
            let total_u = total.max(0) as u64;
            let mut offset = 0u64;
            let mut digest = Sha256::new();
            let existing = self.st(destination)?;
            if let Some(file) = existing.as_ref().filter(|f| !f.is_dir) {
                if self.resumable(destination)? {
                    let size = file.size.max(0) as u64;
                    let retained = (cp.blocks.len() as u64).min(size / RESUME_BLOCK);
                    offset = (retained * RESUME_BLOCK).min(total_u);
                    // A final short block is reusable only when the entire file reached disk.
                    if size == total_u && cp.bytes == total {
                        offset = total_u;
                    }
                    if offset > 0 {
                        let mut reader = self.open_read(destination, 0, offset).map_err(|e| match e {
                            OErr::Code(c) if c == "range_not_supported" => code("size_mismatch"),
                            e => e,
                        })?;
                        let (mut bytes, mut block, mut block_bytes, mut block_digest) = (0u64, 0usize, 0u64, Sha256::new());
                        while let Some(chunk) = self.next_chunk(&mut reader)? {
                            bytes += chunk.len() as u64;
                            if bytes > offset {
                                return Err(code("size_mismatch"));
                            }
                            digest.update(&chunk);
                            let mut start = 0usize;
                            while start < chunk.len() {
                                let end = chunk.len().min(start + (RESUME_BLOCK - block_bytes) as usize);
                                block_digest.update(&chunk[start..end]);
                                block_bytes += (end - start) as u64;
                                start = end;
                                if block_bytes == RESUME_BLOCK || (bytes == offset && start == chunk.len()) {
                                    let got = hex(std::mem::take(&mut block_digest));
                                    if cp.blocks.get(block) != Some(&got) {
                                        return Err(code("size_mismatch"));
                                    }
                                    block += 1;
                                    block_bytes = 0;
                                }
                            }
                        }
                        if bytes != offset {
                            return Err(code("size_mismatch"));
                        }
                    }
                }
            }
            if offset == 0 {
                if existing.is_some() {
                    self.remove_t(destination)?;
                }
                cp.blocks.clear();
                cp.bytes = 0;
            } else {
                cp.blocks.truncate(offset.div_ceil(RESUME_BLOCK) as usize);
                cp.bytes = offset as i64;
            }
            self.set_checkpoint(r, &cp);
            self.set(r, "bytes", json!(offset));
            self.save()?;
            self.progress(r, offset as i64)?;
            if offset < total_u || (total_u == 0 && existing.is_none()) {
                let mut reader = match self.open_read(source, offset, total_u) {
                    Err(OErr::Code(c)) if c == "range_not_supported" => {
                        // Removing only the staging file lets transports without Range restart safely.
                        self.del(r, "resume");
                        self.save()?;
                        self.remove_t(destination)?;
                        expected = Some(before.version.clone());
                        continue;
                    }
                    other => other?,
                };
                let mut writer = self.open_write(destination, total_u, offset)?;
                let (mut bytes, mut block_bytes, mut block_digest) = (offset, 0u64, Sha256::new());
                let mut blocks_since_check = 0;
                let streamed = (|| -> Result<(), OErr> {
                    while let Some(chunk) = self.next_chunk(&mut reader)? {
                        bytes += chunk.len() as u64;
                        if bytes > total_u {
                            return Err(code("size_mismatch"));
                        }
                        digest.update(&chunk);
                        let mut start = 0usize;
                        while start < chunk.len() {
                            let end = chunk.len().min(start + (RESUME_BLOCK - block_bytes) as usize);
                            block_digest.update(&chunk[start..end]);
                            block_bytes += (end - start) as u64;
                            start = end;
                            if block_bytes == RESUME_BLOCK {
                                cp.blocks.push(hex(std::mem::take(&mut block_digest)));
                                cp.bytes += block_bytes as i64;
                                block_bytes = 0;
                                self.set_checkpoint(r, &cp);
                                self.save()?;
                                blocks_since_check += 1;
                                if blocks_since_check % 4 == 0 {
                                    self.assert_card(r, false)?;
                                }
                            }
                        }
                        self.write_chunk(&mut writer, chunk)?;
                        self.progress(r, bytes as i64)?;
                    }
                    if bytes != total_u {
                        return Err(code("size_mismatch"));
                    }
                    Ok(())
                })();
                let finished = self.finish_write(writer);
                streamed?;
                finished?;
                if block_bytes > 0 {
                    cp.blocks.push(hex(block_digest));
                    cp.bytes += block_bytes as i64;
                    self.set_checkpoint(r, &cp);
                    self.save()?;
                }
            }
            let after = self.stat_req(source)?;
            self.check_abort()?;
            if after.version != before.version || after.size != before.size {
                return Err(code("source_changed"));
            }
            let written = self.stat_req(destination)?;
            if written.is_dir || written.size != total {
                return Err(code("size_mismatch"));
            }
            return Ok(hex(digest));
        }
    }

    /// Updates the remote location rows of a card whose original moved on its connection.
    pub(super) fn relink_remote_location(&mut self, r: Ref, source: &Tgt, target: &Tgt, version: &str) -> Result<(), OErr> {
        let (Some(conn), Some(mid)) = (source.conn.as_deref(), self.n(r, "mediaId")) else { return Ok(()) };
        let now = crate::timestamps::now_iso(self.conn)?;
        let tx = self.conn.unchecked_transaction()?;
        let ids: Vec<i64> = {
            let mut stmt = tx.prepare("SELECT id FROM mediaLocations WHERE connectionId = ?1 AND resourceKey = ?2 AND mediaId = ?3")?;
            let rows = stmt.query_map(params![conn, source.key, mid], |row| row.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        for id in ids {
            tx.execute(
                "UPDATE mediaLocations SET resourceKey = ?1, version = ?2, availability = 'available', lastVerifiedAt = ?3 WHERE id = ?4",
                params![target.key, version, now, id],
            )?;
            tx.execute("UPDATE offlineCopies SET version = ?1 WHERE locationId = ?2", params![version, id])?;
        }
        tx.execute(
            "DELETE FROM sourceCatalogEntries WHERE resourceKey = ?1 AND rootId IN (SELECT id FROM sourceCatalogRoots WHERE connectionId = ?2)",
            params![source.key, conn],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// `names(parent)`: the names in a Drive folder other than this item's own file.
    fn drive_names(&mut self, cfg: &DriveConfig, parent: &str, skip: &[Option<String>]) -> Result<HashSet<String>, OErr> {
        let (mut names, mut tokens, mut token, mut count) = (HashSet::new(), HashSet::new(), None::<String>, 0usize);
        loop {
            let page = self.drive_call(dt::list_folder(cfg, parent, token.as_deref()))?;
            for file in &page.files {
                if !skip.iter().any(|s| s.as_deref() == Some(file.id.as_str())) {
                    names.insert(file.name.clone());
                }
            }
            count += page.files.len();
            if count > 500_000 || page.next_page_token.as_ref().is_some_and(|t| tokens.contains(t)) {
                return Err(code("operation_failed"));
            }
            token = page.next_page_token;
            match &token {
                Some(t) => {
                    tokens.insert(t.clone());
                }
                None => return Ok(names),
            }
        }
    }

    fn drive_guard(&self, r: Ref) -> Result<(), OErr> {
        self.check_abort()?;
        self.assert_card(r, false)
    }

    fn drive_skip(&self, r: Ref) -> [Option<String>; 2] {
        [str_of(&self.item(r)["drive"], "fileId").map(str::to_string), self.source_key(r)]
    }

    /// `runDriveOriginal`: Drive ids survive rename/move; reserved ids make creation safe to retry.
    pub(super) fn run_drive(&mut self, r: Ref) -> Result<(), OErr> {
        let cfg = drive_config();
        let kind = self.s(r, "kind").unwrap_or_default();
        let item_id = self.s(r, "id").unwrap_or_default();
        let spool_path = spool(self.db_file, &item_id);
        let source_id = self.source_key(r);
        let source = match &source_id {
            Some(id) => self.drive_stat(&cfg, id)?,
            None => None,
        };
        if self.s(r, "phase").as_deref() == Some("pending") {
            if source_id.is_some() && source.is_none() {
                return Err(code("not_found"));
            }
            if let Some(s) = &source {
                if self.s(r, "version").is_some_and(|v| !v.is_empty() && v != s.version()) {
                    return Err(code("source_changed"));
                }
                if s.mime_type.starts_with("application/vnd.google-apps.") {
                    return Err(code("invalid_file"));
                }
                self.set(r, "version", json!(s.version()));
                self.set(r, "total", json!(s.size));
            }
            let mut drive = Map::new();
            let put = |m: &mut Map<String, Value>, k: &str, v: Option<String>| {
                if let Some(v) = v {
                    m.insert(k.into(), json!(v));
                }
            };
            if kind == "delete" {
                let s = source.as_ref().ok_or_else(|| code("not_found"))?;
                put(&mut drive, "fileId", source_id.clone());
                put(&mut drive, "parentId", Some(String::new()));
                put(&mut drive, "name", Some(s.name.clone()));
                put(&mut drive, "sourceName", Some(s.name.clone()));
                put(&mut drive, "checksum", s.md5_checksum.clone());
                put(&mut drive, "etag", s.etag.clone());
                self.set(r, "drive", Value::Object(drive));
            } else {
                let parent = self.drive_stat(&cfg, &self.target_key(r))?;
                let Some(parent) = parent.filter(|p| p.mime_type == FOLDER_MIME) else { return Err(code("invalid_path")) };
                if kind == "rename" && !source.as_ref().and_then(|s| s.parents.as_ref()).is_some_and(|p| p.contains(&parent.id)) {
                    return Err(code("invalid_path"));
                }
                let mut name = str_of(&self.item(r)["target"], "name").unwrap_or_default().to_string();
                if name.is_empty() && kind == "move" {
                    name = source.as_ref().map(|s| s.name.clone()).unwrap_or_default();
                }
                if !valid_drive_name(&name) {
                    return Err(code("invalid_path"));
                }
                put(&mut drive, "fileId", source_id.clone());
                put(&mut drive, "parentId", Some(parent.id.clone()));
                put(&mut drive, "name", Some(name.clone()));
                put(&mut drive, "sourceName", source.as_ref().map(|s| s.name.clone()));
                put(&mut drive, "checksum", source.as_ref().and_then(|s| s.md5_checksum.clone()));
                put(&mut drive, "etag", source.as_ref().and_then(|s| s.etag.clone()));
                self.set(r, "drive", Value::Object(drive));
                let existing = self.drive_names(&cfg, &parent.id, &self.drive_skip(r))?;
                if existing.contains(&name) {
                    match self.s(r, "conflict").as_deref() {
                        Some("skip") => {
                            self.set(r, "state", json!("skipped"));
                            return self.save();
                        }
                        Some("fail") => return Err(code("conflict")),
                        _ => {
                            self.item_mut(r)["drive"]["name"] = json!(free_drive_name(&existing, &name, kind == "mkdir"));
                        }
                    }
                }
                if kind == "upload" {
                    if self.item(r).get("readyUpload") != Some(&Value::Bool(true)) {
                        return Err(code("upload_required"));
                    }
                    let size = self.n(r, "uploadSize").unwrap_or_default();
                    self.set(r, "total", json!(size));
                    let checksum = md5_file(&spool_path, &self.abort)?;
                    self.item_mut(r)["drive"]["checksum"] = json!(checksum);
                    let version = stat(&spool_path.to_string_lossy())?.version;
                    self.item_mut(r)["drive"]["spoolVersion"] = json!(version);
                }
                if source_id.is_none() {
                    let id = self.drive_call(dt::generate_id(&cfg))?;
                    self.item_mut(r)["drive"]["fileId"] = json!(id);
                }
            }
            self.set(r, "phase", json!("prepared"));
            self.save()?;
        }
        let drive_s = |run: &Self, k: &str| str_of(&run.item(r)["drive"], k).map(str::to_string);
        let id = drive_s(self, "fileId").unwrap_or_default();
        let total = self.n(r, "total").unwrap_or_default();
        if kind == "delete" {
            if let Some(current) = self.drive_stat(&cfg, &id)? {
                if Some(current.version()) != self.s(r, "version") {
                    return Err(code("source_changed"));
                }
                self.set(r, "phase", json!("mutating"));
                self.save()?;
                self.drive_guard(r)?;
                self.drive_call(dt::remove(&cfg, &id, current.etag.as_deref()))?;
            }
            self.drive_guard(r)?;
            self.conn.execute("UPDATE mediaLocations SET availability = 'unavailable' WHERE connectionId = ?1 AND resourceKey = ?2", params![DRIVE, id])?;
            self.conn.execute("UPDATE verifiedMediaCopies SET availability = 'unavailable' WHERE path = ?1", [format!("gdrive://{id}")])?;
            self.set(r, "phase", json!("removed"));
            self.save()?;
        } else {
            let parent_id = drive_s(self, "parentId").unwrap_or_default();
            let mut current = self.drive_stat(&cfg, &id)?;
            if current.is_none() && source_id.is_some() {
                return Err(code("not_found"));
            }
            if current.is_none() {
                self.set(r, "phase", json!("mutating"));
                self.save()?;
                self.drive_guard(r)?;
                let name = drive_s(self, "name").unwrap_or_default();
                let content_type = media_file_content_type(&name).unwrap_or("application/octet-stream").to_string();
                let created = if kind == "upload" {
                    let file = stat(&spool_path.to_string_lossy())?;
                    let spool_version = drive_s(self, "spoolVersion");
                    if file.size != total
                        || spool_version.is_some_and(|v| !v.is_empty() && v != file.version)
                        || Some(md5_file(&spool_path, &self.abort)?) != drive_s(self, "checksum")
                    {
                        return Err(code("source_changed"));
                    }
                    let mut recovery = SpoolRecovery {
                        session: drive_s(self, "uploadSession"),
                        path: spool_path.clone(),
                        abort: self.abort.clone(),
                        conn: db::open_rw(self.db_file).map_err(|_| code("operation_failed"))?,
                        job: self.job.clone(),
                        r,
                        saved: None,
                    };
                    let part = format!(".mediachips-{item_id}.part");
                    let result = self.drive_raw(dt::create(
                        &cfg,
                        &id,
                        &parent_id,
                        &part,
                        None,
                        Some(total.max(0) as u64),
                        Some(&content_type),
                        Some(&mut recovery as &mut dyn DriveUploadRecovery),
                    ))?;
                    if let Some((session, bytes)) = recovery.saved.take() {
                        let drive = &mut self.item_mut(r)["drive"];
                        match session {
                            Some(s) => drive["uploadSession"] = json!(s),
                            None => {
                                if let Some(o) = drive.as_object_mut() {
                                    o.remove("uploadSession");
                                }
                            }
                        }
                        drive["uploadBytes"] = json!(bytes);
                        self.set(r, "bytes", json!(bytes));
                    }
                    result.map_err(drive_err)?
                } else {
                    let ct = (kind != "mkdir").then_some(content_type.as_str());
                    self.drive_call(dt::create(&cfg, &id, &parent_id, &name, None, None, ct, None))?
                };
                current = Some(created);
            }
            let mut current = current.ok_or_else(|| code("not_found"))?;
            let checksum = drive_s(self, "checksum");
            if kind != "mkdir" && (current.size as i64 != total || checksum.is_none() || current.md5_checksum != checksum) {
                return Err(code("source_changed"));
            }
            if kind == "mkdir" && current.mime_type != FOLDER_MIME {
                return Err(code("conflict"));
            }
            let skip = self.drive_skip(r);
            let occupied = self.drive_names(&cfg, &parent_id, &skip)?;
            let mut name = drive_s(self, "name").unwrap_or_default();
            if occupied.contains(&name) {
                if self.s(r, "conflict").as_deref() != Some("keep-both") {
                    return Err(code("conflict"));
                }
                name = free_drive_name(&occupied, &name, kind == "mkdir");
                self.item_mut(r)["drive"]["name"] = json!(name);
                self.save()?;
            }
            if current.name != name || !current.parents.as_ref().is_some_and(|p| p.contains(&parent_id)) {
                // A failed reply may already have applied the change: compare before writing again.
                if source_id.is_some() && self.s(r, "phase").as_deref() == Some("prepared") && Some(current.version()) != self.s(r, "version") {
                    return Err(code("source_changed"));
                }
                if self.drive_names(&cfg, &parent_id, &skip)?.contains(&name) {
                    return Err(code("conflict"));
                }
                self.set(r, "phase", json!("mutating"));
                self.save()?;
                self.drive_guard(r)?;
                current = self.drive_call(dt::update(&cfg, &id, &name, Some(&parent_id), current.etag.as_deref()))?;
            }
            self.set(r, "phase", json!("published"));
            self.save()?;
            self.drive_guard(r)?;
            if self.drive_names(&cfg, &parent_id, &skip)?.contains(&name) {
                return Err(code("conflict"));
            }
            if source_id.is_some() {
                let mid = self.n(r, "mediaId").unwrap_or_default();
                let version = current.version();
                let now = crate::timestamps::now_iso(self.conn)?;
                let tx = self.conn.unchecked_transaction()?;
                // The gdrive:// identity and the user's title stay unchanged.
                tx.execute("UPDATE media SET basename = ?1, ext = ?2 WHERE id = ?3", params![current.name, remote_ext(&current.name), mid])?;
                let ids: Vec<i64> = {
                    let mut stmt = tx.prepare("SELECT id FROM mediaLocations WHERE mediaId = ?1 AND connectionId = ?2 AND resourceKey = ?3")?;
                    let rows = stmt.query_map(params![mid, DRIVE, id], |row| row.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
                    rows
                };
                for loc in ids {
                    tx.execute(
                        "UPDATE mediaLocations SET version = ?1, availability = 'available', lastVerifiedAt = ?2 WHERE id = ?3",
                        params![version, now, loc],
                    )?;
                    tx.execute("UPDATE offlineCopies SET version = ?1 WHERE locationId = ?2", params![version, loc])?;
                }
                tx.commit()?;
            }
            self.set(r, "phase", json!("linked"));
            self.save()?;
        }
        self.set(r, "state", json!("completed"));
        self.set(r, "bytes", json!(total));
        self.del(r, "error");
        self.save()?;
        if kind == "upload" {
            let _ = std::fs::remove_file(&spool_path);
        }
        Ok(())
    }
}

/// Drive refuses separators, control characters and the dot names.
pub(super) fn valid_drive_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.chars().any(|c| c == '/' || c == '\\' || (c as u32) < 0x20)
}

/// `stem (n)ext`, the first free name for keep-both.
pub(super) fn free_drive_name(taken: &HashSet<String>, name: &str, folder: bool) -> String {
    let ext = if folder { String::new() } else { extname(name) };
    let stem = &name[..name.len() - ext.len()];
    let mut n = 1;
    while taken.contains(&format!("{stem} ({n}){ext}")) {
        n += 1;
    }
    format!("{stem} ({n}){ext}")
}

fn ref_mut(job: &mut Value, r: Ref) -> &mut Value {
    match r {
        Ref::Top(i) => &mut items_mut(job)[i],
        Ref::Child(i) => &mut items_mut(job)[i]["transfer"]["upload"],
    }
}

/// The resumable-upload `recovery` of a Drive upload. Journal writes use their own
/// connection because the worker's job is borrowed while the upload runs.
struct SpoolRecovery {
    session: Option<String>,
    path: PathBuf,
    abort: Arc<AtomicBool>,
    conn: db::DbConn,
    job: Value,
    r: Ref,
    saved: Option<(Option<String>, u64)>,
}

impl DriveUploadRecovery for SpoolRecovery {
    fn session(&self) -> Option<String> {
        self.session.clone()
    }

    fn save(&mut self, session: Option<&str>, bytes: u64) -> Result<(), DriveErr> {
        if self.abort.load(Ordering::Relaxed) {
            return Err(DriveErr::coded("cancelled", 499, "The operation was cancelled."));
        }
        let item = ref_mut(&mut self.job, self.r);
        match session {
            Some(s) => item["drive"]["uploadSession"] = json!(s),
            None => {
                if let Some(o) = item["drive"].as_object_mut() {
                    o.remove("uploadSession");
                }
            }
        }
        item["drive"]["uploadBytes"] = json!(bytes);
        item["bytes"] = json!(bytes);
        persist(&self.conn, &self.job).map_err(|_| DriveErr::coded("operation_failed", 500, "Could not save the upload journal."))?;
        self.session = session.map(str::to_string);
        self.saved = Some((self.session.clone(), bytes));
        Ok(())
    }

    fn open(&mut self, offset: u64) -> Result<UploadReader, DriveErr> {
        if self.abort.load(Ordering::Relaxed) {
            return Err(DriveErr::coded("cancelled", 499, "The operation was cancelled."));
        }
        let fail = |_| DriveErr::coded("operation_failed", 500, "Could not read the upload spool.");
        let mut file = std::fs::File::open(&self.path).map_err(fail)?;
        file.seek(SeekFrom::Start(offset)).map_err(fail)?;
        Ok(Box::new(tokio::fs::File::from_std(file)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_matches_known_digests() {
        let digest = |s: &str| {
            let mut m = Md5::new();
            m.update(s.as_bytes());
            m.hex()
        };
        assert_eq!(digest(""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(digest("abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(digest(&"a".repeat(1000)), "cabe45dcc9ae5b66ba86600cca6b8ba8");
        let mut split = Md5::new();
        split.update(b"The quick brown fox ");
        split.update(b"jumps over the lazy dog");
        assert_eq!(split.hex(), "9e107d9d372bb6826bd81d3542a419d6");
    }

    #[test]
    fn remote_refs_build_card_paths_and_stages() {
        let nas = Tgt { conn: Some("c1".into()), key: "Videos/My clip #1.mp4".into() };
        assert_eq!(nas.media_path(), "nas://c1/Videos/My%20clip%20%231.mp4");
        assert_eq!(nas.sibling(".mediachips-x.part").key, "Videos/.mediachips-x.part");
        assert_eq!(Tgt { conn: Some("c1".into()), key: "top.mp4".into() }.sibling("s.part").key, "s.part");
        assert_eq!(Tgt { conn: Some(DRIVE.into()), key: "abc".into() }.media_path(), "gdrive://abc");
        assert_eq!(Tgt::local("C:\\v\\a.mp4").sibling("s.part").key, "C:\\v\\s.part");
        assert_eq!(nas.dirname(), "Videos");
        assert_eq!(remote_ext("Clip.MP4"), "mp4");
    }

    #[test]
    fn error_codes_follow_node() {
        let nas = |c: &str, s: u16| match nas_err(NasError::new(c, "x", s)) {
            OErr::Code(c) => c,
            OErr::Abort => "abort".into(),
        };
        assert_eq!(nas("credentials_required", 400), "auth_required");
        assert_eq!(nas("x", 401), "auth_required");
        assert_eq!(nas("x", 403), "permission_denied");
        assert_eq!(nas("rate_limited", 403), "operation_failed");
        assert_eq!(nas("ECONNRESET", 0), "network_error");
        assert_eq!(nas("EEXIST", 409), "conflict");
        assert_eq!(nas("x", 404), "not_found");
        assert_eq!(nas("read_only", 409), "read_only");
        assert_eq!(nas("weird", 500), "operation_failed");
        assert_eq!(error_code("file_changed", None, None), "source_changed");
        assert_eq!(error_code("EDQUOT", None, None), "no_space");
    }

    #[test]
    fn drive_names_and_keep_both() {
        let taken: HashSet<String> = ["a.mp4", "a (1).mp4"].iter().map(|s| s.to_string()).collect();
        assert_eq!(free_drive_name(&taken, "a.mp4", false), "a (2).mp4");
        assert_eq!(free_drive_name(&taken, "dir.v2", true), "dir.v2 (1)");
        assert!(valid_drive_name("ok.mp4"));
        for bad in ["", ".", "..", "a/b", "a\\b", "a\u{1}"] {
            assert!(!valid_drive_name(bad), "{bad:?}");
        }
    }

    fn copy_run(conn: &Connection, total: u64) -> Run<'_> {
        conn.execute_batch("CREATE TABLE originalOperationJobs (id TEXT PRIMARY KEY, payload TEXT NOT NULL)").unwrap();
        Run {
            conn,
            db_file: "",
            job: json!({ "id": "job", "items": [{ "total": total }] }),
            abort: Arc::new(AtomicBool::new(false)),
            last_progress: Instant::now(),
            remote: Remote::default(),
        }
    }

    #[test]
    fn resumable_copy_journals_reuses_and_restarts() {
        let dir = std::env::temp_dir().join(format!("mc-orig-copy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let data: Vec<u8> = (0..(2 * RESUME_BLOCK + 1000)).map(|i| (i * 31 % 251) as u8).collect();
        let want = hex({ let mut h = Sha256::new(); h.update(&data); h });
        let (src, stage) = (dir.join("src.bin"), dir.join("stage.part"));
        std::fs::write(&src, &data).unwrap();
        let (src_t, stage_t) = (Tgt::local(src.to_string_lossy()), Tgt::local(stage.to_string_lossy()));
        let conn = Connection::open_in_memory().unwrap();
        let mut run = copy_run(&conn, data.len() as u64);
        let r = Ref::Top(0);

        // Fresh copy: three journal blocks, last one short, and the persisted job matches.
        assert_eq!(run.copy_to_stage(r, &src_t, &stage_t, None).unwrap(), want);
        assert_eq!(std::fs::read(&stage).unwrap(), data);
        let cp = run.checkpoint(r).unwrap();
        assert_eq!((cp.blocks.len(), cp.bytes), (3, data.len() as i64));
        assert_eq!(cp.blocks[2], hex({ let mut h = Sha256::new(); h.update(&data[2 * RESUME_BLOCK as usize..]); h }));
        let stored: String = conn.query_row("SELECT payload FROM originalOperationJobs", [], |row| row.get(0)).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&stored).unwrap()["items"][0]["resume"]["bytes"], json!(data.len()));

        // Interrupted after one full block plus some tail: only the verified block is kept.
        let f = std::fs::OpenOptions::new().write(true).open(&stage).unwrap();
        f.set_len(RESUME_BLOCK + 500).unwrap();
        drop(f);
        let mut c = run.checkpoint(r).unwrap();
        c.blocks.truncate(1);
        c.bytes = RESUME_BLOCK as i64;
        run.set_checkpoint(r, &c);
        assert_eq!(run.copy_to_stage(r, &src_t, &stage_t, None).unwrap(), want);
        assert_eq!(std::fs::read(&stage).unwrap(), data);

        // A stage whose first block no longer matches the journal is rejected.
        let mut bad = data.clone();
        bad[10] ^= 0xff;
        std::fs::write(&stage, &bad[..RESUME_BLOCK as usize]).unwrap();
        run.set_checkpoint(r, &c);
        assert!(matches!(run.copy_to_stage(r, &src_t, &stage_t, None), Err(OErr::Code(code)) if code == "size_mismatch"));

        // A source that changed since the journal was written is never mixed in.
        let mut moved = c.clone();
        moved.source_version = "other".into();
        run.set_checkpoint(r, &moved);
        assert!(matches!(run.copy_to_stage(r, &src_t, &stage_t, None), Err(OErr::Code(code)) if code == "source_changed"));

        // Without a journal, a stale stage is replaced from scratch.
        run.del(r, "resume");
        std::fs::write(&stage, b"stale").unwrap();
        assert_eq!(run.copy_to_stage(r, &src_t, &stage_t, None).unwrap(), want);
        assert_eq!(std::fs::read(&stage).unwrap(), data);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
