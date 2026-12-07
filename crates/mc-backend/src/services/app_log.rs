//! Port of `app/server/appLog.ts` (the API side) and `app/server/logRoute.ts`.
//!
//! Every `tracing` event is mirrored, scrubbed, into `<dataDir>/logs/server.log`
//! (2 MiB, two rotated files) once the data folder is known; until then lines
//! wait in memory. `GET /api/logs` and `GET /api/logs/download` read them back.

use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use axum::extract::Query;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use regex::Regex;
use serde_json::{json, Value};

pub const LOG_MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
pub const LOG_KEEP_ROTATED: u32 = 2;
const PENDING_LIMIT: usize = 1000;
const DEFAULT_LINES: i64 = 500;
const MAX_LINES: i64 = 2000;

pub fn is_log_source(value: &str) -> bool {
    value == "server" || value == "main"
}

fn cached(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid log regex"))
}

pub fn strip_ansi(text: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    cached(&R, r"\x1b\[[0-9;]*[A-Za-z]").replace_all(text, "").into_owned()
}

/// Keeps credentials out of files that users are likely to paste into bug reports.
pub fn redact_secrets(text: &str) -> String {
    static BEARER: OnceLock<Regex> = OnceLock::new();
    static QUERY: OnceLock<Regex> = OnceLock::new();
    static JSON_KEY: OnceLock<Regex> = OnceLock::new();
    let out = cached(&BEARER, r"(?i)\bBearer\s+[A-Za-z0-9._~+/-]+=*").replace_all(text, "Bearer [redacted]");
    let out = cached(
        &QUERY,
        r#"(?i)((?:access_token|refresh_token|id_token|client_secret|token|password|api_?key)=)[^&\s"']+"#,
    )
    .replace_all(&out, "${1}[redacted]");
    cached(
        &JSON_KEY,
        r#"(?i)(["']?(?:access_token|refresh_token|id_token|client_secret|password|api_?key|authorization)["']?\s*:\s*["'])[^"']*"#,
    )
    .replace_all(&out, "${1}[redacted]")
    .into_owned()
}

/// `os.homedir()`.
fn home_dir() -> String {
    let key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var(key).unwrap_or_default()
}

/// Replaces the user's home folder with `~` so shared logs don't leak the account name.
pub fn redact_home_dir(text: &str, home: &str) -> String {
    let home = home.trim_end_matches(['\\', '/']);
    if home.encode_utf16().count() < 3 {
        return text.to_string();
    }
    let mut out = text.replace(home, "~");
    let slashed = home.replace('\\', "/");
    if slashed != home {
        out = out.replace(&slashed, "~");
    }
    out
}

pub fn sanitize_log_text_with(text: &str, home: &str) -> String {
    redact_home_dir(&redact_secrets(&strip_ansi(text)), home)
}

pub fn sanitize_log_text(text: &str) -> String {
    sanitize_log_text_with(text, &home_dir())
}

/// `new Date().toISOString()`.
fn iso_now() -> String {
    let now = time::OffsetDateTime::now_utc();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second(),
        now.millisecond()
    )
}

pub fn format_log_line(level: &str, message: &str) -> String {
    format!("{} [{}] {}\n", iso_now(), level, sanitize_log_text(message))
}

pub fn log_file_path(dir: &Path, source: &str, rotation: u32) -> PathBuf {
    if rotation == 0 {
        dir.join(format!("{source}.log"))
    } else {
        dir.join(format!("{source}.{rotation}.log"))
    }
}

struct RotatingLogFile {
    dir: PathBuf,
    size: u64,
}

impl RotatingLogFile {
    fn open(dir: &Path) -> std::io::Result<Self> {
        fs::create_dir_all(dir)?;
        let size = fs::metadata(log_file_path(dir, "server", 0)).map(|m| m.len()).unwrap_or(0);
        Ok(Self { dir: dir.to_path_buf(), size })
    }

    /// Never fails: logging must not take the server down.
    fn write(&mut self, chunk: &str) {
        let len = chunk.len() as u64;
        if self.size > 0 && self.size + len > LOG_MAX_FILE_BYTES {
            self.rotate();
        }
        let appended = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_file_path(&self.dir, "server", 0))
            .and_then(|mut f| f.write_all(chunk.as_bytes()));
        if appended.is_ok() {
            self.size += len;
        }
    }

    fn rotate(&mut self) {
        for i in (1..=LOG_KEEP_ROTATED).rev() {
            let from = log_file_path(&self.dir, "server", i - 1);
            let to = log_file_path(&self.dir, "server", i);
            if !from.exists() {
                continue;
            }
            if i == LOG_KEEP_ROTATED {
                let _ = fs::remove_file(&to);
            }
            if fs::rename(&from, &to).is_err() {
                break;
            }
        }
        self.size = 0;
    }
}

#[derive(Default)]
struct LogState {
    writer: Option<RotatingLogFile>,
    pending: Vec<String>,
    dir: Option<PathBuf>,
}

fn state() -> &'static Mutex<LogState> {
    static STATE: OnceLock<Mutex<LogState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(LogState::default()))
}

fn emit(level: &str, message: &str) {
    let line = format_log_line(level, message);
    let Ok(mut st) = state().lock() else { return };
    if let Some(writer) = st.writer.as_mut() {
        writer.write(&line);
        return;
    }
    st.pending.push(line);
    if st.pending.len() > PENDING_LIMIT {
        st.pending.remove(0);
    }
}

/// Only environment facts that help with bug reports — never the full env.
fn describe_runtime() -> String {
    let platform = match std::env::consts::OS {
        "windows" => "win32",
        "macos" => "darwin",
        other => other,
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "ia32",
        other => other,
    };
    format!(
        "app={} source=server pid={} platform={platform}/{arch} engine=rust",
        env!("CARGO_PKG_VERSION"),
        std::process::id()
    )
}

/// `attachLogDir`: starts writing (pending lines first). A read-only folder keeps
/// the server running without a file.
pub fn attach_log_dir(dir: &Path) {
    let Ok(mut st) = state().lock() else { return };
    if st.writer.is_some() {
        return;
    }
    let Ok(mut writer) = RotatingLogFile::open(dir) else { return };
    writer.write(&format_log_line("info", &format!("==== started {} ====", describe_runtime())));
    for line in std::mem::take(&mut st.pending) {
        writer.write(&line);
    }
    st.writer = Some(writer);
    st.dir = Some(dir.to_path_buf());
}

/// `initAppLog` + the early `attachLogDir(<MEDIA_CHIPS_DATA_DIR>/logs)` of `app/server.ts`.
pub fn attach_from_env() {
    if let Ok(dir) = std::env::var("MEDIA_CHIPS_DATA_DIR") {
        let dir = dir.trim();
        if !dir.is_empty() {
            let p = PathBuf::from(dir);
            attach_log_dir(&std::path::absolute(&p).unwrap_or(p).join("logs"));
        }
    }
}

pub fn get_log_dir() -> Option<PathBuf> {
    state().lock().ok().and_then(|s| s.dir.clone())
}

/// The `console.*` mirror: a `tracing` layer feeding [`emit`].
pub struct FileLogLayer;

#[derive(Default)]
struct MessageVisitor {
    message: String,
    fields: String,
}

impl tracing::field::Visit for MessageVisitor {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if field.name() == "message" {
            self.message.push_str(value);
        } else {
            self.fields.push_str(&format!(" {}={}", field.name(), value));
        }
    }

    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.message.push_str(&format!("{value:?}"));
        } else {
            self.fields.push_str(&format!(" {}={:?}", field.name(), value));
        }
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for FileLogLayer {
    fn on_event(&self, event: &tracing::Event<'_>, _ctx: tracing_subscriber::layer::Context<'_, S>) {
        let level = match *event.metadata().level() {
            tracing::Level::ERROR => "error",
            tracing::Level::WARN => "warn",
            tracing::Level::INFO => "info",
            _ => "debug",
        };
        let mut visitor = MessageVisitor::default();
        event.record(&mut visitor);
        emit(level, &format!("{}{}", visitor.message, visitor.fields));
    }
}

pub struct LogTail {
    pub lines: Vec<String>,
    pub size_bytes: u64,
    pub available: bool,
}

fn read_file_tail(file: &Path, max_bytes: u64) -> String {
    let Ok(mut f) = fs::File::open(file) else { return String::new() };
    let Ok(size) = f.metadata().map(|m| m.len()) else { return String::new() };
    let start = size.saturating_sub(max_bytes);
    let mut buf = Vec::new();
    if f.seek(SeekFrom::Start(start)).is_err() || f.read_to_end(&mut buf).is_err() {
        return String::new();
    }
    let text = String::from_utf8_lossy(&buf).into_owned();
    // Drop a partial first line when the read started mid-file.
    if start > 0 {
        return match text.find('\n') {
            Some(i) => text[i + 1..].to_string(),
            None => text,
        };
    }
    text
}

fn split_lines(text: &str) -> Vec<String> {
    let parts: Vec<&str> = text.split('\n').collect();
    let n = parts.len();
    parts
        .into_iter()
        .enumerate()
        .filter(|(i, line)| !line.is_empty() || *i + 1 < n)
        .map(|(_, l)| l.to_string())
        .collect()
}

pub fn read_log_tail(dir: &Path, source: &str, max_lines: i64) -> LogTail {
    let max_lines = max_lines.clamp(1, 5000) as usize;
    let max_bytes = 512 * 1024;
    let current = log_file_path(dir, source, 0);
    if !current.exists() {
        return LogTail { lines: Vec::new(), size_bytes: 0, available: false };
    }
    let size_bytes = fs::metadata(&current).map(|m| m.len()).unwrap_or(0);
    let mut lines = split_lines(&read_file_tail(&current, max_bytes));
    let mut i = 1;
    while lines.len() < max_lines && i <= LOG_KEEP_ROTATED {
        let rotated = log_file_path(dir, source, i);
        if !rotated.exists() {
            break;
        }
        let mut older = split_lines(&read_file_tail(&rotated, max_bytes));
        older.append(&mut lines);
        lines = older;
        i += 1;
    }
    let skip = lines.len().saturating_sub(max_lines);
    LogTail { lines: lines.split_off(skip), size_bytes, available: true }
}

/// Whole retained history for `source`, oldest first.
pub fn read_log_history(dir: &Path, source: &str) -> String {
    let mut out = String::new();
    for i in (0..=LOG_KEEP_ROTATED).rev() {
        if let Ok(bytes) = fs::read(log_file_path(dir, source, i)) {
            out.push_str(&String::from_utf8_lossy(&bytes));
        }
    }
    out
}

/// `Number.parseInt(value, 10)`: leading integer or `None` (NaN).
fn parse_int(value: &str) -> Option<i64> {
    let s = value.trim_start();
    let (neg, digits) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let end = digits.bytes().take_while(|b| b.is_ascii_digit()).count();
    if end == 0 {
        return None;
    }
    let n: i64 = digits[..end].parse().unwrap_or(i64::MAX);
    Some(if neg { -n } else { n })
}

fn resolve_source(q: &std::collections::HashMap<String, String>) -> Option<String> {
    let raw = q.get("source").map(String::as_str).unwrap_or("");
    let raw = if raw.is_empty() { "server" } else { raw };
    is_log_source(raw).then(|| raw.to_string())
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

/// `GET /api/logs?source=server|main&lines=N`.
pub async fn get_logs(Query(q): Query<std::collections::HashMap<String, String>>) -> Response {
    let Some(source) = resolve_source(&q) else {
        return error(StatusCode::BAD_REQUEST, "Unknown log source");
    };
    let Some(dir) = get_log_dir() else {
        return Json(json!({"source": source, "available": false, "lines": [], "sizeBytes": 0, "path": Value::Null}))
            .into_response();
    };
    let max_lines = match q.get("lines").and_then(|v| parse_int(v)) {
        Some(n) => n.clamp(1, MAX_LINES),
        None => DEFAULT_LINES,
    };
    let tail = read_log_tail(&dir, &source, max_lines);
    let path = redact_home_dir(&log_file_path(&dir, &source, 0).to_string_lossy(), &home_dir());
    let lines: Vec<String> = tail.lines.iter().map(|l| sanitize_log_text(l)).collect();
    Json(json!({
        "source": source,
        "available": tail.available,
        "sizeBytes": tail.size_bytes,
        "path": path,
        "lines": lines,
    }))
    .into_response()
}

/// `GET /api/logs/download?source=...`.
pub async fn download_logs(Query(q): Query<std::collections::HashMap<String, String>>) -> Response {
    let source = resolve_source(&q);
    let dir = get_log_dir();
    let (Some(source), Some(dir)) = (source.clone(), dir) else {
        return if source.is_some() {
            error(StatusCode::NOT_FOUND, "Log is not available")
        } else {
            error(StatusCode::BAD_REQUEST, "Unknown log source")
        };
    };
    let text = sanitize_log_text(&read_log_history(&dir, &source));
    if text.is_empty() {
        return error(StatusCode::NOT_FOUND, "Log is empty");
    }
    (
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"mediachips-{source}.log.txt\"")),
        ],
        text,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubs_secrets_ansi_and_home() {
        let text = "\x1b[31mGET /x?access_token=abc123&y=1\x1b[0m Bearer eyJ.a-b {\"password\": \"hunter2\"} C:\\Users\\bob\\v.mp4 C:/Users/bob/a";
        let out = sanitize_log_text_with(text, "C:\\Users\\bob\\");
        assert_eq!(
            out,
            "GET /x?access_token=[redacted]&y=1 Bearer [redacted] {\"password\": \"[redacted]\"} ~\\v.mp4 ~/a"
        );
        assert_eq!(redact_home_dir("/a/b", "/a"), "/a/b");
    }

    #[test]
    fn parse_int_matches_js() {
        assert_eq!(parse_int("12abc"), Some(12));
        assert_eq!(parse_int("  -3"), Some(-3));
        assert_eq!(parse_int("1e3"), Some(1));
        assert_eq!(parse_int("abc"), None);
        assert_eq!(parse_int(""), None);
    }

    #[test]
    fn tail_spans_rotated_files() {
        let dir = std::env::temp_dir().join(format!("mc-applog-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(log_file_path(&dir, "server", 1), "a\nb\n").unwrap();
        fs::write(log_file_path(&dir, "server", 0), "c\n\nd\n").unwrap();
        let tail = read_log_tail(&dir, "server", 3);
        assert!(tail.available);
        assert_eq!(tail.size_bytes, 5);
        assert_eq!(tail.lines, vec!["c", "", "d"]);
        assert_eq!(read_log_tail(&dir, "server", 10).lines, vec!["a", "b", "c", "", "d"]);
        assert_eq!(read_log_history(&dir, "server"), "a\nb\nc\n\nd\n");
        assert!(!read_log_tail(&dir, "main", 10).available);
        let _ = fs::remove_dir_all(&dir);
    }
}
