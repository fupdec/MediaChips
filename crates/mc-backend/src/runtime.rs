//! Live-app wiring ("cableado").
//!
//! The migration ports every endpoint behind an explicit `?path=<db.sqlite>`
//! query param so the Rust crate can run side by side with the Node backend and
//! be exercised against synthetic libraries. The real Vue frontend, however,
//! never sends `?path=`: like the Node backend, it assumes the server already
//! knows its one *active* library (resolved at boot — see
//! `app/server/serverConfig.ts` / `database.ts`).
//!
//! This module bridges that gap so the frontend can drive the Rust backend:
//!   * a process-global "active library" path (set from `MC_DB_PATH` at boot,
//!     and updatable at runtime by a future switch-database endpoint);
//!   * an axum middleware that rewrites incoming `/api/` requests to carry the
//!     active `path` (when absent) plus the `confirm=1` write-gate token (the
//!     frontend is the trusted driver), so the per-request handlers work
//!     unchanged. It runs *before* the auth gate, which also reads `?path=`.

use std::sync::RwLock;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::Request;
use axum::http::Uri;
use axum::middleware::Next;
use axum::response::Response;

/// The one database the frontend talks to, as an absolute `…/<id>/db.sqlite`
/// path. `None` until set (then the injector is a no-op and gated routes 500
/// with "missing library path", exactly as before the cableado).
static ACTIVE_DB: RwLock<Option<String>> = RwLock::new(None);

/// Seed the active library from the `MC_DB_PATH` environment variable at
/// startup. A blank / unset value leaves the backend in its side-by-side
/// migration mode (handlers still require an explicit `?path=`).
pub fn init_active_db_from_env() {
    if let Ok(raw) = std::env::var("MC_DB_PATH") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            set_active_db(trimmed.to_string());
            tracing::info!("active library set from MC_DB_PATH: {trimmed}");
        }
    }
}

/// Replace the active library path (used by `init_active_db_from_env` and, in
/// future, a switch-database endpoint).
pub fn set_active_db(path: String) {
    if let Ok(mut guard) = ACTIVE_DB.write() {
        *guard = Some(path);
    }
}

/// The current active library path, if one is bound.
pub fn active_db() -> Option<String> {
    ACTIVE_DB.read().ok().and_then(|guard| guard.clone())
}

/// Routes whose `?path=` is a user value (a remote folder or media path), not
/// the library: they read the active library themselves, so nothing is
/// injected and the auth gate uses the bound library.
pub fn query_path_is_user_data(path: &str) -> bool {
    path.starts_with("/api/nas/")
}

/// Percent-encode a query-parameter *value* per RFC 3986 unreserved set, so a
/// Windows path (`C:\…\db.sqlite`, spaces, etc.) round-trips through
/// `serde_urlencoded` back to the exact same string on the handler side.
fn encode_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for &byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Whether the query string already carries a given key (case-insensitive),
/// matching how the handlers' `serde` structs and the auth gate read it.
fn has_key(query: &str, key: &str) -> bool {
    query.split('&').any(|pair| {
        let name = pair.split('=').next().unwrap_or("");
        name.eq_ignore_ascii_case(key)
    })
}

/// Rewrite `/api/*` requests so per-request handlers (and the auth gate) see the
/// bound library and the write-gate token. No-op when no library is bound, for
/// non-`/api/` paths, or when the request already supplies the params.
pub async fn inject_library(mut req: Request, next: Next) -> Response {
    if req.uri().path().starts_with("/api/") && !query_path_is_user_data(req.uri().path()) {
        if let Some(db) = active_db() {
            let uri = req.uri().clone();
            let query = uri.query().unwrap_or("");
            let needs_path = !has_key(query, "path");
            let needs_confirm = !has_key(query, "confirm");
            if needs_path || needs_confirm {
                let mut parts: Vec<String> = Vec::new();
                if !query.is_empty() {
                    parts.push(query.to_string());
                }
                if needs_path {
                    parts.push(format!("path={}", encode_value(&db)));
                }
                if needs_confirm {
                    parts.push("confirm=1".to_string());
                }
                let new_pq = format!("{}?{}", uri.path(), parts.join("&"));
                let mut uri_parts = uri.into_parts();
                if let Ok(pq) = new_pq.parse() {
                    uri_parts.path_and_query = Some(pq);
                    if let Ok(new_uri) = Uri::from_parts(uri_parts) {
                        *req.uri_mut() = new_uri;
                    }
                }
            }
        }
    }
    next.run(req).await
}

/// Port of `node-machine-id`'s `machineId()` (no args → hashed). The platform
/// GUID is read, whitespace-stripped and lower-cased (its `expose()`), then
/// returned as a SHA-256 hex digest (its default `hash()`), so the value the
/// SPA sees matches the Node backend's `/api/getMachineId`. Returns `None` when
/// the GUID cannot be read (the handler maps that to a 500).
pub fn machine_id() -> Option<String> {
    let raw = raw_machine_guid()?;
    let normalized: String = raw
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    if normalized.is_empty() {
        return None;
    }
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(normalized.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    Some(hex)
}

/// Read the raw platform machine GUID the way `node-machine-id` does.
fn raw_machine_guid() -> Option<String> {
    #[cfg(windows)]
    {
        // `reg QUERY HKLM\SOFTWARE\Microsoft\Cryptography /v MachineGuid`, then
        // take the token after `REG_SZ`.
        let out = std::process::Command::new("reg")
            .args([
                "QUERY",
                r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Cryptography",
                "/v",
                "MachineGuid",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        text.split("REG_SZ").nth(1).map(|s| s.to_string())
    }
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/var/lib/dbus/machine-id")
            .or_else(|_| std::fs::read_to_string("/etc/machine-id"))
            .ok()
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("ioreg")
            .args(["-rd1", "-c", "IOPlatformExpertDevice"])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        let after = text.split("IOPlatformUUID").nth(1)?;
        let line = after.lines().next()?;
        Some(line.replace(['=', '"'], ""))
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

/// Milliseconds since the Unix epoch (`Date.now()`), for the ping payload.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Derive the Node-style `config` fields from the active `…/<id>/db.sqlite`
/// path: the active database id (parent folder name) and `config.path` (the
/// database *folder*, which the frontend joins with `media/` etc.).
pub fn active_db_identity() -> Option<(String, String)> {
    let db = active_db()?;
    let p = std::path::Path::new(&db);
    let folder = p.parent()?;
    let id = folder.file_name()?.to_string_lossy().to_string();
    Some((id, folder.to_string_lossy().to_string()))
}

/// Every route path literal registered in `main.rs`, split into segments.
/// Read from the source itself so the table can never drift from the router.
fn route_table() -> &'static Vec<Vec<String>> {
    static TABLE: std::sync::OnceLock<Vec<Vec<String>>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let src = include_str!("main.rs");
        let mut out: Vec<Vec<String>> = Vec::new();
        let mut rest = src;
        while let Some(i) = rest.find("\"/api/") {
            let tail = &rest[i + 1..];
            let Some(end) = tail.find('"') else { break };
            let lit = &tail[..end];
            let segs: Vec<String> = lit.split('/').map(str::to_string).collect();
            if !out.contains(&segs) {
                out.push(segs);
            }
            rest = &tail[end + 1..];
        }
        out
    })
}

fn is_param(seg: &str) -> bool {
    seg.starts_with('{') || seg.starts_with(':') || seg.starts_with('*')
}

/// Map a request path onto the registered route spelling, the way Express
/// matches routes: case-insensitively and with an optional trailing slash
/// (`caseSensitive`/`strict` default to false). Returns `None` when the path
/// already matches exactly or matches nothing.
pub(crate) fn canonical_route_path(path: &str) -> Option<String> {
    let trimmed = if path.len() > 1 && path.ends_with('/') { &path[..path.len() - 1] } else { path };
    let segs: Vec<&str> = trimmed.split('/').collect();
    let table = route_table();
    let fits = |pat: &Vec<String>, exact: bool| {
        pat.len() == segs.len()
            && pat.iter().zip(&segs).all(|(p, s)| {
                is_param(p) || if exact { p == s } else { p.eq_ignore_ascii_case(s) }
            })
    };
    if table.iter().any(|p| fits(p, true)) {
        return (trimmed != path).then(|| trimmed.to_string());
    }
    // Prefer the pattern with the most literal segments (Express registration
    // order is not recoverable here; literal routes beat parameterised ones).
    let best = table
        .iter()
        .filter(|p| fits(p, false))
        .max_by_key(|p| p.iter().filter(|s| !is_param(s)).count())?;
    let rebuilt: Vec<&str> = best
        .iter()
        .zip(&segs)
        .map(|(p, s)| if is_param(p) { *s } else { p.as_str() })
        .collect();
    Some(rebuilt.join("/"))
}

/// Outer middleware (runs before routing): rewrite `/api/*` paths onto the
/// registered spelling so `/api/media/items` reaches `/api/Media/items`, as it
/// does under Express.
pub async fn canonical_route_case(mut req: Request, next: Next) -> Response {
    let path = req.uri().path();
    if path.starts_with("/api/") {
        if let Some(new_path) = canonical_route_path(path) {
            let uri = req.uri().clone();
            let new_pq = match uri.query() {
                Some(q) => format!("{new_path}?{q}"),
                None => new_path,
            };
            let mut uri_parts = uri.into_parts();
            if let Ok(pq) = new_pq.parse() {
                uri_parts.path_and_query = Some(pq);
                if let Ok(new_uri) = Uri::from_parts(uri_parts) {
                    *req.uri_mut() = new_uri;
                }
            }
        }
    }
    next.run(req).await
}

#[cfg(test)]
mod route_case_tests {
    use super::canonical_route_path;

    #[test]
    fn rewrites_like_express() {
        assert_eq!(canonical_route_path("/api/Media/items"), None);
        assert_eq!(canonical_route_path("/api/media/items").as_deref(), Some("/api/Media/items"));
        assert_eq!(canonical_route_path("/api/tag/42").as_deref(), Some("/api/Tag/42"));
        assert_eq!(canonical_route_path("/api/Tag/42/"), Some("/api/Tag/42".to_string()));
        assert_eq!(canonical_route_path("/api/task/clipmodelstatus").as_deref(), Some("/api/Task/clipModelStatus"));
        assert_eq!(canonical_route_path("/api/nope/x"), None);
    }
}
