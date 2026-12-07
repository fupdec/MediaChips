//! Web video import, playback proxy and frame capture — port of
//! `api/services/webVideo/{service,ytDlp,network,html5,frames}.ts` and the
//! pure helpers of `shared/webVideo.ts`.
//!
//! * URLs are normalized exactly like `normalizeWebVideoUrl` (WHATWG parsing via
//!   the `url` crate, tracking parameters dropped, xHamster canonicalized).
//! * Every outbound connection resolves DNS through [`PublicResolver`], which
//!   rejects private/reserved addresses (port of `network.ts`' BlockList) at
//!   connection time, redirects included.
//! * Extraction tries a static HTML5 `<video>` first, then a verified yt-dlp run
//!   behind a local constrained proxy (CONNECT 443 / plain HTTP only).
//! * Playback sessions hand the UI a same-origin `/api/web-video/:id/stream`
//!   URL; HLS manifests are rewritten so every segment goes through the proxy.
//!
//! Simplifications vs Node: the extraction cache keeps only settled results (no
//! in-flight sharing), and `invalidateMediaDerivedCaches` has no Rust analogue.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use regex::Regex;
use rusqlite::Connection;
use serde_json::{json, Map, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::repositories::marks as marks_repo;
use crate::repositories::media as media_repo;
use crate::repositories::media_types as media_types_repo;
use crate::repositories::video_metadata as video_metadata_repo;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// An extraction/playback failure. `code` mirrors the `code` property Node
/// attaches to yt-dlp errors (`rate_limited`, `network_error`,
/// `permission_denied`, `extraction_failed`); plain errors carry `None`.
#[derive(Debug, Clone)]
pub struct WvError {
    pub code: Option<&'static str>,
    pub message: String,
}

impl WvError {
    fn plain(message: impl Into<String>) -> Self {
        WvError { code: None, message: message.into() }
    }
}

type WvResult<T> = Result<T, WvError>;

fn re(pattern: &'static str, cell: &'static OnceLock<Regex>) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid regex"))
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Unguessable v4-shaped id: SipHash keyed by std's OS-seeded `RandomState`
/// over a counter and the clock (session ids are playback capabilities).
pub(crate) fn secure_uuid() -> String {
    static CTR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let c = CTR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let mut words = [0u64; 2];
    for (i, w) in words.iter_mut().enumerate() {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(c);
        h.write_u128(t);
        h.write_usize(i);
        *w = h.finish();
    }
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&words[0].to_le_bytes());
    b[8..].copy_from_slice(&words[1].to_le_bytes());
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

fn num(v: f64) -> Value {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 9.007_199_254_740_992e15 {
        json!(v as i64)
    } else {
        serde_json::Number::from_f64(v).map(Value::Number).unwrap_or(Value::Null)
    }
}

/// JS truthiness for a JSON value.
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

// ---------------------------------------------------------------------------
// shared/webVideo.ts
// ---------------------------------------------------------------------------

fn js_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

/// `normalizeXHamsterUrl(value)`.
pub fn normalize_xhamster_url(value: &str) -> Option<String> {
    static HOST: OnceLock<Regex> = OnceLock::new();
    static P1: OnceLock<Regex> = OnceLock::new();
    static P2: OnceLock<Regex> = OnceLock::new();
    static P3: OnceLock<Regex> = OnceLock::new();
    if value.encode_utf16().count() > 2048 {
        return None;
    }
    let url = url::Url::parse(js_trim(value)).ok()?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() || url.port().is_some() {
        return None;
    }
    let host = url.host_str().unwrap_or("");
    if !re(r"(?i)^(?:[a-z]{2}\.|www\.|m\.)?xhamster(?:\d+)?\.(?:com|desi|one)$", &HOST).is_match(host) {
        return None;
    }
    let path = url.path();
    let id = re(r"^/videos/(?:[A-Za-z0-9_%-]+-)?([a-zA-Z0-9]+)/?$", &P1)
        .captures(path)
        .or_else(|| re(r"^/movies/([a-zA-Z0-9]+)/[^/]*\.html$", &P2).captures(path))
        .or_else(|| re(r"^/embed/([a-zA-Z0-9]+)/?$", &P3).captures(path))?
        .get(1)?
        .as_str()
        .to_string();
    Some(format!("https://xhamster.com/videos/video-{id}"))
}

/// `isPublicWebHostname(hostname)`.
pub fn is_public_web_hostname(hostname: &str) -> bool {
    static DIGITS: OnceLock<Regex> = OnceLock::new();
    static TLD: OnceLock<Regex> = OnceLock::new();
    let lower = hostname.to_lowercase();
    let host = lower.strip_suffix('.').unwrap_or(&lower);
    host.contains('.')
        && !host.contains(':')
        && !host.starts_with('[')
        && !re(r"^[\d.]+$", &DIGITS).is_match(host)
        && !re(r"(?:^|\.)(?:localhost|local|internal|lan|home|invalid|test)$", &TLD).is_match(host)
}

/// `normalizeWebVideoUrl(value)`.
pub fn normalize_web_video_url(value: &str) -> Option<String> {
    static TRACKING: OnceLock<Regex> = OnceLock::new();
    if value.encode_utf16().count() > 2048 || value.chars().any(|c| (c as u32) < 0x20 || c == '\u{7f}') {
        return None;
    }
    let mut url = url::Url::parse(js_trim(value)).ok()?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || !is_public_web_hostname(url.host_str().unwrap_or(""))
    {
        return None;
    }
    if let Some(x) = normalize_xhamster_url(value) {
        return Some(x);
    }
    url.set_fragment(None);
    if url.query().is_some() {
        let tracking = re(r"(?i)^(?:utm_.+|fbclid|gclid|yclid|mc_cid|mc_eid)$", &TRACKING);
        let pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
        let keep: Vec<&(String, String)> = pairs.iter().filter(|(k, _)| !tracking.is_match(k)).collect();
        if keep.len() != pairs.len() {
            if keep.is_empty() {
                url.set_query(None);
            } else {
                let q = url::form_urlencoded::Serializer::new(String::new())
                    .extend_pairs(keep.iter().map(|(k, v)| (k.as_str(), v.as_str())))
                    .finish();
                url.set_query(Some(&q));
            }
        }
    }
    Some(url.as_str().to_string())
}

/// `isWebVideoPath(path)`.
pub fn is_web_video_path(path: &str) -> bool {
    normalize_web_video_url(path).is_some()
}

// ---------------------------------------------------------------------------
// network.ts
// ---------------------------------------------------------------------------

fn v4_in(ip: u32, base: [u8; 4], prefix: u32) -> bool {
    let base = u32::from_be_bytes(base);
    let mask = if prefix == 0 { 0 } else { u32::MAX << (32 - prefix) };
    ip & mask == base & mask
}

fn v6_in(ip: u128, base: u128, prefix: u32) -> bool {
    let mask = if prefix == 0 { 0 } else { u128::MAX << (128 - prefix) };
    ip & mask == base & mask
}

/// `isPublicAddress(address)`.
pub fn is_public_address(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let n = u32::from(v4);
            const BLOCKED: [([u8; 4], u32); 13] = [
                ([0, 0, 0, 0], 8),
                ([10, 0, 0, 0], 8),
                ([100, 64, 0, 0], 10),
                ([127, 0, 0, 0], 8),
                ([169, 254, 0, 0], 16),
                ([172, 16, 0, 0], 12),
                ([192, 0, 0, 0], 24),
                ([192, 0, 2, 0], 24),
                ([192, 168, 0, 0], 16),
                ([198, 18, 0, 0], 15),
                ([198, 51, 100, 0], 24),
                ([203, 0, 113, 0], 24),
                ([224, 0, 0, 0], 3),
            ];
            !BLOCKED.iter().any(|(b, p)| v4_in(n, *b, *p))
        }
        IpAddr::V6(v6) => {
            let n = u128::from(v6);
            v6_in(n, 0x2000u128 << 112, 3)
                && !v6_in(n, 0x2001u128 << 112, 23)
                && !v6_in(n, 0x2001_0db8u128 << 96, 32)
                && !v6_in(n, 0x2002u128 << 112, 16)
                && !v6_in(n, 0x3fffu128 << 112, 20)
        }
    }
}

/// `resolvePublicHost(host)`: every resolved address must be public.
pub async fn resolve_public_host(host: &str, port: u16) -> Result<Vec<SocketAddr>, String> {
    if !is_public_web_hostname(host) {
        return Err("Only public web hosts are supported.".into());
    }
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| e.to_string())?
        .collect();
    if addrs.is_empty() || addrs.iter().any(|a| !is_public_address(a.ip())) {
        return Err("Private or reserved web addresses are not supported.".into());
    }
    Ok(addrs)
}

/// reqwest resolver that validates DNS at connection time (`publicLookup`).
struct PublicResolver;

impl reqwest::dns::Resolve for PublicResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let addrs = resolve_public_host(&host, 0)
                .await
                .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { e.into() })?;
            let it: reqwest::dns::Addrs = Box::new(addrs.into_iter());
            Ok(it)
        })
    }
}

/// `publicHttpsAgent` + `maxRedirects: 0` + `proxy: false`.
fn public_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .dns_resolver(Arc::new(PublicResolver))
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(30))
            .build()
            .expect("web video http client")
    })
}

/// Read a response body with a byte cap (`maxContentLength`).
pub(crate) async fn read_capped(mut response: reqwest::Response, max: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        out.extend_from_slice(&chunk);
        if out.len() > max {
            return Err("maxContentLength size exceeded".into());
        }
    }
    Ok(out)
}

/// A running `startExtractionProxy()`; dropping it closes the listener and
/// every tunnelled connection.
struct ExtractionProxy {
    url: String,
    accept: tokio::task::JoinHandle<()>,
    conns: Arc<Mutex<Vec<tokio::task::AbortHandle>>>,
}

impl Drop for ExtractionProxy {
    fn drop(&mut self) {
        self.accept.abort();
        if let Ok(conns) = self.conns.lock() {
            for c in conns.iter() {
                c.abort();
            }
        }
    }
}

async fn start_extraction_proxy() -> std::io::Result<ExtractionProxy> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let conns: Arc<Mutex<Vec<tokio::task::AbortHandle>>> = Arc::new(Mutex::new(Vec::new()));
    let tracked = conns.clone();
    let accept = tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let handle = tokio::spawn(handle_proxy_connection(socket));
            if let Ok(mut list) = tracked.lock() {
                list.retain(|h| !h.is_finished());
                list.push(handle.abort_handle());
            }
        }
    });
    Ok(ExtractionProxy { url: format!("http://127.0.0.1:{port}"), accept, conns })
}

const PROXY_TIMEOUT: Duration = Duration::from_secs(30);
const FORBIDDEN: &[u8] = b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

async fn connect_public(host: &str, port: u16) -> Option<TcpStream> {
    let addrs = tokio::time::timeout(PROXY_TIMEOUT, resolve_public_host(host, port)).await.ok()?.ok()?;
    for addr in addrs {
        if let Ok(Ok(s)) = tokio::time::timeout(PROXY_TIMEOUT, TcpStream::connect(addr)).await {
            return Some(s);
        }
    }
    None
}

async fn handle_proxy_connection(mut client: TcpStream) {
    // Read the request head.
    let mut buf: Vec<u8> = Vec::with_capacity(4096);
    let head_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > 64 * 1024 {
            return;
        }
        let mut chunk = [0u8; 4096];
        match tokio::time::timeout(PROXY_TIMEOUT, client.read(&mut chunk)).await {
            Ok(Ok(n)) if n > 0 => buf.extend_from_slice(&chunk[..n]),
            _ => return,
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let rest = buf[head_end..].to_vec();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split(' ');
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();

    if method.eq_ignore_ascii_case("CONNECT") {
        let ok = url::Url::parse(&format!("https://{target}")).ok().filter(|u| {
            u.port().is_none()
                && u.username().is_empty()
                && u.password().is_none()
                && u.path() == "/"
                && u.query().is_none()
                && u.fragment().is_none()
                && is_public_web_hostname(u.host_str().unwrap_or(""))
        });
        let Some(target) = ok else {
            let _ = client.write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n").await;
            return;
        };
        let host = target.host_str().unwrap_or("").to_string();
        let Some(mut upstream) = connect_public(&host, 443).await else {
            let _ = client.write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n").await;
            return;
        };
        if client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await.is_err() {
            return;
        }
        if !rest.is_empty() && upstream.write_all(&rest).await.is_err() {
            return;
        }
        let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
        return;
    }

    // Plain HTTP forwarding (absolute-form request target).
    let ok = url::Url::parse(&target).ok().filter(|u| {
        u.scheme() == "http"
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none()
            && is_public_web_hostname(u.host_str().unwrap_or(""))
    });
    let Some(url) = ok else {
        let _ = client.write_all(FORBIDDEN).await;
        return;
    };
    let host = url.host_str().unwrap_or("").to_string();
    let Some(mut upstream) = connect_public(&host, 80).await else {
        let _ = client
            .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    };
    let mut origin_form = url.path().to_string();
    if let Some(q) = url.query() {
        origin_form.push('?');
        origin_form.push_str(q);
    }
    let mut out = format!("{method} {origin_form} HTTP/1.1\r\nHost: {host}\r\n");
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let name = line.split(':').next().unwrap_or("").trim().to_ascii_lowercase();
        if matches!(name.as_str(), "host" | "proxy-authorization" | "proxy-connection" | "connection" | "keep-alive") {
            continue;
        }
        out.push_str(line);
        out.push_str("\r\n");
    }
    out.push_str("Connection: close\r\n\r\n");
    if upstream.write_all(out.as_bytes()).await.is_err() {
        return;
    }
    if !rest.is_empty() && upstream.write_all(&rest).await.is_err() {
        return;
    }
    let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
}

// ---------------------------------------------------------------------------
// html5.ts
// ---------------------------------------------------------------------------

/// `publicUrl(value, base)`.
fn public_url(value: &str, base: &str) -> Option<String> {
    let base = url::Url::parse(base).ok()?;
    let url = base.join(value).ok()?;
    (url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && is_public_web_hostname(url.host_str().unwrap_or("")))
    .then(|| url.as_str().to_string())
}

fn decode_entities(s: &str) -> String {
    static ENT: OnceLock<Regex> = OnceLock::new();
    re(r"&(#[0-9]+|#[xX][0-9a-fA-F]+|[a-zA-Z]+);", &ENT)
        .replace_all(s, |c: &regex::Captures| {
            let e = &c[1];
            let decoded = if let Some(hex) = e.strip_prefix("#x").or_else(|| e.strip_prefix("#X")) {
                u32::from_str_radix(hex, 16).ok().and_then(char::from_u32).map(String::from)
            } else if let Some(dec) = e.strip_prefix('#') {
                dec.parse::<u32>().ok().and_then(char::from_u32).map(String::from)
            } else {
                match e {
                    "amp" => Some("&".into()),
                    "lt" => Some("<".into()),
                    "gt" => Some(">".into()),
                    "quot" => Some("\"".into()),
                    "apos" => Some("'".into()),
                    "nbsp" => Some("\u{a0}".into()),
                    _ => None,
                }
            };
            decoded.unwrap_or_else(|| c[0].to_string())
        })
        .into_owned()
}

fn parse_attrs(raw: &str) -> Vec<(String, String)> {
    static ATTR: OnceLock<Regex> = OnceLock::new();
    re(r#"([^\s"'>/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?"#, &ATTR)
        .captures_iter(raw)
        .map(|c| {
            let v = c.get(2).or(c.get(3)).or(c.get(4)).map(|m| m.as_str()).unwrap_or("");
            (c[1].to_ascii_lowercase(), decode_entities(v))
        })
        .collect()
}

fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

/// `parseHtml5Video(html, page)`: a single static `<video>` without executing
/// scripts. Returns the yt-dlp-shaped extraction or `None`.
pub fn parse_html5_video(html: &str, page: &str) -> Option<Value> {
    static NOISE: OnceLock<Regex> = OnceLock::new();
    static TAG: OnceLock<Regex> = OnceLock::new();
    static TITLE: OnceLock<Regex> = OnceLock::new();
    let clean = re(
        r"(?is)<!--.*?-->|<script\b[^>]*>.*?</script\s*>|<style\b[^>]*>.*?</style\s*>",
        &NOISE,
    )
    .replace_all(html, "");
    let tag_re = re(r#"(?s)<(/?)([a-zA-Z][a-zA-Z0-9-]*)((?:[^>"']|"[^"]*"|'[^']*')*)>"#, &TAG);
    let mut videos = 0usize;
    let mut video_attrs: Vec<(String, String)> = Vec::new();
    let mut sources: Vec<Vec<(String, String)>> = Vec::new();
    let mut base_href: Option<String> = None;
    let mut in_video = false;
    for c in tag_re.captures_iter(&clean) {
        let closing = !c[1].is_empty();
        let name = c[2].to_ascii_lowercase();
        let raw = c.get(3).map(|m| m.as_str()).unwrap_or("");
        match (closing, name.as_str()) {
            (false, "video") => {
                videos += 1;
                if videos == 1 {
                    video_attrs = parse_attrs(raw);
                    in_video = !raw.trim_end().ends_with('/');
                } else {
                    in_video = false;
                }
            }
            (true, "video") => in_video = false,
            (false, "source") if in_video && videos == 1 => sources.push(parse_attrs(raw)),
            (false, "base") if base_href.is_none() => {
                base_href = Some(attr(&parse_attrs(raw), "href").unwrap_or("").to_string());
            }
            _ => {}
        }
    }
    if videos != 1 {
        return None;
    }
    let base_value = base_href.filter(|h| !h.is_empty()).unwrap_or_else(|| page.to_string());
    let base = public_url(&base_value, page)?;
    let candidates: Vec<Vec<(String, String)>> = if attr(&video_attrs, "src").is_some_and(|s| !s.is_empty()) {
        vec![video_attrs.clone()]
    } else {
        sources
    };
    let mut formats: Vec<Value> = Vec::new();
    for node in &candidates {
        let Some(url) = attr(node, "src").filter(|s| !s.is_empty()).and_then(|s| public_url(s, &base)) else {
            continue;
        };
        let ty = attr(node, "type").unwrap_or("").split(';').next().unwrap_or("").trim().to_lowercase();
        let pathname = url::Url::parse(&url).map(|u| u.path().to_lowercase()).unwrap_or_default();
        let hls = ty == "application/vnd.apple.mpegurl" || ty == "application/x-mpegurl" || pathname.ends_with(".m3u8");
        if !hls && ty != "video/mp4" && !pathname.ends_with(".mp4") {
            continue;
        }
        formats.push(json!({ "url": url, "ext": "mp4", "protocol": if hls { "m3u8_native" } else { "https" } }));
    }
    if formats.is_empty() {
        return None;
    }
    let title = attr(&video_attrs, "title")
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .or_else(|| {
            re(r"(?is)<title\b[^>]*>(.*?)</title\s*>", &TITLE)
                .captures(&clean)
                .map(|c| decode_entities(&c[1]).trim().to_string())
                .filter(|t| !t.is_empty())
        })
        .unwrap_or_else(|| {
            url::Url::parse(page).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default()
        });
    let thumbnail = attr(&video_attrs, "poster")
        .filter(|p| !p.is_empty())
        .and_then(|p| public_url(p, &base));
    Some(json!({
        "title": title,
        "formats": formats,
        "thumbnail": thumbnail,
        "http_headers": { "Referer": page },
    }))
}

/// `extractHtml5Video(page)`: validated public redirects only, 10 s, 2 MB.
async fn extract_html5_video(page: &str) -> Result<Option<Value>, String> {
    static CT: OnceLock<Regex> = OnceLock::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    let mut url = page.to_string();
    for _ in 0..5 {
        let fut = async {
            let response = public_client()
                .get(&url)
                .header("Accept", "text/html,application/xhtml+xml")
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let status = response.status().as_u16();
            let location = response
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
                .filter(|l| !l.is_empty());
            let ctype = response
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            let body = if (300..400).contains(&status) && location.is_some() {
                Vec::new()
            } else {
                read_capped(response, 2 * 1024 * 1024).await?
            };
            Ok::<_, String>((status, location, ctype, body))
        };
        let (status, location, ctype, body) = tokio::time::timeout_at(deadline, fut)
            .await
            .map_err(|_| "timeout".to_string())??;
        if (300..400).contains(&status) {
            if let Some(loc) = location {
                match public_url(&loc, &url) {
                    Some(next) => {
                        url = next;
                        continue;
                    }
                    None => return Ok(None),
                }
            }
        }
        if status != 200 || !re(r"(?i)^(?:text/html|application/xhtml\+xml)(?:;|$)", &CT).is_match(&ctype) {
            return Ok(None);
        }
        return Ok(parse_html5_video(&String::from_utf8_lossy(&body), &url));
    }
    Ok(None)
}

// ---------------------------------------------------------------------------
// ytDlp.ts
// ---------------------------------------------------------------------------

/// `ytDlpAssetName()` for the running platform.
pub fn yt_dlp_asset_name() -> Result<&'static str, String> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "x86_64" | "aarch64") => Ok("yt-dlp_macos"),
        ("windows", "x86_64") => Ok("yt-dlp.exe"),
        ("linux", "x86_64") => Ok("yt-dlp_linux"),
        ("linux", "aarch64") => Ok("yt-dlp_linux_aarch64"),
        _ => Err("Set MEDIA_CHIPS_YTDLP_PATH to a yt-dlp executable for this platform.".into()),
    }
}

fn managed_path() -> Result<PathBuf, String> {
    Ok(crate::services::config_file::app_folder_base()
        .join("tools")
        .join("yt-dlp")
        .join(yt_dlp_asset_name()?))
}

fn configured_yt_dlp() -> Option<String> {
    std::env::var("MEDIA_CHIPS_YTDLP_PATH").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// `officialDownload(value)`.
fn official_download(value: &str) -> Result<url::Url, String> {
    static PATH: OnceLock<Regex> = OnceLock::new();
    let url = url::Url::parse(value).map_err(|e| e.to_string())?;
    let ok = url.scheme() == "https"
        && url.host_str() == Some("github.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && re(r"^/yt-dlp/yt-dlp/releases/download/[^/]+/[^/]+$", &PATH).is_match(url.path());
    if ok {
        Ok(url)
    } else {
        Err("Invalid yt-dlp release URL.".into())
    }
}

/// `install()`: official release asset, SHA-256 verified before it is written.
async fn install_yt_dlp() -> Result<PathBuf, String> {
    use sha2::{Digest, Sha256};
    static DIGEST: OnceLock<Regex> = OnceLock::new();
    let name = yt_dlp_asset_name()?;
    let destination = managed_path()?;
    let api = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let response = api
        .get("https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest")
        .header("User-Agent", "MediaChips")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("Request failed with status code {}", response.status().as_u16()));
    }
    let release: Value =
        serde_json::from_slice(&read_capped(response, 2 * 1024 * 1024).await?).map_err(|e| e.to_string())?;
    let asset = release
        .get("assets")
        .and_then(Value::as_array)
        .and_then(|a| a.iter().find(|i| i.get("name").and_then(Value::as_str) == Some(name)));
    let digest = asset.and_then(|a| a.get("digest")).and_then(Value::as_str).unwrap_or("");
    let Some(asset) = asset.filter(|_| re(r"^sha256:[a-f0-9]{64}$", &DIGEST).is_match(digest)) else {
        return Err("The official yt-dlp release has no verified executable for this platform.".into());
    };
    let asset_url = official_download(asset.get("browser_download_url").and_then(Value::as_str).unwrap_or(""))?;
    if asset_url.path().rsplit('/').next() != Some(name) {
        return Err("Invalid yt-dlp release asset.".into());
    }
    let download = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(120))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let u = attempt.url();
            let allowed = u.scheme() == "https"
                && u.username().is_empty()
                && u.password().is_none()
                && matches!(
                    u.host_str(),
                    Some("github.com" | "release-assets.githubusercontent.com" | "objects.githubusercontent.com")
                );
            if attempt.previous().len() > 3 {
                attempt.error("Maximum number of redirects exceeded")
            } else if !allowed {
                attempt.error("Invalid yt-dlp download redirect.")
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|e| e.to_string())?;
    let response = download.get(asset_url.as_str()).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("Request failed with status code {}", response.status().as_u16()));
    }
    let bytes = read_capped(response, 100 * 1024 * 1024).await?;
    let hex: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if format!("sha256:{hex}") != digest {
        return Err("yt-dlp checksum verification failed.".into());
    }
    if let Some(dir) = destination.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
    }
    let temporary = PathBuf::from(format!("{}.{}.tmp", destination.display(), secure_uuid()));
    let result = async {
        write_new_file(&temporary, &bytes, true).await?;
        tokio::fs::rename(&temporary, &destination).await.map_err(|e| e.to_string())
    }
    .await;
    let _ = tokio::fs::remove_file(&temporary).await;
    result.map(|_| destination)
}

/// `fs.writeFile(path, bytes, {flag: 'wx', mode})`.
async fn write_new_file(path: &Path, bytes: &[u8], executable: bool) -> Result<(), String> {
    let mut opts = tokio::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        opts.mode(if executable { 0o755 } else { 0o644 });
    }
    #[cfg(not(unix))]
    let _ = executable;
    let mut file = opts.open(path).await.map_err(|e| e.to_string())?;
    file.write_all(bytes).await.map_err(|e| e.to_string())?;
    file.flush().await.map_err(|e| e.to_string())
}

/// `updateYtDlp()`: one updater at a time, in memory and on disk.
async fn update_yt_dlp() -> Result<String, String> {
    static INSTALLING: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    if let Some(c) = configured_yt_dlp() {
        return Ok(c);
    }
    let _guard = INSTALLING.get_or_init(|| tokio::sync::Mutex::new(())).lock().await;
    let destination = managed_path()?;
    if let Some(dir) = destination.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
    }
    let lock_path = PathBuf::from(format!("{}.lock", destination.display()));
    match tokio::fs::OpenOptions::new().write(true).create_new(true).open(&lock_path).await {
        Ok(lock) => {
            let result = install_yt_dlp().await;
            if result.is_ok() {
                let _ = tokio::fs::write(format!("{}.checked", destination.display()), now_ms().to_string()).await;
            }
            drop(lock);
            let _ = tokio::fs::remove_file(&lock_path).await;
            result.map(|p| p.to_string_lossy().into_owned())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            tokio::fs::metadata(&destination).await.map_err(|e| e.to_string())?;
            Ok(destination.to_string_lossy().into_owned())
        }
        Err(e) => Err(e.to_string()),
    }
}

/// `getYtDlpPath()`.
async fn get_yt_dlp_path() -> Result<String, String> {
    if let Some(c) = configured_yt_dlp() {
        return Ok(c);
    }
    let destination = managed_path()?;
    let exists = tokio::fs::metadata(&destination).await.is_ok();
    if exists {
        if let Ok(text) = tokio::fs::read_to_string(format!("{}.checked", destination.display())).await {
            if let Some(checked) = crate::validation::js_string_to_number(&text) {
                if checked.is_finite() && checked > (now_ms() as f64) - 24.0 * 60.0 * 60.0 * 1000.0 {
                    return Ok(destination.to_string_lossy().into_owned());
                }
            }
        }
    }
    match update_yt_dlp().await {
        Ok(p) => Ok(p),
        Err(_) if exists => Ok(destination.to_string_lossy().into_owned()),
        Err(_) => Err(
            "Unable to install verified yt-dlp. Check the connection or configure MEDIA_CHIPS_YTDLP_PATH.".into(),
        ),
    }
}

/// Error classification of a failed yt-dlp run (stderr is never exposed).
pub fn classify_yt_dlp_failure(killed: bool, stderr: &str) -> WvError {
    static TIMEOUT: OnceLock<Regex> = OnceLock::new();
    static BLOCKED: OnceLock<Regex> = OnceLock::new();
    static LIMIT: OnceLock<Regex> = OnceLock::new();
    let timed_out = killed || re(r"(?i)timed?\s*out|timeout", &TIMEOUT).is_match(stderr);
    let blocked = re(r"(?i)Cloudflare anti-bot challenge|HTTP Error (?:401|403)", &BLOCKED).is_match(stderr);
    let message = if timed_out {
        "The video request timed out. Check the connection and try opening the original page."
    } else if blocked {
        "The site blocked video extraction. Open the original page to check its access requirements."
    } else {
        "Unable to extract this video. The site may be unsupported, unavailable, restricted, or require an updated yt-dlp adapter."
    };
    let code = if re(r"(?i)HTTP Error 429", &LIMIT).is_match(stderr) {
        "rate_limited"
    } else if timed_out {
        "network_error"
    } else if blocked {
        "permission_denied"
    } else {
        "extraction_failed"
    };
    WvError { code: Some(code), message: message.into() }
}

/// `extractWebVideo(db, input)`: HTML5 first, then yt-dlp behind the proxy.
async fn extract_web_video(input: &str) -> WvResult<Value> {
    let Some(url) = normalize_web_video_url(input) else {
        return Err(WvError::plain("Invalid public HTTPS video page URL."));
    };
    if let Ok(Some(html5)) = extract_html5_video(&url).await {
        return Ok(html5);
    }
    let binary = get_yt_dlp_path().await.map_err(WvError::plain)?;
    let proxy = start_extraction_proxy().await.map_err(|e| WvError::plain(e.to_string()))?;
    let mut cmd = tokio::process::Command::new(&binary);
    cmd.args([
        "--ignore-config",
        "--no-plugin-dirs",
        "--no-cache-dir",
        "--no-playlist",
        "--skip-download",
        "--proxy",
        &proxy.url,
        "--playlist-items",
        "1,2",
        "--format",
        "best[ext=mp4]/best",
        "--dump-single-json",
        "--no-warnings",
        "--socket-timeout",
        "15",
        "--retries",
        "1",
        "--extractor-retries",
        "1",
        "--",
        &url,
    ])
    .env("NO_PROXY", "")
    .env("no_proxy", "")
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped())
    .kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let result = match cmd.spawn() {
        Err(_) => Err(classify_yt_dlp_failure(false, "")),
        Ok(child) => match tokio::time::timeout(Duration::from_secs(60), child.wait_with_output()).await {
            Err(_) => Err(classify_yt_dlp_failure(true, "")),
            Ok(Err(_)) => Err(classify_yt_dlp_failure(false, "")),
            Ok(Ok(out)) => {
                let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
                if out.stdout.len() > 8 * 1024 * 1024 || out.stderr.len() > 8 * 1024 * 1024 {
                    Err(classify_yt_dlp_failure(true, &stderr))
                } else if !out.status.success() {
                    Err(classify_yt_dlp_failure(false, &stderr))
                } else {
                    serde_json::from_slice::<Value>(&out.stdout).map_err(|_| classify_yt_dlp_failure(false, ""))
                }
            }
        },
    };
    drop(proxy);
    result
}

// ---------------------------------------------------------------------------
// service.ts: parsing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct WebStream {
    pub url: String,
    pub kind: &'static str,
    pub headers: Vec<(String, String)>,
    pub width: f64,
    pub height: f64,
    pub master: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Extraction {
    pub thumbnail: Option<String>,
    pub title: String,
    pub duration: f64,
    pub current: WebStream,
    pub streams: Vec<WebStream>,
    pub qualities: Vec<f64>,
    pub quality: Option<f64>,
    pub adaptive: bool,
}

/// `validateStreamUrl(value)`.
pub fn validate_stream_url(value: &str) -> Result<String, String> {
    let url = url::Url::parse(value).map_err(|e| e.to_string())?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || !is_public_web_hostname(url.host_str().unwrap_or(""))
    {
        return Err("Unsupported public HTTPS stream URL.".into());
    }
    Ok(url.as_str().to_string())
}

// zod-shaped type checks (`FormatSchema` / `ExtractionSchema` / envelope).
fn opt_kind(o: &Map<String, Value>, key: &str, ok: fn(&Value) -> bool, nullable: bool) -> bool {
    match o.get(key) {
        None => true,
        Some(Value::Null) => nullable,
        Some(v) => ok(v),
    }
}
fn is_str(v: &Value) -> bool {
    v.is_string()
}
fn is_num(v: &Value) -> bool {
    v.is_number()
}
fn is_bool(v: &Value) -> bool {
    v.is_boolean()
}
fn is_str_record(v: &Value) -> bool {
    v.as_object().is_some_and(|m| m.values().all(Value::is_string))
}

fn valid_format(v: &Value) -> bool {
    let Some(o) = v.as_object() else { return false };
    o.get("url").is_some_and(Value::is_string)
        && opt_kind(o, "ext", is_str, false)
        && opt_kind(o, "protocol", is_str, false)
        && opt_kind(o, "height", is_num, true)
        && opt_kind(o, "width", is_num, true)
        && opt_kind(o, "vcodec", is_str, true)
        && opt_kind(o, "acodec", is_str, true)
        && opt_kind(o, "http_headers", is_str_record, false)
        && opt_kind(o, "manifest_url", is_str, false)
        && opt_kind(o, "has_drm", is_bool, true)
}

fn valid_extraction(o: &Map<String, Value>) -> bool {
    opt_kind(o, "thumbnail", is_str, true)
        && opt_kind(
            o,
            "thumbnails",
            |v| {
                v.as_array().is_some_and(|a| {
                    a.iter().all(|t| t.as_object().is_some_and(|t| t.get("url").is_some_and(Value::is_string)))
                })
            },
            false,
        )
        && o.get("title").is_some_and(Value::is_string)
        && opt_kind(o, "duration", is_num, true)
        && o.get("formats").and_then(Value::as_array).is_some_and(|a| a.iter().all(valid_format))
        && opt_kind(o, "http_headers", is_str_record, false)
        && opt_kind(o, "_type", is_str, false)
}

const INVALID_EXTRACTION: &str = "Invalid extraction output.";

/// `unwrapSingleVideo(raw)`.
fn unwrap_single_video(mut raw: Value) -> Result<Value, String> {
    for _ in 0..5 {
        let Some(o) = raw.as_object() else { return Err(INVALID_EXTRACTION.into()) };
        if !opt_kind(o, "_type", is_str, false)
            || !opt_kind(o, "extractor", is_str, false)
            || !opt_kind(o, "entries", Value::is_array, false)
        {
            return Err(INVALID_EXTRACTION.into());
        }
        let ty = o.get("_type").and_then(Value::as_str).unwrap_or("");
        if ty.is_empty() || ty == "video" {
            return Ok(raw);
        }
        let entries = o.get("entries").and_then(Value::as_array);
        if o.get("extractor").and_then(Value::as_str) == Some("generic")
            && ty == "playlist"
            && entries.is_some_and(|e| e.len() == 1)
        {
            let next = entries.and_then(|e| e.first()).cloned().unwrap_or(Value::Null);
            raw = next;
            continue;
        }
        break;
    }
    Err("Import a single video page, rather than a playlist or channel.".into())
}

fn js_or_zero(v: Option<&Value>) -> f64 {
    match v.and_then(Value::as_f64) {
        Some(f) if f != 0.0 && !f.is_nan() => f,
        _ => 0.0,
    }
}

fn utf16_slice(s: &str, max: usize) -> String {
    let mut count = 0usize;
    let mut out = String::new();
    for ch in s.chars() {
        let n = ch.len_utf16();
        if count + n > max {
            break;
        }
        count += n;
        out.push(ch);
    }
    out
}

/// `parseExtraction(raw, pageUrl)`.
pub fn parse_extraction(raw: Value, page_url: &str) -> Result<Extraction, String> {
    let data = unwrap_single_video(raw)?;
    let o = data.as_object().ok_or(INVALID_EXTRACTION)?;
    if !valid_extraction(o) {
        return Err(INVALID_EXTRACTION.into());
    }
    let str_of = |m: &Map<String, Value>, k: &str| m.get(k).and_then(Value::as_str).map(str::to_string);
    let mut formats: Vec<&Map<String, Value>> = o["formats"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_object).collect())
        .unwrap_or_default();
    formats.retain(|f| {
        if validate_stream_url(f.get("url").and_then(Value::as_str).unwrap_or("")).is_err() {
            return false;
        }
        let protocol = f.get("protocol").and_then(Value::as_str);
        !truthy(f.get("has_drm"))
            && f.get("vcodec").and_then(Value::as_str) != Some("none")
            && f.get("acodec").and_then(Value::as_str) != Some("none")
            && (protocol.is_some_and(|p| p.starts_with("m3u8"))
                || (f.get("ext").and_then(Value::as_str) == Some("mp4")
                    && (protocol.is_none_or(str::is_empty) || protocol == Some("https"))))
    });
    let score = |f: &Map<String, Value>| {
        let vcodec = f.get("vcodec").and_then(Value::as_str).unwrap_or("");
        let protocol = f.get("protocol").and_then(Value::as_str).unwrap_or("");
        (if vcodec.starts_with("avc") || vcodec.starts_with("h264") { 1_000_000.0 } else { 0.0 })
            + (if protocol.starts_with("m3u8") { 100_000.0 } else { 0.0 })
            + js_or_zero(f.get("height"))
    };
    formats.sort_by(|a, b| score(b).partial_cmp(&score(a)).unwrap_or(std::cmp::Ordering::Equal));
    if formats.is_empty() {
        return Err("No supported MP4/HLS video stream was found.".into());
    }
    let top_headers = o.get("http_headers").and_then(Value::as_object);
    let streams: Vec<WebStream> = formats
        .iter()
        .map(|item| {
            // {...data.http_headers, ...item.http_headers}
            let mut merged: Vec<(String, String)> = Vec::new();
            for src in [top_headers, item.get("http_headers").and_then(Value::as_object)].into_iter().flatten() {
                for (k, v) in src {
                    let v = v.as_str().unwrap_or("").to_string();
                    if let Some(slot) = merged.iter_mut().find(|(mk, _)| mk == k) {
                        slot.1 = v;
                    } else {
                        merged.push((k.clone(), v));
                    }
                }
            }
            let mut headers: Vec<(String, String)> = Vec::new();
            for (k, v) in merged {
                let lower = k.to_lowercase();
                if ["user-agent", "origin", "accept", "accept-language", "referer"].contains(&lower.as_str())
                    && !v.contains(['\r', '\n'])
                {
                    if let Some(slot) = headers.iter_mut().find(|(hk, _)| *hk == lower) {
                        slot.1 = v;
                    } else {
                        headers.push((lower, v));
                    }
                }
            }
            match headers.iter_mut().find(|(k, _)| k == "referer") {
                Some(slot) if slot.1.is_empty() => slot.1 = page_url.to_string(),
                Some(_) => {}
                None => headers.push(("referer".into(), page_url.to_string())),
            }
            let protocol = item.get("protocol").and_then(Value::as_str).unwrap_or("");
            let hls = protocol.starts_with("m3u8");
            let master = if hls {
                str_of(item, "manifest_url").filter(|m| !m.is_empty()).and_then(|m| validate_stream_url(&m).ok())
            } else {
                None
            };
            WebStream {
                url: str_of(item, "url").unwrap_or_default(),
                kind: if hls { "hls" } else { "mp4" },
                headers,
                width: js_or_zero(item.get("width")),
                height: js_or_zero(item.get("height")),
                master,
            }
        })
        .collect();
    let mut thumb_candidates: Vec<Option<String>> = vec![str_of(o, "thumbnail")];
    if let Some(list) = o.get("thumbnails").and_then(Value::as_array) {
        thumb_candidates.extend(list.iter().rev().map(|t| t.get("url").and_then(Value::as_str).map(str::to_string)));
    }
    let thumbnail = thumb_candidates
        .into_iter()
        .flatten()
        .find(|u| !u.is_empty() && validate_stream_url(u).is_ok_and(|h| !h.is_empty()));
    let mut qualities: Vec<f64> = Vec::new();
    for s in &streams {
        if s.height > 0.0 && !qualities.contains(&s.height) {
            qualities.push(s.height);
        }
    }
    qualities.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    let duration = o.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
    Ok(Extraction {
        thumbnail,
        title: utf16_slice(o["title"].as_str().unwrap_or(""), 1000),
        duration: if duration.is_nan() { 0.0 } else { duration.max(0.0) },
        current: streams[0].clone(),
        streams,
        qualities,
        quality: None,
        adaptive: false,
    })
}

/// `selectStreamQuality(source, quality)`.
pub fn select_stream_quality(source: &Extraction, quality: Option<f64>) -> Result<Extraction, String> {
    let selected = match quality {
        None => source.streams.first(),
        Some(q) => source.streams.iter().find(|s| s.height == q),
    };
    let Some(selected) = selected else {
        return Err("This video quality is no longer available. Refresh the stream.".into());
    };
    let adaptive = quality.is_none() && selected.master.is_some();
    let mut current = selected.clone();
    if adaptive {
        current.url = selected.master.clone().unwrap_or_default();
    }
    Ok(Extraction { current, quality, adaptive, ..source.clone() })
}

/// `rewriteHlsManifest(text, base, register)`.
pub fn rewrite_hls_manifest(
    text: &str,
    base: &str,
    mut register: impl FnMut(&str) -> Result<String, String>,
) -> Result<String, String> {
    static URI: OnceLock<Regex> = OnceLock::new();
    if !js_trim(text).starts_with("#EXTM3U") && !text.trim_start().starts_with("#EXTM3U") {
        return Err("Invalid HLS manifest.".into());
    }
    let base = url::Url::parse(base).map_err(|e| e.to_string())?;
    let mut replace = |uri: &str| -> Result<String, String> {
        let abs = base.join(uri).map_err(|e| e.to_string())?;
        register(&validate_stream_url(abs.as_str())?)
    };
    let uri_re = re(r#"URI="([^"]+)""#, &URI);
    let mut out: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.starts_with('#') {
            let mut result = String::new();
            let mut last = 0;
            for c in uri_re.captures_iter(line) {
                let m = c.get(0).expect("match");
                result.push_str(&line[last..m.start()]);
                result.push_str(&format!("URI=\"{}\"", replace(&c[1])?));
                last = m.end();
            }
            result.push_str(&line[last..]);
            out.push(result);
        } else if !js_trim(line).is_empty() {
            out.push(replace(js_trim(line))?);
        } else {
            out.push(line.to_string());
        }
    }
    Ok(out.join("\n"))
}

// ---------------------------------------------------------------------------
// service.ts: cache, sessions, import, playback
// ---------------------------------------------------------------------------

struct CacheEntry {
    expires: u64,
    value: Extraction,
}

fn cache() -> &'static Mutex<HashMap<String, CacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `resolve(db, page, fresh)`: a 60 s extraction cache per library + page.
async fn resolve(db_key: &str, page: &str, fresh: bool) -> WvResult<Extraction> {
    let key = format!("{db_key}:{page}");
    if !fresh {
        if let Ok(c) = cache().lock() {
            if let Some(e) = c.get(&key).filter(|e| e.expires > now_ms()) {
                return Ok(e.value.clone());
            }
        }
    }
    let raw = extract_web_video(page).await?;
    let value = parse_extraction(raw, page).map_err(WvError::plain)?;
    if let Ok(mut c) = cache().lock() {
        if c.len() >= 100 && !c.contains_key(&key) {
            if let Some(oldest) = c.iter().min_by_key(|(_, e)| e.expires).map(|(k, _)| k.clone()) {
                c.remove(&oldest);
            }
        }
        c.insert(key, CacheEntry { expires: now_ms() + 60_000, value: value.clone() });
    }
    Ok(value)
}

struct Session {
    seq: u64,
    db_key: String,
    media_id: i64,
    page: String,
    source: Extraction,
    by_id: HashMap<String, String>,
    by_url: HashMap<String, String>,
    expires: u64,
    started: bool,
}

impl Session {
    fn set_resource(&mut self, id: &str, url: &str) {
        if let Some(old) = self.by_id.insert(id.to_string(), url.to_string()) {
            if self.by_url.get(&old).map(String::as_str) == Some(id) {
                self.by_url.remove(&old);
            }
        }
        if id == "root" {
            self.by_url.insert(url.to_string(), id.to_string());
        } else {
            self.by_url.entry(url.to_string()).or_insert_with(|| id.to_string());
        }
    }
}

fn sessions() -> &'static Mutex<HashMap<String, Session>> {
    static SESSIONS: OnceLock<Mutex<HashMap<String, Session>>> = OnceLock::new();
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn media_deleted(media: &Value) -> bool {
    truthy(media.get("deletedAt"))
}

/// `findPage(db, id)`.
fn find_page(conn: &Connection, id: f64) -> WvResult<String> {
    let media = if id.is_finite() && id.fract() == 0.0 {
        media_repo::find_by_id(conn, id as i64).map_err(|e| WvError::plain(e.to_string()))?
    } else {
        None
    };
    media
        .filter(|m| !media_deleted(m))
        .and_then(|m| m.get("path").and_then(Value::as_str).and_then(normalize_web_video_url))
        .ok_or_else(|| WvError::plain("Web video not found in the active library."))
}

/// `importWebVideo(db, input)` → `{ id, title, created }`.
pub async fn import_web_video(db_path: &str, input: &str) -> WvResult<Value> {
    let Some(page) = normalize_web_video_url(input) else {
        return Err(WvError::plain("Invalid public HTTPS video page URL."));
    };
    {
        let conn = crate::db::open_rw(db_path).map_err(|e| WvError::plain(e.to_string()))?;
        if let Some(existing) =
            media_repo::find_by_path_variants(&conn, &[page.clone()]).map_err(|e| WvError::plain(e.to_string()))?
        {
            if media_deleted(&existing) {
                return Err(WvError::plain("This video is in Trash. Restore it before importing again."));
            }
            let title = existing.get("name").and_then(Value::as_str).unwrap_or("").to_string();
            return Ok(json!({ "id": existing.get("id").cloned().unwrap_or(Value::Null), "title": title, "created": false }));
        }
    }
    let source = resolve(db_path, &page, false).await?;
    let conn = crate::db::open_rw(db_path).map_err(|e| WvError::plain(e.to_string()))?;
    let media_type = media_types_repo::find_by_type(&conn, "video").map_err(|e| WvError::plain(e.to_string()))?;
    let Some(media_type_id) = media_type.get("id").and_then(Value::as_i64) else {
        return Err(WvError::plain("Video media type is not configured."));
    };
    let tx = conn.unchecked_transaction().map_err(|e| WvError::plain(e.to_string()))?;
    let (row, created) = media_repo::find_or_create_by_path(
        &tx,
        &page,
        Some(&source.title),
        Some(&source.title),
        Some("mp4"),
        None,
        None,
        Some(media_type_id),
    )
    .map_err(|e| WvError::plain(e.to_string()))?;
    let id = row.get("id").cloned().unwrap_or(Value::Null);
    if created {
        let mut meta = Map::new();
        meta.insert("mediaId".into(), id.clone());
        meta.insert("duration".into(), num((source.duration + 0.5).floor()));
        meta.insert("width".into(), num(source.current.width));
        meta.insert("height".into(), num(source.current.height));
        video_metadata_repo::upsert(&tx, &meta).map_err(|e| WvError::plain(e.to_string()))?;
    }
    tx.commit().map_err(|e| WvError::plain(e.to_string()))?;
    Ok(json!({ "id": id, "title": source.title, "created": created }))
}

/// `downloadRemoteThumbnail(input, signal, headers)`: a small public HTTPS
/// image (8 MiB cap, 15 s, up to 3 redirects, DNS restricted to public
/// addresses). A redirected CDN never receives the provider headers.
pub(crate) async fn download_remote_thumbnail(input: &str, headers: &[(String, String)]) -> Result<Vec<u8>, String> {
    let mut url = url::Url::parse(input).map_err(|e| e.to_string())?;
    let mut headers: Vec<(String, String)> = headers.to_vec();
    for _ in 0..=3 {
        let host = url.host_str().unwrap_or_default().to_string();
        if url.scheme() != "https"
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
            || !is_public_web_hostname(&host)
        {
            return Err("Invalid thumbnail URL.".into());
        }
        let mut req = public_client().get(url.clone()).timeout(Duration::from_secs(15));
        for (k, v) in &headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let response = req.send().await.map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        if !(200..400).contains(&status) {
            return Err(format!("Request failed with status code {status}"));
        }
        if status >= 300 {
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| "Invalid thumbnail redirect.".to_string())?;
            url = url.join(location).map_err(|e| e.to_string())?;
            headers.clear();
            continue;
        }
        return read_capped(response, 8 * 1024 * 1024).await;
    }
    Err("Too many thumbnail redirects.".into())
}

/// `resolveWebVideoThumbnail(db, mediaId)`: the extractor's poster, if any.
pub(crate) async fn resolve_web_video_thumbnail(db_path: &str, media_id: i64) -> Result<Option<Vec<u8>>, String> {
    let page = {
        let conn = crate::db::open_rw(db_path).map_err(|e| e.to_string())?;
        find_page(&conn, media_id as f64).map_err(|e| e.message)?
    };
    let source = resolve(db_path, &page, false).await.map_err(|e| e.message)?;
    let Some(thumbnail) = source.thumbnail.as_deref().filter(|t| !t.is_empty()) else { return Ok(None) };
    download_remote_thumbnail(thumbnail, &source.current.headers).await.map(Some)
}

/// `prepareWebVideo(db, mediaId, { quality, fresh })`.
pub async fn prepare_web_video(db_path: &str, media_id: f64, quality: Option<f64>, fresh: bool) -> WvResult<Value> {
    let page = {
        let conn = crate::db::open_rw(db_path).map_err(|e| WvError::plain(e.to_string()))?;
        find_page(&conn, media_id)?
    };
    let source = select_stream_quality(&resolve(db_path, &page, fresh).await?, quality).map_err(WvError::plain)?;
    {
        let conn = crate::db::open_rw(db_path).map_err(|e| WvError::plain(e.to_string()))?;
        if find_page(&conn, media_id)? != page {
            return Err(WvError::plain("The active library changed. Open the video again."));
        }
    }
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let session_id = secure_uuid();
    let id = media_id as i64;
    let body = json!({
        "url": format!("/api/web-video/{id}/stream?session={session_id}&resource=root"),
        "kind": source.current.kind,
        "title": source.title,
        "qualities": source.qualities.iter().map(|q| num(*q)).collect::<Vec<_>>(),
        "quality": source.quality.map(num).unwrap_or(Value::Null),
        "adaptive": source.adaptive,
    });
    let mut list = sessions().lock().map_err(|_| WvError::plain("session lock"))?;
    let now = now_ms();
    list.retain(|_, s| s.expires >= now);
    if list.len() >= 100 {
        if let Some(oldest) = list.iter().min_by_key(|(_, s)| s.seq).map(|(k, _)| k.clone()) {
            list.remove(&oldest);
        }
    }
    let root = source.current.url.clone();
    let mut session = Session {
        seq: SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        db_key: db_path.to_string(),
        media_id: id,
        page,
        source,
        by_id: HashMap::new(),
        by_url: HashMap::new(),
        expires: now + 6 * 60 * 60 * 1000,
        started: false,
    };
    session.set_resource("root", &root);
    list.insert(session_id, session);
    Ok(body)
}

/// `sourceRetryAfter({ response })` for an upstream 429.
pub fn parse_retry_after(value: &str, now_secs: f64) -> Option<u64> {
    static NUM: OnceLock<Regex> = OnceLock::new();
    let t = value.trim();
    let seconds = if re(r"^\d+(?:\.\d+)?$", &NUM).is_match(t) {
        t.parse::<f64>().ok()?
    } else {
        parse_http_date(t)? - now_secs
    };
    (seconds.is_finite() && seconds >= 0.0).then(|| seconds.ceil().min(2_147_483_647.0) as u64)
}

/// IMF-fixdate (`Sun, 06 Nov 1994 08:49:37 GMT`) → epoch seconds.
fn parse_http_date(s: &str) -> Option<f64> {
    static DATE: OnceLock<Regex> = OnceLock::new();
    let c = re(
        r"^[A-Za-z]{3},\s+(\d{1,2})\s+([A-Za-z]{3})\s+(\d{4})\s+(\d{2}):(\d{2}):(\d{2})\s+GMT$",
        &DATE,
    )
    .captures(s)?;
    let months = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let m = months.iter().position(|x| c[2].eq_ignore_ascii_case(x))? as i64 + 1;
    let (d, y): (i64, i64) = (c[1].parse().ok()?, c[3].parse().ok()?);
    let (hh, mm, ss): (i64, i64, i64) = (c[4].parse().ok()?, c[5].parse().ok()?, c[6].parse().ok()?);
    // days_from_civil
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = if y2 >= 0 { y2 } else { y2 - 399 } / 400;
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days * 86_400 + hh * 3600 + mm * 60 + ss) as f64)
}

/// `requestStream(url, headers)`: up to 5 validated manual redirects.
async fn request_stream(
    url: &str,
    headers: &[(String, String)],
    range: Option<&str>,
) -> Result<(reqwest::Response, String), String> {
    let mut url = url.to_string();
    for _ in 0..5 {
        let valid = validate_stream_url(&url)?;
        let mut req = public_client().get(&valid);
        for (k, v) in headers {
            req = req.header(k.as_str(), v.as_str());
        }
        if let Some(r) = range {
            req = req.header("Range", r);
        }
        let response = tokio::time::timeout(Duration::from_secs(30), req.send())
            .await
            .map_err(|_| "timeout of 30000ms exceeded".to_string())?
            .map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        let location = response
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .filter(|l| !l.is_empty())
            .map(str::to_string);
        if (300..400).contains(&status) {
            if let Some(loc) = location {
                drop(response);
                let next = url::Url::parse(&valid).and_then(|b| b.join(&loc)).map_err(|e| e.to_string())?;
                url = validate_stream_url(next.as_str())?;
                continue;
            }
        }
        return Ok((response, valid));
    }
    Err("Too many upstream redirects.".into())
}

fn json_response(status: u16, body: &Value) -> axum::response::Response {
    crate::http::send_json(
        axum::http::StatusCode::from_u16(status).unwrap_or(axum::http::StatusCode::BAD_GATEWAY),
        body,
    )
}

fn body_stream(response: reqwest::Response) -> axum::body::Body {
    let stream = futures_util::stream::unfold(Some(response), |state| async move {
        let mut r = state?;
        match r.chunk().await {
            Ok(Some(b)) => Some((Ok::<_, std::io::Error>(b), Some(r))),
            Ok(None) => None,
            Err(e) => Some((Err(std::io::Error::other(e)), None)),
        }
    });
    axum::body::Body::from_stream(stream)
}

pub struct StreamRequest {
    pub db_path: String,
    pub media_id: f64,
    pub session_id: String,
    pub resource_id: String,
    pub token: String,
    pub range: Option<String>,
}

/// `streamWebVideo(db, req, res, mediaId)`. `Err` = an exception before any
/// byte was sent (the route maps it to 502).
pub async fn stream_web_video(req: StreamRequest) -> Result<axum::response::Response, String> {
    let snapshot = {
        let list = sessions().lock().map_err(|_| "session lock".to_string())?;
        list.get(&req.session_id).map(|s| {
            (
                s.media_id,
                s.db_key.clone(),
                s.expires,
                s.page.clone(),
                s.source.clone(),
                s.by_id.get(&req.resource_id).cloned(),
                s.started,
            )
        })
    };
    let expired = || {
        json_response(410, &json!({ "code": "session_expired", "message": "Playback session expired. Open the video again." }))
    };
    let Some((media_id, db_key, expires, page, mut source, remote, started)) = snapshot else {
        return Ok(expired());
    };
    if media_id as f64 != req.media_id || db_key != req.db_path || expires < now_ms() {
        return Ok(expired());
    }
    {
        let conn = crate::db::open_rw(&req.db_path).map_err(|e| e.to_string())?;
        if find_page(&conn, req.media_id).map_err(|e| e.message)? != page {
            return Ok(expired());
        }
    }
    let Some(remote) = remote else {
        return Ok(axum::response::Response::builder()
            .status(404)
            .body(axum::body::Body::empty())
            .expect("response"));
    };
    let range = req.range.as_deref();
    let is_root = req.resource_id == "root";
    let mut upstream = request_stream(&remote, &source.current.headers, range).await?;
    if is_root && [401, 403, 410].contains(&upstream.0.status().as_u16()) {
        drop(upstream);
        let fresh = resolve(&req.db_path, &page, true).await.map_err(|e| e.message)?;
        source = select_stream_quality(&fresh, source.quality)?;
        if let Ok(mut list) = sessions().lock() {
            if let Some(s) = list.get_mut(&req.session_id) {
                s.source = source.clone();
                s.set_resource("root", &source.current.url);
            }
        }
        upstream = request_stream(&source.current.url, &source.current.headers, range).await?;
    }
    if is_root && source.current.kind == "mp4" && !started && upstream.0.status().as_u16() == 404 {
        let alternatives: Vec<WebStream> = source
            .streams
            .iter()
            .filter(|s| {
                s.kind == "mp4"
                    && s.url != source.current.url
                    && s.width == source.current.width
                    && s.height == source.current.height
            })
            .take(3)
            .cloned()
            .collect();
        for alternative in alternatives {
            if upstream.0.status().as_u16() != 404 {
                break;
            }
            drop(upstream);
            upstream = request_stream(&alternative.url, &alternative.headers, range).await?;
            if [200, 206].contains(&upstream.0.status().as_u16()) {
                source.current = alternative.clone();
                if let Ok(mut list) = sessions().lock() {
                    if let Some(s) = list.get_mut(&req.session_id) {
                        s.source.current = alternative.clone();
                        s.set_resource("root", &alternative.url);
                    }
                }
            }
        }
    }
    let (response, url) = upstream;
    let status = response.status().as_u16();
    if status != 200 && status != 206 {
        let mapped = if [403, 404, 410, 416, 429].contains(&status) { status } else { 502 };
        let retry = if mapped == 429 {
            response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| parse_retry_after(v, now_ms() as f64 / 1000.0))
        } else {
            None
        };
        drop(response);
        let code = match mapped {
            429 => "rate_limited",
            410 => "session_expired",
            403 => "permission_denied",
            404 => "not_found",
            _ => "network_error",
        };
        let mut resp = json_response(mapped, &json!({ "code": code, "message": "The remote video stream is unavailable." }));
        if let Some(r) = retry {
            if let Ok(v) = axum::http::HeaderValue::from_str(&r.to_string()) {
                resp.headers_mut().insert("retry-after", v);
            }
        }
        return Ok(resp);
    }
    static M3U8: OnceLock<Regex> = OnceLock::new();
    static MPEGURL: OnceLock<Regex> = OnceLock::new();
    let ctype = response.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let manifest = re(r"(?i)mpegurl", &MPEGURL).is_match(&ctype)
        || re(r"(?i)\.m3u8(?:\?|$)", &M3U8).is_match(&url)
        || (is_root && source.current.kind == "hls");
    if manifest {
        let bytes = read_capped(response, 2 * 1024 * 1024)
            .await
            .map_err(|_| "HLS manifest is too large.".to_string())?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let media_id = media_id;
        let session_id = req.session_id.clone();
        let token = req.token.clone();
        let mut list = sessions().lock().map_err(|_| "session lock".to_string())?;
        let session = list.get_mut(&req.session_id).ok_or("Playback session expired.")?;
        let rewritten = rewrite_hls_manifest(&text, &url, |uri| {
            let id = match session.by_url.get(uri) {
                Some(id) => id.clone(),
                None => {
                    if session.by_id.len() > 10_000 {
                        return Err("Too many HLS resources.".into());
                    }
                    let id = secure_uuid();
                    session.set_resource(&id, uri);
                    id
                }
            };
            let mut params = url::form_urlencoded::Serializer::new(String::new());
            params.append_pair("session", &session_id).append_pair("resource", &id);
            if !token.is_empty() {
                params.append_pair("token", &token);
            }
            Ok(format!("/api/web-video/{media_id}/stream?{}", params.finish()))
        })?;
        drop(list);
        return Ok(axum::response::Response::builder()
            .status(200)
            .header("content-type", "application/vnd.apple.mpegurl; charset=utf-8")
            .header("cache-control", "no-store")
            .body(axum::body::Body::from(rewritten))
            .expect("response"));
    }
    if is_root {
        if let Ok(mut list) = sessions().lock() {
            if let Some(s) = list.get_mut(&req.session_id) {
                s.started = true;
            }
        }
    }
    let content_type = if is_root {
        "video/mp4".to_string()
    } else if ctype.is_empty() {
        "application/octet-stream".to_string()
    } else {
        ctype
    };
    let mut builder = axum::response::Response::builder()
        .status(status)
        .header("cache-control", "no-store")
        .header("content-type", content_type);
    for name in ["content-length", "content-range", "accept-ranges"] {
        if let Some(v) = response.headers().get(name).filter(|v| !v.is_empty()) {
            builder = builder.header(name, v.clone());
        }
    }
    Ok(builder.body(body_stream(response)).expect("response"))
}

// ---------------------------------------------------------------------------
// frames.ts
// ---------------------------------------------------------------------------

fn find_live_media(conn: &Connection, media_id: f64) -> Option<Value> {
    if !(media_id.is_finite() && media_id.fract() == 0.0) {
        return None;
    }
    media_repo::find_by_id(conn, media_id as i64).ok().flatten().filter(|m| !media_deleted(m))
}

/// `saveWebVideoFrame(db, mediaId, input)`: the API picks the destination and
/// checks marker ownership; the JPEG is re-encoded (≤ 640 / 360 px wide).
pub async fn save_web_video_frame(
    db_path: &str,
    media_id: f64,
    target: &str,
    mark_id: Option<f64>,
    image: &str,
    is_allowed_path: fn(&str) -> bool,
) -> Result<(), String> {
    let is_mark = target == "mark";
    let lib_dir = Path::new(db_path).parent().map(Path::to_path_buf).filter(|p| !p.as_os_str().is_empty());
    let media_path = {
        let conn = crate::db::open_rw(db_path).map_err(|e| e.to_string())?;
        let media = find_live_media(&conn, media_id)
            .filter(|m| m.get("path").and_then(Value::as_str).is_some_and(is_allowed_path));
        let (Some(_), Some(media)) = (&lib_dir, media) else {
            return Err("Web video not found.".into());
        };
        if is_mark {
            let mark = marks_repo::find_by_id(&conn, mark_id.unwrap_or(f64::NAN)).map_err(|e| e.to_string())?;
            let owned = mark.is_some_and(|m| {
                !truthy(m.get("deletedAt")) && m.get("mediaId").and_then(Value::as_f64) == Some(media_id)
            });
            if !owned {
                return Err("Marker does not belong to this video.".into());
            }
        }
        media.get("path").and_then(Value::as_str).unwrap_or("").to_string()
    };
    let lib_dir = lib_dir.unwrap_or_default();
    let file_name = if is_mark {
        format!("{}.jpg", num(mark_id.unwrap_or(0.0)))
    } else {
        format!("{}.jpg", num(media_id))
    };
    let destination =
        lib_dir.join("media").join("videos").join(if is_mark { "marks" } else { "thumbs" }).join(file_name);
    let encoded = image.strip_prefix("data:image/jpeg;base64,").unwrap_or("");
    let bytes = crate::services::image_create::decode_base64_forgiving(encoded);
    if bytes.len() > 2 * 1024 * 1024 || bytes.first() != Some(&0xff) || bytes.get(1) != Some(&0xd8) {
        return Err("Invalid JPEG frame.".into());
    }
    let width = if is_mark { 360 } else { 640 };
    let jpeg = tokio::task::spawn_blocking(move || encode_frame(&bytes, width))
        .await
        .map_err(|e| e.to_string())??;
    let assert_current = || -> Result<(), String> {
        let conn = crate::db::open_rw(db_path).map_err(|e| e.to_string())?;
        let current = find_live_media(&conn, media_id);
        if current.and_then(|m| m.get("path").and_then(Value::as_str).map(str::to_string)).as_deref()
            != Some(media_path.as_str())
        {
            return Err("Web video not found.".into());
        }
        if is_mark
            && marks_repo::find_by_id_and_media_id(&conn, mark_id.unwrap_or(f64::NAN), media_id)
                .map_err(|e| e.to_string())?
                .is_none()
        {
            return Err("Marker does not belong to this video.".into());
        }
        Ok(())
    };
    let temporary = PathBuf::from(format!("{}.{}.tmp", destination.display(), secure_uuid()));
    assert_current()?;
    if let Some(dir) = destination.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
    }
    let result = async {
        write_new_file(&temporary, &jpeg, false).await?;
        assert_current()?;
        tokio::fs::rename(&temporary, &destination).await.map_err(|e| e.to_string())
    }
    .await;
    let _ = tokio::fs::remove_file(&temporary).await;
    result
}

/// sharp `resize({ width, withoutEnlargement: true }).jpeg({ quality: 85 })`
/// with `limitInputPixels: 16_777_216`.
fn encode_frame(bytes: &[u8], width: u32) -> Result<Vec<u8>, String> {
    let (w, h) = image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Jpeg)
        .into_dimensions()
        .map_err(|e| e.to_string())?;
    if (w as u64) * (h as u64) > 16_777_216 {
        return Err("Input image exceeds pixel limit".into());
    }
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg).map_err(|e| e.to_string())?;
    let img = if w > width {
        let nh = ((h as f64) * (width as f64) / (w as f64)).round().max(1.0) as u32;
        img.resize_exact(width, nh, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&img.to_rgb8())
        .map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_urls() {
        assert_eq!(
            normalize_web_video_url("https://example.com/watch?v=1&utm_source=x#t=3").as_deref(),
            Some("https://example.com/watch?v=1")
        );
        assert_eq!(
            normalize_web_video_url("https://example.com/watch?utm_source=x").as_deref(),
            Some("https://example.com/watch")
        );
        assert_eq!(
            normalize_web_video_url(" https://Example.com/a b?q=a%20b ").as_deref(),
            Some("https://example.com/a%20b?q=a%20b")
        );
        assert_eq!(
            normalize_web_video_url("https://example.com/w?q=a%20b&fbclid=1").as_deref(),
            Some("https://example.com/w?q=a+b")
        );
        assert!(normalize_web_video_url("http://example.com/").is_none());
        assert!(normalize_web_video_url("https://user@example.com/").is_none());
        assert!(normalize_web_video_url("https://example.com:8443/").is_none());
        assert!(normalize_web_video_url("https://localhost/").is_none());
        assert!(normalize_web_video_url("https://box.local/").is_none());
        assert!(normalize_web_video_url("https://10.0.0.1/").is_none());
        assert!(normalize_web_video_url("https://example.com/\n").is_none());
    }

    #[test]
    fn canonicalizes_xhamster() {
        for input in [
            "https://de.xhamster.com/videos/some-title-xh1AbC2?utm=1",
            "https://xhamster2.com/embed/xh1AbC2",
            "https://m.xhamster.desi/movies/xh1AbC2/whatever.html",
        ] {
            assert_eq!(
                normalize_web_video_url(input).as_deref(),
                Some("https://xhamster.com/videos/video-xh1AbC2"),
                "{input}"
            );
        }
    }

    #[test]
    fn public_addresses() {
        for ip in ["8.8.8.8", "1.1.1.1", "2606:4700::1111"] {
            assert!(is_public_address(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.20.0.1",
            "192.168.1.1",
            "169.254.1.1",
            "100.64.0.1",
            "224.0.0.1",
            "240.0.0.1",
            "0.0.0.0",
            "::1",
            "fe80::1",
            "fc00::1",
            "::ffff:8.8.8.8",
            "2001:db8::1",
            "2002::1",
            "2001::1",
            "3fff::1",
        ] {
            assert!(!is_public_address(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn parses_extraction() {
        let raw = json!({
            "_type": "playlist", "extractor": "generic",
            "entries": [{
                "title": "Clip", "duration": 12.6,
                "thumbnails": [{"url": "https://cdn.example.com/a.jpg"}, {"url": "http://cdn.example.com/b.jpg"}],
                "http_headers": {"User-Agent": "UA", "Cookie": "secret", "Referer": ""},
                "formats": [
                    {"url": "https://cdn.example.com/low.mp4", "ext": "mp4", "protocol": "https", "height": 360, "width": 640, "vcodec": "vp9"},
                    {"url": "https://cdn.example.com/hi.mp4", "ext": "mp4", "height": 720, "width": 1280, "vcodec": "avc1"},
                    {"url": "https://cdn.example.com/m.m3u8", "ext": "mp4", "protocol": "m3u8_native", "height": 480, "manifest_url": "https://cdn.example.com/master.m3u8"},
                    {"url": "https://cdn.example.com/drm.mp4", "ext": "mp4", "has_drm": true},
                    {"url": "https://10.0.0.1/x.mp4", "ext": "mp4"},
                    {"url": "https://cdn.example.com/audio.mp4", "ext": "mp4", "vcodec": "none"}
                ]
            }]
        });
        let e = parse_extraction(raw, "https://example.com/page").unwrap();
        let urls: Vec<&str> = e.streams.iter().map(|s| s.url.as_str()).collect();
        assert_eq!(urls, ["https://cdn.example.com/hi.mp4", "https://cdn.example.com/m.m3u8", "https://cdn.example.com/low.mp4"]);
        assert_eq!(e.qualities, [720.0, 480.0, 360.0]);
        assert_eq!(e.duration, 12.6);
        assert_eq!(e.thumbnail.as_deref(), Some("https://cdn.example.com/a.jpg"));
        assert_eq!(
            e.current.headers,
            vec![("user-agent".to_string(), "UA".to_string()), ("referer".to_string(), "https://example.com/page".to_string())]
        );
        let hls = select_stream_quality(&e, Some(480.0)).unwrap();
        assert!(!hls.adaptive);
        assert_eq!(hls.current.url, "https://cdn.example.com/m.m3u8");
        assert!(select_stream_quality(&e, Some(1080.0)).is_err());
        let playlist = json!({"_type": "playlist", "extractor": "youtube", "entries": [{}]});
        assert_eq!(
            parse_extraction(playlist, "https://example.com/").unwrap_err(),
            "Import a single video page, rather than a playlist or channel."
        );
        assert!(parse_extraction(json!({"title": "x", "formats": [{"url": "https://a.example.com/a.webm", "ext": "webm"}]}), "https://example.com/").is_err());
        assert!(parse_extraction(json!({"title": "x", "formats": [{"url": "https://a.example.com/a.mp4", "ext": null}]}), "https://example.com/").is_err());
    }

    #[test]
    fn rewrites_hls() {
        let text = "#EXTM3U\r\n#EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"\r\nseg1.ts\r\n\r\nhttps://other.example.com/seg2.ts";
        let mut seen = Vec::new();
        let out = rewrite_hls_manifest(text, "https://cdn.example.com/v/index.m3u8", |u| {
            seen.push(u.to_string());
            Ok(format!("/p/{}", seen.len()))
        })
        .unwrap();
        assert_eq!(out, "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"/p/1\"\n/p/2\n\n/p/3");
        assert_eq!(seen[1], "https://cdn.example.com/v/seg1.ts");
        assert!(rewrite_hls_manifest("nope", "https://cdn.example.com/", |_| Ok(String::new())).is_err());
        assert!(rewrite_hls_manifest("#EXTM3U\nhttp://cdn.example.com/a.ts", "https://cdn.example.com/", |_| Ok(String::new())).is_err());
    }

    #[test]
    fn parses_html5_player() {
        let html = r#"<html><head><title> Page &amp; Title </title><!-- <video src="x.mp4"> --></head>
            <body><script>var s = "<video>";</script>
            <video poster="/p.jpg"><source src="/v/a.webm" type="video/webm"><source src="/v/b.mp4" type="video/mp4; codecs=avc1"><source src="/v/c.m3u8"></video></body></html>"#;
        let v = parse_html5_video(html, "https://example.com/watch").unwrap();
        assert_eq!(v["title"], "Page & Title");
        assert_eq!(v["thumbnail"], "https://example.com/p.jpg");
        assert_eq!(
            v["formats"],
            json!([
                {"url": "https://example.com/v/b.mp4", "ext": "mp4", "protocol": "https"},
                {"url": "https://example.com/v/c.m3u8", "ext": "mp4", "protocol": "m3u8_native"}
            ])
        );
        assert!(parse_html5_video("<video src='a.mp4'></video><video src='b.mp4'></video>", "https://example.com/").is_none());
        let titled = parse_html5_video("<video title='T' src='a.mp4'></video>", "https://example.com/").unwrap();
        assert_eq!(titled["title"], "T");
        assert_eq!(titled["http_headers"]["Referer"], "https://example.com/");
        let host = parse_html5_video("<video src='https://cdn.example.org/a.mp4'></video>", "https://example.com/x").unwrap();
        assert_eq!(host["title"], "example.com");
    }

    #[test]
    fn classifies_failures_and_retry_after() {
        assert_eq!(classify_yt_dlp_failure(false, "ERROR: HTTP Error 429: Too Many").code, Some("rate_limited"));
        assert_eq!(classify_yt_dlp_failure(false, "HTTP Error 403: Forbidden").code, Some("permission_denied"));
        assert_eq!(classify_yt_dlp_failure(true, "").code, Some("network_error"));
        assert_eq!(classify_yt_dlp_failure(false, "Read timed out").code, Some("network_error"));
        assert_eq!(classify_yt_dlp_failure(false, "Unsupported URL").code, Some("extraction_failed"));
        assert_eq!(parse_retry_after("12.2", 0.0), Some(13));
        assert_eq!(parse_retry_after("Sun, 06 Nov 1994 08:49:37 GMT", 784_111_770.0), Some(7));
        assert_eq!(parse_retry_after("soon", 0.0), None);
    }

    #[test]
    fn secure_uuid_shape() {
        let a = secure_uuid();
        let b = secure_uuid();
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        assert_eq!(&a[14..15], "4");
    }
}
