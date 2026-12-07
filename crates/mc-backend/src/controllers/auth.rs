//! Auth routes — a faithful port of `registerAuthRoutes` in `app/server/auth.js`:
//!
//!   GET  /api/auth/status   -> { required, authenticated }
//!   POST /api/auth/login    (validated body) -> { token, required } | 400 | 401
//!   POST /api/auth/logout   -> { success: true }
//!
//! The session store lives in `services::auth` (process-global). Each handler
//! takes `?path=` to locate the library, plus `?token=` / `Authorization` for
//! the authenticated check. Unlike the Node service, which binds one db, the
//! security settings are read fresh from the db named per request.

use axum::body::Bytes;
use axum::extract::{Query, Request};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::db;
use crate::http;
use crate::services::auth;
use crate::validation::type_name;

#[derive(Deserialize)]
pub struct AuthQuery {
    pub path: String,
    pub token: Option<String>,
}

#[derive(Deserialize)]
pub struct LoginQuery {
    pub path: String,
}

#[derive(Deserialize)]
pub struct LogoutQuery {
    pub token: Option<String>,
}

type Issues = Vec<(String, String)>;

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// `AuthLoginRequestSchema = z.object({ password: z.string().optional() })`
/// (default object: unknown keys stripped, not an error). Returns the validated
/// optional password. A non-object root is `Expected object, received <type>`;
/// a non-string `password` is `Expected string, received <type>`.
fn validate_login(body: Value) -> Result<Option<String>, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    match obj.get("password") {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(other) => Err(vec![(
            "password".into(),
            format!("Expected string, received {}", type_name(other)),
        )]),
    }
}

/// GET /api/auth/status
pub async fn status(Query(q): Query<AuthQuery>, headers: HeaderMap) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(_) => {
            return http::send_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "message": "Failed to read auth status" }),
            )
        }
    };
    let required = match auth::is_auth_required(&conn) {
        Ok(r) => r,
        Err(_) => {
            return http::send_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "message": "Failed to read auth status" }),
            )
        }
    };
    let authenticated = auth::is_request_authenticated(&headers, q.token.as_deref());
    http::send_json(
        StatusCode::OK,
        &json!({ "required": required, "authenticated": authenticated }),
    )
}

const LOGIN_WINDOW_MS: u64 = 15 * 60 * 1000;
const LOGIN_MAX_FAILURES: u32 = 10;

/// Per-client failed-login counter (`createLoginThrottle` in auth.ts) so the
/// password can't be brute-forced over LAN. Key = socket address.
static FAILURES: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<String, (u32, u64)>>,
> = std::sync::LazyLock::new(Default::default);

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn throttle_entry(
    map: &mut std::collections::HashMap<String, (u32, u64)>,
    key: &str,
    now: u64,
) -> Option<(u32, u64)> {
    match map.get(key).copied() {
        Some(e) if now < e.1 => Some(e),
        _ => {
            map.remove(key);
            None
        }
    }
}

fn throttle_retry_after_ms(key: &str, now: u64) -> u64 {
    let mut map = FAILURES.lock().unwrap_or_else(|e| e.into_inner());
    match throttle_entry(&mut map, key, now) {
        Some((count, reset_at)) if count >= LOGIN_MAX_FAILURES => reset_at - now,
        _ => 0,
    }
}

fn throttle_record_failure(key: &str, now: u64) {
    let mut map = FAILURES.lock().unwrap_or_else(|e| e.into_inner());
    match throttle_entry(&mut map, key, now) {
        Some((count, reset_at)) => {
            map.insert(key.to_string(), (count + 1, reset_at));
        }
        None => {
            map.insert(key.to_string(), (1, now + LOGIN_WINDOW_MS));
        }
    }
}

fn throttle_reset(key: &str) {
    FAILURES.lock().unwrap_or_else(|e| e.into_inner()).remove(key);
}

/// POST /api/auth/login
pub async fn login(
    Query(q): Query<LoginQuery>,
    ext: axum::http::Extensions,
    body: Bytes,
) -> Response {
    let password = match validate_login(parse_body(&body)) {
        Ok(p) => p,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(_) => {
            return http::send_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "message": "Login failed" }),
            )
        }
    };
    let required = match auth::is_auth_required(&conn) {
        Ok(r) => r,
        Err(_) => {
            return http::send_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "message": "Login failed" }),
            )
        }
    };
    // Protection off: mint a session regardless of the (optional) password.
    if !required {
        let token = match auth::create_session(&conn) {
            Ok(t) => t,
            Err(_) => {
                return http::send_json(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &json!({ "message": "Login failed" }),
                )
            }
        };
        return http::send_json(
            StatusCode::OK,
            &json!({ "token": token, "required": false }),
        );
    }
    let password = match password {
        Some(p) => p,
        None => {
            return http::send_json(
                StatusCode::BAD_REQUEST,
                &json!({ "message": "Password required" }),
            )
        }
    };
    let key = crate::controllers::cloud_accounts::remote_address(&ext)
        .unwrap_or_else(|| "unknown".to_string());
    let wait_ms = throttle_retry_after_ms(&key, now_ms());
    if wait_ms > 0 {
        let mut resp = http::send_json(
            StatusCode::TOO_MANY_REQUESTS,
            &json!({ "message": "Too many failed attempts. Try again later." }),
        );
        if let Ok(v) = axum::http::HeaderValue::from_str(&wait_ms.div_ceil(1000).to_string()) {
            resp.headers_mut().insert(axum::http::header::RETRY_AFTER, v);
        }
        return resp;
    }
    let valid = match auth::verify_password(&conn, &password) {
        Ok(v) => v,
        Err(_) => {
            return http::send_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "message": "Login failed" }),
            )
        }
    };
    if !valid {
        throttle_record_failure(&key, now_ms());
        return http::send_json(
            StatusCode::UNAUTHORIZED,
            &json!({ "message": "Invalid password" }),
        );
    }
    throttle_reset(&key);
    let token = match auth::create_session(&conn) {
        Ok(t) => t,
        Err(_) => {
            return http::send_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "message": "Login failed" }),
            )
        }
    };
    http::send_json(StatusCode::OK, &json!({ "token": token, "required": true }))
}

/// POST /api/auth/logout
pub async fn logout(Query(q): Query<LogoutQuery>, headers: HeaderMap) -> Response {
    if let Some(token) = auth::extract_token(&headers, q.token.as_deref()) {
        auth::revoke_token(&token);
    }
    http::send_json(StatusCode::OK, &json!({ "success": true }))
}

/// `PUBLIC_PATHS` from `app/server/auth.js` — compared case-insensitively against
/// the path (query stripped). `/api/setting` makes the Setting *list* public
/// while `/api/Setting/{option}` (get-one / update) stays gated.
const PUBLIC_PATHS: &[&str] = &[
    "/api/health",
    "/api/ping",
    "/api/config",
    "/api/clear-cache",
    "/api/auth/login",
    "/api/auth/status",
    "/api/auth/logout",
    "/api/setting",
];

/// `isPublicApiPath(url)` — `url.split('?')[0].toLowerCase()` ∈ PUBLIC_PATHS.
/// The axum path already excludes the query string.
fn is_public_api_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    PUBLIC_PATHS.contains(&lower.as_str())
}

/// Migration-stateless routes that carry no library `?path=` (their only query
/// param, when present, means something else — a recipe path). Node gates these
/// behind the single *bound* db, but the Rust port locates the library solely
/// from `?path=`, which these endpoints cannot supply. They never touch the
/// library, so the gate lets them through — a documented, deliberate divergence
/// limited to the chip-recipe *catalog* fetch endpoints.
const GATE_BYPASS_PATHS: &[&str] = &[
    "/api/meta/chiprecipecatalog",
    "/api/meta/chiprecipecatalogfile",
];

fn is_gate_bypass_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    GATE_BYPASS_PATHS.contains(&lower.as_str())
}

#[derive(Default)]
struct GateParams {
    path: Option<String>,
    token: Option<String>,
}

/// Read `path` / `token` from the raw query, keeping the first value of a
/// repeated key (Express turns repeats into an array and `extractToken` takes
/// `[0]`); a struct deserializer would reject the whole query instead.
fn gate_params(uri: &axum::http::Uri) -> GateParams {
    let pairs: Vec<(String, String)> = Query::<Vec<(String, String)>>::try_from_uri(uri)
        .map(|q| q.0)
        .unwrap_or_default();
    let first = |key: &str| pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    GateParams {
        path: first("path"),
        token: first("token"),
    }
}

/// `createAuthMiddleware(authService)` — a faithful port of the global
/// `app.use(...)` auth gate in `app/server.js`:
///
///   - non-`/api/` paths, `OPTIONS` requests and public paths pass through;
///   - otherwise, when password protection is on and the request is not
///     authenticated, respond `401 { message: "Authentication required" }`.
///
/// Node binds one db to the service; here the library is taken from `?path=`
/// (every gated route already requires it). A db-open / read failure maps to
/// Node's `next(err)` — a 500 — a branch unreachable with a valid library.
pub async fn auth_gate(req: Request, next: Next) -> Response {
    let path = req.uri().path();
    // `!url.startsWith('/api/')` — case-sensitive, matching req.url.
    if !path.starts_with("/api/") {
        return next.run(req).await;
    }
    if req.method() == Method::OPTIONS {
        return next.run(req).await;
    }
    if is_public_api_path(path) {
        return next.run(req).await;
    }
    if is_gate_bypass_path(path) {
        return next.run(req).await;
    }
    let mut params = gate_params(req.uri());
    if crate::runtime::query_path_is_user_data(path) {
        params.path = crate::runtime::active_db();
    }
    let db_path = match params.path.as_deref() {
        Some(p) if !p.is_empty() => p,
        // Node always has a bound db; a gated request with no library is an
        // error path (next(err)).
        _ => return http::send_server_error("auth gate: missing library path"),
    };
    let conn = match db::open_rw(db_path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let required = match auth::is_auth_required(&conn) {
        Ok(r) => r,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    if !required {
        return next.run(req).await;
    }
    if auth::is_request_authenticated(req.headers(), params.token.as_deref()) {
        return next.run(req).await;
    }
    http::send_json(
        StatusCode::UNAUTHORIZED,
        &json!({ "message": "Authentication required" }),
    )
}

#[cfg(test)]
mod throttle_tests {
    use super::*;

    #[test]
    fn locks_after_max_failures_until_window_ends() {
        let key = "test-throttle-client";
        throttle_reset(key);
        for _ in 0..LOGIN_MAX_FAILURES - 1 {
            throttle_record_failure(key, 1_000);
        }
        assert_eq!(throttle_retry_after_ms(key, 1_000), 0);
        throttle_record_failure(key, 2_000);
        assert_eq!(throttle_retry_after_ms(key, 2_000), LOGIN_WINDOW_MS - 1_000);
        assert_eq!(throttle_retry_after_ms(key, 1_000 + LOGIN_WINDOW_MS), 0);
        throttle_record_failure(key, 1_000);
        throttle_reset(key);
        assert_eq!(throttle_retry_after_ms(key, 1_000), 0);
    }

    #[test]
    fn gate_params_survive_repeated_keys() {
        let p = gate_params(&"/api/nas/x?path=%2Fa&path=%2Fb&token=t1&token=t2".parse().unwrap());
        assert_eq!(p.path.as_deref(), Some("/a"));
        assert_eq!(p.token.as_deref(), Some("t1"));
        assert!(gate_params(&"/api/nas/x".parse().unwrap()).token.is_none());
    }
}
