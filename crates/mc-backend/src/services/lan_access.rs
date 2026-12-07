//! Port of the process-level LAN state of `app/server/lanAccess.ts`
//! (`lanEnabled` / `envLocked`, `getBindHost`) plus the origin gate of
//! `app/server/constants.ts` (`isAllowedOrigin`, `isAllowedHostHeader`,
//! `createCorsMiddleware`), the LAN Host policy of `app/server/allowedHosts.ts`
//! (DNS-rebinding guard), and the
//! listener-restart hook (`serverDeps.restartListener`) the HTTP serve loop in
//! `main` waits on.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::OnceLock;

use axum::body::Body;
use axum::extract::Request;
use axum::http::{HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;
use tokio::sync::Notify;

/// `let lanEnabled = true` (module default before `initLanAccess`).
static LAN_ENABLED: AtomicBool = AtomicBool::new(true);
static ENV_LOCKED: AtomicBool = AtomicBool::new(false);
/// Port the live listener is bound to (0 until the first bind).
static LISTEN_PORT: AtomicU16 = AtomicU16::new(0);

fn rebind_notify() -> &'static Notify {
    static N: OnceLock<Notify> = OnceLock::new();
    N.get_or_init(Notify::new)
}

/// `readEnvLanAccess()`: `None` when unset/empty, else membership in
/// `['1','true','yes','on']`.
pub fn env_lan_access() -> Option<bool> {
    match std::env::var("MEDIA_CHIPS_ALLOW_LAN") {
        Ok(v) if !v.is_empty() => Some(["1", "true", "yes", "on"].contains(&v.to_lowercase().as_str())),
        _ => None,
    }
}

/// `isLanAccessEnabled()`.
pub fn is_enabled() -> bool {
    LAN_ENABLED.load(Ordering::SeqCst)
}

pub fn set_enabled(enabled: bool) {
    LAN_ENABLED.store(enabled, Ordering::SeqCst);
}

/// `isLanAccessEnvLocked()`.
pub fn is_env_locked() -> bool {
    ENV_LOCKED.load(Ordering::SeqCst)
}

/// Boot outside host mode: Node's module defaults, with the env override that
/// `initLanAccess` would apply first.
pub fn init_standalone() {
    if let Some(v) = env_lan_access() {
        set_enabled(v);
        ENV_LOCKED.store(true, Ordering::SeqCst);
    }
}

/// `initLanAccess` result in host mode.
pub fn init(enabled: bool, env_locked: bool) {
    set_enabled(enabled);
    ENV_LOCKED.store(env_locked, Ordering::SeqCst);
}

/// `getBindHost()`: `0.0.0.0` with LAN access, loopback without.
pub fn bind_host() -> IpAddr {
    if is_enabled() {
        IpAddr::V4(Ipv4Addr::UNSPECIFIED)
    } else {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    }
}

/// `serverDeps.restartListener()`: asks the serve loop to close the current
/// listener and bind again (new host / port from the config).
pub fn request_rebind() {
    rebind_notify().notify_one();
}

pub async fn rebind_requested() {
    rebind_notify().notified().await;
}

pub fn set_listen_port(port: u16) {
    LISTEN_PORT.store(port, Ordering::SeqCst);
}

pub fn listen_port() -> Option<u16> {
    match LISTEN_PORT.load(Ordering::SeqCst) {
        0 => None,
        p => Some(p),
    }
}

/// `isPrivateIpv4(hostname)` — the three regexes, on the URL hostname.
fn is_private_ipv4(hostname: &str) -> bool {
    if hostname.starts_with("10.") || hostname.starts_with("192.168.") {
        return true;
    }
    // /^172\.(1[6-9]|2\d|3[0-1])\./
    let Some(rest) = hostname.strip_prefix("172.") else { return false };
    let b = rest.as_bytes();
    if b.len() < 3 || b[2] != b'.' {
        return false;
    }
    matches!((b[0], b[1]), (b'1', b'6'..=b'9') | (b'2', b'0'..=b'9') | (b'3', b'0'..=b'1'))
}

// ---------------------------------------------------------------------------
// Host header policy for LAN mode — port of `app/server/allowedHosts.ts`.
//
// A DNS-rebinding attack needs a DNS name the attacker controls that later
// resolves to this server, so the browser keeps sending that name as Host.
// Anything a hostile page cannot register is safe to accept: IP literals,
// single-label names and private suffixes, this machine's own hostname,
// MEDIA_CHIPS_PUBLIC_HOST and the names listed in MEDIA_CHIPS_ALLOWED_HOSTS.
// ---------------------------------------------------------------------------

const PRIVATE_SUFFIXES: [&str; 5] = [".local", ".lan", ".home.arpa", ".internal", ".localhost"];

/// `ALLOWED_HOSTS_ENV`.
pub const ALLOWED_HOSTS_ENV: &str = "MEDIA_CHIPS_ALLOWED_HOSTS";
const PUBLIC_HOST_ENV: &str = "MEDIA_CHIPS_PUBLIC_HOST";

/// `LanHostPolicyOptions`: `None` fields fall back to the environment / OS.
#[derive(Default, Clone)]
pub struct LanHostPolicy {
    /// Raw MEDIA_CHIPS_ALLOWED_HOSTS value: comma/space separated, `*.example.com` and `*` supported.
    pub allowed_hosts_env: Option<String>,
    /// Raw MEDIA_CHIPS_PUBLIC_HOST value.
    pub public_host_env: Option<String>,
    pub machine_hostname: Option<String>,
}

impl LanHostPolicy {
    fn allowed_hosts_raw(&self) -> String {
        match &self.allowed_hosts_env {
            Some(v) => v.clone(),
            None => std::env::var(ALLOWED_HOSTS_ENV).unwrap_or_default(),
        }
    }

    fn public_host_raw(&self) -> String {
        match &self.public_host_env {
            Some(v) => v.clone(),
            None => std::env::var(PUBLIC_HOST_ENV).unwrap_or_default(),
        }
    }

    fn machine_hostname_raw(&self) -> String {
        match &self.machine_hostname {
            Some(v) => v.clone(),
            None => machine_hostname().to_string(),
        }
    }
}

/// `os.hostname()`, resolved once: the `hostname` command keeps the real case
/// (unlike `%COMPUTERNAME%`, which is upper-cased and truncated to 15 chars).
fn machine_hostname() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        if let Ok(o) = std::process::Command::new("hostname").output() {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if o.status.success() && !s.is_empty() {
                return s;
            }
        }
        std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default()
    })
}

/// `normalizeHostname(value)`: strip scheme, path, port and brackets, lower-case:
/// `"https://Media.Example.com:443/x"` -> `"media.example.com"`.
pub fn normalize_hostname(value: &str) -> String {
    static SCHEME: OnceLock<regex::Regex> = OnceLock::new();
    let mut host = crate::paths::js_trim(value).to_lowercase();
    if host.is_empty() {
        return host;
    }
    let scheme = SCHEME.get_or_init(|| regex::Regex::new(r"^[a-z][a-z0-9+.-]*://").expect("valid scheme regex"));
    if let Some(m) = scheme.find(&host) {
        host = host[m.end()..].to_string();
    }
    if let Some(i) = host.find(['/', '?', '#']) {
        host.truncate(i);
    }
    if host.starts_with('[') {
        return match host.find(']') {
            Some(end) if end > 0 => host[1..end].to_string(),
            _ => String::new(),
        };
    }
    // Bare IPv6 without brackets has several colons; leave it whole.
    if host.matches(':').count() > 1 {
        return host;
    }
    let mut out = host.split(':').next().unwrap_or("").to_string();
    if out.ends_with('.') {
        out.pop();
    }
    out
}

/// `parseAllowedHosts(raw)`.
pub fn parse_allowed_hosts(raw: &str) -> Vec<String> {
    raw.split(|c: char| c == ',' || crate::paths::is_js_whitespace(c))
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            let trimmed = crate::paths::js_trim(entry).to_lowercase();
            if trimmed == "*" {
                "*".to_string()
            } else if let Some(rest) = trimmed.strip_prefix("*.") {
                format!("*.{}", normalize_hostname(rest))
            } else {
                normalize_hostname(&trimmed)
            }
        })
        .filter(|entry| !entry.is_empty())
        .collect()
}

fn matches_allowed_entry(hostname: &str, entry: &str) -> bool {
    if entry == "*" {
        return true;
    }
    if let Some(rest) = entry.strip_prefix('*') {
        if rest.starts_with('.') {
            return hostname.ends_with(rest) && hostname.len() > rest.len();
        }
    }
    hostname == entry
}

/// `net.isIP(hostname) !== 0` (IPv6 zone ids such as `fe80::1%eth0` included).
fn is_ip_literal(hostname: &str) -> bool {
    if hostname.parse::<IpAddr>().is_ok() {
        return true;
    }
    match hostname.split_once('%') {
        Some((addr, zone)) if !zone.is_empty() => addr.parse::<std::net::Ipv6Addr>().is_ok(),
        _ => false,
    }
}

/// `isLanHostAllowed(rawHostname, options)`: whether a Host header hostname may
/// reach the server while it listens on the LAN.
pub fn is_lan_host_allowed(raw_hostname: &str, policy: &LanHostPolicy) -> bool {
    let hostname = normalize_hostname(raw_hostname);
    if hostname.is_empty() {
        return false;
    }
    if is_ip_literal(&hostname) || !hostname.contains('.') {
        return true;
    }
    if PRIVATE_SUFFIXES.iter().any(|suffix| hostname.ends_with(suffix)) {
        return true;
    }
    let machine = normalize_hostname(&policy.machine_hostname_raw());
    if !machine.is_empty() && (hostname == machine || hostname == format!("{machine}.local")) {
        return true;
    }
    let public_host = normalize_hostname(&policy.public_host_raw());
    if !public_host.is_empty() && hostname == public_host {
        return true;
    }
    parse_allowed_hosts(&policy.allowed_hosts_raw())
        .iter()
        .any(|entry| matches_allowed_entry(&hostname, entry))
}

/// `isExplicitlyAllowedHost(rawHostname, options)`: names from
/// MEDIA_CHIPS_ALLOWED_HOSTS / MEDIA_CHIPS_PUBLIC_HOST, which also count as
/// trusted browser origins (never the `*` wildcard).
pub fn is_explicitly_allowed_host(raw_hostname: &str, policy: &LanHostPolicy) -> bool {
    let hostname = normalize_hostname(raw_hostname);
    if hostname.is_empty() {
        return false;
    }
    let public_host = normalize_hostname(&policy.public_host_raw());
    if !public_host.is_empty() && hostname == public_host {
        return true;
    }
    parse_allowed_hosts(&policy.allowed_hosts_raw())
        .iter()
        .any(|entry| entry != "*" && matches_allowed_entry(&hostname, entry))
}

fn is_loopback_host(hostname: &str) -> bool {
    ["localhost", "127.0.0.1", "::1"].contains(&hostname)
}

/// `hostnameFromHostHeader(host)`: `"localhost:3000"` -> `"localhost"`,
/// `"[::1]:3000"` -> `"::1"`.
fn hostname_from_host_header(host: &str) -> String {
    let value = crate::paths::js_trim(host).to_lowercase();
    if value.starts_with('[') {
        return match value.find(']') {
            Some(end) if end > 0 => value[1..end].to_string(),
            _ => String::new(),
        };
    }
    value.split(':').next().unwrap_or("").to_string()
}

/// `isAllowedHostHeader(host)` with explicit LAN state and policy. A missing Host
/// is a bare HTTP/1.0 or in-process caller; a browser always sends one.
pub fn is_allowed_host_header_with(host: Option<&str>, lan_enabled: bool, policy: &LanHostPolicy) -> bool {
    let host = match host {
        None => return true,
        Some(h) if h.is_empty() => return true,
        Some(h) => h,
    };
    let hostname = hostname_from_host_header(host);
    if is_loopback_host(&hostname) {
        return true;
    }
    lan_enabled && is_lan_host_allowed(&hostname, policy)
}

/// `isAllowedHostHeader(host)` — the DNS-rebinding guard. With LAN access off
/// every legitimate request names a loopback host; with LAN on only names an
/// attacker cannot own pass.
pub fn is_allowed_host_header(host: Option<&str>) -> bool {
    is_allowed_host_header_with(host, is_enabled(), &LanHostPolicy::default())
}

/// `isAllowedOrigin(origin, requestHost)` with explicit LAN state and policy.
/// The hostname is the WHATWG one (`new URL`): lowercase, IPv4 canonicalised,
/// IPv6 kept in brackets (so `[::1]` is NOT in the loopback list, exactly like
/// Node). `request_host` (the Host header) lets a same-origin page through as
/// long as that Host itself passes the rebinding guard.
pub fn is_allowed_origin_with(
    origin: Option<&str>,
    request_host: Option<&str>,
    lan_enabled: bool,
    policy: &LanHostPolicy,
) -> bool {
    let origin = match origin {
        None => return true,
        Some(o) if o.is_empty() => return true,
        Some(o) => o,
    };
    let Ok(parsed) = url::Url::parse(origin) else { return false };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    let hostname = parsed.host_str().unwrap_or("").to_lowercase();
    if is_loopback_host(&hostname) {
        return true;
    }
    if !lan_enabled {
        return false;
    }
    if is_private_ipv4(&hostname) || is_explicitly_allowed_host(&hostname, policy) {
        return true;
    }
    let host = request_host.map(|h| crate::paths::js_trim(h).to_lowercase()).unwrap_or_default();
    if host.is_empty() {
        return false;
    }
    // WHATWG `url.host`: hostname plus the port when it is not the scheme default.
    let origin_host = match parsed.port() {
        Some(p) => format!("{hostname}:{p}"),
        None => hostname,
    };
    origin_host == host && is_allowed_host_header_with(Some(&host), lan_enabled, policy)
}

/// `isAllowedOrigin(origin, requestHost)`.
pub fn is_allowed_origin(origin: Option<&str>, request_host: Option<&str>) -> bool {
    is_allowed_origin_with(origin, request_host, is_enabled(), &LanHostPolicy::default())
}

/// `createCorsMiddleware()` — the first middleware of the Express app (so it
/// also gates `/watcher` and `/moving` upgrades and the SPA). `/api/get-file`
/// additionally runs `applyCorsHeaders`, which answers an Origin-less request
/// with `Access-Control-Allow-Origin: *`.
pub async fn cors_gate(req: Request, next: Next) -> Response {
    // Node reads `req.headers.host` / `req.headers.origin`: the first header.
    let host = req
        .headers()
        .get(axum::http::header::HOST)
        .map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned());
    if !is_allowed_host_header(host.as_deref()) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "Host is not allowed",
                "hint": format!("Add this host name to {ALLOWED_HOSTS_ENV} to open MediaChips through it."),
            })),
        )
            .into_response();
    }
    let origin = req
        .headers()
        .get(axum::http::header::ORIGIN)
        .map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned());
    if !is_allowed_origin(origin.as_deref(), host.as_deref()) {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "Origin is not allowed" }))).into_response();
    }
    let is_options = req.method() == Method::OPTIONS;
    let get_file = matches!(*req.method(), Method::GET | Method::HEAD | Method::POST)
        && {
            let p = req.uri().path();
            let p = p.strip_suffix('/').unwrap_or(p);
            p.eq_ignore_ascii_case("/api/get-file")
        };

    let mut res = if is_options {
        // `res.sendStatus(200)`.
        let mut r = Response::new(Body::from("OK"));
        r.headers_mut()
            .insert(axum::http::header::CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
        r
    } else {
        next.run(req).await
    };

    let h = res.headers_mut();
    match origin.as_deref() {
        Some(o) if !o.is_empty() => {
            if let Ok(v) = HeaderValue::from_str(o) {
                h.insert("access-control-allow-origin", v);
                h.insert("vary", HeaderValue::from_static("Origin"));
            }
        }
        _ => {
            if get_file && !is_options {
                h.insert("access-control-allow-origin", HeaderValue::from_static("*"));
            }
        }
    }
    h.insert(
        "access-control-allow-methods",
        HeaderValue::from_static("GET, POST, PUT, DELETE, OPTIONS, PATCH"),
    );
    h.insert(
        "access-control-allow-headers",
        HeaderValue::from_static(
            "Origin, X-Requested-With, Content-Type, Accept, Authorization, Content-Disposition, Range, X-MediaChips-Client",
        ),
    );
    h.insert("access-control-allow-credentials", HeaderValue::from_static("true"));
    h.insert(
        "access-control-expose-headers",
        HeaderValue::from_static("Content-Disposition, Content-Range, Accept-Ranges, Content-Length"),
    );
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_ipv4() {
        for h in ["10.0.0.1", "192.168.1.2", "172.16.0.1", "172.31.9.9", "172.20.1.1"] {
            assert!(is_private_ipv4(h), "{h}");
        }
        for h in ["172.15.0.1", "172.32.0.1", "172.1.0.1", "11.0.0.1", "192.169.0.1"] {
            assert!(!is_private_ipv4(h), "{h}");
        }
    }

    fn none() -> LanHostPolicy {
        LanHostPolicy {
            allowed_hosts_env: Some(String::new()),
            public_host_env: Some(String::new()),
            machine_hostname: Some("studio".into()),
        }
    }

    fn with_allowed(allowed: &str) -> LanHostPolicy {
        LanHostPolicy { allowed_hosts_env: Some(allowed.into()), ..none() }
    }

    #[test]
    fn origins() {
        for lan in [true, false] {
            let o = |origin: Option<&str>| is_allowed_origin_with(origin, None, lan, &none());
            assert!(o(None));
            assert!(o(Some("")));
            assert!(o(Some("http://LOCALHOST:5173")));
            assert!(o(Some("http://127.0.0.1")));
            assert!(!o(Some("http://[::1]:3000")));
            assert!(!o(Some("ftp://localhost")));
            assert!(!o(Some("null")));
            assert!(!o(Some("https://evil.com")));
        }
        assert!(is_allowed_origin_with(Some("http://192.168.1.5:12321"), None, true, &none()));
        assert!(!is_allowed_origin_with(Some("http://192.168.1.5:12321"), None, false, &none()));
    }

    #[test]
    fn normalize_hostname_cases() {
        for (input, expected) in [
            ("https://Media.Example.com:443/path", "media.example.com"),
            ("nas.local:12321", "nas.local"),
            ("[fd00::1]:12321", "fd00::1"),
            ("fd00::1", "fd00::1"),
            ("example.com.", "example.com"),
            ("", ""),
        ] {
            assert_eq!(normalize_hostname(input), expected, "{input}");
        }
    }

    #[test]
    fn lan_host_accepts_ip_literals() {
        for host in ["192.168.1.20", "10.0.0.2", "100.101.102.103", "203.0.113.7", "fd00::1", "fe80::1", "fe80::1%eth0"] {
            assert!(is_lan_host_allowed(host, &none()), "{host}");
        }
    }

    #[test]
    fn lan_host_accepts_local_names() {
        for host in ["nas", "mediachips", "nas.local", "media.lan", "box.home.arpa", "srv.internal", "app.localhost"] {
            assert!(is_lan_host_allowed(host, &none()), "{host}");
        }
    }

    #[test]
    fn lan_host_accepts_machine_hostname_and_local_form() {
        let machine = LanHostPolicy { machine_hostname: Some("studio.corp.example".into()), ..none() };
        assert!(is_lan_host_allowed("studio.corp.example", &machine));
        assert!(is_lan_host_allowed("studio.local", &none()));
    }

    #[test]
    fn lan_host_rejects_public_dns_names() {
        for host in ["evil.example", "rebind.attacker.com", "127.0.0.1.nip.io", "local.evil.com"] {
            assert!(!is_lan_host_allowed(host, &none()), "{host}");
        }
        assert!(!is_lan_host_allowed("", &none()));
    }

    #[test]
    fn lan_host_allowed_hosts_env_with_wildcards() {
        let p = with_allowed("media.example.com, *.home.example.org");
        assert!(is_lan_host_allowed("media.example.com", &p));
        assert!(is_lan_host_allowed("tv.home.example.org", &p));
        assert!(!is_lan_host_allowed("home.example.org", &p));
        assert!(!is_lan_host_allowed("other.example.com", &p));
        assert!(is_lan_host_allowed("anything.example", &with_allowed("*")));
    }

    #[test]
    fn lan_host_public_host_given_as_url() {
        let p = LanHostPolicy { public_host_env: Some("https://nas.example.net:8443/".into()), ..none() };
        assert!(is_lan_host_allowed("nas.example.net", &p));
    }

    #[test]
    fn explicitly_allowed_never_wildcard() {
        assert!(is_explicitly_allowed_host("media.example.com", &with_allowed("media.example.com")));
        assert!(!is_explicitly_allowed_host("evil.example", &with_allowed("*")));
        assert!(!is_explicitly_allowed_host("nas.local", &none()));
    }

    #[test]
    fn parse_allowed_hosts_splits_and_normalizes() {
        assert_eq!(
            parse_allowed_hosts(" Media.Example.com:443 , *.Home.Org\nhttps://x.dev/ "),
            vec!["media.example.com", "*.home.org", "x.dev"]
        );
    }

    #[test]
    fn host_header_with_lan_on() {
        let h = |host: &str| is_allowed_host_header_with(Some(host), true, &none());
        assert!(!h("rebind.attacker.example:12321"));
        for host in ["192.168.1.20:12321", "nas.local:12321", "nas:12321", "[fd00::5]:12321", "localhost:12321"] {
            assert!(h(host), "{host}");
        }
        assert!(is_allowed_host_header_with(None, true, &none()));
        let proxy = with_allowed("media.example.com");
        assert!(is_allowed_host_header_with(Some("media.example.com"), true, &proxy));
        assert!(is_allowed_origin_with(Some("https://media.example.com"), Some("media.example.com"), true, &proxy));
    }

    #[test]
    fn same_origin_page_by_local_name() {
        assert!(is_allowed_origin_with(Some("http://nas.local:12321"), Some("nas.local:12321"), true, &none()));
        assert!(is_allowed_origin_with(Some("http://[fd00::5]:12321"), Some("[fd00::5]:12321"), true, &none()));
        assert!(!is_allowed_origin_with(
            Some("http://rebind.attacker.example:12321"),
            Some("rebind.attacker.example:12321"),
            true,
            &none()
        ));
        assert!(!is_allowed_origin_with(Some("https://evil.example"), Some("192.168.1.20:12321"), true, &none()));
    }

    #[test]
    fn host_header_with_lan_off() {
        let h = |host: &str| is_allowed_host_header_with(Some(host), false, &none());
        assert!(h("127.0.0.1:12321"));
        assert!(h("localhost:3000"));
        assert!(h("[::1]:3000"));
        assert!(!h("192.168.1.20:12321"));
        assert!(!h("nas.local:12321"));
        assert!(!h("evil.example:3000"));
        let proxy = with_allowed("media.example.com");
        assert!(!is_allowed_origin_with(Some("https://media.example.com"), Some("media.example.com"), false, &proxy));
    }

    /// A rebound public Host is refused (LAN on or off) with the 403 hint body.
    #[tokio::test]
    async fn gate_refuses_rebound_host_with_hint() {
        use tower::ServiceExt;
        let app = axum::Router::new()
            .route("/api/config", axum::routing::get(|| async { "{}" }))
            .layer(axum::middleware::from_fn(cors_gate));
        let req = axum::http::Request::builder()
            .uri("/api/config")
            .header("host", "rebind.attacker.example:12321")
            .body(Body::empty())
            .unwrap();
        let res = app.oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN);
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["error"], "Host is not allowed");
        assert_eq!(v["hint"], "Add this host name to MEDIA_CHIPS_ALLOWED_HOSTS to open MediaChips through it.");
    }

    /// Every SPA request carries `X-MediaChips-Client`; the Tauri page
    /// (`http://localhost:<port>`) calls the API on `127.0.0.1`, so a preflight
    /// that omits it blocks `/api/config` and the app never leaves "Reconnecting…".
    #[tokio::test]
    async fn preflight_allows_the_spa_client_header() {
        use tower::ServiceExt;
        let app = axum::Router::new()
            .route("/api/config", axum::routing::get(|| async { "{}" }))
            .layer(axum::middleware::from_fn(cors_gate));
        let req = axum::http::Request::builder()
            .method(Method::OPTIONS)
            .uri("/api/config")
            .header("origin", "http://localhost:12321")
            .header("access-control-request-method", "GET")
            .header("access-control-request-headers", "x-mediachips-client")
            .body(Body::empty())
            .unwrap();
        let res = app.oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let h = res.headers();
        assert_eq!(h.get("access-control-allow-origin").unwrap(), "http://localhost:12321");
        let allowed = h.get("access-control-allow-headers").unwrap().to_str().unwrap().to_ascii_lowercase();
        for name in ["x-mediachips-client", "range", "authorization", "content-type"] {
            assert!(allowed.split(", ").any(|v| v == name), "{name} missing from {allowed}");
        }
        let exposed = h.get("access-control-expose-headers").unwrap().to_str().unwrap();
        assert!(exposed.contains("Content-Range") && exposed.contains("Accept-Ranges"));
    }
}
