//! Port of `setupStaticApp` (`app/server/createApp.ts`): the built SPA under
//! `dist/` served by `express.static`, plus `connect-history-api-fallback`
//! (`disableDotRule: true`) for client-side routes, skipped for `/api/*` and
//! `/socket.io/*`. Wired as the router fallback, so every explicit route wins
//! (in Node the static handler sits before the API routes, but `dist/` holds no
//! `api/` folder, so the observable order is the same).
//!
//! The directory is `MC_STATIC_DIR`, else `<MEDIA_CHIPS_RESOURCES_PATH>/dist`,
//! else `dist/` next to the executable, else `projectPath('dist')` (repo root
//! found by walking up from the executable).

use std::path::PathBuf;
use std::sync::OnceLock;

use axum::body::Body;
use axum::extract::Request;
use axum::http::{header, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use tower::ServiceExt;
use tower_http::services::ServeDir;

pub fn static_dir() -> Option<&'static PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let has_index = |p: &PathBuf| p.join("index.html").is_file();
        if let Ok(v) = std::env::var("MC_STATIC_DIR") {
            let v = v.trim();
            if !v.is_empty() {
                return Some(PathBuf::from(v));
            }
        }
        for key in ["MEDIA_CHIPS_RESOURCES_PATH", "MC_RESOURCES_PATH"] {
            if let Ok(v) = std::env::var(key) {
                let p = PathBuf::from(v.trim()).join("dist");
                if !v.trim().is_empty() && has_index(&p) {
                    return Some(p);
                }
            }
        }
        if let Some(p) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("dist"))) {
            if has_index(&p) {
                return Some(p);
            }
        }
        crate::services::chip_recipe_catalog::project_root()
            .map(|r| r.join("dist"))
            .filter(has_index)
    })
    .as_ref()
}

/// `connect-history-api-fallback`'s `acceptsHtml` with the default
/// `htmlAcceptHeaders` (`text/html`, `*/*`); a missing Accept never rewrites.
fn accepts_html(req: &Request) -> bool {
    match req.headers().get(header::ACCEPT).and_then(|v| v.to_str().ok()) {
        Some(a) => a.contains("text/html") || a.contains("*/*"),
        None => false,
    }
}

async fn serve(dir: &PathBuf, req: Request) -> Response {
    let res = match ServeDir::new(dir).oneshot(req).await {
        Ok(r) => r.map(Body::new),
        Err(e) => match e {},
    };
    if res.status() == StatusCode::TEMPORARY_REDIRECT {
        if let Some(loc) = res.headers().get(header::LOCATION).and_then(|v| v.to_str().ok()) {
            return directory_redirect(loc);
        }
    }
    res
}

/// serve-static's `createRedirectDirectoryListener` (a directory without the
/// trailing slash): 301 + a small HTML document.
fn directory_redirect(loc: &str) -> Response {
    let escaped = loc
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;");
    let doc = format!(
        "<!DOCTYPE html>
<html lang=\"en\">
<head>
<meta charset=\"utf-8\">
<title>Redirecting</title>
</head>
<body>
<pre>Redirecting to {escaped}</pre>
</body>
</html>
"
    );
    let mut r = Response::new(Body::from(doc));
    *r.status_mut() = StatusCode::MOVED_PERMANENTLY;
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, header::HeaderValue::from_static("text/html; charset=UTF-8"));
    h.insert(header::CONTENT_SECURITY_POLICY, header::HeaderValue::from_static("default-src 'none'"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, header::HeaderValue::from_static("nosniff"));
    if let Ok(v) = header::HeaderValue::from_str(loc) {
        h.insert(header::LOCATION, v);
    }
    r
}

/// Router fallback: `express.static(dist)` → history rewrite → `express.static`.
pub async fn fallback(req: Request) -> Response {
    let is_get = matches!(*req.method(), Method::GET | Method::HEAD);
    let Some(dir) = static_dir() else {
        if is_get && req.uri().path() == "/" {
            return "MediaChips Rust backend (migration foundation). Try GET /api/health".into_response();
        }
        return StatusCode::NOT_FOUND.into_response();
    };
    if !is_get {
        return StatusCode::NOT_FOUND.into_response();
    }
    let path = req.uri().path().to_string();
    let rewrite = !(path.starts_with("/api/") || path.starts_with("/socket.io/")) && accepts_html(&req);

    let (parts, body) = req.into_parts();
    let first = serve(dir, Request::from_parts(parts.clone(), body)).await;
    if first.status() != StatusCode::NOT_FOUND || !rewrite {
        return first;
    }
    // `req.url = rewriteTarget` ('/index.html'), query dropped like the default rewrite.
    let mut parts = parts;
    parts.uri = Uri::from_static("/index.html");
    serve(dir, Request::from_parts(parts, Body::empty())).await
}
