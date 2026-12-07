//! NAS transports (`api/services/nas/transport.ts`, `webdav.ts`, `errors.ts` and
//! `mediaSources/nasAdapter.ts`, `range.ts`).
//!
//! WebDAV runs over reqwest with manual redirects; FTP runs over a raw TCP control and passive
//! data connection (the `basic-ftp` subset the Node backend uses), wrapped in TLS for explicit
//! FTPS (`AUTH TLS`, `PBSZ 0`, `PROT P`, certificates verified against the host name). SFTP runs
//! over russh + russh-sftp (the `ssh2` subset the Node backend uses), the host key pinned by its
//! `SHA256:` fingerprint.

use std::collections::HashMap;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use axum::body::Bytes;
use futures_util::Stream;
use serde_json::{json, Map, Value};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

const IO_TIMEOUT: Duration = Duration::from_secs(15);

// ---------------------------------------------------------------- errors

/// `NasError(code, message, status = 422, fingerprint?)`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NasError {
    pub code: String,
    pub message: String,
    pub status: u16,
    pub fingerprint: Option<String>,
}

impl NasError {
    pub(crate) fn new(code: &str, message: &str, status: u16) -> Self {
        Self { code: code.into(), message: message.into(), status, fingerprint: None }
    }
    /// `normalizeNasError` of an error without a recognised failure kind.
    pub(crate) fn connection_failed() -> Self {
        Self::new("connection_failed", "The NAS request failed. Check the server configuration and try again.", 502)
    }
    pub(crate) fn network() -> Self {
        Self::new("network_error", "The NAS server could not be reached. Check the network and server address.", 502)
    }
    fn auth() -> Self {
        Self::new("auth_required", "NAS sign-in is required. Update the credentials and reconnect.", 409)
    }
    fn permission() -> Self {
        Self::new("permission_denied", "This NAS account does not have permission to read the folder.", 403)
    }
}

/// `sourceFailure` of a socket error: the network kinds, else a plain failure.
pub(crate) fn io_failure(e: &std::io::Error) -> NasError {
    use std::io::ErrorKind::*;
    match e.kind() {
        ConnectionRefused | ConnectionReset | ConnectionAborted | TimedOut | HostUnreachable | NetworkUnreachable
        | AddrNotAvailable => NasError::network(),
        _ => NasError::connection_failed(),
    }
}

/// An FTP reply error (`FTPError`): 530 is a sign-in failure, 550 with a permission text is a denial.
fn ftp_error(code: u16, message: &str) -> NasError {
    static PERM: OnceLock<regex::Regex> = OnceLock::new();
    let perm = PERM.get_or_init(|| regex::Regex::new(r"(?i)permission|denied|not allowed|access").expect("regex"));
    if code == 530 {
        NasError::auth()
    } else if code == 550 && perm.is_match(message) {
        NasError::permission()
    } else {
        NasError::connection_failed()
    }
}

// ---------------------------------------------------------------- paths, versions, ranges

/// `normalizeNasRelativePath(value)`.
pub(crate) fn normalize_rel(value: &str) -> Result<String, NasError> {
    let bad = crate::controllers::media_copies_bulk::js_len(value) > 2048
        || value.chars().any(|c| c == '\\' || (c as u32) < 0x20 || c as u32 == 0x7f)
        || value.starts_with('/')
        || value.split('/').any(|p| p == ".." || p == ".");
    if bad {
        return Err(NasError::new("invalid_path", "Invalid remote path.", 400));
    }
    Ok(value.split('/').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("/"))
}

/// `safeName(name)`.
fn safe_name(name: &str) -> bool {
    name != "." && name != ".." && !name.chars().any(|c| c == '/' || c == '\\' || (c as u32) < 0x20 || c as u32 == 0x7f)
}

pub(crate) fn sha256_hex(s: &str) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// `nasVersionMatches(stored, current)`.
pub(crate) fn version_matches(stored: &str, current: &str) -> bool {
    stored.is_empty() || stored == current || stored == format!("sha256:{}", sha256_hex(current))
}

/// `parseSourceRange(header, size)` → `(start, end, partial)`.
pub(crate) fn parse_range(header: Option<&str>, size: u64) -> Option<(u64, u64, bool)> {
    const MAX_SAFE: u64 = 9_007_199_254_740_991;
    if size > MAX_SAFE {
        return None;
    }
    let Some(header) = header.filter(|h| !h.is_empty()) else {
        // `size - 1` of an empty file is -1 in JS; such a file is never streamed.
        return Some((0, size.saturating_sub(1), false));
    };
    let rest = header.strip_prefix("bytes=")?;
    let (a, b) = rest.split_once('-')?;
    if !a.chars().all(|c| c.is_ascii_digit()) || !b.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if (a.is_empty() && b.is_empty()) || size == 0 {
        return None;
    }
    let num = |s: &str| s.parse::<f64>().ok().filter(|n| *n <= MAX_SAFE as f64).map(|n| n as u64);
    let start = if !a.is_empty() { num(a)? } else { size.saturating_sub(num(b).unwrap_or(u64::MAX)) };
    let end = if !a.is_empty() && !b.is_empty() { (size - 1).min(num(b).unwrap_or(u64::MAX)) } else { size - 1 };
    if start >= size || end < start {
        return None;
    }
    Some((start, end, true))
}

// ---------------------------------------------------------------- config

#[derive(Clone, Debug)]
pub(crate) struct NasConfig {
    pub protocol: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub root: String,
    /// SFTP: the trusted `SHA256:` host key fingerprint.
    pub host_fingerprint: Option<String>,
}

/// `NasCredentials` as the vault stores it (`JSON.stringify` drops absent fields).
#[derive(Clone, Debug, Default)]
pub(crate) struct NasSecret {
    pub password: Option<String>,
    pub private_key: Option<String>,
    pub passphrase: Option<String>,
}

impl NasSecret {
    pub(crate) fn from_json(text: &str) -> Self {
        let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        let field = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        Self { password: field("password"), private_key: field("privateKey"), passphrase: field("passphrase") }
    }
    pub(crate) fn to_json(&self) -> String {
        let mut o = Map::new();
        if let Some(p) = &self.password {
            o.insert("password".into(), json!(p));
        }
        if let Some(p) = &self.private_key {
            o.insert("privateKey".into(), json!(p));
        }
        if let Some(p) = &self.passphrase {
            o.insert("passphrase".into(), json!(p));
        }
        Value::Object(o).to_string()
    }
    pub(crate) fn has_password(&self) -> bool {
        self.password.as_deref().is_some_and(|p| !p.is_empty())
    }
    pub(crate) fn has_private_key(&self) -> bool {
        self.private_key.as_deref().is_some_and(|p| !p.is_empty())
    }
}

// ---------------------------------------------------------------- files

/// A transport entry (`NasEntry` / `NasFile`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct NasFile {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub is_directory: bool,
    pub modified_at: Option<i64>,
    pub etag: Option<String>,
    /// WebDAV entries carry their keys in another order than FTP entries.
    pub webdav: bool,
}

impl NasFile {
    /// `nasFileVersion(file)`.
    pub(crate) fn version(&self) -> String {
        let etag = self.etag.as_deref().filter(|e| !e.is_empty()).map(|e| format!(":{e}")).unwrap_or_default();
        format!("{}:{}{}", self.size, self.modified_at.unwrap_or(0), etag)
    }

    /// The adapter object (`{...file, resourceKey, name, version, contentType}`) of a listed entry.
    pub(crate) fn object_json(&self) -> Map<String, Value> {
        let mut o = Map::new();
        o.insert("name".into(), json!(self.name));
        o.insert("path".into(), json!(self.path));
        if self.webdav {
            o.insert("isDirectory".into(), json!(self.is_directory));
            o.insert("size".into(), json!(self.size));
        } else {
            o.insert("size".into(), json!(self.size));
            o.insert("isDirectory".into(), json!(self.is_directory));
        }
        if let Some(m) = self.modified_at {
            o.insert("modifiedAt".into(), json!(m));
        }
        if let Some(e) = &self.etag {
            o.insert("etag".into(), json!(e));
        }
        o.insert("resourceKey".into(), json!(self.path));
        o.insert("name".into(), json!(self.path.rsplit('/').next().unwrap_or_default()));
        o.insert("version".into(), json!(self.version()));
        let content_type = crate::controllers::copy_discovery::media_file_content_type(&self.path).unwrap_or("application/octet-stream");
        o.insert("contentType".into(), json!(content_type));
        o
    }
}

pub(crate) type ByteStream = Pin<Box<dyn Stream<Item = Result<Bytes, NasError>> + Send>>;

// ---------------------------------------------------------------- writes

fn upload_size_changed() -> NasError {
    NasError::new("size_mismatch", "Upload size changed.", 409)
}

fn upload_incomplete() -> NasError {
    NasError::new("size_mismatch", "Upload was incomplete.", 409)
}

fn destination_exists() -> NasError {
    NasError::new("conflict", "Destination already exists.", 409)
}

fn below_root_required() -> NasError {
    NasError::new("invalid_path", "Select a file below the root.", 400)
}

/// `path.posix.dirname` / `basename` of a normalized, non-empty relative key (`"."` → `""`).
fn split_parent(rel: &str) -> (&str, &str) {
    match rel.rfind('/') {
        Some(i) => (&rel[..i], &rel[i + 1..]),
        None => ("", rel),
    }
}

/// The byte counter `nasAdapter.write` pipes uploads through: reports the bytes of this
/// request, refuses an overrun of `size`, and ends with an error when the input ends short
/// (so a transport aborts instead of committing a truncated upload).
pub(crate) struct UploadInput<'a> {
    stream: ByteStream,
    size: u64,
    offset: u64,
    bytes: u64,
    done: bool,
    progress: &'a mut (dyn FnMut(u64) + Send),
}

impl<'a> UploadInput<'a> {
    pub(crate) fn new(stream: ByteStream, size: u64, offset: u64, progress: &'a mut (dyn FnMut(u64) + Send)) -> Self {
        Self { stream, size, offset, bytes: 0, done: false, progress }
    }

    /// The next chunk; `None` once the input ended with exactly `size - offset` bytes.
    pub(crate) async fn next(&mut self) -> Option<Result<Bytes, NasError>> {
        use futures_util::StreamExt;
        if self.done {
            return None;
        }
        match self.stream.next().await {
            Some(Ok(chunk)) => {
                self.bytes += chunk.len() as u64;
                (self.progress)(self.bytes);
                if self.bytes + self.offset > self.size {
                    self.done = true;
                    return Some(Err(upload_size_changed()));
                }
                Some(Ok(chunk))
            }
            Some(Err(e)) => {
                self.done = true;
                Some(Err(e))
            }
            None => {
                self.done = true;
                (self.bytes + self.offset != self.size).then(|| Err(upload_incomplete()))
            }
        }
    }

    /// The final `bytes + offset !== size` check.
    fn complete(&self) -> Result<(), NasError> {
        if self.bytes + self.offset != self.size {
            return Err(upload_incomplete());
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- transport

pub(crate) enum Transport {
    WebDav(WebDav),
    Ftp(Box<Ftp>),
    Sftp(Sftp),
    /// Unit-test stand-in for the connection pool (no network).
    #[cfg(test)]
    Fake { open: Arc<AtomicBool>, closes: Arc<AtomicUsize>, bytes: Arc<Vec<u8>> },
}

/// `connectNas(config, credentials)`.
pub(crate) async fn connect(config: &NasConfig, secret: &NasSecret) -> Result<Transport, NasError> {
    match config.protocol.as_str() {
        "webdav" => WebDav::connect(config, secret).await.map(Transport::WebDav),
        "ftp" | "ftps" => Ftp::connect(config, secret).await.map(|f| Transport::Ftp(Box::new(f))),
        "sftp" => Sftp::connect(config, secret).await.map(Transport::Sftp),
        _ => Err(NasError::new("unsupported_protocol", "This NAS protocol is not available in this build.", 422)),
    }
}

impl Transport {
    /// `isOpen?.() !== false` for the connection pool.
    pub(crate) fn is_open(&self) -> bool {
        match self {
            Transport::WebDav(w) => !w.closed.load(Ordering::SeqCst),
            Transport::Ftp(_) => true,
            Transport::Sftp(s) => !s.inner._ssh.is_closed(),
            #[cfg(test)]
            Transport::Fake { open, .. } => open.load(Ordering::SeqCst),
        }
    }

    /// `transport.close()` — marks WebDAV closed and drops the session.
    pub(crate) fn close(self) {
        match self {
            Transport::WebDav(w) => {
                w.closed.store(true, Ordering::SeqCst);
            }
            Transport::Ftp(_) | Transport::Sftp(_) => {}
            #[cfg(test)]
            Transport::Fake { open, closes, .. } => {
                open.store(false, Ordering::SeqCst);
                closes.fetch_add(1, Ordering::SeqCst);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn fake() -> (Self, Arc<AtomicBool>, Arc<AtomicUsize>) {
        Self::fake_bytes(&vec![0u8; 10])
    }

    #[cfg(test)]
    pub(crate) fn fake_bytes(data: &[u8]) -> (Self, Arc<AtomicBool>, Arc<AtomicUsize>) {
        let open = Arc::new(AtomicBool::new(true));
        let closes = Arc::new(AtomicUsize::new(0));
        (
            Self::Fake { open: open.clone(), closes: closes.clone(), bytes: Arc::new(data.to_vec()) },
            open,
            closes,
        )
    }

    pub(crate) async fn list(&mut self, key: &str) -> Result<Vec<NasFile>, NasError> {
        match self {
            Transport::WebDav(w) => w.list(key).await,
            Transport::Ftp(f) => f.list(key).await,
            Transport::Sftp(s) => s.list(key).await,
            #[cfg(test)]
            Transport::Fake { .. } => Ok(vec![]),
        }
    }
    pub(crate) async fn stat(&mut self, key: &str) -> Result<NasFile, NasError> {
        match self {
            Transport::WebDav(w) => w.stat(key).await,
            Transport::Ftp(f) => f.stat(key).await,
            Transport::Sftp(s) => s.stat(key).await,
            #[cfg(test)]
            Transport::Fake { bytes, .. } => Ok(NasFile {
                name: key.into(),
                path: key.into(),
                size: bytes.len() as u64,
                ..Default::default()
            }),
        }
    }
    /// A bounded read; FTP ends its session at the end of it.
    pub(crate) async fn read(self, key: &str, start: u64, end: u64) -> Result<ByteStream, NasError> {
        match self {
            Transport::WebDav(w) => w.read(key, start, end).await,
            Transport::Ftp(f) => f.read(key, start, end).await,
            Transport::Sftp(s) => s.read(key, start, end).await,
            #[cfg(test)]
            Transport::Fake { bytes, .. } => fake_range_stream(&bytes, start, end),
        }
    }
    /// WebDAV/SFTP read that keeps the session for the pool to reclaim afterwards.
    pub(crate) async fn read_kept(&self, key: &str, start: u64, end: u64) -> Result<ByteStream, NasError> {
        match self {
            Transport::WebDav(w) => w.read(key, start, end).await,
            Transport::Sftp(s) => s.read(key, start, end).await,
            Transport::Ftp(_) => Err(NasError::new("unsupported_protocol", "FTP reads consume the session.", 422)),
            #[cfg(test)]
            Transport::Fake { bytes, .. } => fake_range_stream(bytes, start, end),
        }
    }
    /// `transport.mkdir(key)`: create a folder that must not exist yet.
    pub(crate) async fn mkdir(&mut self, key: &str) -> Result<(), NasError> {
        let key = normalize_rel(key)?;
        match self {
            Transport::WebDav(w) => w.mkdir(&key).await,
            Transport::Ftp(f) => f.mkdir(&key).await,
            Transport::Sftp(s) => s.mkdir(&key).await,
            #[cfg(test)]
            Transport::Fake { .. } => Ok(()),
        }
    }
    /// `adapter.write(key, input, size, progress)`: a new file of exactly `size` bytes;
    /// `progress` gets the bytes sent by this request.
    pub(crate) async fn write(&mut self, key: &str, input: ByteStream, size: u64, progress: &mut (dyn FnMut(u64) + Send)) -> Result<(), NasError> {
        self.upload(key, input, size, 0, progress).await
    }
    /// `adapter.resumeWrite(key, input, size, offset, progress)`: continue a staged file at
    /// `offset` (offset 0 is a plain write, like the Node adapter). SFTP only.
    pub(crate) async fn resume_write(
        &mut self,
        key: &str,
        input: ByteStream,
        size: u64,
        offset: u64,
        progress: &mut (dyn FnMut(u64) + Send),
    ) -> Result<(), NasError> {
        if !self.supports_resume() {
            return Err(NasError::new("read_only", "This NAS protocol cannot resume uploads.", 409));
        }
        self.upload(key, input, size, offset, progress).await
    }
    async fn upload(&mut self, key: &str, input: ByteStream, size: u64, offset: u64, progress: &mut (dyn FnMut(u64) + Send)) -> Result<(), NasError> {
        let key = normalize_rel(key)?;
        let mut input = UploadInput::new(input, size, offset, progress);
        match self {
            Transport::Sftp(s) if offset > 0 => s.resume_write(&key, &mut input, size, offset).await?,
            Transport::Sftp(s) => s.write(&key, &mut input).await?,
            Transport::WebDav(w) => w.write(&key, &mut input, size).await?,
            Transport::Ftp(f) => f.write(&key, &mut input).await?,
            #[cfg(test)]
            Transport::Fake { .. } => return Err(NasError::connection_failed()),
        }
        input.complete()
    }
    /// `transport.move(from, to)`: the target must not exist.
    pub(crate) async fn move_to(&mut self, from: &str, to: &str) -> Result<(), NasError> {
        let (from, to) = (normalize_rel(from)?, normalize_rel(to)?);
        match self {
            Transport::WebDav(w) => w.move_to(&from, &to).await,
            Transport::Ftp(f) => f.move_to(&from, &to).await,
            Transport::Sftp(s) => s.move_to(&from, &to).await,
            #[cfg(test)]
            Transport::Fake { .. } => Ok(()),
        }
    }
    /// `transport.remove(key)`: delete one file.
    pub(crate) async fn remove(&mut self, key: &str) -> Result<(), NasError> {
        let key = normalize_rel(key)?;
        match self {
            Transport::WebDav(w) => w.remove(&key).await,
            Transport::Ftp(f) => f.remove(&key).await,
            Transport::Sftp(s) => s.remove(&key).await,
            #[cfg(test)]
            Transport::Fake { .. } => Ok(()),
        }
    }
    /// `!!transport.resumeWrite`.
    pub(crate) fn supports_resume(&self) -> bool {
        matches!(self, Transport::Sftp(_))
    }
    /// Another session over the same connection where the protocol allows it (WebDAV, SFTP).
    pub(crate) fn reusable(&self) -> Option<Transport> {
        match self {
            Transport::WebDav(w) => Some(Transport::WebDav(w.clone())),
            Transport::Ftp(_) => None,
            Transport::Sftp(s) => Some(Transport::Sftp(s.clone())),
            #[cfg(test)]
            Transport::Fake { open, closes, bytes } => Some(Transport::Fake {
                open: open.clone(),
                closes: closes.clone(),
                bytes: bytes.clone(),
            }),
        }
    }
}

#[cfg(test)]
fn fake_range_stream(bytes: &[u8], start: u64, end: u64) -> Result<ByteStream, NasError> {
    if end < start || end as usize >= bytes.len() {
        return Err(NasError::new("invalid_range", "Invalid byte range.", 416));
    }
    let slice = Bytes::copy_from_slice(&bytes[start as usize..=end as usize]);
    Ok(Box::pin(futures_util::stream::once(async move { Ok(slice) })))
}

// ---------------------------------------------------------------- adapter

/// `adapter.list(key, pageToken)`: directories first, by name, 5000 per page.
pub(crate) async fn adapter_list(t: &mut Transport, key: &str, page_token: Option<&str>) -> Result<(Vec<NasFile>, Option<String>), NasError> {
    let offset = match page_token {
        None => 0u64,
        Some(token) => {
            let canonical = !token.is_empty() && token.chars().all(|c| c.is_ascii_digit()) && (token == "0" || !token.starts_with('0'));
            match token.parse::<u64>() {
                Ok(n) if canonical && n <= 9_007_199_254_740_991 => n,
                _ => return Err(NasError::new("invalid_page", "Invalid directory continuation.", 400)),
            }
        }
    };
    let key = normalize_rel(key)?;
    let mut entries = t.list(&key).await?;
    entries.sort_by(|a, b| {
        b.is_directory.cmp(&a.is_directory).then_with(|| crate::services::locale_collate::locale_compare(&a.name, &b.name))
    });
    let end = offset.saturating_add(5000);
    let next = ((entries.len() as u64) > end).then(|| end.to_string());
    let page = entries.into_iter().skip(offset.min(usize::MAX as u64) as usize).take(5000).collect();
    Ok((page, next))
}

/// `adapter.stat(key)`.
pub(crate) async fn adapter_stat(t: &mut Transport, key: &str) -> Result<NasFile, NasError> {
    let key = normalize_rel(key)?;
    let mut file = t.stat(&key).await?;
    file.name = key.rsplit('/').next().unwrap_or_default().to_string();
    file.path = key;
    Ok(file)
}

/// Collect a bounded stream (oshash samples).
pub(crate) async fn collect(mut body: ByteStream, limit: usize) -> Result<Vec<u8>, NasError> {
    use futures_util::StreamExt;
    let mut out = Vec::with_capacity(limit);
    while let Some(chunk) = body.next().await {
        let chunk = chunk?;
        if out.len() + chunk.len() > limit {
            return Err(NasError::connection_failed());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

// ---------------------------------------------------------------- XML (namespace aware, no DTD)

#[derive(Debug, Default)]
pub(crate) struct XmlNode {
    pub ns: String,
    pub local: String,
    pub children: Vec<XmlChild>,
}

#[derive(Debug)]
pub(crate) enum XmlChild {
    Element(XmlNode),
    Text(String),
}

impl XmlNode {
    /// DAV: element children named `name`.
    pub(crate) fn dav(&self, name: &str) -> impl Iterator<Item = &XmlNode> {
        let name = name.to_string();
        self.children.iter().filter_map(move |c| match c {
            XmlChild::Element(e) if e.ns == "DAV:" && e.local == name => Some(e),
            _ => None,
        })
    }
    pub(crate) fn text_content(&self) -> String {
        let mut out = String::new();
        fn walk(n: &XmlNode, out: &mut String) {
            for c in &n.children {
                match c {
                    XmlChild::Text(t) => out.push_str(t),
                    XmlChild::Element(e) => walk(e, out),
                }
            }
        }
        walk(self, &mut out);
        out
    }
    /// `text(element, name)`: the first DAV child's trimmed text content.
    fn dav_text(&self, name: &str) -> String {
        self.dav(name).next().map(|e| e.text_content().trim().to_string()).unwrap_or_default()
    }
}

fn decode_entities(s: &str) -> Option<String> {
    if !s.contains('&') {
        return Some(s.to_string());
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let semi = after.find(';')?;
        let name = &after[..semi];
        let ch = match name {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            _ if name.starts_with("#x") || name.starts_with("#X") => char::from_u32(u32::from_str_radix(&name[2..], 16).ok()?)?,
            _ if name.starts_with('#') => char::from_u32(name[1..].parse().ok()?)?,
            _ => return None,
        };
        out.push(ch);
        rest = &after[semi + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// Parse a document; `None` when it is malformed (the `DOMParser` error handler).
pub(crate) fn parse_xml(src: &str) -> Option<XmlNode> {
    struct Frame {
        qname: String,
        node: XmlNode,
        prefix: String,
        bindings: Vec<(String, String)>,
    }
    fn resolve(stack: &[Frame], own: &[(String, String)], prefix: &str) -> Option<String> {
        if prefix == "xml" {
            return Some("http://www.w3.org/XML/1998/namespace".into());
        }
        if let Some((_, uri)) = own.iter().rev().find(|(p, _)| p == prefix) {
            return Some(uri.clone());
        }
        for f in stack.iter().rev() {
            if let Some((_, uri)) = f.bindings.iter().rev().find(|(p, _)| p == prefix) {
                return Some(uri.clone());
            }
        }
        if prefix.is_empty() { Some(String::new()) } else { None }
    }
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut stack: Vec<Frame> = Vec::new();
    let mut root: Option<XmlNode> = None;
    let mut i = 0usize;
    let b = src.as_bytes();
    while i < b.len() {
        if b[i] == b'<' {
            let rest = &src[i..];
            if rest.starts_with("<?") {
                let end = rest.find("?>")?;
                i += end + 2;
            } else if rest.starts_with("<!--") {
                let end = rest[4..].find("-->")?;
                i += 4 + end + 3;
            } else if rest.starts_with("<![CDATA[") {
                let end = rest[9..].find("]]>")?;
                let text = &rest[9..9 + end];
                stack.last_mut()?.node.children.push(XmlChild::Text(text.to_string()));
                i += 9 + end + 3;
            } else if rest.starts_with("<!") {
                return None;
            } else if rest.starts_with("</") {
                let end = rest.find('>')?;
                let name = rest[2..end].trim_end();
                let frame = stack.pop()?;
                if frame.qname != name {
                    return None;
                }
                let _ = frame.prefix;
                match stack.last_mut() {
                    Some(parent) => parent.node.children.push(XmlChild::Element(frame.node)),
                    None => {
                        if root.is_some() {
                            return None;
                        }
                        root = Some(frame.node);
                    }
                }
                i += end + 1;
            } else {
                // Start tag.
                let mut j = i + 1;
                while j < b.len() && !b[j].is_ascii_whitespace() && b[j] != b'/' && b[j] != b'>' {
                    j += 1;
                }
                let qname = src[i + 1..j].to_string();
                if qname.is_empty() || qname.contains('<') {
                    return None;
                }
                let mut attrs: Vec<(String, String)> = Vec::new();
                let self_closing;
                loop {
                    while j < b.len() && b[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j >= b.len() {
                        return None;
                    }
                    if b[j] == b'>' {
                        self_closing = false;
                        j += 1;
                        break;
                    }
                    if b[j] == b'/' {
                        if b.get(j + 1) != Some(&b'>') {
                            return None;
                        }
                        self_closing = true;
                        j += 2;
                        break;
                    }
                    let start = j;
                    while j < b.len() && b[j] != b'=' && !b[j].is_ascii_whitespace() && b[j] != b'>' && b[j] != b'/' {
                        j += 1;
                    }
                    let name = src[start..j].to_string();
                    while j < b.len() && b[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if name.is_empty() || b.get(j) != Some(&b'=') {
                        return None;
                    }
                    j += 1;
                    while j < b.len() && b[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    let quote = *b.get(j)?;
                    if quote != b'"' && quote != b'\'' {
                        return None;
                    }
                    let vstart = j + 1;
                    let vend = vstart + src[vstart..].find(quote as char)?;
                    let raw = &src[vstart..vend];
                    if raw.contains('<') || attrs.iter().any(|(n, _)| *n == name) {
                        return None;
                    }
                    attrs.push((name, decode_entities(raw)?));
                    j = vend + 1;
                }
                let mut bindings = Vec::new();
                for (name, value) in &attrs {
                    if name == "xmlns" {
                        bindings.push((String::new(), value.clone()));
                    } else if let Some(p) = name.strip_prefix("xmlns:") {
                        if value.is_empty() {
                            return None;
                        }
                        bindings.push((p.to_string(), value.clone()));
                    }
                }
                let (prefix, local) = match qname.split_once(':') {
                    Some((p, l)) if !p.is_empty() && !l.is_empty() && !l.contains(':') => (p.to_string(), l.to_string()),
                    Some(_) => return None,
                    None => (String::new(), qname.clone()),
                };
                let ns = resolve(&stack, &bindings, &prefix)?;
                if root.is_some() && stack.is_empty() {
                    return None;
                }
                let node = XmlNode { ns, local, children: Vec::new() };
                if self_closing {
                    match stack.last_mut() {
                        Some(parent) => parent.node.children.push(XmlChild::Element(node)),
                        None => root = Some(node),
                    }
                } else {
                    stack.push(Frame { qname, node, prefix, bindings });
                }
                i = j;
            }
        } else {
            let end = src[i..].find('<').map_or(b.len(), |e| i + e);
            let raw = &src[i..end];
            let text = decode_entities(raw)?;
            match stack.last_mut() {
                Some(f) => f.node.children.push(XmlChild::Text(text)),
                None => {
                    if !raw.trim().is_empty() {
                        return None;
                    }
                }
            }
            i = end;
        }
    }
    if !stack.is_empty() {
        return None;
    }
    root
}

/// `Date.parse` of an HTTP date (RFC 1123 / 850 / asctime) or an ISO 8601 timestamp.
pub(crate) fn parse_http_date(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if s.as_bytes().first().is_some_and(|b| b.is_ascii_digit()) && s.contains('T') {
        if let Some(ms) = crate::services::ffprobe::parse_date_ms(s) {
            return Some(ms as i64);
        }
    }
    let month = |m: &str| -> Option<u8> {
        let months = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
        months.iter().position(|x| m.len() >= 3 && x.eq_ignore_ascii_case(&m[..3])).map(|p| p as u8 + 1)
    };
    // Drop a leading weekday ("Mon," / "Monday,").
    let body = match s.split_once(',') {
        Some((day, rest)) if day.chars().all(|c| c.is_ascii_alphabetic()) => rest.trim(),
        _ => s,
    };
    let parts: Vec<&str> = body.split(|c: char| c.is_whitespace() || c == '-').filter(|p| !p.is_empty()).collect();
    let (day, mon, year, clock, zone) = if parts.len() >= 4 && parts[0].chars().all(|c| c.is_ascii_digit()) {
        (parts[0], parts[1], parts[2], parts[3], parts.get(4).copied().unwrap_or("GMT"))
    } else if parts.len() >= 5 && month(parts[1]).is_some() {
        // asctime: "Sun Nov  6 08:49:37 1994".
        (parts[2], parts[1], parts[4], parts[3], "GMT")
    } else {
        return None;
    };
    let mut year: i32 = year.parse().ok()?;
    if year < 50 {
        year += 2000;
    } else if year < 100 {
        year += 1900;
    }
    let month = time::Month::try_from(month(mon)?).ok()?;
    let date = time::Date::from_calendar_date(year, month, day.parse().ok()?).ok()?;
    let hms: Vec<u8> = clock.split(':').map(|p| p.parse().ok()).collect::<Option<Vec<_>>>()?;
    let t = time::Time::from_hms(*hms.first()?, *hms.get(1)?, hms.get(2).copied().unwrap_or(0)).ok()?;
    let offset_minutes: i64 = match zone.to_ascii_uppercase().as_str() {
        "GMT" | "UT" | "UTC" | "Z" => 0,
        z if (z.starts_with('+') || z.starts_with('-')) && z.len() == 5 => {
            let sign = if z.starts_with('-') { -1 } else { 1 };
            let h: i64 = z[1..3].parse().ok()?;
            let m: i64 = z[3..5].parse().ok()?;
            sign * (h * 60 + m)
        }
        _ => return None,
    };
    let utc = time::PrimitiveDateTime::new(date, t).assume_utc();
    Some(utc.unix_timestamp() * 1000 - offset_minutes * 60_000)
}

// ---------------------------------------------------------------- WebDAV

const PROPS: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:prop><d:resourcetype/><d:getcontentlength/><d:getlastmodified/><d:getetag/></d:prop></d:propfind>"#;

fn invalid_response() -> NasError {
    NasError::new("invalid_response", "Invalid WebDAV server response.", 502)
}

fn dav_success(status: &str) -> bool {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"^HTTP/\d(?:\.\d)? 2\d\d(?:\s|$)").expect("regex")).is_match(status)
}

/// The error of a WebDAV reply outside 200/201/204/206/207 (not a followed redirect).
fn webdav_status_error(status: u16, method: &str) -> NasError {
    match status {
        401 => NasError::new("auth_required", "WebDAV sign-in is required. Check the username and app password.", 409),
        403 => NasError::new("permission_denied", "The WebDAV account cannot read this folder.", 403),
        404 => NasError::new("not_found", "WebDAV file or folder is unavailable.", 404),
        // `If-None-Match: *` failed: the target exists.
        412 if method == "PUT" || method == "MKCOL" => destination_exists(),
        412 => NasError::new("file_changed", "The WebDAV file changed. Open the new version.", 409),
        409 | 405 => NasError::new("conflict", "Destination exists or its parent is unavailable.", 409),
        416 => NasError::new("invalid_range", "Invalid WebDAV byte range.", 416),
        _ => NasError::new("connection_failed", "The WebDAV request failed.", 502),
    }
}

fn webdav_root_refused() -> NasError {
    NasError::new("invalid_path", "Cannot change the NAS root.", 400)
}

/// A streamed upload body fed through a channel, so the borrowed upload input can be pumped
/// alongside the request; its exact size frames the request with `Content-Length`.
struct ChannelBody {
    rx: tokio::sync::mpsc::Receiver<Result<Bytes, std::io::Error>>,
    size: u64,
}

impl http_body::Body for ChannelBody {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<http_body::Frame<Bytes>, std::io::Error>>> {
        self.rx.poll_recv(cx).map(|item| item.map(|r| r.map(http_body::Frame::data)))
    }

    fn size_hint(&self) -> http_body::SizeHint {
        http_body::SizeHint::with_exact(self.size)
    }
}

/// One WebDAV session: HTTPS only; redirects must stay below the configured root.
#[derive(Clone)]
pub(crate) struct WebDav {
    client: reqwest::Client,
    origin: url::Url,
    root_path: String,
    auth: String,
    validators: HashMap<String, String>,
    /// `isOpen`: HTTP has no session to lose; the pool uses this after `close()`.
    closed: Arc<AtomicBool>,
}

impl WebDav {
    async fn connect(config: &NasConfig, secret: &NasSecret) -> Result<Self, NasError> {
        let host = if config.host.contains(':') && !config.host.starts_with('[') { format!("[{}]", config.host) } else { config.host.clone() };
        let origin = url::Url::parse(&format!("https://{host}:{}", config.port)).map_err(|_| NasError::connection_failed())?;
        let root: Vec<String> = config.root.split('/').filter(|p| !p.is_empty()).map(crate::services::scraper::encode_uri_component).collect();
        let root = format!("/{}", root.join("/"));
        let root_path = if root == "/" { root } else { format!("{root}/") };
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(IO_TIMEOUT)
            .read_timeout(IO_TIMEOUT)
            .build()
            .map_err(|_| NasError::connection_failed())?;
        let credentials = format!("{}:{}", config.username, secret.password.clone().unwrap_or_default());
        let auth = format!("Basic {}", crate::services::secret_vault::base64_encode(credentials.as_bytes()));
        let mut dav = Self {
            client,
            origin,
            root_path,
            auth,
            validators: HashMap::new(),
            closed: Arc::new(AtomicBool::new(false)),
        };
        if !dav.stat("").await?.is_directory {
            return Err(NasError::new("not_directory", "The selected WebDAV root is not a folder.", 422));
        }
        Ok(dav)
    }

    fn url_for(&self, key: &str) -> Result<url::Url, NasError> {
        let key = normalize_rel(key)?;
        let encoded: Vec<String> = key.split('/').filter(|p| !p.is_empty()).map(crate::services::scraper::encode_uri_component).collect();
        self.origin.join(&format!("{}{}", self.root_path, encoded.join("/"))).map_err(|_| invalid_response())
    }

    /// `keyFor(href, requested)`.
    fn key_for(&self, href: &str, requested: &url::Url) -> Result<String, NasError> {
        let url = requested.join(href).map_err(|_| invalid_response())?;
        let same_origin = url.scheme() == self.origin.scheme()
            && url.host_str() == self.origin.host_str()
            && url.port_or_known_default() == self.origin.port_or_known_default();
        if !same_origin || !url.username().is_empty() || url.password().is_some() || url.query().is_some_and(|q| !q.is_empty())
            || url.fragment().is_some_and(|f| !f.is_empty())
        {
            return Err(invalid_response());
        }
        let decode = |value: &str| -> Result<Vec<String>, NasError> {
            value
                .split('/')
                .filter(|p| !p.is_empty())
                .map(|part| {
                    let decoded = crate::paths::decode_uri_component(part).ok_or_else(invalid_response)?;
                    if decoded.is_empty() || decoded == "." || decoded == ".." || decoded.chars().any(|c| c == '/' || c == '\\' || (c as u32) < 0x20 || c as u32 == 0x7f) {
                        return Err(invalid_response());
                    }
                    Ok(decoded)
                })
                .collect()
        };
        let parts = decode(url.path())?;
        let base = decode(&self.root_path)?;
        if parts.len() < base.len() || base.iter().enumerate().any(|(i, p)| parts.get(i) != Some(p)) {
            return Err(invalid_response());
        }
        normalize_rel(&parts[base.len()..].join("/"))
    }

    fn request_error(e: &reqwest::Error) -> NasError {
        if e.is_timeout() {
            return NasError::new("network_error", "WebDAV server timed out.", 502);
        }
        let mut chain = String::new();
        let mut source: Option<&dyn std::error::Error> = Some(e);
        let mut io: Option<NasError> = None;
        while let Some(s) = source {
            chain.push_str(&s.to_string().to_ascii_lowercase());
            chain.push(' ');
            if let Some(ioe) = s.downcast_ref::<std::io::Error>() {
                io.get_or_insert_with(|| io_failure(ioe));
            }
            source = s.source();
        }
        if chain.contains("certificate") || chain.contains("cert_") || chain.contains("sec_e_") || chain.contains("tls") || chain.contains("ssl") {
            return NasError::new("tls_error", "WebDAV TLS certificate verification failed. Configure a trusted server certificate.", 502);
        }
        if io.as_ref().is_some_and(|e| e.code == "network_error") {
            return io.unwrap_or_else(NasError::network);
        }
        if e.is_connect() {
            return NasError::network();
        }
        io.unwrap_or_else(NasError::connection_failed)
    }

    async fn request(&self, url: url::Url, method: &str, headers: &[(&str, String)], body: Option<&'static str>) -> Result<reqwest::Response, NasError> {
        self.request_body(url, method, headers, body, None).await
    }

    /// `request(url, method, headers, body)`: a fixed text body is resent on redirects; a
    /// streamed one is sent once (only GET and PROPFIND follow redirects).
    async fn request_body(
        &self,
        url: url::Url,
        method: &str,
        headers: &[(&str, String)],
        body: Option<&'static str>,
        mut stream: Option<reqwest::Body>,
    ) -> Result<reqwest::Response, NasError> {
        let method_value = reqwest::Method::from_bytes(method.as_bytes()).map_err(|_| NasError::connection_failed())?;
        let mut url = url;
        let mut redirects = 0;
        loop {
            let mut req = self.client.request(method_value.clone(), url.clone()).header(reqwest::header::AUTHORIZATION, &self.auth);
            for (k, v) in headers {
                req = req.header(*k, v);
            }
            if let Some(b) = body {
                req = req.body(b);
            } else if let Some(b) = stream.take() {
                req = req.body(b);
            }
            let response = req.send().await.map_err(|e| Self::request_error(&e))?;
            let status = response.status().as_u16();
            if [301, 302, 307, 308].contains(&status) {
                let location = response.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()).map(str::to_string);
                let Some(location) = location.filter(|l| !l.is_empty() && redirects < 3 && (method == "GET" || method == "PROPFIND")) else {
                    return Err(invalid_response());
                };
                self.key_for(&location, &url)?;
                url = url.join(&location).map_err(|_| invalid_response())?;
                redirects += 1;
                continue;
            }
            if ![200, 201, 204, 206, 207].contains(&status) {
                return Err(webdav_status_error(status, method));
            }
            return Ok(response);
        }
    }

    async fn propfind(&self, key: &str, depth1: bool) -> Result<Vec<NasFile>, NasError> {
        let key = normalize_rel(key)?;
        let url = self.url_for(&key)?;
        let headers = [
            ("Depth", if depth1 { "1" } else { "0" }.to_string()),
            ("Content-Type", "application/xml; charset=utf-8".to_string()),
        ];
        let mut response = self.request(url.clone(), "PROPFIND", &headers, Some(PROPS)).await?;
        if response.status().as_u16() != 207 {
            return Err(invalid_response());
        }
        let mut raw: Vec<u8> = Vec::new();
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) => {
                    if raw.len() + chunk.len() > 16 * 1024 * 1024 {
                        return Err(invalid_response());
                    }
                    raw.extend_from_slice(&chunk);
                }
                Ok(None) => break,
                Err(e) => return Err(Self::request_error(&e)),
            }
        }
        let xml = String::from_utf8_lossy(&raw);
        let lower = xml.to_ascii_lowercase();
        if lower.contains("<!doctype") || lower.contains("<!entity") {
            return Err(invalid_response());
        }
        let doc = parse_xml(&xml).ok_or_else(invalid_response)?;
        if doc.local != "multistatus" || doc.ns != "DAV:" {
            return Err(invalid_response());
        }
        let mut entries: Vec<NasFile> = Vec::new();
        for item in doc.dav("response") {
            let href = item.dav_text("href");
            if href.is_empty() {
                return Err(invalid_response());
            }
            let resource_key = self.key_for(&href, &url)?;
            let parent = resource_key.rfind('/').map_or("", |i| &resource_key[..i]);
            if resource_key != key && (!depth1 || parent != key) {
                continue;
            }
            let status = item.dav_text("status");
            if !status.is_empty() && !dav_success(&status) {
                continue;
            }
            let props: Vec<&XmlNode> = item.dav("propstat").filter(|p| dav_success(&p.dav_text("status"))).flat_map(|p| p.dav("prop")).collect();
            let property = |name: &str| props.iter().flat_map(|p| p.dav(name)).next();
            let Some(kind) = property("resourcetype") else { continue };
            let is_directory = kind.dav("collection").next().is_some();
            let size = if is_directory {
                0
            } else {
                let raw = property("getcontentlength").map(|p| p.text_content().trim().to_string()).unwrap_or_default();
                if raw.is_empty() || !raw.chars().all(|c| c.is_ascii_digit()) {
                    return Err(invalid_response());
                }
                match raw.parse::<f64>() {
                    Ok(n) if n <= 9_007_199_254_740_991.0 => n as u64,
                    _ => return Err(invalid_response()),
                }
            };
            let modified = property("getlastmodified").and_then(|p| parse_http_date(&p.text_content()));
            let etag = property("getetag").map(|p| p.text_content().trim().to_string()).filter(|e| !e.is_empty());
            if entries.iter().any(|e| e.path == resource_key) {
                return Err(invalid_response());
            }
            entries.push(NasFile {
                name: resource_key.rsplit('/').next().unwrap_or_default().to_string(),
                path: resource_key,
                size,
                is_directory,
                modified_at: modified,
                etag,
                webdav: true,
            });
        }
        Ok(entries)
    }

    async fn stat(&mut self, key: &str) -> Result<NasFile, NasError> {
        let key = normalize_rel(key)?;
        let entry = self
            .propfind(&key, false)
            .await?
            .into_iter()
            .find(|e| e.path == key)
            .ok_or_else(|| NasError::new("not_found", "WebDAV file or folder is unavailable.", 404))?;
        if let Some(tag) = entry.etag.as_ref().filter(|t| !t.starts_with("W/")) {
            self.validators.insert(key, tag.clone());
        }
        Ok(entry)
    }

    async fn list(&mut self, key: &str) -> Result<Vec<NasFile>, NasError> {
        let key = normalize_rel(key)?;
        let entries = self.propfind(&key, true).await?;
        if !entries.iter().any(|e| e.path == key && e.is_directory) {
            return Err(NasError::new("not_directory", "The WebDAV path is not a folder.", 422));
        }
        Ok(entries.into_iter().filter(|e| e.path != key).collect())
    }

    async fn read(&self, key: &str, start: u64, end: u64) -> Result<ByteStream, NasError> {
        let key = normalize_rel(key)?;
        if end < start {
            return Err(NasError::new("invalid_range", "Invalid WebDAV byte range.", 416));
        }
        let mut headers = vec![("Range", format!("bytes={start}-{end}")), ("Accept-Encoding", "identity".to_string())];
        if let Some(tag) = self.validators.get(&key) {
            headers.push(("If-Match", tag.clone()));
        }
        let response = self.request(self.url_for(&key)?, "GET", &headers, None).await?;
        let header = |n: reqwest::header::HeaderName| response.headers().get(n).and_then(|v| v.to_str().ok()).map(str::to_string);
        let expected = end - start + 1;
        let status = response.status().as_u16();
        let valid_range = status == 206
            && header(reqwest::header::CONTENT_RANGE).is_some_and(|r| {
                static RE: OnceLock<regex::Regex> = OnceLock::new();
                let re = RE.get_or_init(|| regex::Regex::new(r"^bytes (\d+)-(\d+)/(\d+)$").expect("regex"));
                re.captures(&r).is_some_and(|c| {
                    let n = |i: usize| c[i].parse::<f64>().unwrap_or(f64::NAN);
                    n(1) == start as f64 && n(2) == end as f64 && n(3) > end as f64
                })
            });
        let full_file = status == 200 && start == 0 && header(reqwest::header::CONTENT_LENGTH).and_then(|l| l.trim().parse::<u64>().ok()) == Some(expected);
        let encoding = header(reqwest::header::CONTENT_ENCODING).filter(|e| !e.is_empty() && e != "identity");
        if (!valid_range && !full_file) || encoding.is_some() {
            return Err(NasError::new("range_not_supported", "The WebDAV server did not return the requested byte range.", 502));
        }
        Ok(Box::pin(futures_util::stream::unfold(Some((response, 0u64)), move |state| async move {
            let (mut r, received) = state?;
            match r.chunk().await {
                Ok(Some(chunk)) => {
                    let total = received + chunk.len() as u64;
                    if total > expected {
                        return Some((Err(invalid_response()), None));
                    }
                    Some((Ok(chunk), Some((r, total))))
                }
                Ok(None) if received == expected => None,
                Ok(None) => Some((Err(NasError::new("incomplete_stream", "The WebDAV file ended unexpectedly.", 502)), None)),
                Err(_) => Some((Err(NasError::new("stream_failed", "WebDAV stream interrupted.", 502)), None)),
            }
        })))
    }

    async fn mkdir(&mut self, key: &str) -> Result<(), NasError> {
        if key.is_empty() {
            return Err(webdav_root_refused());
        }
        self.request(self.url_for(key)?, "MKCOL", &[("If-None-Match", "*".to_string())], None).await?;
        Ok(())
    }

    /// `PUT` with `If-None-Match: *`; the input is pumped into the request body as it is sent.
    async fn write(&mut self, key: &str, input: &mut UploadInput<'_>, size: u64) -> Result<(), NasError> {
        if key.is_empty() {
            return Err(webdav_root_refused());
        }
        let url = self.url_for(key)?;
        let headers = [
            ("If-None-Match", "*".to_string()),
            ("Content-Type", "application/octet-stream".to_string()),
            ("Content-Length", size.to_string()),
        ];
        let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(4);
        let body = reqwest::Body::wrap(ChannelBody { rx, size });
        let pump = async move {
            while let Some(chunk) = input.next().await {
                match chunk {
                    Ok(chunk) => {
                        if tx.send(Ok(chunk)).await.is_err() {
                            // The request ended early; its own error is reported.
                            return Ok(());
                        }
                    }
                    Err(e) => {
                        // Abort the request instead of letting a short body through.
                        let _ = tx.send(Err(std::io::Error::other("upload aborted"))).await;
                        return Err(e);
                    }
                }
            }
            Ok(())
        };
        let (response, pumped) = tokio::join!(self.request_body(url, "PUT", &headers, None, Some(body)), pump);
        // Like the Node counter, an input failure wins over the request error it causes.
        pumped?;
        response.map(drop)
    }

    async fn move_to(&mut self, from: &str, to: &str) -> Result<(), NasError> {
        if from.is_empty() || to.is_empty() {
            return Err(webdav_root_refused());
        }
        let mut headers = vec![("Destination", self.url_for(to)?.to_string()), ("Overwrite", "F".to_string())];
        if let Some(tag) = self.validators.get(from) {
            headers.push(("If-Match", tag.clone()));
        }
        match self.request(self.url_for(from)?, "MOVE", &headers, None).await {
            Ok(_) => Ok(()),
            Err(e) if e.code == "file_changed" => {
                // Keep the original conditional error if the target is inaccessible.
                if self.stat(to).await.is_ok() {
                    return Err(destination_exists());
                }
                Err(e)
            }
            Err(e) => Err(e),
        }
    }

    async fn remove(&mut self, key: &str) -> Result<(), NasError> {
        if key.is_empty() {
            return Err(webdav_root_refused());
        }
        let headers: Vec<(&str, String)> = self.validators.get(key).map(|tag| ("If-Match", tag.clone())).into_iter().collect();
        self.request(self.url_for(key)?, "DELETE", &headers, None).await?;
        Ok(())
    }
}

// ---------------------------------------------------------------- FTP

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FtpKind {
    File,
    Directory,
    Link,
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FtpEntry {
    pub name: String,
    pub kind: FtpKind,
    pub size: u64,
    pub modified_at: Option<i64>,
}

/// `parseMLSxDate`: `YYYYMMDDHHMMSS[.sss]` in UTC.
fn mlsx_date(value: &str) -> Option<i64> {
    if value.len() < 14 || !value.is_char_boundary(14) {
        return None;
    }
    let n = |a: usize, b: usize| value.get(a..b).and_then(|s| s.parse::<i64>().ok());
    let date = time::Date::from_calendar_date(n(0, 4)? as i32, time::Month::try_from(n(4, 6)? as u8).ok()?, n(6, 8)? as u8).ok()?;
    let t = time::Time::from_hms(n(8, 10)? as u8, n(10, 12)? as u8, n(12, 14)? as u8).ok()?;
    let ms = value.get(15..).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
    Some(time::PrimitiveDateTime::new(date, t).assume_utc().unix_timestamp() * 1000 + ms)
}

fn parse_mlsd_line(line: &str) -> Option<FtpEntry> {
    let (facts, name) = line.split_once(' ')?;
    if name.is_empty() || name == "." || name == ".." {
        return None;
    }
    let mut entry = FtpEntry { name: name.to_string(), kind: FtpKind::Unknown, size: 0, modified_at: None };
    for fact in facts.split(';') {
        let Some((key, value)) = fact.split_once('=') else { continue };
        if value.is_empty() {
            continue;
        }
        match key.to_ascii_lowercase().as_str() {
            "type" => match value.to_ascii_lowercase().as_str() {
                "file" => entry.kind = FtpKind::File,
                "dir" => entry.kind = FtpKind::Directory,
                "cdir" | "pdir" => return None,
                v if v.starts_with("os.unix=slink") || v.starts_with("os.unix=symlink") => entry.kind = FtpKind::Link,
                _ => {}
            },
            "size" | "sizd" => entry.size = value.parse().unwrap_or(0),
            "modify" => entry.modified_at = mlsx_date(value),
            _ => {}
        }
    }
    Some(entry)
}

fn unix_line_re() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| {
        regex::Regex::new(concat!(
            r"([bcdelfmpSs-])",
            r"(((r|-)(w|-)([xsStTL-]))((r|-)(w|-)([xsStTL-]))((r|-)(w|-)([xsStTL-]?)))\+?",
            r"\s*(\d+)\s+",
            r"(?:(\S+(?:\s\S+)*?)\s+)?",
            r"(?:(\S+(?:\s\S+)*)\s+)?",
            r"(\d+(?:,\s*\d+)?)\s+",
            r"((?:\d+[-/]\d+[-/]\d+)|(?:\S{3}\s+\d{1,2})|(?:\d{1,2}\s+\S{3})|(?:\d{1,2}月\s+\d{1,2}日))\s+",
            r"((?:\d+(?::\d+)?)|(?:\d{4}年))\s(.*)"
        ))
        .expect("regex")
    })
}

fn dos_line_re() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"(\S+)\s+(\S+)\s+(?:(<DIR>)|([0-9]+))\s+(\S.*)").expect("regex"))
}

fn parse_unix_line(line: &str) -> Option<FtpEntry> {
    let c = unix_line_re().captures(line)?;
    let mut name = c.get(21)?.as_str().to_string();
    if name == "." || name == ".." {
        return None;
    }
    let kind = match &c[1] {
        "d" => FtpKind::Directory,
        "l" => FtpKind::Link,
        "b" | "c" | "f" | "-" => FtpKind::File,
        _ => FtpKind::Unknown,
    };
    if kind == FtpKind::Link {
        if let Some(i) = name.find(" -> ") {
            name.truncate(i);
        }
    }
    let size = c[18].split(',').next().unwrap_or("0").trim().parse().unwrap_or(0);
    Some(FtpEntry { name, kind, size, modified_at: None })
}

fn parse_dos_line(line: &str) -> Option<FtpEntry> {
    let c = dos_line_re().captures(line)?;
    let name = c[5].to_string();
    if name == "." || name == ".." {
        return None;
    }
    let (kind, size) = if c.get(3).is_some() {
        (FtpKind::Directory, 0)
    } else {
        (FtpKind::File, c.get(4).and_then(|s| s.as_str().parse().ok()).unwrap_or(0))
    };
    Some(FtpEntry { name, kind, size, modified_at: None })
}

/// `parseList(rawList)`: the parser is chosen from the last line (DOS, Unix, then MLSD).
pub(crate) fn parse_ftp_list(raw: &str) -> Result<Vec<FtpEntry>, NasError> {
    let lines: Vec<&str> = raw.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).filter(|l| !l.trim().is_empty()).collect();
    let Some(last) = lines.last() else { return Ok(Vec::new()) };
    static MLSD: OnceLock<regex::Regex> = OnceLock::new();
    let mlsd = MLSD.get_or_init(|| regex::Regex::new(r"^\S+=\S+;").expect("regex"));
    let parse: fn(&str) -> Option<FtpEntry> = if last.len() >= 2 && last.as_bytes()[..2].iter().all(u8::is_ascii_digit) && dos_line_re().is_match(last) {
        parse_dos_line
    } else if unix_line_re().is_match(last) {
        parse_unix_line
    } else if mlsd.is_match(last) || last.starts_with(' ') {
        parse_mlsd_line
    } else {
        return Err(NasError::connection_failed());
    };
    Ok(lines.into_iter().filter_map(parse).collect())
}

fn ip_is_private_v4(ip: &str) -> bool {
    match ip.parse::<std::net::Ipv4Addr>() {
        Ok(v4) => {
            let o = v4.octets();
            o[0] == 10 || (o[0] == 172 && (16..=31).contains(&o[1])) || (o[0] == 192 && o[1] == 168) || o[0] == 127
        }
        Err(_) => false,
    }
}

async fn timed<T>(f: impl std::future::Future<Output = std::io::Result<T>>) -> Result<T, NasError> {
    match tokio::time::timeout(IO_TIMEOUT, f).await {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(io_failure(&e)),
        // basic-ftp reports its own timeout as a plain error.
        Err(_) => Err(NasError::connection_failed()),
    }
}

/// A plain or TLS socket.
pub(crate) trait FtpIo: AsyncRead + AsyncWrite + Unpin + Send + Sync {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + Sync> FtpIo for T {}

/// `secureOptions: {rejectUnauthorized: true}`: system roots, host name checked.
fn tls_connector() -> Result<tokio_native_tls::TlsConnector, NasError> {
    native_tls::TlsConnector::builder()
        .min_protocol_version(Some(native_tls::Protocol::Tlsv12))
        .build()
        .map(tokio_native_tls::TlsConnector::from)
        .map_err(|_| NasError::connection_failed())
}

async fn tls_wrap<S: FtpIo + 'static>(tls: &tokio_native_tls::TlsConnector, host: &str, stream: S) -> Result<Box<dyn FtpIo>, NasError> {
    match tokio::time::timeout(IO_TIMEOUT, tls.connect(host, stream)).await {
        Ok(Ok(s)) => Ok(Box::new(s)),
        // Like Node, an untrusted certificate is a plain `connection_failed`.
        Ok(Err(_)) => Err(NasError::connection_failed()),
        Err(_) => Err(NasError::connection_failed()),
    }
}

/// One FTP session (`basic-ftp` client with the defaults the Node backend uses).
pub(crate) struct Ftp {
    ctrl: BufReader<Box<dyn FtpIo>>,
    /// FTPS: the connector and the host name certificates are checked against.
    tls: Option<(tokio_native_tls::TlsConnector, String)>,
    peer: IpAddr,
    root: String,
    list_commands: Vec<&'static str>,
    passive: Option<bool>,
}

impl Ftp {
    async fn reply(&mut self) -> Result<(u16, String), NasError> {
        let mut first = Vec::new();
        let n = timed(self.ctrl.read_until(b'\n', &mut first)).await?;
        if n == 0 {
            return Err(NasError::connection_failed());
        }
        let first = String::from_utf8_lossy(&first).trim_end_matches(['\r', '\n']).to_string();
        let code: u16 = first.get(..3).and_then(|c| c.parse().ok()).ok_or_else(NasError::connection_failed)?;
        let mut message = first.clone();
        if first.as_bytes().get(3) == Some(&b'-') {
            let end = format!("{code} ");
            loop {
                let mut line = Vec::new();
                if timed(self.ctrl.read_until(b'\n', &mut line)).await? == 0 {
                    return Err(NasError::connection_failed());
                }
                let line = String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']).to_string();
                message.push('\n');
                message.push_str(&line);
                if line.starts_with(&end) || line == code.to_string() {
                    break;
                }
            }
        }
        Ok((code, message))
    }

    /// Send a command; 4xx/5xx replies are `FTPError`s.
    async fn send(&mut self, command: &str) -> Result<(u16, String), NasError> {
        timed(self.ctrl.get_mut().write_all(format!("{command}\r\n").as_bytes())).await?;
        let (code, message) = self.reply().await?;
        if code >= 400 {
            return Err(ftp_error(code, &message));
        }
        Ok((code, message))
    }

    async fn connect(config: &NasConfig, secret: &NasSecret) -> Result<Self, NasError> {
        let host = config.host.trim_start_matches('[').trim_end_matches(']').to_string();
        let addr = match tokio::time::timeout(IO_TIMEOUT, tokio::net::lookup_host((host.as_str(), config.port))).await {
            Ok(Ok(mut addrs)) => addrs.next().ok_or_else(NasError::network)?,
            Ok(Err(_)) => return Err(NasError::network()),
            Err(_) => return Err(NasError::connection_failed()),
        };
        let stream = timed(TcpStream::connect(addr)).await?;
        let ctrl: Box<dyn FtpIo> = Box::new(stream);
        let mut ftp =
            Self { ctrl: BufReader::new(ctrl), tls: None, peer: addr.ip(), root: String::new(), list_commands: Vec::new(), passive: None };
        let (code, message) = ftp.reply().await?;
        if code >= 400 {
            return Err(ftp_error(code, &message));
        }
        if config.protocol == "ftps" {
            // `useTLS`: AUTH TLS, then the control socket is upgraded in place.
            let (code, _) = ftp.send("AUTH TLS").await?;
            if code != 234 {
                return Err(NasError::connection_failed());
            }
            let tls = tls_connector()?;
            let plain = std::mem::replace(&mut ftp.ctrl, BufReader::new(Box::new(tokio::io::join(tokio::io::empty(), tokio::io::sink()))));
            let raw = plain.into_inner();
            ftp.ctrl = BufReader::new(tls_wrap(&tls, &host, raw).await?);
            ftp.tls = Some((tls, host.clone()));
        }
        let (code, _) = ftp.send(&format!("USER {}", config.username)).await?;
        if code != 230 && code != 202 {
            let (code, _) = ftp.send(&format!("PASS {}", secret.password.clone().unwrap_or_default())).await?;
            if code == 332 {
                return Err(NasError::connection_failed());
            }
        }
        // useDefaultSettings
        timed(ftp.ctrl.get_mut().write_all(b"FEAT\r\n")).await?;
        let (code, features) = ftp.reply().await?;
        let mlst = code < 400 && features.lines().skip(1).any(|l| l.trim().to_ascii_uppercase().starts_with("MLST"));
        ftp.list_commands = if mlst { vec!["MLSD", "LIST -a", "LIST"] } else { vec!["LIST -a", "LIST"] };
        ftp.send("TYPE I").await?;
        if ftp.tls.is_some() {
            ftp.send("PBSZ 0").await?;
            ftp.send("PROT P").await?;
        }
        for command in ["STRU F", "OPTS UTF8 ON"] {
            let _ = ftp.send(command).await;
        }
        if mlst {
            let _ = ftp.send("OPTS MLST type;size;modify;unique;unix.mode;unix.owner;unix.group;unix.ownername;unix.groupname").await;
        }
        ftp.send(&format!("CWD {}", config.root)).await?;
        let (_, pwd) = ftp.send("PWD").await?;
        static PWD: OnceLock<regex::Regex> = OnceLock::new();
        let re = PWD.get_or_init(|| regex::Regex::new(r#""(.+)""#).expect("regex"));
        ftp.root = re.captures(&pwd).map(|c| c[1].to_string()).ok_or_else(NasError::connection_failed)?;
        Ok(ftp)
    }

    async fn epsv(&mut self) -> Result<TcpStream, NasError> {
        let (code, message) = self.send("EPSV").await?;
        static RE: OnceLock<regex::Regex> = OnceLock::new();
        let re = RE.get_or_init(|| regex::Regex::new(r"\(\|\|\|(\d+)\|\)").expect("regex"));
        let port: u16 = re.captures(&message).filter(|_| code == 229).and_then(|c| c[1].parse().ok()).ok_or_else(NasError::connection_failed)?;
        timed(TcpStream::connect((self.peer, port))).await
    }

    async fn pasv(&mut self) -> Result<TcpStream, NasError> {
        let (code, message) = self.send("PASV").await?;
        static RE: OnceLock<regex::Regex> = OnceLock::new();
        let re = RE.get_or_init(|| regex::Regex::new(r"([-\d]+,[-\d]+,[-\d]+,[-\d]+),([-\d]+),([-\d]+)").expect("regex"));
        let c = re.captures(&message).filter(|_| code == 227).ok_or_else(NasError::connection_failed)?;
        let mut host = c[1].replace(',', ".");
        let p1: i64 = c[2].parse().map_err(|_| NasError::connection_failed())?;
        let p2: i64 = c[3].parse().map_err(|_| NasError::connection_failed())?;
        let port = u16::try_from((p1 & 255) * 256 + (p2 & 255)).map_err(|_| NasError::connection_failed())?;
        let control = self.peer.to_string();
        if ip_is_private_v4(&host) && !ip_is_private_v4(&control) {
            host = control;
        }
        timed(TcpStream::connect((host.as_str(), port))).await
    }

    /// `prepareTransfer`: EPSV, then PASV; the first mode that works is kept.
    async fn data(&mut self) -> Result<TcpStream, NasError> {
        match self.passive {
            Some(true) => return self.epsv().await,
            Some(false) => return self.pasv().await,
            None => {}
        }
        match self.epsv().await {
            Ok(s) => {
                self.passive = Some(true);
                Ok(s)
            }
            Err(_) => {
                let s = self.pasv().await?;
                self.passive = Some(false);
                Ok(s)
            }
        }
    }

    /// Send the transfer command; on FTPS the data socket's TLS handshake runs
    /// alongside it, since servers start TLS on it once the command arrives.
    async fn transfer(&mut self, data: TcpStream, command: &str) -> Result<((u16, String), Box<dyn FtpIo>), NasError> {
        let Some((tls, host)) = self.tls.clone() else {
            return Ok((self.send(command).await?, Box::new(data)));
        };
        let (reply, data) = tokio::join!(self.send(command), tls_wrap(&tls, &host, data));
        let reply = reply?;
        if reply.0 >= 200 {
            // A completion before any data: nothing to read.
            return Ok((reply, Box::new(tokio::io::join(tokio::io::empty(), tokio::io::sink()))));
        }
        Ok((reply, data?))
    }

    async fn list_with(&mut self, command: &str) -> Result<String, NasError> {
        let data = self.data().await?;
        let ((code, _), mut data) = self.transfer(data, command).await?;
        if code >= 200 {
            // A completion before any data: an empty listing.
            return Ok(String::new());
        }
        let mut raw = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = timed(data.read(&mut buf)).await?;
            if n == 0 {
                break;
            }
            raw.extend_from_slice(&buf[..n]);
        }
        drop(data);
        let (code, message) = self.reply().await?;
        if code >= 400 {
            return Err(ftp_error(code, &message));
        }
        Ok(String::from_utf8_lossy(&raw).into_owned())
    }

    /// `client.list(path)`: try each list command, keeping the first that works.
    async fn list_remote(&mut self, remote: &str) -> Result<Vec<FtpEntry>, NasError> {
        let mut last = NasError::connection_failed();
        for candidate in self.list_commands.clone() {
            let command = if remote.is_empty() { candidate.to_string() } else { format!("{candidate} {remote}") };
            match self.list_with(&command).await {
                Ok(raw) => {
                    self.list_commands = vec![candidate];
                    return parse_ftp_list(&raw);
                }
                Err(e) if e.code == "connection_failed" || e.code == "auth_required" || e.code == "permission_denied" => {
                    // Only reply errors move on to the next command; socket failures end the session.
                    last = e;
                }
                Err(e) => return Err(e),
            }
        }
        Err(last)
    }

    fn join(folder: &str, part: &str) -> String {
        if folder.ends_with('/') { format!("{folder}{part}") } else { format!("{folder}/{part}") }
    }

    async fn resolve(&mut self, relative: &str) -> Result<(String, Option<FtpEntry>), NasError> {
        let parts: Vec<String> = normalize_rel(relative)?.split('/').filter(|p| !p.is_empty()).map(str::to_string).collect();
        let mut folder = self.root.clone();
        let mut entry = None;
        for part in parts {
            let found = self.list_remote(&folder).await?.into_iter().find(|e| e.name == part);
            match found {
                Some(e) if e.kind != FtpKind::Link => entry = Some(e),
                _ => return Err(NasError::new("not_found", "Remote file or folder is unavailable.", 404)),
            }
            folder = Self::join(&folder, &part);
        }
        Ok((folder, entry))
    }

    async fn list(&mut self, relative: &str) -> Result<Vec<NasFile>, NasError> {
        let (remote, entry) = self.resolve(relative).await?;
        if entry.as_ref().is_some_and(|e| e.kind != FtpKind::Directory) {
            return Err(NasError::new("not_directory", "Remote path is not a folder.", 422));
        }
        let base = normalize_rel(relative)?;
        Ok(self
            .list_remote(&remote)
            .await?
            .into_iter()
            .filter(|e| safe_name(&e.name) && (e.kind == FtpKind::Directory || e.kind == FtpKind::File))
            .map(|e| NasFile {
                path: if base.is_empty() { e.name.clone() } else { format!("{base}/{}", e.name) },
                name: e.name,
                size: e.size,
                is_directory: e.kind == FtpKind::Directory,
                modified_at: e.modified_at,
                etag: None,
                webdav: false,
            })
            .collect())
    }

    async fn stat(&mut self, relative: &str) -> Result<NasFile, NasError> {
        let (_, entry) = self.resolve(relative).await?;
        Ok(match entry {
            Some(e) => NasFile { size: e.size, is_directory: e.kind == FtpKind::Directory, modified_at: e.modified_at, ..Default::default() },
            None => NasFile { size: 0, is_directory: true, ..Default::default() },
        })
    }

    async fn read(mut self: Box<Self>, relative: &str, start: u64, end: u64) -> Result<ByteStream, NasError> {
        let (remote, _) = self.resolve(relative).await?;
        let stream_failed = || NasError::new("stream_failed", "FTP stream interrupted. Reconnect and retry.", 502);
        let data = self.data().await.map_err(|_| stream_failed())?;
        if start > 0 {
            self.send(&format!("REST {start}")).await.map_err(|_| stream_failed())?;
        }
        let ((code, _), data) = self.transfer(data, &format!("RETR {remote}")).await.map_err(|_| stream_failed())?;
        if code >= 200 {
            return Err(NasError::new("incomplete_stream", "The NAS file ended unexpectedly.", 502));
        }
        let remaining = end - start + 1;
        // The control connection stays open until the bounded read ends, then the session closes.
        Ok(Box::pin(futures_util::stream::unfold(Some((data, self, remaining)), move |state| async move {
            let (mut data, ftp, remaining) = state?;
            if remaining == 0 {
                return None;
            }
            let mut buf = vec![0u8; remaining.min(64 * 1024) as usize];
            match tokio::time::timeout(IO_TIMEOUT, data.read(&mut buf)).await {
                Ok(Ok(0)) => Some((Err(NasError::new("incomplete_stream", "The NAS file ended unexpectedly.", 502)), None)),
                Ok(Ok(n)) => {
                    buf.truncate(n);
                    Some((Ok(Bytes::from(buf)), Some((data, ftp, remaining - n as u64))))
                }
                _ => Some((Err(NasError::new("stream_failed", "FTP stream interrupted. Reconnect and retry.", 502)), None)),
            }
        })))
    }

    /// `destination(relative)`: an absent name in an existing folder below the root.
    async fn destination(&mut self, relative: &str) -> Result<String, NasError> {
        let rel = normalize_rel(relative)?;
        if rel.is_empty() {
            return Err(below_root_required());
        }
        let (parent_key, name) = split_parent(&rel);
        let (parent, entry) = self.resolve(parent_key).await?;
        if entry.is_some_and(|e| e.kind != FtpKind::Directory) {
            return Err(NasError::new("not_directory", "Destination parent is not a folder.", 400));
        }
        if self.list_remote(&parent).await?.iter().any(|f| f.name == name) {
            return Err(destination_exists());
        }
        Ok(Self::join(&parent, name))
    }

    async fn mkdir(&mut self, relative: &str) -> Result<(), NasError> {
        let remote = self.destination(relative).await?;
        self.send(&format!("MKD {remote}")).await?;
        Ok(())
    }

    /// `client.uploadFrom(input, destination)`: `STOR` over a passive data connection.
    async fn write(&mut self, relative: &str, input: &mut UploadInput<'_>) -> Result<(), NasError> {
        let remote = self.destination(relative).await?;
        let data = self.data().await?;
        let ((code, _), mut data) = self.transfer(data, &format!("STOR {remote}")).await?;
        if code >= 200 {
            // A completion before the server accepted any data.
            return Err(NasError::connection_failed());
        }
        while let Some(chunk) = input.next().await {
            timed(data.write_all(&chunk?)).await?;
        }
        timed(data.shutdown()).await?;
        drop(data);
        let (code, message) = self.reply().await?;
        if code >= 400 {
            return Err(ftp_error(code, &message));
        }
        Ok(())
    }

    /// `client.rename(remote, destination(to))`.
    async fn move_to(&mut self, from: &str, to: &str) -> Result<(), NasError> {
        let (remote, _) = self.resolve(from).await?;
        let target = self.destination(to).await?;
        self.send(&format!("RNFR {remote}")).await?;
        self.send(&format!("RNTO {target}")).await?;
        Ok(())
    }

    /// `client.remove(remote)`: regular files only.
    async fn remove(&mut self, relative: &str) -> Result<(), NasError> {
        let (remote, entry) = self.resolve(relative).await?;
        if !entry.is_some_and(|e| e.kind == FtpKind::File) {
            return Err(NasError::new("invalid_file", "Select a regular file.", 400));
        }
        self.send(&format!("DELE {remote}")).await?;
        Ok(())
    }
}

// ---------------------------------------------------------------- SFTP

/// `SHA256:` + unpadded base64 of the SHA-256 of the host key blob (`hostVerifier`).
pub(crate) fn ssh_fingerprint(blob: &[u8]) -> String {
    use sha2::Digest;
    let b64 = crate::services::secret_vault::base64_encode(&sha2::Sha256::digest(blob));
    format!("SHA256:{}", b64.trim_end_matches('='))
}

/// The error a mismatching host key reports, carrying the key's fingerprint.
fn host_key_error(trusted: Option<&str>, fingerprint: String) -> NasError {
    let mut e = if trusted.is_some() {
        NasError::new("host_key_changed", "The NAS SSH key changed. Verify its fingerprint before reconnecting.", 409)
    } else {
        NasError::new("host_key_required", "Verify and trust the NAS SSH fingerprint.", 409)
    };
    e.fingerprint = Some(fingerprint);
    e
}

/// `insideRoot(root, remote)`.
fn sftp_inside_root(root: &str, remote: &str) -> Result<(), NasError> {
    let prefix = if root == "/" { "/".to_string() } else { format!("{root}/") };
    if remote != root && !remote.starts_with(&prefix) {
        return Err(NasError::new("outside_root", "This path is outside the selected NAS folder.", 403));
    }
    Ok(())
}

/// `path.posix.normalize` of an absolute path (a trailing slash is kept).
fn posix_normalize(path: &str) -> String {
    let absolute = path.starts_with('/');
    let trailing = path.len() > 1 && path.ends_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|p| *p != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            p => parts.push(p),
        }
    }
    let mut out = parts.join("/");
    if absolute {
        out.insert(0, '/');
    }
    if out.is_empty() {
        out.push('.');
    }
    if trailing && !out.ends_with('/') {
        out.push('/');
    }
    out
}

/// An SFTP request error: status 3 is a denial, the rest a plain failure.
fn sftp_error(e: russh_sftp::client::error::Error) -> NasError {
    use russh_sftp::client::error::Error as E;
    match e {
        E::Status(s) if s.status_code == russh_sftp::protocol::StatusCode::PermissionDenied => NasError::permission(),
        E::Timeout => NasError::network(),
        _ => NasError::connection_failed(),
    }
}

/// An SSH transport error before the session is ready.
fn ssh_error(e: russh::Error) -> NasError {
    use russh::Error as E;
    match e {
        E::IO(io) => io_failure(&io),
        E::ConnectionTimeout | E::KeepaliveTimeout | E::InactivityTimeout | E::Elapsed(_) => NasError::network(),
        E::Disconnect | E::HUP => NasError::new("connection_closed", "SFTP connection closed.", 502),
        E::NoAuthMethod | E::NotAuthenticated => NasError::auth(),
        _ => NasError::connection_failed(),
    }
}

/// Pins the server key to the trusted fingerprint; a mismatch is kept for the error.
struct HostCheck {
    trusted: Option<String>,
    rejected: std::sync::Arc<std::sync::Mutex<Option<NasError>>>,
}

impl russh::client::Handler for HostCheck {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &russh::keys::PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        let blob = match key {
            russh::keys::PublicKeyOrCertificate::PublicKey { key, .. } => key.to_bytes(),
            russh::keys::PublicKeyOrCertificate::Certificate(cert) => cert.to_bytes(),
        };
        let Ok(blob) = blob else { return Ok(false) };
        let fingerprint = ssh_fingerprint(&blob);
        if self.trusted.as_deref() == Some(fingerprint.as_str()) {
            return Ok(true);
        }
        *self.rejected.lock().unwrap_or_else(|e| e.into_inner()) = Some(host_key_error(self.trusted.as_deref(), fingerprint));
        Ok(false)
    }
}

struct SftpInner {
    /// Keeps the SSH connection open while the session is in use.
    _ssh: russh::client::Handle<HostCheck>,
    sftp: russh_sftp::client::SftpSession,
    root: String,
}

/// One SFTP session; clones share the connection (`reusable`).
#[derive(Clone)]
pub(crate) struct Sftp {
    inner: std::sync::Arc<SftpInner>,
}

impl Sftp {
    async fn connect(config: &NasConfig, secret: &NasSecret) -> Result<Self, NasError> {
        let host = config.host.trim_start_matches('[').trim_end_matches(']').to_string();
        let rejected = std::sync::Arc::new(std::sync::Mutex::new(None));
        let handler = HostCheck { trusted: config.host_fingerprint.clone(), rejected: rejected.clone() };
        let ssh_config = std::sync::Arc::new(russh::client::Config {
            keepalive_interval: Some(Duration::from_secs(10)),
            keepalive_max: 3,
            ..Default::default()
        });
        // `readyTimeout: 15_000` covers the handshake and the sign-in (`client-timeout`).
        let ready = async {
            let addrs: Vec<std::net::SocketAddr> = match tokio::net::lookup_host((host.as_str(), config.port)).await {
                Ok(addrs) => addrs.collect(),
                Err(_) => return Err(NasError::network()),
            };
            if addrs.is_empty() {
                return Err(NasError::network());
            }
            let mut ssh = match russh::client::connect(ssh_config, addrs.as_slice(), handler).await {
                Ok(h) => h,
                Err(e) => {
                    let host = rejected.lock().unwrap_or_else(|p| p.into_inner()).take();
                    return Err(host.unwrap_or_else(|| ssh_error(e)));
                }
            };
            let mut signed_in = false;
            if let Some(password) = secret.password.as_deref().filter(|p| !p.is_empty()) {
                signed_in = ssh.authenticate_password(config.username.as_str(), password).await.map_err(ssh_error)?.success();
            }
            if !signed_in {
                if let Some(pem) = secret.private_key.as_deref().filter(|k| !k.is_empty()) {
                    // A key that cannot be parsed or decrypted fails like the Node client.
                    let key = russh::keys::decode_secret_key(pem, secret.passphrase.as_deref().filter(|p| !p.is_empty()))
                        .map_err(|_| NasError::connection_failed())?;
                    let hash = ssh.best_supported_rsa_hash().await.map_err(ssh_error)?.flatten();
                    let key = russh::keys::PrivateKeyWithHashAlg::new(std::sync::Arc::new(key), hash);
                    signed_in = ssh.authenticate_publickey(config.username.as_str(), key).await.map_err(ssh_error)?.success();
                }
            }
            if !signed_in {
                return Err(NasError::auth());
            }
            Ok(ssh)
        };
        let ssh = match tokio::time::timeout(IO_TIMEOUT, ready).await {
            Ok(r) => r?,
            Err(_) => return Err(NasError::network()),
        };
        let channel = timed_ssh(ssh.channel_open_session()).await?;
        timed_ssh(channel.request_subsystem(true, "sftp")).await?;
        let sftp_config = russh_sftp::client::Config { max_concurrent_reads: 64, ..Default::default() };
        let sftp = match tokio::time::timeout(IO_TIMEOUT, russh_sftp::client::SftpSession::new_with_config(channel.into_stream(), sftp_config)).await {
            Ok(r) => r.map_err(sftp_error)?,
            Err(_) => return Err(NasError::network()),
        };
        let root = posix_normalize(&sftp.canonicalize(config.root.as_str()).await.map_err(sftp_error)?);
        let root_stats = sftp.metadata(root.as_str()).await.map_err(sftp_error)?;
        if !root_stats.file_type().is_dir() {
            return Err(NasError::new("not_directory", "The selected NAS root is not a folder.", 422));
        }
        Ok(Self { inner: std::sync::Arc::new(SftpInner { _ssh: ssh, sftp, root }) })
    }

    /// `realPath(relative)`: canonical, and inside the root.
    async fn real_path(&self, relative: &str) -> Result<String, NasError> {
        let rel = normalize_rel(relative)?;
        let root = &self.inner.root;
        let remote = if rel.is_empty() { root.clone() } else { posix_normalize(&format!("{root}/{rel}")) };
        let canonical = self.inner.sftp.canonicalize(remote).await.map_err(sftp_error)?;
        sftp_inside_root(root, &canonical)?;
        Ok(canonical)
    }

    async fn list(&mut self, relative: &str) -> Result<Vec<NasFile>, NasError> {
        let folder = self.real_path(relative).await?;
        let base = normalize_rel(relative)?;
        let entries = self.inner.sftp.read_dir(folder).await.map_err(sftp_error)?;
        Ok(entries
            .filter_map(|e| {
                let name = e.file_name();
                let attrs = e.metadata();
                if !safe_name(&name) || attrs.file_type().is_symlink() || !(attrs.file_type().is_dir() || attrs.file_type().is_file()) {
                    return None;
                }
                Some(NasFile {
                    path: if base.is_empty() { name.clone() } else { format!("{base}/{name}") },
                    name,
                    size: attrs.size.unwrap_or(0),
                    is_directory: attrs.file_type().is_dir(),
                    modified_at: Some(i64::from(attrs.mtime.unwrap_or(0)) * 1000),
                    etag: None,
                    webdav: false,
                })
            })
            .collect())
    }

    async fn stat(&mut self, relative: &str) -> Result<NasFile, NasError> {
        let remote = self.real_path(relative).await?;
        let st = self.inner.sftp.metadata(remote).await.map_err(sftp_error)?;
        if !st.file_type().is_file() && !st.file_type().is_dir() {
            return Err(NasError::new("invalid_file", "Select a regular video file.", 422));
        }
        Ok(NasFile {
            size: st.size.unwrap_or(0),
            modified_at: Some(i64::from(st.mtime.unwrap_or(0)) * 1000),
            is_directory: st.file_type().is_dir(),
            ..Default::default()
        })
    }

    /// Pipelined reads of `start..=end`; a short file ends the stream early, like `createParallelSftpReadStream`.
    async fn read(&self, relative: &str, start: u64, end: u64) -> Result<ByteStream, NasError> {
        use tokio::io::AsyncSeekExt;
        let remote = self.real_path(relative).await?;
        let mut file = self.inner.sftp.open(remote).await.map_err(sftp_error)?;
        if start > 0 {
            file.seek(std::io::SeekFrom::Start(start)).await.map_err(|e| io_failure(&e))?;
        }
        let remaining = end.saturating_sub(start) + 1;
        // Keep an Arc clone so the SSH session outlives this stream while the
        // pooled handle can still be released separately.
        let session = self.clone();
        Ok(Box::pin(futures_util::stream::unfold(Some((file, session, remaining)), move |state| async move {
            let (mut file, session, remaining) = state?;
            if remaining == 0 {
                return None;
            }
            let mut buf = vec![0u8; remaining.min(256 * 1024) as usize];
            match file.read(&mut buf).await {
                Ok(0) => None,
                Ok(n) => {
                    buf.truncate(n);
                    Some((Ok(Bytes::from(buf)), Some((file, session, remaining - n as u64))))
                }
                Err(e) => Some((Err(io_failure(&e)), None)),
            }
        })))
    }

    /// `mutablePath(relative)`: no component below the root may be a symbolic link.
    async fn mutable_path(&self, relative: &str) -> Result<String, NasError> {
        let rel = normalize_rel(relative)?;
        let mut remote = self.inner.root.clone();
        for part in rel.split('/').filter(|p| !p.is_empty()) {
            remote = posix_normalize(&format!("{remote}/{part}"));
            let st = self.inner.sftp.symlink_metadata(remote.as_str()).await.map_err(sftp_error)?;
            if st.file_type().is_symlink() {
                return Err(NasError::new("invalid_file", "Original writes cannot follow symbolic links.", 400));
            }
        }
        self.real_path(&rel).await
    }

    /// `destination(relative)`: an absent name in a real folder below the root.
    async fn destination(&self, relative: &str) -> Result<String, NasError> {
        let rel = normalize_rel(relative)?;
        if rel.is_empty() {
            return Err(below_root_required());
        }
        let (parent_key, name) = split_parent(&rel);
        let parent = self.mutable_path(parent_key).await?;
        let remote = posix_normalize(&format!("{parent}/{name}"));
        match self.inner.sftp.symlink_metadata(remote.as_str()).await {
            Ok(_) => Err(destination_exists()),
            Err(russh_sftp::client::error::Error::Status(s)) if s.status_code == russh_sftp::protocol::StatusCode::NoSuchFile => Ok(remote),
            Err(e) => Err(sftp_error(e)),
        }
    }

    async fn mkdir(&mut self, relative: &str) -> Result<(), NasError> {
        let remote = self.destination(relative).await?;
        self.inner.sftp.create_dir(remote).await.map_err(sftp_error)
    }

    /// `createWriteStream(destination, {flags: 'wx'})`.
    async fn write(&mut self, relative: &str, input: &mut UploadInput<'_>) -> Result<(), NasError> {
        use russh_sftp::protocol::OpenFlags;
        let remote = self.destination(relative).await?;
        let flags = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::EXCLUDE;
        let mut file = self.inner.sftp.open_with_flags(remote, flags).await.map_err(sftp_error)?;
        while let Some(chunk) = input.next().await {
            file.write_all(&chunk?).await.map_err(|e| io_failure(&e))?;
        }
        file.shutdown().await.map_err(|e| io_failure(&e))
    }

    /// `resumeWrite`: reopen the staged file, cut it back to `offset` and append the rest.
    async fn resume_write(&mut self, relative: &str, input: &mut UploadInput<'_>, size: u64, offset: u64) -> Result<(), NasError> {
        use russh_sftp::protocol::OpenFlags;
        use tokio::io::AsyncSeekExt;
        let remote = self.mutable_path(relative).await?;
        let mut file = self.inner.sftp.open_with_flags(remote, OpenFlags::READ | OpenFlags::WRITE).await.map_err(sftp_error)?;
        let result = async {
            let st = file.metadata().await.map_err(sftp_error)?;
            if !st.file_type().is_file() || st.size.unwrap_or(0) < offset || offset > size {
                return Err(NasError::new("size_mismatch", "Invalid staging file.", 409));
            }
            let mut attrs = russh_sftp::protocol::FileAttributes::empty();
            attrs.size = Some(offset);
            file.set_metadata(attrs).await.map_err(sftp_error)?;
            file.seek(std::io::SeekFrom::Start(offset)).await.map_err(|e| io_failure(&e))?;
            let mut position = offset;
            while let Some(chunk) = input.next().await {
                let chunk = chunk?;
                if position + chunk.len() as u64 > size {
                    return Err(upload_size_changed());
                }
                file.write_all(&chunk).await.map_err(|e| io_failure(&e))?;
                position += chunk.len() as u64;
            }
            if position != size {
                return Err(upload_incomplete());
            }
            Ok(())
        }
        .await;
        // `finally { close }`: a failed close replaces the outcome, as in JS.
        file.shutdown().await.map_err(|e| io_failure(&e))?;
        result
    }

    /// Standard SFTP rename (refuses an existing target); never `posix-rename`.
    async fn move_to(&mut self, from: &str, to: &str) -> Result<(), NasError> {
        let remote = self.mutable_path(from).await?;
        let target = self.destination(to).await?;
        self.inner.sftp.rename(remote, target).await.map_err(sftp_error)
    }

    async fn remove(&mut self, relative: &str) -> Result<(), NasError> {
        let remote = self.mutable_path(relative).await?;
        self.inner.sftp.remove_file(remote).await.map_err(sftp_error)
    }
}

async fn timed_ssh<T>(f: impl std::future::Future<Output = Result<T, russh::Error>>) -> Result<T, NasError> {
    match tokio::time::timeout(IO_TIMEOUT, f).await {
        Ok(r) => r.map_err(ssh_error),
        Err(_) => Err(NasError::network()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sftp_fingerprints_and_roots() {
        // sha256("") = 47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=
        assert_eq!(ssh_fingerprint(b""), "SHA256:47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU");
        let e = host_key_error(None, "SHA256:x".into());
        assert_eq!((e.code.as_str(), e.status, e.fingerprint.as_deref()), ("host_key_required", 409, Some("SHA256:x")));
        assert_eq!(host_key_error(Some("SHA256:y"), "SHA256:x".into()).code, "host_key_changed");
        assert!(sftp_inside_root("/srv", "/srv").is_ok());
        assert!(sftp_inside_root("/srv", "/srv/a").is_ok());
        assert_eq!(sftp_inside_root("/srv", "/srvx").unwrap_err().code, "outside_root");
        assert_eq!(sftp_inside_root("/srv", "/etc").unwrap_err().status, 403);
        assert!(sftp_inside_root("/", "/etc").is_ok());
        assert_eq!(posix_normalize("/a//b/./c/../d"), "/a/b/d");
        assert_eq!(posix_normalize("/a/b/"), "/a/b/");
        assert_eq!(posix_normalize("/.."), "/");
        let denied = russh_sftp::client::error::Error::Status(russh_sftp::protocol::Status {
            id: 0,
            status_code: russh_sftp::protocol::StatusCode::PermissionDenied,
            error_message: String::new(),
            language_tag: String::new(),
        });
        assert_eq!(sftp_error(denied).code, "permission_denied");
        assert_eq!(sftp_error(russh_sftp::client::error::Error::Timeout).code, "network_error");
        assert_eq!(ssh_error(russh::Error::HUP).code, "connection_closed");
    }

    #[test]
    fn relative_paths() {
        assert_eq!(normalize_rel("a//b/").unwrap(), "a/b");
        assert_eq!(normalize_rel("").unwrap(), "");
        for bad in ["/a", "a/../b", "./a", "a\\b", "a\u{1}"] {
            assert_eq!(normalize_rel(bad).unwrap_err().code, "invalid_path");
        }
    }

    #[test]
    fn ranges() {
        assert_eq!(parse_range(None, 10), Some((0, 9, false)));
        assert_eq!(parse_range(Some("bytes=2-4"), 10), Some((2, 4, true)));
        assert_eq!(parse_range(Some("bytes=2-"), 10), Some((2, 9, true)));
        assert_eq!(parse_range(Some("bytes=-3"), 10), Some((7, 9, true)));
        assert_eq!(parse_range(Some("bytes=-30"), 10), Some((0, 9, true)));
        assert_eq!(parse_range(Some("bytes=5-100"), 10), Some((5, 9, true)));
        assert_eq!(parse_range(Some("bytes=10-"), 10), None);
        assert_eq!(parse_range(Some("bytes=5-2"), 10), None);
        assert_eq!(parse_range(Some("bytes=-"), 10), None);
        assert_eq!(parse_range(Some("bytes=0-1"), 0), None);
        assert_eq!(parse_range(Some("items=0-1"), 10), None);
    }

    #[test]
    fn versions() {
        let f = NasFile { size: 5, modified_at: Some(1000), etag: Some("\"x\"".into()), ..Default::default() };
        assert_eq!(f.version(), "5:1000:\"x\"");
        let g = NasFile { size: 5, ..Default::default() };
        assert_eq!(g.version(), "5:0");
        assert!(version_matches("", "5:0"));
        assert!(version_matches("5:0", "5:0"));
        assert!(version_matches(&format!("sha256:{}", sha256_hex("5:0")), "5:0"));
        assert!(!version_matches("6:0", "5:0"));
    }

    #[test]
    fn xml_namespaces() {
        let doc = parse_xml(
            r#"<?xml version="1.0"?><!-- c --><D:multistatus xmlns:D="DAV:"><D:response><D:href>/a%20b/</D:href>
            <D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat>
            </D:response><response xmlns="DAV:"><href><![CDATA[/x]]>&amp;y</href></response></D:multistatus>"#,
        )
        .unwrap();
        assert_eq!((doc.ns.as_str(), doc.local.as_str()), ("DAV:", "multistatus"));
        let responses: Vec<_> = doc.dav("response").collect();
        assert_eq!(responses.len(), 2);
        assert_eq!(responses[0].dav_text("href"), "/a%20b/");
        assert_eq!(responses[1].dav_text("href"), "/x&y");
        assert!(parse_xml("<a><b></a>").is_none());
        assert!(parse_xml("<a/><b/>").is_none());
        assert!(parse_xml("<a>&bogus;</a>").is_none());
        assert!(parse_xml("<p:a/>").is_none());
    }

    #[test]
    fn http_dates() {
        assert_eq!(parse_http_date("Mon, 12 Jan 2015 10:00:00 GMT"), Some(1_421_056_800_000));
        assert_eq!(parse_http_date("2015-01-12T10:00:00Z"), Some(1_421_056_800_000));
        assert_eq!(parse_http_date("Monday, 12-Jan-15 10:00:00 GMT"), Some(1_421_056_800_000));
        assert_eq!(parse_http_date("garbage"), None);
        assert_eq!(parse_http_date(""), None);
    }

    #[test]
    fn ftp_listings() {
        let unix = "drwxr-xr-x    2 user group     4096 Jan 12 10:00 Movies\r\n-rw-r--r--    1 user group 12345 Jan 12  2015 a b.mp4\r\nlrwxrwxrwx 1 u g 4 Jan 1 10:00 l -> t\r\n";
        let e = parse_ftp_list(unix).unwrap();
        assert_eq!(e.len(), 3);
        assert_eq!((e[0].name.as_str(), &e[0].kind), ("Movies", &FtpKind::Directory));
        assert_eq!((e[1].name.as_str(), e[1].size, &e[1].kind), ("a b.mp4", 12345, &FtpKind::File));
        assert_eq!((e[2].name.as_str(), &e[2].kind), ("l", &FtpKind::Link));
        let mlsd = "type=cdir;modify=20150112100000; .\r\ntype=dir;modify=20150112100000; Movies\r\ntype=file;size=42;modify=20150112100000.5; clip.mkv\r\n";
        let e = parse_ftp_list(mlsd).unwrap();
        assert_eq!(e.len(), 2);
        assert_eq!(e[1], FtpEntry { name: "clip.mkv".into(), kind: FtpKind::File, size: 42, modified_at: Some(1_421_056_800_005) });
        let dos = "01-12-15  10:00AM       <DIR>          Movies\r\n01-12-15  10:00AM                 1024 a.mp4\r\n";
        let e = parse_ftp_list(dos).unwrap();
        assert_eq!((e[0].kind.clone(), e[1].size), (FtpKind::Directory, 1024));
        assert!(parse_ftp_list("what is this").is_err());
        assert!(parse_ftp_list("").unwrap().is_empty());
    }

    #[test]
    fn object_key_order() {
        let ftp = NasFile { name: "a.mp4".into(), path: "d/a.mp4".into(), size: 3, ..Default::default() };
        let keys: Vec<String> = ftp.object_json().keys().cloned().collect();
        assert_eq!(keys, ["name", "path", "size", "isDirectory", "resourceKey", "version", "contentType"]);
        let dav = NasFile { webdav: true, modified_at: Some(1), etag: Some("e".into()), ..ftp };
        let keys: Vec<String> = dav.object_json().keys().cloned().collect();
        assert_eq!(keys, ["name", "path", "isDirectory", "size", "modifiedAt", "etag", "resourceKey", "version", "contentType"]);
    }

    #[test]
    fn ftp_reply_errors() {
        assert_eq!(ftp_error(530, "Login incorrect").code, "auth_required");
        assert_eq!(ftp_error(550, "Permission denied").code, "permission_denied");
        assert_eq!(ftp_error(550, "No such file").code, "connection_failed");
    }

    fn chunks(parts: &[&'static [u8]]) -> ByteStream {
        let items: Vec<Result<Bytes, NasError>> = parts.iter().map(|p| Ok(Bytes::from_static(p))).collect();
        Box::pin(futures_util::stream::iter(items))
    }

    async fn drain(input: &mut UploadInput<'_>) -> Result<Vec<u8>, NasError> {
        let mut out = Vec::new();
        while let Some(chunk) = input.next().await {
            out.extend_from_slice(&chunk?);
        }
        input.complete()?;
        Ok(out)
    }

    #[test]
    fn parent_split() {
        assert_eq!(split_parent("a.mp4"), ("", "a.mp4"));
        assert_eq!(split_parent("d/e/a.mp4"), ("d/e", "a.mp4"));
    }

    #[test]
    fn webdav_status_errors() {
        let e = webdav_status_error(412, "PUT");
        assert_eq!((e.code.as_str(), e.message.as_str(), e.status), ("conflict", "Destination already exists.", 409));
        assert_eq!(webdav_status_error(412, "MKCOL").code, "conflict");
        assert_eq!(webdav_status_error(412, "MOVE").code, "file_changed");
        assert_eq!(webdav_status_error(412, "DELETE").code, "file_changed");
        let e = webdav_status_error(405, "MKCOL");
        assert_eq!((e.code.as_str(), e.message.as_str()), ("conflict", "Destination exists or its parent is unavailable."));
        assert_eq!(webdav_status_error(409, "PUT").code, "conflict");
        assert_eq!(webdav_status_error(401, "PUT").status, 409);
        assert_eq!(webdav_status_error(403, "DELETE").code, "permission_denied");
        assert_eq!(webdav_status_error(404, "MOVE").code, "not_found");
        assert_eq!(webdav_status_error(416, "GET").code, "invalid_range");
        assert_eq!(webdav_status_error(507, "PUT").code, "connection_failed");
    }

    #[tokio::test]
    async fn upload_counter() {
        let mut seen = Vec::new();
        let mut progress = |n: u64| seen.push(n);
        let mut input = UploadInput::new(chunks(&[b"abc", b"de"]), 5, 0, &mut progress);
        assert_eq!(drain(&mut input).await.unwrap(), b"abcde");
        drop(input);
        assert_eq!(seen, [3, 5]);

        // An overrun is refused once its chunk is counted (progress first, like the Node counter).
        let mut seen = Vec::new();
        let mut progress = |n: u64| seen.push(n);
        let mut input = UploadInput::new(chunks(&[b"abc", b"de"]), 4, 0, &mut progress);
        let e = drain(&mut input).await.unwrap_err();
        assert_eq!((e.code.as_str(), e.message.as_str(), e.status), ("size_mismatch", "Upload size changed.", 409));
        assert!(input.next().await.is_none());
        drop(input);
        assert_eq!(seen, [3, 5]);

        // A short input ends with an error instead of a clean end.
        let mut progress = |_: u64| {};
        let mut input = UploadInput::new(chunks(&[b"abc"]), 5, 0, &mut progress);
        assert_eq!(drain(&mut input).await.unwrap_err().message, "Upload was incomplete.");

        // The offset of a resumed upload counts towards the size; progress stays per request.
        let mut seen = Vec::new();
        let mut progress = |n: u64| seen.push(n);
        let mut input = UploadInput::new(chunks(&[b"de"]), 5, 3, &mut progress);
        assert_eq!(drain(&mut input).await.unwrap(), b"de");
        drop(input);
        assert_eq!(seen, [2]);
        let mut progress = |_: u64| {};
        let mut input = UploadInput::new(chunks(&[b"def"]), 5, 3, &mut progress);
        assert_eq!(drain(&mut input).await.unwrap_err().message, "Upload size changed.");

        // Input failures pass through unchanged.
        let failing: ByteStream = Box::pin(futures_util::stream::iter(vec![Ok(Bytes::from_static(b"a")), Err(NasError::network())]));
        let mut progress = |_: u64| {};
        let mut input = UploadInput::new(failing, 5, 0, &mut progress);
        assert_eq!(drain(&mut input).await.unwrap_err().code, "network_error");
    }

    type FakeFs = std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, Option<Vec<u8>>>>>;

    fn fake_parent(path: &str) -> &str {
        path.rsplit_once('/').map_or("", |(p, _)| p)
    }

    /// A one-session FTP server over an in-memory tree (`None` = folder): PASV, MLSD, STOR,
    /// MKD, RNFR/RNTO and DELE.
    async fn fake_ftp(listener: tokio::net::TcpListener, fs: FakeFs) {
        let (sock, _) = listener.accept().await.unwrap();
        let (r, mut w) = sock.into_split();
        let mut r = BufReader::new(r);
        let mut pasv: Option<tokio::net::TcpListener> = None;
        let mut rename_from: Option<String> = None;
        loop {
            let mut line = String::new();
            if r.read_line(&mut line).await.unwrap_or(0) == 0 {
                break;
            }
            let line = line.trim_end().to_string();
            let (cmd, arg) = line.split_once(' ').unwrap_or((line.as_str(), ""));
            let arg = arg.to_string();
            let reply = match cmd {
                "PASV" => {
                    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                    let port = l.local_addr().unwrap().port();
                    pasv = Some(l);
                    format!("227 Entering Passive Mode (127,0,0,1,{},{})", port >> 8, port & 255)
                }
                "MLSD" => {
                    let listing: String = fs
                        .lock()
                        .unwrap()
                        .iter()
                        .filter(|(p, _)| fake_parent(p) == arg)
                        .map(|(p, v)| {
                            let name = p.rsplit('/').next().unwrap();
                            match v {
                                None => format!("type=dir;modify=20150112100000; {name}\r\n"),
                                Some(b) => format!("type=file;size={};modify=20150112100000; {name}\r\n", b.len()),
                            }
                        })
                        .collect();
                    w.write_all(b"150 Opening\r\n").await.unwrap();
                    let (mut d, _) = pasv.take().unwrap().accept().await.unwrap();
                    d.write_all(listing.as_bytes()).await.unwrap();
                    drop(d);
                    "226 Done".to_string()
                }
                "STOR" => {
                    w.write_all(b"150 Ready\r\n").await.unwrap();
                    let (mut d, _) = pasv.take().unwrap().accept().await.unwrap();
                    let mut body = Vec::new();
                    d.read_to_end(&mut body).await.unwrap();
                    fs.lock().unwrap().insert(arg, Some(body));
                    "226 Stored".to_string()
                }
                "MKD" => {
                    fs.lock().unwrap().insert(arg, None);
                    "257 Created".to_string()
                }
                "RNFR" if fs.lock().unwrap().contains_key(&arg) => {
                    rename_from = Some(arg);
                    "350 Ready".to_string()
                }
                "RNTO" => {
                    let mut fs = fs.lock().unwrap();
                    let from = rename_from.take().unwrap();
                    let value = fs.remove(&from).unwrap();
                    fs.insert(arg, value);
                    "250 Renamed".to_string()
                }
                "DELE" => {
                    fs.lock().unwrap().remove(&arg);
                    "250 Deleted".to_string()
                }
                _ => "550 No such file".to_string(),
            };
            if w.write_all(format!("{reply}\r\n").as_bytes()).await.is_err() {
                break;
            }
        }
    }

    async fn fake_session(fs: &FakeFs) -> Transport {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(fake_ftp(listener, fs.clone()));
        let ctrl: Box<dyn FtpIo> = Box::new(TcpStream::connect(addr).await.unwrap());
        Transport::Ftp(Box::new(Ftp {
            ctrl: BufReader::new(ctrl),
            tls: None,
            peer: addr.ip(),
            root: "/root".into(),
            list_commands: vec!["MLSD"],
            passive: Some(false),
        }))
    }

    #[tokio::test]
    async fn ftp_writes_against_a_fake_server() {
        let fs: FakeFs = Default::default();
        {
            let mut tree = fs.lock().unwrap();
            tree.insert("/root/a.bin".into(), Some(b"hello".to_vec()));
            tree.insert("/root/sub".into(), None);
        }
        let mut t = fake_session(&fs).await;
        assert!(!t.supports_resume());

        t.mkdir("new").await.unwrap();
        assert_eq!(fs.lock().unwrap().get("/root/new"), Some(&None));
        let e = t.mkdir("a.bin").await.unwrap_err();
        assert_eq!((e.code.as_str(), e.message.as_str(), e.status), ("conflict", "Destination already exists.", 409));
        let e = t.mkdir("a.bin/x").await.unwrap_err();
        assert_eq!((e.code.as_str(), e.message.as_str(), e.status), ("not_directory", "Destination parent is not a folder.", 400));
        let e = t.mkdir("").await.unwrap_err();
        assert_eq!((e.code.as_str(), e.message.as_str()), ("invalid_path", "Select a file below the root."));

        let mut seen = Vec::new();
        let mut progress = |n: u64| seen.push(n);
        t.write("sub//x.bin", chunks(&[b"abc", b"def"]), 6, &mut progress).await.unwrap();
        assert_eq!(seen, [3, 6]);
        assert_eq!(fs.lock().unwrap().get("/root/sub/x.bin"), Some(&Some(b"abcdef".to_vec())));
        let mut progress = |_: u64| {};
        assert_eq!(t.write("sub/x.bin", chunks(&[b"a"]), 1, &mut progress).await.unwrap_err().code, "conflict");
        let e = t.resume_write("sub/x.bin", chunks(&[b"a"]), 7, 6, &mut progress).await.unwrap_err();
        assert_eq!((e.code.as_str(), e.status), ("read_only", 409));

        t.move_to("a.bin", "sub/a.bin").await.unwrap();
        assert!(!fs.lock().unwrap().contains_key("/root/a.bin"));
        assert_eq!(fs.lock().unwrap().get("/root/sub/a.bin"), Some(&Some(b"hello".to_vec())));
        assert_eq!(t.move_to("sub/a.bin", "sub/x.bin").await.unwrap_err().code, "conflict");
        assert_eq!(t.move_to("missing", "b").await.unwrap_err().code, "not_found");

        let e = t.remove("sub").await.unwrap_err();
        assert_eq!((e.code.as_str(), e.message.as_str(), e.status), ("invalid_file", "Select a regular file.", 400));
        assert_eq!(t.remove("").await.unwrap_err().code, "invalid_file");
        t.remove("sub/a.bin").await.unwrap();
        assert!(!fs.lock().unwrap().contains_key("/root/sub/a.bin"));
        assert_eq!(t.remove("../x").await.unwrap_err().code, "invalid_path");

        // Size checks: a session per failed upload (an aborted STOR leaves its reply pending).
        let mut progress = |_: u64| {};
        let mut t = fake_session(&fs).await;
        let e = t.write("big.bin", chunks(&[b"abc", b"def"]), 4, &mut progress).await.unwrap_err();
        assert_eq!(e.message, "Upload size changed.");
        let mut t = fake_session(&fs).await;
        let e = t.write("short.bin", chunks(&[b"abc"]), 4, &mut progress).await.unwrap_err();
        assert_eq!(e.message, "Upload was incomplete.");
    }
}
