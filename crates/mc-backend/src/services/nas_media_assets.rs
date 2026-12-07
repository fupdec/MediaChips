//! Port of `api/services/nas/mediaAssets.ts` (+ `mediaAssetsState.ts`,
//! `mediaProbe.ts`, `mediaInput.ts`): fills metadata and caches a cover for
//! `nas://` video / audio / image cards through bounded, authenticated range
//! reads. FFmpeg never sees credentials: it reads a private loopback URL that
//! proxies one pinned NAS object.
//!
//! Like Node: one unit at a time (at most 32 waiting), one per (library, media,
//! source, version) key, a 15-minute backoff after a failure (at most 5000
//! remembered keys) and a `media/nas-assets/<id>.json` marker that holds off
//! the next attempt (15 minutes while the cover is pending, else 24 hours).
//! Background units wait while a NAS stream is playing (and 8 s after it), for
//! at most five minutes. The background scan starts 12 s after launch and runs
//! every 10 s over 32 cards at a time.
//!
//! Divergences: there are no derived media caches to invalidate, and the
//! unit's 100 s budget is checked between steps (the FFmpeg runs have their
//! own 35 s / 45 s limits) instead of aborting an in-flight read.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Map, Value};

use crate::services::nas_transport::{parse_range, version_matches};
use crate::services::remote_source::{self, RemoteFile};

const RETRY_MS: u64 = 15 * 60_000;
const SUCCESS_RETRY_MS: u64 = 24 * 60 * 60_000;
pub(crate) const NAS_PROBE_MAX_BYTES: u64 = 32 * 1024 * 1024;
pub(crate) const NAS_THUMB_MAX_BYTES: u64 = 64 * 1024 * 1024;
const UNIT_BUDGET: Duration = Duration::from_secs(100);
const MAX_PENDING: usize = 32;
/// `NAS_REQUEST_MAX_WAITING`: cards the user scrolls past ask for their cover and
/// metadata. Few enough waiters that they all fit the queue once the user stops
/// (an overflow would count as a failure and park the card for `RETRY_MS`); the
/// periodic worker covers the rest of the library.
pub(crate) const NAS_REQUEST_MAX_WAITING: usize = 16;
/// `NAS_INTERACTION_HOLD_MAX_MS`: upper bound of one scroll hold, so a stuck
/// client cannot freeze background work for long.
pub(crate) const NAS_INTERACTION_HOLD_MAX_MS: u64 = 5_000;
const MAX_FAILED: usize = 5000;
const FOREGROUND_GRACE_MS: u64 = 8_000;
const BACKGROUND_MAX_WAIT: Duration = Duration::from_secs(5 * 60);
const INPUT_OPTIONS: &[&str] = &[
    "-protocol_whitelist",
    "http,tcp",
    "-format_whitelist",
    "mov,matroska,webm,avi,asf,flv,mpeg,mpegts,ogg,mp3,wav,flac,aac,ac3,amr,aiff,ape,au,wv,caf,image2,jpeg_pipe,png_pipe,webp_pipe,bmp_pipe,tiff_pipe,gif,apng",
    "-rw_timeout",
    "15000000",
    "-probesize",
    "5000000",
    "-analyzeduration",
    "5000000",
];

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

// ---------------------------------------------------------------- foreground gate (foregroundActivity.ts)

static FOREGROUND_ACTIVE: AtomicU32 = AtomicU32::new(0);
static FOREGROUND_LAST: AtomicU64 = AtomicU64::new(0);
static HOLD_UNTIL: AtomicU64 = AtomicU64::new(0);

/// `beginNasForegroundWork()`: marks one interactive NAS read until the guard drops.
pub(crate) struct ForegroundGuard;

pub(crate) fn begin_foreground_work() -> ForegroundGuard {
    FOREGROUND_ACTIVE.fetch_add(1, Ordering::SeqCst);
    FOREGROUND_LAST.store(now_ms(), Ordering::SeqCst);
    ForegroundGuard
}

impl Drop for ForegroundGuard {
    fn drop(&mut self) {
        // Each guard was counted by `begin_foreground_work`, so this never underflows.
        FOREGROUND_ACTIVE.fetch_sub(1, Ordering::SeqCst);
        FOREGROUND_LAST.store(now_ms(), Ordering::SeqCst);
    }
}

/// `holdNasBackgroundWork(ms)`: the user is scrolling a library page, so probes
/// started now would compete with the thumbnails and list requests of the cards
/// scrolling into view. A scroll has no end event: the UI repeats this while it
/// scrolls and the hold simply runs out, with no grace period of its own.
pub(crate) fn hold_background_work(ms: u64) {
    let until = now_ms() + ms.min(NAS_INTERACTION_HOLD_MAX_MS);
    HOLD_UNTIL.fetch_max(until, Ordering::SeqCst);
}

/// `isNasForegroundBusy()`.
pub(crate) fn is_foreground_busy() -> bool {
    let now = now_ms();
    FOREGROUND_ACTIVE.load(Ordering::SeqCst) > 0
        || now.saturating_sub(FOREGROUND_LAST.load(Ordering::SeqCst)) < FOREGROUND_GRACE_MS
        || now < HOLD_UNTIL.load(Ordering::SeqCst)
}

pub(crate) fn wait_for_foreground_idle() {
    let deadline = Instant::now() + BACKGROUND_MAX_WAIT;
    while is_foreground_busy() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(500));
    }
}

// ---------------------------------------------------------------- state files (mediaAssetsState.ts)

/// `nasAssetsStatePath(dbPath, id)`.
pub(crate) fn state_path(lib: &Path, id: i64) -> PathBuf {
    lib.join("media").join("nas-assets").join(format!("{id}.json"))
}

/// `nasThumbnailPath(dbPath, kind, id)`.
pub(crate) fn thumbnail_path(lib: &Path, kind: &str, id: i64) -> PathBuf {
    let folder = match kind {
        "image" => "images",
        "audio" => "audios",
        _ => "videos",
    };
    lib.join("media").join(folder).join("thumbs").join(format!("{id}.jpg"))
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AssetsState {
    pub thumbnail: String,
    pub retry_at: f64,
}

/// `readNasAssetsState(dbPath, id, source, version)`.
pub(crate) fn read_state(lib: &Path, id: i64, source: &str, version: Option<&str>) -> Option<AssetsState> {
    let state: Value = serde_json::from_slice(&std::fs::read(state_path(lib, id)).ok()?).ok()?;
    let retry_at = state.get("retryAt").and_then(Value::as_f64).filter(|v| v.is_finite())?;
    let thumbnail = state.get("thumbnail").and_then(Value::as_str).filter(|t| matches!(*t, "ready" | "unavailable" | "pending"))?;
    if state.get("source").and_then(Value::as_str) != Some(source) {
        return None;
    }
    if let Some(v) = version {
        if state.get("version").and_then(Value::as_str) != Some(v) {
            return None;
        }
    }
    Some(AssetsState { thumbnail: thumbnail.to_string(), retry_at })
}

fn thumb_version(file: &Path) -> Option<i64> {
    crate::controllers::cloud_accounts::nas_thumbnail_version(file)
}

// ---------------------------------------------------------------- pinned unit

/// What a unit pinned when it started; any change stops it with `source_changed`.
#[derive(Clone)]
struct Pin {
    db_file: String,
    lib: PathBuf,
    id: i64,
    kind: String,
    source: String,
    connection_id: String,
    location_id: String,
    resource_key: String,
    version: String,
    config: String,
    credential_ref: String,
    deadline: Instant,
    disposed: Arc<AtomicBool>,
    /// An explicit refresh: the probe overwrites the measured fields.
    force: bool,
}

fn code(c: &str) -> String {
    c.to_string()
}

/// `resolveMediaLocation` for a live `nas://` card with its connection snapshot.
fn resolve(conn: &Connection, id: i64) -> Option<(String, Option<i64>, crate::controllers::nas::Location, String, String)> {
    let (path, type_id, deleted): (String, Option<i64>, Option<String>) = conn
        .query_row("SELECT path, mediaTypeId, deletedAt FROM media WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()
        .ok()??;
    if deleted.is_some_and(|d| !d.is_empty()) {
        return None;
    }
    let location = crate::controllers::nas::resolve_nas_location(conn, id, &path)?;
    let (config, credential_ref): (String, String) = conn
        .query_row("SELECT config, credentialRef FROM sourceConnections WHERE id = ?1", [&location.connection_id], |r| {
            Ok((r.get::<_, Option<String>>(0)?.unwrap_or_default(), r.get::<_, Option<String>>(1)?.unwrap_or_default()))
        })
        .optional()
        .ok()??;
    Some((path, type_id, location, config, credential_ref))
}

impl Pin {
    /// `assertCurrent()`: same library, same card source, location and connection.
    fn assert_current(&self) -> Result<(), String> {
        if self.disposed.load(Ordering::SeqCst) {
            return Err(code("aborted"));
        }
        if Instant::now() > self.deadline {
            return Err(code("timeout"));
        }
        if crate::runtime::active_db().as_deref() != Some(self.db_file.as_str()) {
            return Err(code("source_changed"));
        }
        let conn = crate::db::open_readonly(&self.db_file).map_err(|_| code("source_changed"))?;
        match resolve(&conn, self.id) {
            Some((path, _, l, config, credential_ref))
                if path == self.source
                    && l.id == self.location_id
                    && l.resource_key == self.resource_key
                    && l.version == self.version
                    && config == self.config
                    && credential_ref == self.credential_ref =>
            {
                Ok(())
            }
            _ => Err(code("source_changed")),
        }
    }

    fn open(&self) -> Result<remote_source::Source, String> {
        let conn = crate::db::open_readonly(&self.db_file).map_err(|_| code("source_changed"))?;
        remote_source::open(&conn, &self.connection_id).map_err(remote_code)
    }

    /// The pinned object's `stat`, checked against kind, key and version.
    fn stat(&self) -> Result<RemoteFile, String> {
        let source = self.open()?;
        let file = remote_source::block_on(source.stat(&self.resource_key)).map_err(remote_code)?;
        self.assert_current()?;
        if file.is_dir
            || file.key != self.resource_key
            || file.size <= 0
            || !file.content_type.starts_with(&format!("{}/", self.kind))
            || !version_matches(&self.version, &file.version)
        {
            return Err(code("source_changed"));
        }
        Ok(file)
    }
}

fn remote_code(e: remote_source::RemoteErr) -> String {
    match e {
        remote_source::RemoteErr::Code(c) => c,
        remote_source::RemoteErr::Stop => code("aborted"),
    }
}

// ---------------------------------------------------------------- loopback input (mediaInput.ts)

struct InputShared {
    pin: Pin,
    file: RemoteFile,
    route: String,
    max_bytes: u64,
    bytes: AtomicU64,
    count: AtomicU32,
    stop: AtomicBool,
    failure: Mutex<Option<String>>,
}

/// `createNasMediaInput`: a private loopback HTTP input for one pinned NAS object.
struct MediaInput {
    url: String,
    port: u16,
    shared: Arc<InputShared>,
}

impl MediaInput {
    fn start(pin: &Pin, file: &RemoteFile, max_bytes: u64) -> Result<MediaInput, String> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| code("network_error"))?;
        let port = listener.local_addr().map_err(|_| code("network_error"))?.port();
        let route = format!("/{}/media", crate::services::secret_vault::secure_uuid());
        let shared = Arc::new(InputShared {
            pin: pin.clone(),
            file: file.clone(),
            route: route.clone(),
            max_bytes,
            bytes: AtomicU64::new(0),
            count: AtomicU32::new(0),
            stop: AtomicBool::new(false),
            failure: Mutex::new(None),
        });
        let accept = shared.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if accept.stop.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let shared = accept.clone();
                std::thread::spawn(move || serve(&shared, stream));
            }
        });
        Ok(MediaInput { url: format!("http://127.0.0.1:{port}{route}"), port, shared })
    }

    /// `assertHealthy()`.
    fn assert_healthy(&self) -> Result<(), String> {
        if let Some(f) = self.shared.failure.lock().ok().and_then(|f| f.clone()) {
            return Err(f);
        }
        if self.shared.pin.disposed.load(Ordering::SeqCst) {
            return Err(code("aborted"));
        }
        Ok(())
    }
}

impl Drop for MediaInput {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        // Wake the accept loop so it sees the stop flag.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

fn read_request(stream: &mut TcpStream) -> Option<(String, String, Option<String>)> {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut byte).ok()?;
        if n == 0 || buf.len() > 16 * 1024 {
            return None;
        }
        buf.extend_from_slice(&byte[..n]);
    }
    let text = String::from_utf8_lossy(&buf).into_owned();
    let mut lines = text.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_string();
    let target = first.next()?.to_string();
    let range = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("range"))
        .map(|(_, v)| v.trim().to_string());
    Some((method, target, range))
}

fn write_head(stream: &mut TcpStream, status: u16, headers: &[(String, String)]) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        206 => "Partial Content",
        404 => "Not Found",
        416 => "Range Not Satisfiable",
        429 => "Too Many Requests",
        _ => "Bad Gateway",
    };
    let mut head = format!("HTTP/1.1 {status} {reason}\r\nConnection: close\r\n");
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    if !headers.iter().any(|(k, _)| k == "Content-Length") {
        head.push_str("Content-Length: 0\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())
}

fn serve(shared: &InputShared, mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let Some((method, target, range)) = read_request(&mut stream) else { return };
    if shared.stop.load(Ordering::SeqCst) {
        return;
    }
    if target != shared.route || !matches!(method.as_str(), "GET" | "HEAD") {
        let _ = write_head(&mut stream, 404, &[]);
        return;
    }
    let failed = shared.failure.lock().map(|f| f.is_some()).unwrap_or(true);
    if failed || shared.pin.disposed.load(Ordering::SeqCst) || shared.count.fetch_add(1, Ordering::SeqCst) + 1 > 64 {
        let _ = write_head(&mut stream, 429, &[]);
        return;
    }
    let mut started = false;
    let result = stream_range(shared, &mut stream, &method, range.as_deref(), &mut started);
    if let Err(err) = result {
        if err == "source_changed" && !shared.pin.disposed.load(Ordering::SeqCst) {
            if let Ok(mut f) = shared.failure.lock() {
                f.get_or_insert_with(|| code("source_changed"));
            }
        }
        if !started {
            let _ = write_head(&mut stream, 502, &[]);
        }
    }
}

fn stream_range(shared: &InputShared, stream: &mut TcpStream, method: &str, range: Option<&str>, started: &mut bool) -> Result<(), String> {
    use futures_util::StreamExt;
    shared.pin.assert_current()?;
    let size = shared.file.size as u64;
    let Some((start, end, partial)) = parse_range(range, size) else {
        *started = true;
        let _ = write_head(stream, 416, &[("Content-Range".into(), format!("bytes */{size}"))]);
        return Ok(());
    };
    let mut headers = vec![
        ("Content-Type".to_string(), shared.file.content_type.clone()),
        ("Accept-Ranges".to_string(), "bytes".to_string()),
        ("Cache-Control".to_string(), "no-store".to_string()),
        ("Content-Length".to_string(), (end - start + 1).to_string()),
    ];
    if partial {
        headers.push(("Content-Range".into(), format!("bytes {start}-{end}/{size}")));
    }
    let status = if partial { 206 } else { 200 };
    if method == "HEAD" {
        *started = true;
        let _ = write_head(stream, status, &headers);
        return Ok(());
    }
    let source = shared.pin.open()?;
    let latest = remote_source::block_on(source.stat(&shared.file.key)).map_err(remote_code)?;
    if latest.version != shared.file.version || latest.size != shared.file.size || latest.is_dir {
        return Err(code("source_changed"));
    }
    shared.pin.assert_current()?;
    let remote_source::Source::Nas(ctx) = &source else { return Err(code("invalid_range_response")) };
    remote_source::block_on(async {
        let t = crate::controllers::nas::open(ctx).await.map_err(|e| e.code.clone())?;
        let mut body = t.read(&shared.file.key, start, end).await.map_err(|e| e.code.clone())?;
        *started = true;
        write_head(stream, status, &headers).map_err(|_| code("aborted"))?;
        while let Some(chunk) = body.next().await {
            let chunk = chunk.map_err(|e| e.code.clone())?;
            if shared.stop.load(Ordering::SeqCst) {
                break;
            }
            let total = shared.bytes.fetch_add(chunk.len() as u64, Ordering::SeqCst) + chunk.len() as u64;
            if total > shared.max_bytes {
                if let Ok(mut f) = shared.failure.lock() {
                    f.get_or_insert_with(|| code("nas_read_limit"));
                }
                return Err(code("nas_read_limit"));
            }
            if stream.write_all(&chunk).is_err() {
                // FFmpeg closed the connection after reading what it needed.
                break;
            }
        }
        Ok(())
    })
}

// ---------------------------------------------------------------- probe and thumbnail (mediaProbe.ts)

/// Runs a process with a wall-clock limit; the child is killed when it passes.
fn run_timed(binary: &Path, args: &[String], timeout: Duration, max_stdout: usize) -> Result<Vec<u8>, String> {
    let mut command = Command::new(binary);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let mut stdout = child.stdout.take().ok_or("no stdout")?;
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let mut chunk = [0u8; 8192];
        while let Ok(n) = stdout.read(&mut chunk) {
            if n == 0 {
                break;
            }
            if out.len() + n > max_stdout {
                return Err(());
            }
            out.extend_from_slice(&chunk[..n]);
        }
        Ok(out)
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("timeout".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let out = reader.join().map_err(|_| "reader failed".to_string())?.map_err(|_| "maxBuffer exceeded".to_string())?;
    if !status.success() {
        return Err(format!("{} exited with {status}", binary.display()));
    }
    Ok(out)
}

/// JS `Number(value) > 0` for ffprobe's numeric strings.
fn positive(v: Option<&Value>) -> Option<f64> {
    let n = match v? {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) if !s.trim().is_empty() => s.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    (n.is_finite() && n > 0.0).then_some(n)
}

fn num(n: f64) -> Value {
    crate::services::cloud_adapter::num_value(n)
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Probe {
    pub metadata: Map<String, Value>,
    pub cover_index: Option<i64>,
}

/// The `probeNasMedia` result built from an ffprobe JSON payload.
pub(crate) fn probe_from_json(raw: &Value) -> Probe {
    let empty = Vec::new();
    let streams = raw.get("streams").and_then(Value::as_array).unwrap_or(&empty);
    let codec_type = |s: &Value| s.get("codec_type").and_then(Value::as_str).map(str::to_string);
    let attached = |s: &Value| s.pointer("/disposition/attached_pic").and_then(Value::as_i64).is_some_and(|v| v != 0);
    let stream = streams
        .iter()
        .find(|s| codec_type(s).as_deref() == Some("video") && !attached(s))
        .or_else(|| streams.iter().find(|s| codec_type(s).as_deref() == Some("audio")));
    let format = raw.get("format");
    let mut metadata = Map::new();
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(v) = value {
            metadata.insert(key.into(), v);
        }
    };
    let duration = positive(format.and_then(|f| f.get("duration"))).or_else(|| positive(stream.and_then(|s| s.get("duration"))));
    put("duration", duration.map(num));
    // getVideoStreamDimensions: the primary video stream (cover art skipped), rotation applied.
    let (width, height) = crate::services::ffprobe::get_video_stream_dimensions(raw);
    let width = (width > 0.0).then_some(width);
    let height = (height > 0.0).then_some(height);
    put("width", width.map(num));
    put("height", height.map(num));
    let bitrate = positive(format.and_then(|f| f.get("bit_rate"))).or_else(|| positive(stream.and_then(|s| s.get("bit_rate"))));
    put("bitrate", bitrate.map(num));
    put("fps", stream.and_then(|s| crate::services::ffprobe::resolve_stream_fps(s, f64::NAN)).map(|f| json!(f)));
    put("codec", stream.and_then(|s| s.get("codec_name")).filter(|v| v.is_string()).cloned());
    let mut tags = Map::new();
    for source in [format.and_then(|f| f.get("tags")), stream.and_then(|s| s.get("tags"))] {
        if let Some(Value::Object(t)) = source {
            tags.extend(t.clone());
        }
    }
    for key in ["title", "artist", "album"] {
        put(key, tags.get(key).filter(|v| v.is_string()).cloned());
    }
    let cover_index = streams.iter().find(|s| codec_type(s).as_deref() == Some("video") && attached(s)).and_then(|s| s.get("index")).and_then(Value::as_i64);
    Probe { metadata, cover_index }
}

fn probe_nas_media(url: &str) -> Result<Probe, String> {
    let mut args: Vec<String> = ["-v", "error", "-max_alloc", "67108864", "-threads", "1"].iter().map(|s| s.to_string()).collect();
    args.extend(INPUT_OPTIONS.iter().map(|s| s.to_string()));
    args.extend(["-show_format", "-show_streams", "-of", "json", url].iter().map(|s| s.to_string()));
    let out = run_timed(&crate::services::ffprobe::ffprobe_binary(), &args, Duration::from_secs(35), 2 * 1024 * 1024)?;
    let raw: Value = serde_json::from_slice(&out).map_err(|e| e.to_string())?;
    Ok(probe_from_json(&raw))
}

/// The seek of `createNasThumbnail`.
pub(crate) fn thumbnail_seek(kind: &str, duration: Option<f64>, seek_ratio: Option<f64>) -> f64 {
    match (kind, duration) {
        ("video", Some(d)) if d > 0.0 => match seek_ratio {
            None => (d / 2.0).min(30.0),
            Some(r) => d * r.clamp(0.0, 0.999),
        },
        _ => 0.0,
    }
}

fn create_nas_thumbnail(url: &str, output: &Path, kind: &str, duration: Option<f64>, cover_index: Option<i64>) -> Result<(), String> {
    let seek = thumbnail_seek(kind, duration, None);
    let mut args: Vec<String> =
        ["-nostdin", "-hide_banner", "-loglevel", "error", "-max_alloc", "67108864", "-threads", "1"].iter().map(|s| s.to_string()).collect();
    args.extend(INPUT_OPTIONS.iter().map(|s| s.to_string()));
    if seek != 0.0 {
        args.push("-ss".into());
        args.push(ryu_js::Buffer::new().format(seek).to_string());
    }
    let map = if kind == "audio" { format!("0:{}", cover_index.map(|i| i.to_string()).unwrap_or_default()) } else { "0:V:0".into() };
    args.extend(["-i".to_string(), url.to_string(), "-map".into(), map, "-an".into(), "-threads".into(), "1".into()]);
    args.extend(["-vf", "scale='min(640,iw)':-2", "-frames:v", "1", "-q:v", "3", "-f", "image2", "-y"].iter().map(|s| s.to_string()));
    args.push(output.to_string_lossy().into_owned());
    run_timed(&crate::services::ffmpeg::ffmpeg_binary(), &args, Duration::from_secs(45), 1024 * 1024).map(|_| ())
}

// ---------------------------------------------------------------- the service

#[derive(Default)]
struct State {
    pending: HashSet<String>,
    failed: Vec<(String, u64)>,
    /// Card ids a `request` is holding for (at most `NAS_REQUEST_MAX_WAITING`).
    requested: HashSet<i64>,
    waiting: usize,
    cursor: Option<(String, i64, u64)>,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(Default::default)
}

fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    f(&mut state().lock().unwrap_or_else(|p| p.into_inner()))
}

/// The single queue slot.
fn slot() -> &'static Mutex<()> {
    static SLOT: OnceLock<Mutex<()>> = OnceLock::new();
    SLOT.get_or_init(Default::default)
}

fn disposed() -> Arc<AtomicBool> {
    static DISPOSED: OnceLock<Arc<AtomicBool>> = OnceLock::new();
    DISPOSED.get_or_init(Default::default).clone()
}

pub(crate) fn read_metadata(conn: &Connection, id: i64) -> Map<String, Value> {
    let mut out = Map::new();
    let filesize: Option<f64> = conn.query_row("SELECT filesize FROM media WHERE id = ?1", [id], |r| r.get(0)).optional().ok().flatten().flatten();
    out.insert("filesize".into(), json!(filesize.unwrap_or(0.0)));
    let video = conn
        .query_row("SELECT duration, bitrate, codec, width, height, fps FROM videoMetadata WHERE mediaId = ?1", [id], |r| {
            Ok((r.get::<_, Option<f64>>(0)?, r.get::<_, Option<f64>>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<f64>>(3)?, r.get::<_, Option<f64>>(4)?, r.get::<_, Option<f64>>(5)?))
        })
        .optional()
        .ok()
        .flatten();
    let image: Option<(Option<f64>, Option<f64>)> =
        conn.query_row("SELECT width, height FROM imageMetadata WHERE mediaId = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok().flatten();
    let pick = |a: Option<f64>, b: Option<f64>| a.filter(|v| *v != 0.0).or(b).unwrap_or(0.0);
    let (vw, vh) = video.as_ref().map_or((None, None), |v| (v.3, v.4));
    let (iw, ih) = image.unwrap_or((None, None));
    out.insert("width".into(), json!(pick(iw, vw)));
    out.insert("height".into(), json!(pick(ih, vh)));
    out.insert("duration".into(), json!(video.as_ref().and_then(|v| v.0).unwrap_or(0.0)));
    out.insert("bitrate".into(), json!(video.as_ref().and_then(|v| v.1).unwrap_or(0.0)));
    out.insert("fps".into(), json!(video.as_ref().and_then(|v| v.5).unwrap_or(0.0)));
    out.insert("codec".into(), video.and_then(|v| v.2).map_or(Value::Null, Value::String));
    out
}

fn metadata_complete(kind: &str, known: &Map<String, Value>) -> bool {
    let n = |k: &str| known.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let codec = known.get("codec").and_then(Value::as_str).is_some_and(|c| !c.is_empty());
    let complete = if kind == "image" {
        n("width") > 0.0 && n("height") > 0.0
    } else {
        n("duration") > 0.0 && n("bitrate") > 0.0 && codec && (kind != "video" || (n("width") > 0.0 && n("height") > 0.0 && n("fps") > 0.0))
    };
    complete && n("filesize") > 0.0
}

fn remember_failure(key: &str) {
    with_state(|s| {
        s.failed.retain(|(k, _)| k != key);
        if s.failed.len() >= MAX_FAILED {
            s.failed.remove(0);
        }
        s.failed.push((key.to_string(), now_ms() + RETRY_MS));
    });
}

/// `ensure(id, {background})` on the active library. `Ok(true)` when metadata
/// or the cover changed, `Ok(false)` when there was nothing to do.
pub(crate) fn ensure(id: i64, background: bool) -> Result<bool, String> {
    ensure_with(id, background, false)
}

/// `ensure(id, {background, force})`. `force` is an explicit user refresh:
/// re-probe even after a recent failure or with complete metadata, and let the
/// probe overwrite the measured fields.
fn ensure_with(id: i64, background: bool, force: bool) -> Result<bool, String> {
    let disposed = disposed();
    if background {
        wait_for_foreground_idle();
    }
    let Some(db_file) = crate::runtime::active_db() else { return Ok(false) };
    let Some(lib) = Path::new(&db_file).parent().map(Path::to_path_buf) else { return Ok(false) };
    let conn = crate::db::open_readonly(&db_file).map_err(|e| e.to_string())?;
    let Some((source, type_id, location, config, credential_ref)) = resolve(&conn, id) else { return Ok(false) };
    let kind: String = type_id
        .and_then(|t| conn.query_row("SELECT type FROM mediaTypes WHERE id = ?1", [t], |r| r.get::<_, Option<String>>(0)).optional().ok().flatten().flatten())
        .unwrap_or_default();
    if !matches!(kind.as_str(), "video" | "audio" | "image") {
        return Ok(false);
    }
    let key = format!("{}:{id}:{source}:{}", lib.display(), location.version);
    let now = now_ms();
    let (running, failed) = with_state(|s| {
        s.failed.retain(|(_, until)| *until > now);
        (s.pending.contains(&key), s.failed.iter().any(|(k, _)| k == &key))
    });
    if running {
        // Node hands a refresh the unit already in flight; wait for it so the caller sees its result.
        if force {
            let deadline = Instant::now() + UNIT_BUDGET + Duration::from_secs(60);
            while with_state(|s| s.pending.contains(&key)) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        return Ok(false);
    }
    if failed && !force {
        return Ok(false);
    }
    let destination = thumbnail_path(&lib, &kind, id);
    let cached = thumb_version(&destination).is_some();
    if !force {
        if let Some(state) = read_state(&lib, id, &source, Some(&location.version)) {
            if state.retry_at > now as f64 && (state.thumbnail != "ready" || cached) {
                return Ok(false);
            }
        }
        if metadata_complete(&kind, &read_metadata(&conn, id)) && cached {
            return Ok(false);
        }
    }
    drop(conn);
    let pin = Pin {
        db_file,
        lib,
        id,
        kind,
        source,
        connection_id: location.connection_id,
        location_id: location.id,
        resource_key: location.resource_key,
        version: location.version,
        config,
        credential_ref,
        deadline: Instant::now() + UNIT_BUDGET,
        disposed,
        force,
    };
    let admitted = with_state(|s| {
        if s.waiting >= MAX_PENDING || !s.pending.insert(key.clone()) {
            return false;
        }
        s.waiting += 1;
        true
    });
    if !admitted {
        return Err(code("queue_full"));
    }
    let result = {
        let _slot = slot().lock().unwrap_or_else(|p| p.into_inner());
        with_state(|s| s.waiting -= 1);
        let mut pin = pin;
        pin.deadline = Instant::now() + UNIT_BUDGET;
        crate::controllers::background_tasks::track_background_work(
            "nasAssets",
            || run_unit(&pin, &destination, NAS_PROBE_MAX_BYTES, NAS_THUMB_MAX_BYTES),
            |_| true,
        )
    };
    with_state(|s| s.pending.remove(&key));
    match &result {
        // A success clears the cooldown left by earlier attempts.
        Ok(_) => with_state(|s| s.failed.retain(|(k, _)| k != &key)),
        Err(_) => remember_failure(&key),
    }
    result
}

fn run_unit(pin: &Pin, destination: &Path, max_probe: u64, max_thumb: u64) -> Result<bool, String> {
    pin.assert_current()?;
    let file = pin.stat()?;
    let probe = {
        let input = MediaInput::start(pin, &file, max_probe)?;
        let probe = probe_nas_media(&input.url);
        input.assert_healthy()?;
        probe?
    };
    let after_probe = pin.stat()?;
    if after_probe.version != file.version || after_probe.size != file.size {
        return Err(code("source_changed"));
    }
    let mut changed = {
        let conn = crate::db::open_rw(&pin.db_file).map_err(|e| e.to_string())?;
        let before = read_metadata(&conn, pin.id);
        let mut object = match &file.raw {
            Value::Object(o) => o.clone(),
            _ => Map::new(),
        };
        object.insert("size".into(), json!(file.size));
        object.insert("mediaMetadata".into(), Value::Object(probe.metadata.clone()));
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        crate::controllers::cloud_accounts::fill_cloud_media_metadata_with(&tx, pin.id, &pin.kind, &Value::Object(object), pin.force)?;
        tx.commit().map_err(|e| e.to_string())?;
        read_metadata(&conn, pin.id) != before
    };
    let mut thumbnail = if thumb_version(destination).is_some() { "ready" } else { "pending" };
    if thumbnail != "ready" && pin.kind == "audio" && probe.cover_index.is_none() {
        thumbnail = "unavailable";
    }
    if thumbnail == "pending" {
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if thumb_version(destination).is_none() {
            match std::fs::remove_file(destination) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
                _ => {}
            }
        }
        let temporary = PathBuf::from(format!("{}.{}.tmp.jpg", destination.display(), crate::services::secret_vault::secure_uuid()));
        let outcome = write_cover(pin, &file, &probe, &temporary, destination, max_thumb);
        let _ = std::fs::remove_file(&temporary);
        match outcome {
            Ok(wrote) => {
                changed |= wrote;
                thumbnail = "ready";
            }
            Err(err) => {
                pin.assert_current()?;
                if err == "source_changed" {
                    return Err(err);
                }
                // Useful metadata remains committed even if a cover needs another attempt.
            }
        }
    }
    let marker = state_path(&pin.lib, pin.id);
    let temporary = PathBuf::from(format!("{}.{}.tmp", marker.display(), crate::services::secret_vault::secure_uuid()));
    let retry = now_ms() + if thumbnail == "pending" { RETRY_MS } else { SUCCESS_RETRY_MS };
    let body = json!({"source": pin.source, "version": pin.version, "thumbnail": thumbnail, "retryAt": retry});
    let written = (|| {
        if let Some(parent) = marker.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(&temporary).map_err(|e| e.to_string())?;
        out.write_all(body.to_string().as_bytes()).map_err(|e| e.to_string())?;
        drop(out);
        pin.assert_current()?;
        std::fs::rename(&temporary, &marker).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_file(&temporary);
    written?;
    Ok(changed)
}

/// Renders the cover into `temporary` and publishes it without replacing a
/// cover that appeared meanwhile. `Ok(true)` when this unit wrote it.
fn write_cover(pin: &Pin, file: &RemoteFile, probe: &Probe, temporary: &Path, destination: &Path, max_thumb: u64) -> Result<bool, String> {
    {
        let input = MediaInput::start(pin, file, max_thumb)?;
        let duration = probe.metadata.get("duration").and_then(Value::as_f64);
        let rendered = create_nas_thumbnail(&input.url, temporary, &pin.kind, duration, probe.cover_index);
        input.assert_healthy()?;
        rendered?;
    }
    if thumb_version(temporary).is_none() {
        return Err(code("invalid_thumbnail"));
    }
    // Match the video thumb cache's size floor even for a tiny solid frame.
    let size = std::fs::metadata(temporary).map_err(|e| e.to_string())?.len();
    if size < 512 {
        let mut out = std::fs::OpenOptions::new().append(true).open(temporary).map_err(|e| e.to_string())?;
        out.write_all(&vec![0u8; (512 - size) as usize]).map_err(|e| e.to_string())?;
    }
    let after = pin.stat()?;
    if after.version != file.version || after.size != file.size {
        return Err(code("source_changed"));
    }
    pin.assert_current()?;
    let mut wrote = false;
    match std::fs::OpenOptions::new().write(true).create_new(true).open(destination) {
        Ok(mut out) => {
            let bytes = std::fs::read(temporary).map_err(|e| e.to_string())?;
            out.write_all(&bytes).map_err(|e| e.to_string())?;
            wrote = true;
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.to_string()),
    }
    if thumb_version(destination).is_none() {
        return Err(code("invalid_thumbnail"));
    }
    if pin.kind == "video" {
        if let Ok(conn) = crate::db::open_rw(&pin.db_file) {
            let _ = crate::services::visual_hash_backfill::upsert_thumbnail_visual_hash(&conn, &pin.lib.to_string_lossy(), pin.id);
        }
    }
    Ok(wrote)
}

/// Admits one `request` for `id`: not disposed, not already waiting, room left.
fn admit_request(id: i64) -> bool {
    if disposed().load(Ordering::SeqCst) {
        return false;
    }
    with_state(|s| s.requested.len() < NAS_REQUEST_MAX_WAITING && s.requested.insert(id))
}

/// `request(id)`: fire-and-forget for card requests (cover, metadata prefetch,
/// automatic "update info"). It never makes an HTTP response wait for a network
/// probe, holds off while the user scrolls or streams from the NAS, and swallows
/// errors (an offline NAS is retried by the background worker).
pub(crate) fn request(id: i64) {
    if !admit_request(id) {
        return;
    }
    std::thread::spawn(move || {
        wait_for_foreground_idle();
        if !disposed().load(Ordering::SeqCst) {
            let _ = ensure(id, false);
        }
        with_state(|s| s.requested.remove(&id));
    });
}

/// `refresh(id)`: "Update file info" on a NAS card. The user waits for the
/// answer, so it neither yields to scrolling nor skips a card whose metadata
/// looks complete (the file may have been replaced with the same name).
pub(crate) fn refresh(id: i64) -> Result<bool, String> {
    ensure_with(id, false, true)
}

/// `tick()`: the next 32 `nas://` cards after the cursor, rescanned from the
/// start 15 minutes after a short page.
fn tick() {
    if disposed().load(Ordering::SeqCst) || is_foreground_busy() {
        return;
    }
    let Some(db_file) = crate::runtime::active_db() else { return };
    let (mut after, next_scan) = with_state(|s| match &s.cursor {
        Some((db, id, next)) if db == &db_file => (*id, *next),
        _ => (0, 0),
    });
    let mut next_scan = next_scan;
    if next_scan != 0 && next_scan <= now_ms() {
        after = 0;
        next_scan = 0;
    }
    let rows: Vec<i64> = match crate::db::open_readonly(&db_file) {
        Ok(conn) => conn
            .prepare(
                "SELECT m.id FROM media m JOIN mediaTypes t ON t.id = m.mediaTypeId
                 WHERE m.id > ?1 AND m.path LIKE 'nas://%' AND (m.deletedAt IS NULL OR m.deletedAt = '')
                 AND t.type IN ('video','image','audio') ORDER BY m.id LIMIT 32",
            )
            .and_then(|mut stmt| stmt.query_map([after], |r| r.get(0))?.collect())
            .unwrap_or_default(),
        Err(_) => return,
    };
    for id in &rows {
        if crate::runtime::active_db().as_deref() != Some(db_file.as_str()) || disposed().load(Ordering::SeqCst) {
            return;
        }
        // Disconnected sources retry later without interrupting the library.
        let _ = ensure(*id, true);
    }
    if crate::runtime::active_db().as_deref() != Some(db_file.as_str()) {
        return;
    }
    if let Some(last) = rows.last() {
        after = *last;
    }
    if rows.len() < 32 && next_scan == 0 {
        next_scan = now_ms() + RETRY_MS;
    }
    with_state(|s| s.cursor = Some((db_file, after, next_scan)));
}

/// Background driver: first tick 12 s after launch, then every 10 s.
pub fn spawn_worker() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(12));
        loop {
            if !crate::services::library_compat::is_library_blocked() {
                tick();
            }
            std::thread::sleep(Duration::from_secs(10));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_reads_metadata_and_cover_art() {
        let raw = json!({
            "format": {"duration": "12.5", "bit_rate": "128000", "tags": {"title": "Song", "artist": "A"}},
            "streams": [
                {"index": 0, "codec_type": "audio", "codec_name": "mp3", "tags": {"title": "Track"}},
                {"index": 1, "codec_type": "video", "codec_name": "mjpeg", "width": 300, "height": 300, "disposition": {"attached_pic": 1}}
            ]
        });
        let probe = probe_from_json(&raw);
        assert_eq!(probe.cover_index, Some(1));
        let m = &probe.metadata;
        assert_eq!(m["duration"], json!(12.5));
        assert_eq!(m["bitrate"], json!(128000));
        assert_eq!(m["codec"], json!("mp3"));
        assert_eq!(m["title"], json!("Track"));
        assert_eq!(m["artist"], json!("A"));
        assert_eq!((m["width"].clone(), m["height"].clone()), (json!(300), json!(300)));
        assert!(m.get("fps").is_none() && m.get("album").is_none());

        let video = probe_from_json(&json!({
            "format": {"duration": "", "bit_rate": "0"},
            "streams": [{"index": 0, "codec_type": "video", "codec_name": "h264", "width": 1920, "height": 0,
                         "avg_frame_rate": "30000/1001", "duration": "60", "bit_rate": "5000"}]
        }));
        assert_eq!(video.cover_index, None);
        assert_eq!(video.metadata["duration"], json!(60));
        assert_eq!(video.metadata["bitrate"], json!(5000));
        assert_eq!(video.metadata["fps"], json!(30));
        assert!(video.metadata.get("width").is_none());
    }

    #[test]
    fn probe_size_skips_cover_art_and_applies_rotation() {
        let probe = probe_from_json(&json!({
            "format": {"duration": "10"},
            "streams": [
                {"index": 0, "codec_type": "video", "codec_name": "mjpeg", "width": 1280, "height": 720, "disposition": {"attached_pic": 1}},
                {"index": 1, "codec_type": "video", "codec_name": "h264", "width": 3840, "height": 2160,
                 "side_data_list": [{"rotation": -90}]}
            ]
        }));
        assert_eq!((probe.metadata["width"].clone(), probe.metadata["height"].clone()), (json!(2160), json!(3840)));
        assert_eq!(probe.cover_index, Some(0));
    }

    #[test]
    fn seeks_like_node() {
        assert_eq!(thumbnail_seek("video", Some(100.0), None), 30.0);
        assert_eq!(thumbnail_seek("video", Some(10.0), None), 5.0);
        assert_eq!(thumbnail_seek("video", Some(10.0), Some(2.0)), 9.99);
        assert_eq!(thumbnail_seek("audio", Some(10.0), None), 0.0);
        assert_eq!(thumbnail_seek("video", None, None), 0.0);
    }

    #[test]
    fn state_files_match_source_and_version() {
        let dir = std::env::temp_dir().join(format!("mc-nas-assets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("media/nas-assets")).unwrap();
        std::fs::write(state_path(&dir, 7), r#"{"source":"nas://c/a.mp4","version":"v1","thumbnail":"pending","retryAt":5}"#).unwrap();
        assert_eq!(read_state(&dir, 7, "nas://c/a.mp4", Some("v1")), Some(AssetsState { thumbnail: "pending".into(), retry_at: 5.0 }));
        assert_eq!(read_state(&dir, 7, "nas://c/a.mp4", None).map(|s| s.thumbnail), Some("pending".into()));
        assert!(read_state(&dir, 7, "nas://c/a.mp4", Some("v2")).is_none());
        assert!(read_state(&dir, 7, "nas://c/b.mp4", None).is_none());
        std::fs::write(state_path(&dir, 8), r#"{"source":"s","version":"v","thumbnail":"weird","retryAt":5}"#).unwrap();
        assert!(read_state(&dir, 8, "s", None).is_none());
        assert_eq!(thumbnail_path(&dir, "audio", 3), dir.join("media").join("audios").join("thumbs").join("3.jpg"));
        assert_eq!(thumbnail_path(&dir, "video", 3), dir.join("media").join("videos").join("thumbs").join("3.jpg"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn completeness_matches_node() {
        let base = |pairs: &[(&str, Value)]| {
            let mut m: Map<String, Value> = pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
            m.entry("filesize").or_insert(json!(10));
            m
        };
        assert!(metadata_complete("image", &base(&[("width", json!(2)), ("height", json!(2))])));
        assert!(!metadata_complete("image", &base(&[("width", json!(2)), ("height", json!(0))])));
        let audio = base(&[("duration", json!(1)), ("bitrate", json!(1)), ("codec", json!("mp3"))]);
        assert!(metadata_complete("audio", &audio));
        assert!(!metadata_complete("video", &audio));
        let mut no_size = audio.clone();
        no_size.insert("filesize".into(), json!(0));
        assert!(!metadata_complete("audio", &no_size));
    }

    #[test]
    fn requests_are_deduped_and_bounded() {
        // Ids far from anything other tests use; released again at the end.
        let ids: Vec<i64> = (0..20).map(|i| 9_000_000 + i).collect();
        assert!(admit_request(ids[0]));
        assert!(!admit_request(ids[0]), "a card waits once");
        let admitted = ids[1..].iter().filter(|id| admit_request(**id)).count();
        assert!(admitted <= NAS_REQUEST_MAX_WAITING - 1);
        assert!(with_state(|s| s.requested.len()) <= NAS_REQUEST_MAX_WAITING);
        with_state(|s| s.requested.retain(|id| !ids.contains(id)));
    }

    #[test]
    fn scroll_hold_is_bounded() {
        hold_background_work(1);
        assert!(HOLD_UNTIL.load(Ordering::SeqCst) >= now_ms());
        hold_background_work(60_000);
        let until = HOLD_UNTIL.load(Ordering::SeqCst);
        assert!(until <= now_ms() + NAS_INTERACTION_HOLD_MAX_MS);
        assert!(is_foreground_busy());
        // A shorter hold never shortens a longer one.
        hold_background_work(0);
        assert_eq!(HOLD_UNTIL.load(Ordering::SeqCst), until);
        HOLD_UNTIL.store(0, Ordering::SeqCst);
    }

    #[test]
    fn foreground_work_holds_background_units() {
        let guard = begin_foreground_work();
        assert!(is_foreground_busy());
        drop(guard);
        // Still inside the grace period right after the stream ends.
        assert!(is_foreground_busy());
    }
}
