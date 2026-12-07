//! `/api/cloud-accounts/*` — port of `api/routes/CloudAccounts.routes.ts` and
//! `api/services/cloudAccounts/accounts.ts` (account management + OAuth).
//!
//! Account secrets live in the `<data>/cloud-accounts` vault (Node
//! `createNasCredentialStore`, stored as `{"password": "<json>"}`); the
//! profile registry is `source_profiles` (attached by `open_library`).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::{
    body::Bytes,
    extract::{Path as AxPath, Query},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::runtime;
use crate::services::secret_vault::{self, Vault, VaultError};
use crate::services::source_profiles;

const PROVIDERS: [&str; 3] = ["gdrive", "onedrive", "dropbox"];
const ZOD: &str = "\u{0}zod";

#[derive(Debug, Clone)]
pub(crate) struct Fail {
    pub code: String,
    pub status: u16,
    pub retry_after: Option<u64>,
}

pub(crate) fn fail(code: &str, status: u16) -> Fail {
    Fail { code: code.to_string(), status, retry_after: None }
}

pub(crate) fn invalid() -> Fail {
    fail(ZOD, 400)
}

impl From<VaultError> for Fail {
    fn from(e: VaultError) -> Self {
        fail(e.code, e.status)
    }
}

impl From<rusqlite::Error> for Fail {
    fn from(_: rusqlite::Error) -> Self {
        fail("cloud_request_failed", 502)
    }
}

pub(crate) fn now_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}

pub(crate) fn error_response(f: Fail) -> Response {
    let (code, message) = if f.code == ZOD {
        ("cloud_request_failed", "Invalid cloud request.")
    } else {
        (f.code.as_str(), "Cloud request failed. Check the account connection.")
    };
    let status = StatusCode::from_u16(f.status).unwrap_or(StatusCode::BAD_GATEWAY);
    let mut response =
        (status, [(header::CACHE_CONTROL, "private, no-store")], Json(json!({ "code": code, "message": message }))).into_response();
    if let (429, Some(seconds)) = (f.status, f.retry_after) {
        if let Ok(v) = header::HeaderValue::from_str(&seconds.to_string()) {
            response.headers_mut().insert(header::RETRY_AFTER, v);
        }
    }
    response
}

fn respond(status: u16, body: Value) -> Response {
    let status = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
    (status, [(header::CACHE_CONTROL, "private, no-store")], Json(body)).into_response()
}

fn reply(result: Result<Value, Fail>, status: u16) -> Response {
    match result {
        Ok(body) => respond(status, body),
        Err(f) => error_response(f),
    }
}

// ---------------------------------------------------------------- validation

pub(crate) fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

pub(crate) fn param_id(raw: &str) -> Result<String, Fail> {
    if is_uuid(raw) { Ok(raw.to_string()) } else { Err(invalid()) }
}

fn body_json(body: &Bytes) -> Value {
    if body.is_empty() {
        return Value::Null;
    }
    serde_json::from_slice(body).unwrap_or(Value::Null)
}

fn is_state(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn trimmed(v: Option<&Value>, max: usize) -> Result<String, Fail> {
    let s = v.and_then(Value::as_str).ok_or_else(invalid)?.trim().to_string();
    let n = s.encode_utf16().count();
    if n == 0 || n > max { Err(invalid()) } else { Ok(s) }
}

/// `CloudAccountInputSchema` (strict).
pub(crate) fn parse_input(raw: &Value) -> Result<Map<String, Value>, Fail> {
    let obj = raw.as_object().ok_or_else(invalid)?;
    if obj.keys().any(|k| !["provider", "name", "clientId", "clientSecret", "redirectUri"].contains(&k.as_str())) {
        return Err(invalid());
    }
    let provider = obj.get("provider").and_then(Value::as_str).filter(|p| PROVIDERS.contains(p)).ok_or_else(invalid)?;
    let name = trimmed(obj.get("name"), 120)?;
    let client_id = trimmed(obj.get("clientId"), 1024)?;
    let secret = match obj.get("clientSecret") {
        None => None,
        Some(v) => {
            let s = v.as_str().ok_or_else(invalid)?;
            if s.encode_utf16().count() > 4096 {
                return Err(invalid());
            }
            Some(s.to_string())
        }
    };
    let redirect = obj.get("redirectUri").and_then(Value::as_str).ok_or_else(invalid)?;
    if redirect.encode_utf16().count() > 2048 {
        return Err(invalid());
    }
    let url = url::Url::parse(redirect).map_err(|_| invalid())?;
    let ok = ["http", "https"].contains(&url.scheme())
        && url.username().is_empty()
        && url.password().unwrap_or("").is_empty()
        && url.query().unwrap_or("").is_empty()
        && url.fragment().unwrap_or("").is_empty()
        && ["/api/cloud-accounts/oauth/callback", "/api/drive/oauth/callback"].contains(&url.path());
    if !ok {
        return Err(invalid());
    }
    let mut out = Map::new();
    out.insert("provider".into(), json!(provider));
    out.insert("name".into(), json!(name));
    out.insert("clientId".into(), json!(client_id));
    if let Some(s) = secret {
        out.insert("clientSecret".into(), json!(s));
    }
    out.insert("redirectUri".into(), json!(redirect));
    Ok(out)
}

// ---------------------------------------------------------------- callbacks

pub(crate) fn api_port() -> u16 {
    crate::services::lan_access::listen_port().unwrap_or(12321)
}

pub(crate) fn local_callback(kind: &str) -> String {
    format!("http://127.0.0.1:{}/api/{kind}/oauth/callback", api_port())
}

pub(crate) fn callback_reaches_api(uri: &str, port: u16) -> bool {
    let Ok(url) = url::Url::parse(uri) else { return false };
    let host = match url.host() {
        Some(url::Host::Ipv6(a)) => format!("[{a}]"),
        Some(h) => h.to_string(),
        None => String::new(),
    };
    if !["localhost", "127.0.0.1", "[::1]"].contains(&host.as_str()) {
        return true;
    }
    url.port_or_known_default().unwrap_or(0) == port
}

fn is_loopback_address(addr: &str) -> bool {
    let a = addr.trim();
    a == "::1" || a.starts_with("127.") || a.starts_with("::ffff:127.")
}

/// The socket's remote address (`req.socket.remoteAddress`), when the server was started with connect info.
pub(crate) fn remote_address(ext: &axum::http::Extensions) -> Option<String> {
    ext.get::<axum::extract::ConnectInfo<std::net::SocketAddr>>().map(|c| c.0.ip().to_string())
}

/// `oauthLaunchMode`: loopback callbacks open only in a browser on the API machine.
pub(crate) fn oauth_launch_mode(headers: &HeaderMap, remote: Option<&str>, redirect_uri: &str) -> &'static str {
    let Ok(url) = url::Url::parse(redirect_uri) else { return "paste" };
    let host = match url.host() {
        Some(url::Host::Ipv6(a)) => format!("[{a}]"),
        Some(h) => h.to_string(),
        None => String::new(),
    };
    if !["localhost", "127.0.0.1", "[::1]"].contains(&host.as_str()) {
        return "callback";
    }
    let forwarded = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()).and_then(|v| v.split(',').next()).map(str::trim);
    if let Some(from) = forwarded.filter(|f| !f.is_empty()) {
        if !is_loopback_address(from) {
            return "paste";
        }
    }
    if remote.is_some_and(is_loopback_address) {
        "callback"
    } else {
        "paste"
    }
}

/// The main Google Drive OAuth client (`getDriveConfig`), reusable by extra Google accounts.
pub(crate) fn shared_google_client(port: u16) -> Option<(String, String, String)> {
    const CONFIG_ID: &str = "57ee4e46-5d80-4b93-81d0-d0e5ee7c2e90";
    let flag = |n: &str| std::env::var(n).map(|v| ["1", "true", "yes", "on"].contains(&v.trim().to_lowercase().as_str())).unwrap_or(false);
    let vault = Vault::new(secret_vault::data_root().join("google-drive").join("configuration"));
    let mut saved = Map::new();
    if vault.has(CONFIG_ID).unwrap_or(false) {
        if let Ok(text) = vault.get(CONFIG_ID) {
            let pw = serde_json::from_str::<Value>(&text).ok().and_then(|v| v.get("password").and_then(Value::as_str).map(str::to_string));
            if let Some(Value::Object(m)) = serde_json::from_str::<Value>(pw.as_deref().filter(|s| !s.is_empty()).unwrap_or("{}")).ok() {
                saved = m;
            }
        }
    }
    let pick = |key: &str, env: &str| -> String {
        saved.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| std::env::var(env).unwrap_or_default())
    };
    let client_id = pick("clientId", "GOOGLE_OAUTH_CLIENT_ID").trim().to_string();
    let client_secret: String = pick("clientSecret", "GOOGLE_OAUTH_CLIENT_SECRET").chars().filter(|c| !c.is_whitespace()).collect();
    let env_redirect = std::env::var("GOOGLE_OAUTH_REDIRECT_URI").ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty() && callback_reaches_api(v, api_port()));
    let redirect = saved
        .get("redirectUri")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or(env_redirect)
        .unwrap_or_else(|| local_callback("drive"))
        .trim()
        .to_string();
    if flag("MEDIA_CHIPS_DRIVE_MOCK") || client_id.is_empty() || client_secret.is_empty() || !callback_reaches_api(&redirect, port) {
        return None;
    }
    Some((client_id, client_secret, redirect))
}

fn with_shared_google_client(body: Value) -> Result<Value, Fail> {
    let body = if body.is_null() { json!({}) } else { body };
    let Some(obj) = body.as_object() else { return Ok(body) };
    let has_client = obj.get("clientId").and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty());
    if obj.get("provider").and_then(Value::as_str) != Some("gdrive") || has_client {
        return Ok(body);
    }
    let Some((id, secret, redirect)) = shared_google_client(api_port()) else {
        return Err(fail("google_client_missing", 409));
    };
    let mut out = obj.clone();
    out.insert("clientId".into(), json!(id));
    out.insert("clientSecret".into(), json!(secret));
    out.insert("redirectUri".into(), json!(redirect));
    Ok(Value::Object(out))
}

fn managed_input(provider: &str, port: u16) -> Option<Map<String, Value>> {
    let (prefix, name) = match provider {
        "gdrive" => ("GOOGLE", "Google Drive"),
        "onedrive" => ("ONEDRIVE", "OneDrive"),
        "dropbox" => ("DROPBOX", "Dropbox"),
        _ => return None,
    };
    let env = |n: String| std::env::var(n).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let client_id = env(format!("MEDIA_CHIPS_CLOUD_{prefix}_CLIENT_ID"))?;
    let client_secret = env(format!("MEDIA_CHIPS_CLOUD_{prefix}_CLIENT_SECRET"))?;
    let redirect = env("MEDIA_CHIPS_CLOUD_REDIRECT_URI".into())?;
    let parsed = parse_input(&json!({ "provider": provider, "name": name, "clientId": client_id, "clientSecret": client_secret, "redirectUri": redirect })).ok()?;
    callback_reaches_api(&redirect, port).then_some(parsed)
}

// ---------------------------------------------------------------- accounts state

struct Pending {
    id: String,
    verifier: String,
    expires: f64,
    generation: String,
}

struct Outcome {
    id: String,
    result: String,
    expires: f64,
}

#[derive(Default)]
struct State {
    pending: HashMap<String, Pending>,
    /// Insertion-ordered like a JS `Map`.
    outcomes: Vec<(String, Outcome)>,
}

fn state() -> &'static Mutex<State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(Mutex::default)
}

fn lock() -> std::sync::MutexGuard<'static, State> {
    state().lock().unwrap_or_else(|e| e.into_inner())
}

impl State {
    fn outcome_mut(&mut self, key: &str) -> Option<&mut Outcome> {
        self.outcomes.iter_mut().find(|(k, _)| k == key).map(|(_, o)| o)
    }
}

pub(crate) fn vault() -> Vault {
    Vault::new(secret_vault::data_root().join("cloud-accounts"))
}

pub(crate) type Account = Map<String, Value>;

pub(crate) fn get(id: &str) -> Result<Account, Fail> {
    let v = vault();
    if !v.has(id)? {
        return Err(fail("auth_required", 409));
    }
    let text = v.get(id)?;
    let outer: Value = serde_json::from_str(&text).map_err(|_| fail("cloud_request_failed", 502))?;
    let pw = outer.get("password").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("{}");
    match serde_json::from_str::<Value>(pw) {
        Ok(Value::Object(m)) => Ok(m),
        _ => Err(fail("cloud_request_failed", 502)),
    }
}

fn save(id: &str, value: &Account) -> Result<(), Fail> {
    let inner = serde_json::to_string(value).unwrap_or_else(|_| "{}".into());
    vault().set(id, &json!({ "password": inner }).to_string())?;
    Ok(())
}

fn s<'a>(a: &'a Account, key: &str) -> &'a str {
    a.get(key).and_then(Value::as_str).unwrap_or("")
}

fn del(a: &mut Account, key: &str) {
    a.retain(|k, _| k != key);
}

pub(crate) fn open_db() -> Result<crate::db::DbConn, Fail> {
    let db = runtime::active_db().ok_or_else(|| fail("cloud_request_failed", 502))?;
    Ok(source_profiles::open_library(&db)?)
}

/// Bind the profile and require a cloud `sourceConnections` row owning its credential.
pub(crate) fn row(conn: &Connection, id: &str) -> Result<String, Fail> {
    source_profiles::bind(conn, id, &PROVIDERS)?;
    let found: Option<(String, Option<String>)> = conn
        .query_row("SELECT provider, credentialRef FROM main.sourceConnections WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    match found {
        Some((provider, cred)) if !source_profiles::is_removed(conn, id) && PROVIDERS.contains(&provider.as_str()) && cred.as_deref() == Some(id) => Ok(provider),
        _ => Err(fail("account_not_found", 404)),
    }
}

pub(crate) fn list(conn: &Connection) -> Result<Vec<Value>, Fail> {
    let now = now_ms();
    Ok(source_profiles::list(conn, None)?
        .into_iter()
        .filter(|a| a.credential_ref == a.id && a.provider != "nas")
        .map(|a| {
            let creds = get(&a.id).ok();
            let name = serde_json::from_str::<Value>(&a.config)
                .ok()
                .and_then(|c| c.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).map(str::to_string))
                .unwrap_or_else(|| a.provider.clone());
            let authenticated = creds.as_ref().is_some_and(|c| {
                !s(c, "accessToken").is_empty() && (c.get("expiresAt").and_then(Value::as_f64).unwrap_or(0.0) > now || !s(c, "refreshToken").is_empty())
            });
            json!({
                "id": a.id,
                "provider": a.provider,
                "name": name,
                "redirectUri": creds.as_ref().map(|c| s(c, "redirectUri").to_string()).unwrap_or_default(),
                "authenticated": authenticated,
            })
        })
        .collect())
}

fn find(conn: &Connection, id: &str) -> Result<Value, Fail> {
    list(conn)?.into_iter().find(|a| a["id"] == id).ok_or_else(|| fail("account_not_found", 404))
}

fn create(conn: &Connection, raw: &Value) -> Result<Value, Fail> {
    let mut input = parse_input(raw)?;
    let id = secret_vault::secure_uuid();
    input.insert("generation".into(), json!(secret_vault::secure_uuid()));
    save(&id, &input)?;
    let created_at = crate::timestamps::now_iso(conn)?;
    let inserted = conn.execute(
        "INSERT INTO sourceConnections (id, provider, config, credentialRef, createdAt) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![id, s(&input, "provider"), json!({ "name": s(&input, "name") }).to_string(), id, created_at],
    );
    if inserted.is_err() {
        let _ = vault().delete(&id);
        inserted?;
    }
    find(conn, &id)
}

fn configure(conn: &Connection, id: &str, raw: &Value) -> Result<Value, Fail> {
    let provider = row(conn, id)?;
    let mut input = parse_input(raw)?;
    if s(&input, "provider") != provider {
        return Err(fail("provider_cannot_change", 400));
    }
    if vault().has(id)? {
        cancel(conn, id)?;
    }
    input.insert("generation".into(), json!(secret_vault::secure_uuid()));
    save(id, &input)?;
    conn.execute("UPDATE sourceConnections SET config = ?1 WHERE id = ?2", rusqlite::params![json!({ "name": s(&input, "name") }).to_string(), id])?;
    lock().pending.retain(|_, e| e.id != id);
    find(conn, id)
}

fn cancel(conn: &Connection, id: &str) -> Result<(), Fail> {
    row(conn, id)?;
    let mut value = get(id)?;
    value.insert("generation".into(), json!(secret_vault::secure_uuid()));
    save(id, &value)?;
    let mut st = lock();
    st.pending.retain(|_, e| e.id != id);
    for (_, o) in st.outcomes.iter_mut() {
        if o.id == id && o.result == "waiting" {
            o.result = "cancelled".into();
        }
    }
    Ok(())
}

fn logout(conn: &Connection, id: &str) -> Result<(), Fail> {
    cancel(conn, id)?;
    let mut value = get(id)?;
    for key in ["accessToken", "refreshToken", "expiresAt"] {
        del(&mut value, key);
    }
    value.insert("generation".into(), json!(secret_vault::secure_uuid()));
    save(id, &value)?;
    lock().pending.retain(|_, e| e.id != id);
    Ok(())
}

fn remove(conn: &Connection, id: &str) -> Result<(), Fail> {
    if source_profiles::is_removed(conn, id) {
        return Ok(());
    }
    row(conn, id)?;
    vault().delete(id)?;
    {
        let mut st = lock();
        st.pending.retain(|_, e| e.id != id);
        st.outcomes.retain(|(_, o)| o.id != id);
    }
    source_profiles::remove(conn, id)?;
    Ok(())
}

struct Endpoints {
    auth: &'static str,
    token: &'static str,
    scope: &'static str,
}

fn endpoints(provider: &str) -> Endpoints {
    match provider {
        "onedrive" => Endpoints {
            auth: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
            token: "https://login.microsoftonline.com/common/oauth2/v2.0/token",
            scope: "offline_access Files.Read",
        },
        "dropbox" => Endpoints {
            auth: "https://www.dropbox.com/oauth2/authorize",
            token: "https://api.dropboxapi.com/oauth2/token",
            scope: "files.metadata.read files.content.read",
        },
        _ => Endpoints {
            auth: "https://accounts.google.com/o/oauth2/v2/auth",
            token: "https://oauth2.googleapis.com/token",
            scope: "https://www.googleapis.com/auth/drive.readonly",
        },
    }
}

fn start(conn: &Connection, id: &str) -> Result<(String, String, String), Fail> {
    row(conn, id)?;
    let value = get(id)?;
    cancel(conn, id)?;
    let generation = s(&get(id)?, "generation").to_string();
    let provider = s(&value, "provider").to_string();
    let now = now_ms();
    let state_key = secret_vault::hex(&secret_vault::random_bytes::<32>());
    let verifier = secret_vault::base64url(&secret_vault::random_bytes::<48>());
    {
        let mut st = lock();
        st.pending.retain(|_, e| !(e.expires < now || e.id == id));
        if st.pending.len() >= 100 {
            return Err(fail("too_many_authorizations", 429));
        }
        st.outcomes.retain(|(_, o)| o.expires >= now);
        while st.outcomes.len() >= 1000 {
            st.outcomes.remove(0);
        }
        st.pending.insert(state_key.clone(), Pending { id: id.into(), verifier: verifier.clone(), expires: now + 600_000.0, generation });
        st.outcomes.push((state_key.clone(), Outcome { id: id.into(), result: "waiting".into(), expires: now + 600_000.0 }));
    }
    let ep = endpoints(&provider);
    let challenge = secret_vault::base64url(&Sha256::digest(verifier.as_bytes()));
    let mut q = url::form_urlencoded::Serializer::new(String::new());
    q.append_pair("client_id", s(&value, "clientId"))
        .append_pair("redirect_uri", s(&value, "redirectUri"))
        .append_pair("response_type", "code")
        .append_pair("state", &state_key)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("scope", ep.scope);
    match provider.as_str() {
        "gdrive" => {
            q.append_pair("access_type", "offline").append_pair("prompt", "consent select_account");
        }
        "onedrive" => {
            q.append_pair("prompt", "select_account");
        }
        _ => {
            q.append_pair("token_access_type", "offline");
        }
    }
    Ok((format!("{}?{}", ep.auth, q.finish()), state_key, s(&value, "redirectUri").to_string()))
}

fn owns(state_key: &str) -> bool {
    lock().pending.get(state_key).is_some_and(|p| p.expires > now_ms())
}

pub(crate) fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_default()
}

/// Token endpoint exchange; returns the new access token.
pub(crate) async fn exchange(id: &str, value: &Account, fields: &[(&str, &str)]) -> Result<String, Fail> {
    let mut form: Vec<(String, String)> = fields.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    form.push(("client_id".into(), s(value, "clientId").into()));
    if !s(value, "clientSecret").is_empty() {
        form.push(("client_secret".into(), s(value, "clientSecret").into()));
    }
    let refreshing = fields.iter().any(|(k, v)| *k == "grant_type" && *v == "refresh_token");
    let response = http_client().post(endpoints(s(value, "provider")).token).form(&form).send().await;
    let (ok, data) = match response {
        Ok(r) => {
            let ok = r.status().is_success();
            (ok, r.bytes().await.ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()))
        }
        Err(_) => (false, None),
    };
    if !ok {
        let reason = data.as_ref().and_then(|d| d.get("error")).and_then(Value::as_str).unwrap_or("").to_string();
        if reason == "invalid_grant" && refreshing && get(id).map(|c| s(&c, "generation") == s(value, "generation")).unwrap_or(false) {
            let mut next = value.clone();
            del(&mut next, "accessToken");
            del(&mut next, "refreshToken");
            next.insert("generation".into(), json!(secret_vault::secure_uuid()));
            save(id, &next)?;
            return Err(fail("auth_required", 409));
        }
        let code = if ["invalid_client", "invalid_grant", "redirect_uri_mismatch"].contains(&reason.as_str()) { reason.as_str() } else { "network_error" };
        return Err(fail(code, 409));
    }
    let data = data.unwrap_or(Value::Null);
    let token = match data.get("access_token") {
        Some(Value::String(t)) if !t.is_empty() => t.clone(),
        Some(v @ Value::Number(_)) => v.to_string(),
        _ => return Err(fail("cloud_authorization_failed", 409)),
    };
    // Logout/reconfiguration during a token exchange must not restore an old session.
    if s(&get(id)?, "generation") != s(value, "generation") {
        return Err(fail("account_changed", 409));
    }
    let mut next = value.clone();
    next.insert("accessToken".into(), json!(token));
    let refresh = data.get("refresh_token").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_string).or_else(|| {
        if refreshing { value.get("refreshToken").and_then(Value::as_str).map(str::to_string) } else { None }
    });
    match refresh {
        Some(r) => {
            next.insert("refreshToken".into(), json!(r));
        }
        None => del(&mut next, "refreshToken"),
    }
    let expires_in = match data.get("expires_in") {
        Some(Value::Number(n)) => n.as_f64().filter(|v| *v != 0.0).unwrap_or(3600.0),
        Some(Value::String(t)) if !t.is_empty() => t.trim().parse::<f64>().unwrap_or(f64::NAN),
        _ => 3600.0,
    };
    let expires_at = now_ms() + expires_in * 1000.0;
    next.insert("expiresAt".into(), serde_json::Number::from_f64(expires_at.round()).map(Value::Number).unwrap_or(Value::Null));
    save(id, &next)?;
    Ok(token)
}

async fn callback(state_key: &str, code: Option<&str>, denied: bool) -> Result<String, Fail> {
    let entry = lock().pending.remove(state_key);
    let Some(entry) = entry.filter(|e| e.expires >= now_ms()) else {
        return Err(fail("oauth_state_expired", 400));
    };
    let run = async {
        let value = get(&entry.id)?;
        let code = code.filter(|c| !c.is_empty()).filter(|_| !denied).ok_or_else(|| fail("oauth_denied", 400))?;
        if s(&value, "generation") != entry.generation {
            return Err(fail("account_changed", 409));
        }
        let redirect = s(&value, "redirectUri").to_string();
        exchange(
            &entry.id,
            &value,
            &[("grant_type", "authorization_code"), ("code", code), ("redirect_uri", &redirect), ("code_verifier", &entry.verifier)],
        )
        .await?;
        Ok(())
    };
    let result: Result<(), Fail> = run.await;
    let mut st = lock();
    match result {
        Ok(()) => {
            if let Some(o) = st.outcome_mut(state_key) {
                o.result = "connected".into();
            }
            Ok(entry.id)
        }
        Err(f) => {
            if let Some(o) = st.outcome_mut(state_key).filter(|o| o.result == "waiting") {
                o.result = f.code.clone();
            }
            Err(f)
        }
    }
}

const EXPIRED_MESSAGE: &str = "The sign-in session expired or the server restarted. Start sign-in again. / Сеанс входа истёк или сервер перезапустился. Начните вход заново.";

/// `completeOAuth` with the cloud-accounts handler registered.
async fn complete_oauth(state_key: &str, code: Option<&str>, error: Option<&str>) -> Result<(), (String, String)> {
    if is_state(state_key) && crate::controllers::cloud_drive::owns_oauth_state(state_key) {
        return crate::controllers::cloud_drive::complete_oauth(state_key, code, error).await;
    }
    if !is_state(state_key) || !owns(state_key) {
        return Err(("expired".into(), EXPIRED_MESSAGE.into()));
    }
    callback(state_key, code, error.is_some()).await.map(|_| ()).map_err(|f| {
        let message = match f.code.as_str() {
            "oauth_denied" => "Access was not granted. Start sign-in again. / Доступ не предоставлен. Начните вход заново.",
            "invalid_client" => "The provider rejected the Client ID or secret. / Провайдер отклонил Client ID или секрет.",
            "redirect_uri_mismatch" => "The redirect URI does not match the provider app settings. / Адрес возврата не совпадает с настройками приложения у провайдера.",
            "network_error" => "MediaChips could not reach the provider to finish sign-in. / MediaChips не удалось связаться с провайдером для завершения входа.",
            _ => "Sign-in failed or expired. Start sign-in again in MediaChips. / Вход не удался или истёк. Начните заново в MediaChips.",
        };
        (f.code, message.to_string())
    })
}

fn escape_html(v: &str) -> String {
    v.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

pub(crate) fn oauth_result_page(result: &Result<(), (String, String)>) -> String {
    let text = match result {
        Ok(()) => "Account connected. You can close this window. / Аккаунт подключён. Можно закрыть это окно.".to_string(),
        Err((_, m)) => m.clone(),
    };
    format!(
        "<!doctype html><html><meta charset=\"utf-8\"><meta name=\"referrer\" content=\"no-referrer\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>MediaChips</title>\
<body style=\"font:15px/1.5 system-ui,sans-serif;display:grid;place-items:center;min-height:100vh;margin:0;padding:16px;box-sizing:border-box;text-align:center\">\
<p>{}</p>{}</body></html>",
        escape_html(&text),
        if result.is_ok() { "<script>setTimeout(() => window.close(), 600)</script>" } else { "" }
    )
}

/// `markCatalogSourceDisconnected`.
pub(crate) fn mark_catalog_source_disconnected(conn: &Connection, connection_id: &str) -> Result<(), Fail> {
    conn.execute("UPDATE mediaLocations SET availability = 'unavailable' WHERE connectionId = ?1", [connection_id])?;
    let pattern = if connection_id == "google-drive" {
        "gdrive://%".to_string()
    } else {
        let provider: Option<String> = conn
            .query_row("SELECT provider FROM sourceConnections WHERE id = ?1", [connection_id], |r| r.get(0))
            .optional()?;
        format!("{}://{connection_id}/%", provider.filter(|p| !p.is_empty()).unwrap_or_else(|| "nas".into()))
    };
    conn.execute(
        "UPDATE verifiedMediaCopies SET availability = 'unavailable' WHERE path LIKE ?1 AND (?2 != 'google-drive' OR path NOT LIKE 'gdrive://%/%')",
        rusqlite::params![pattern, connection_id],
    )?;
    Ok(())
}

/// Cloud playback sessions are dropped when an account's credentials change.
/// One playback URL = one library card + one observed original version (cloudPlayback.ts).
#[derive(Clone)]
struct PlaybackSession {
    media_id: i64,
    connection_id: String,
    version: String,
    size: Value,
    expires: f64,
    adapter: crate::services::cloud_adapter::CloudAdapter,
    db: String,
    target: crate::controllers::source_catalog::CloudTarget,
}

fn playback_sessions() -> &'static Mutex<Vec<(String, PlaybackSession)>> {
    static SESSIONS: OnceLock<Mutex<Vec<(String, PlaybackSession)>>> = OnceLock::new();
    SESSIONS.get_or_init(|| Mutex::new(Vec::new()))
}

pub(crate) fn invalidate_playback(id: &str) {
    if let Ok(mut sessions) = playback_sessions().lock() {
        sessions.retain(|(_, s)| s.connection_id != id);
    }
}

/// `assertCurrent()`: same library, same card, location and connection.
fn assert_playback_current(db: &str, media_id: i64, target: &crate::controllers::source_catalog::CloudTarget) -> Result<(), Fail> {
    if runtime::active_db().as_deref() != Some(db) {
        return Err(fail("library_changed", 409));
    }
    let current = crate::controllers::source_catalog::cloud_target(&*open_db()?, media_id)
        .map_err(|s| if s == 404 || s == 409 { fail("cloud_request_failed", s) } else { fail("source_changed", 409) })?;
    if current != *target {
        return Err(fail("source_changed", 409));
    }
    Ok(())
}

fn is_playable_type(content_type: &str) -> bool {
    static PLAYABLE: OnceLock<regex::Regex> = OnceLock::new();
    PLAYABLE
        .get_or_init(|| regex::Regex::new(r"^(video/|audio/|image/(jpeg|png|gif|webp|avif|bmp)$)").expect("regex"))
        .is_match(content_type)
}

fn media_param(raw: &str) -> Result<i64, Fail> {
    crate::validation::js_string_to_number(raw)
        .filter(|n| n.fract() == 0.0 && *n > 0.0 && *n <= 9_007_199_254_740_991.0)
        .map(|n| n as i64)
        .ok_or_else(invalid)
}

/// Streams an upstream download with the proxy headers (status/length/range kept).
fn proxy_response(upstream: reqwest::Response, content_type: String, etag: Option<String>, head: bool) -> Response {
    let mut builder = Response::builder()
        .status(upstream.status().as_u16())
        .header(header::CACHE_CONTROL, "private, no-store")
        .header(header::CONTENT_TYPE, content_type)
        .header("X-Content-Type-Options", "nosniff")
        .header(header::ACCEPT_RANGES, "bytes");
    if let Some(tag) = etag {
        builder = builder.header(header::ETAG, tag);
    }
    for name in [header::CONTENT_LENGTH, header::CONTENT_RANGE] {
        if let Some(v) = upstream.headers().get(&name) {
            builder = builder.header(name, v.clone());
        }
    }
    let body = if head {
        axum::body::Body::empty()
    } else {
        axum::body::Body::from_stream(futures_util::stream::unfold(Some(upstream), |state| async move {
            let mut r = state?;
            match r.chunk().await {
                Ok(Some(b)) => Some((Ok::<_, std::io::Error>(b), Some(r))),
                Ok(None) => None,
                Err(e) => Some((Err(std::io::Error::other(e)), None)),
            }
        }))
    };
    builder.body(body).unwrap_or_else(|_| error_response(fail("cloud_request_failed", 502)))
}

// ---------------------------------------------------------------- handlers

pub async fn configuration() -> Response {
    let port = api_port();
    let managed: Vec<&str> = PROVIDERS.iter().copied().filter(|p| managed_input(p, port).is_some()).collect();
    respond(
        200,
        json!({
            "redirectUri": local_callback("cloud-accounts"),
            "mode": "local-credentials",
            "managed": managed,
            "googleClient": shared_google_client(port).is_some(),
        }),
    )
}

pub async fn managed(body: Bytes) -> Response {
    let run = || -> Result<Value, Fail> {
        let body = body_json(&body);
        let obj = body.as_object().ok_or_else(invalid)?;
        if obj.len() != 1 {
            return Err(invalid());
        }
        let provider = obj.get("provider").and_then(Value::as_str).filter(|p| PROVIDERS.contains(p)).ok_or_else(invalid)?;
        let input = managed_input(provider, api_port()).ok_or_else(|| fail("managed_oauth_unavailable", 409))?;
        create(&*open_db()?, &Value::Object(input))
    };
    reply(run(), 201)
}

pub async fn list_accounts() -> Response {
    reply(open_db().and_then(|c| list(&c)).map(Value::Array), 200)
}

pub async fn create_account(body: Bytes) -> Response {
    let run = || -> Result<Value, Fail> {
        let input = with_shared_google_client(body_json(&body))?;
        create(&*open_db()?, &input)
    };
    reply(run(), 201)
}

pub async fn configure_account(AxPath(id): AxPath<String>, body: Bytes) -> Response {
    let run = || -> Result<Value, Fail> {
        let id = param_id(&id)?;
        let input = with_shared_google_client(body_json(&body))?;
        let account = configure(&*open_db()?, &id, &input)?;
        invalidate_playback(&id);
        Ok(account)
    };
    reply(run(), 200)
}

pub async fn oauth_start(AxPath(id): AxPath<String>, headers: HeaderMap, ext: axum::http::Extensions) -> Response {
    let run = || -> Result<Value, Fail> {
        let id = param_id(&id)?;
        let conn = open_db()?;
        if let Some(account) = list(&conn)?.into_iter().find(|a| a["id"] == id.as_str()) {
            if !callback_reaches_api(account["redirectUri"].as_str().unwrap_or(""), api_port()) {
                return Err(fail("redirect_uri_mismatch", 400));
            }
        }
        let (url, state_key, redirect) = start(&conn, &id)?;
        invalidate_playback(&id);
        Ok(json!({ "url": url, "state": state_key, "mode": oauth_launch_mode(&headers, remote_address(&ext).as_deref(), &redirect) }))
    };
    reply(run(), 200)
}

pub async fn oauth_status(AxPath(id): AxPath<String>, Query(q): Query<HashMap<String, String>>) -> Response {
    let run = || -> Result<Value, Fail> {
        let id = param_id(&id)?;
        let state_key = q.get("state").filter(|s| is_state(s)).ok_or_else(invalid)?;
        let conn = open_db()?;
        row(&conn, &id)?;
        let st = lock();
        let result = st
            .outcomes
            .iter()
            .find(|(k, _)| k == state_key)
            .map(|(_, o)| o)
            .filter(|o| o.id == id && o.expires > now_ms())
            .map(|o| o.result.clone())
            .unwrap_or_else(|| "expired".into());
        Ok(json!({ "result": result }))
    };
    reply(run(), 200)
}

pub async fn oauth_cancel(AxPath(id): AxPath<String>) -> Response {
    let run = || -> Result<Value, Fail> {
        let id = param_id(&id)?;
        cancel(&*open_db()?, &id)?;
        Ok(json!({ "ok": true }))
    };
    reply(run(), 200)
}

pub async fn oauth_callback(Query(q): Query<HashMap<String, String>>) -> Response {
    let state_key = q.get("state").cloned().unwrap_or_default();
    let error = q.get("error").filter(|e| !e.is_empty()).cloned();
    let result = complete_oauth(&state_key, q.get("code").map(String::as_str), error.as_deref()).await;
    let status = if result.is_ok() { StatusCode::OK } else { StatusCode::BAD_REQUEST };
    (status, [(header::CACHE_CONTROL, "no-store"), (header::CONTENT_TYPE, "text/html; charset=utf-8")], oauth_result_page(&result)).into_response()
}

pub async fn oauth_complete(body: Bytes) -> Response {
    let body = body_json(&body);
    let parsed = body.get("url").and_then(Value::as_str).filter(|u| u.encode_utf16().count() <= 8192).and_then(|u| url::Url::parse(u.trim()).ok()).and_then(|u| {
        let get = |k: &str| u.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.to_string()).filter(|v| !v.is_empty());
        let state_key = get("state").unwrap_or_default();
        is_state(&state_key).then(|| (state_key, get("code"), get("error")))
    });
    let Some((state_key, code, error)) = parsed else {
        return respond(400, json!({ "code": "invalid_oauth_url", "message": "Paste the full address from the browser address bar." }));
    };
    match complete_oauth(&state_key, code.as_deref(), error.as_deref()).await {
        Ok(()) => respond(200, json!({ "ok": true })),
        Err((code, message)) => respond(400, json!({ "code": code, "message": message })),
    }
}

pub async fn delete_account(AxPath(id): AxPath<String>) -> Response {
    let run = || -> Result<Value, Fail> {
        let id = param_id(&id)?;
        let conn = open_db()?;
        remove(&conn, &id)?;
        invalidate_playback(&id);
        mark_catalog_source_disconnected(&conn, &id)?;
        Ok(json!({ "ok": true }))
    };
    reply(run(), 200)
}

pub async fn logout_account(AxPath(id): AxPath<String>) -> Response {
    let run = || -> Result<Value, Fail> {
        let id = param_id(&id)?;
        let conn = open_db()?;
        logout(&conn, &id)?;
        invalidate_playback(&id);
        mark_catalog_source_disconnected(&conn, &id)?;
        Ok(json!({ "ok": true }))
    };
    reply(run(), 200)
}

// ---------------------------------------------------------------- metadata snapshot

/// `isCloudMetadataPath` = cloud || drive || NAS media path.
pub(crate) fn is_cloud_metadata_path(path: &str) -> bool {
    crate::controllers::media_copies_bulk::parse_cloud_media_path_full(path).is_some()
        || crate::controllers::media_copies_bulk::parse_drive_media_path(path).is_some()
        || crate::controllers::media_relink::parse_nas_media_path(path).is_some()
}

fn sql_value(v: rusqlite::types::ValueRef<'_>) -> Value {
    use rusqlite::types::ValueRef;
    match v {
        ValueRef::Integer(i) => json!(i),
        ValueRef::Real(f) => serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null),
        ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).into_owned()),
        _ => Value::Null,
    }
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// JS `a || fallback`.
fn or_else(a: Option<&Value>, fallback: Value) -> Value {
    a.filter(|v| truthy(v)).cloned().unwrap_or(fallback)
}

/// `nasThumbnailVersion(file)`: a JPEG of at least 128 bytes -> floor(mtimeMs), min 1.
pub(crate) fn nas_thumbnail_version(file: &std::path::Path) -> Option<i64> {
    use std::io::Read;
    let info = std::fs::metadata(file).ok()?;
    if !info.is_file() || info.len() < 128 {
        return None;
    }
    let mut header = [0u8; 2];
    std::fs::File::open(file).ok()?.read_exact(&mut header).ok()?;
    if header != [0xff, 0xd8] {
        return None;
    }
    let ms = info.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as i64;
    Some(ms.max(1))
}

/// `nasThumbnailSnapshot(db, id)` (api/services/nas/mediaAssetsState.ts).
fn nas_thumbnail_snapshot(conn: &Connection, lib: &std::path::Path, id: i64, path: &str, type_id: Option<i64>, out: &mut Map<String, Value>) {
    if crate::controllers::media_relink::parse_nas_media_path(path).is_none() {
        return;
    }
    let kind: Option<String> = type_id
        .and_then(|t| conn.query_row("SELECT type FROM main.mediaTypes WHERE id = ?1", [t], |r| r.get(0)).optional().ok().flatten());
    let folder = match kind.as_deref().filter(|k| !k.is_empty()).unwrap_or("video") {
        "image" => "images",
        "audio" => "audios",
        _ => "videos",
    };
    let thumb = lib.join("media").join(folder).join("thumbs").join(format!("{id}.jpg"));
    if let Some(version) = nas_thumbnail_version(&thumb) {
        out.insert("thumbnailState".into(), json!("ready"));
        out.insert("thumbnailVersion".into(), json!(version));
        return;
    }
    let state = std::fs::read(lib.join("media").join("nas-assets").join(format!("{id}.json")))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(|s| {
            s.get("source").and_then(Value::as_str) == Some(path)
                && s.get("retryAt").and_then(Value::as_f64).is_some_and(f64::is_finite)
                && matches!(s.get("thumbnail").and_then(Value::as_str), Some("ready" | "unavailable" | "pending"))
        });
    let unavailable = state.as_ref().and_then(|s| s.get("thumbnail")).and_then(Value::as_str) == Some("unavailable");
    out.insert("thumbnailState".into(), json!(if unavailable { "unavailable" } else { "pending" }));
}

fn row_map(conn: &Connection, sql: &str, id: i64) -> Option<Map<String, Value>> {
    conn.query_row(sql, [id], |r| {
        let names: Vec<String> = r.as_ref().column_names().map(|n| n.to_string()).collect();
        let mut m = Map::new();
        for (i, name) in names.into_iter().enumerate() {
            m.insert(name, sql_value(r.get_ref(i)?));
        }
        Ok(m)
    })
    .optional()
    .ok()
    .flatten()
}

/// `readCloudMediaMetadata(db, mediaId)` (api/services/cloudAccounts).
pub(crate) fn read_cloud_media_metadata(conn: &Connection, lib: &std::path::Path, id: i64) -> Option<Value> {
    let card = row_map(conn, "SELECT id, path, filesize, mediaTypeId, deletedAt FROM main.media WHERE id = ?1", id)?;
    if truthy(card.get("deletedAt").unwrap_or(&Value::Null)) {
        return None;
    }
    let path = card.get("path").and_then(Value::as_str).unwrap_or("").to_string();
    let video = row_map(conn, "SELECT * FROM main.videoMetadata WHERE mediaId = ?1", id);
    let image = row_map(conn, "SELECT * FROM main.imageMetadata WHERE mediaId = ?1", id);
    let v = |k: &str| video.as_ref().and_then(|m| m.get(k));
    let i = |k: &str| image.as_ref().and_then(|m| m.get(k));
    let mut out = Map::new();
    nas_thumbnail_snapshot(conn, lib, id, &path, card.get("mediaTypeId").and_then(Value::as_i64), &mut out);
    out.insert("id".into(), json!(id));
    out.insert("path".into(), card.get("path").cloned().unwrap_or(Value::Null));
    out.insert("filesize".into(), or_else(card.get("filesize"), json!(0)));
    out.insert("width".into(), or_else(i("width").filter(|x| truthy(x)).or(v("width")), json!(0)));
    out.insert("height".into(), or_else(i("height").filter(|x| truthy(x)).or(v("height")), json!(0)));
    for k in ["duration", "bitrate", "fps"] {
        out.insert(k.into(), or_else(v(k), json!(0)));
    }
    for k in ["title", "artist", "album", "codec"] {
        out.insert(k.into(), or_else(v(k), Value::Null));
    }
    if image.is_some() {
        out.insert("orientation".into(), or_else(i("orientation"), json!(1)));
    }
    Some(Value::Object(out))
}

/// `z.object({ids: z.array(z.number().int().positive()).min(1).max(64)}).strict()`, deduped in order.
fn snapshot_ids(body: &Value) -> Result<Vec<i64>, Fail> {
    let obj = body.as_object().filter(|o| o.len() == 1).ok_or_else(invalid)?;
    let ids = obj.get("ids").and_then(Value::as_array).filter(|a| (1..=64).contains(&a.len())).ok_or_else(invalid)?;
    let mut out: Vec<i64> = Vec::new();
    for id in ids {
        let n = id.as_f64().filter(|f| f.fract() == 0.0 && *f > 0.0 && *f <= i64::MAX as f64).ok_or_else(invalid)? as i64;
        if !out.contains(&n) {
            out.push(n);
        }
    }
    Ok(out)
}

/// `z.object({ms: z.number().int().min(0).max(NAS_INTERACTION_HOLD_MAX_MS)}).strict()`.
fn hold_ms(body: &Value) -> Result<u64, Fail> {
    let obj = body.as_object().filter(|o| o.len() == 1).ok_or_else(invalid)?;
    let max = crate::services::nas_media_assets::NAS_INTERACTION_HOLD_MAX_MS as f64;
    let ms = obj.get("ms").and_then(Value::as_f64).filter(|f| f.fract() == 0.0 && (0.0..=max).contains(f)).ok_or_else(invalid)?;
    Ok(ms as u64)
}

/// POST /metadata/hold {ms} — the UI repeats this while the user scrolls a page
/// with remote cards: NAS probes and previews wait meanwhile.
pub async fn metadata_hold(body: Bytes) -> Response {
    match hold_ms(&body_json(&body)) {
        Ok(ms) => {
            crate::services::nas_media_assets::hold_background_work(ms);
            StatusCode::NO_CONTENT.into_response()
        }
        Err(f) => error_response(f),
    }
}

pub async fn metadata_snapshot(body: Bytes) -> Response {
    let run = || -> Result<Value, Fail> {
        let ids = snapshot_ids(&body_json(&body))?;
        let db = runtime::active_db().ok_or_else(|| fail("cloud_request_failed", 502))?;
        let lib = std::path::Path::new(&db).parent().map(std::path::Path::to_path_buf).unwrap_or_default();
        let conn = open_db()?;
        let items: Vec<Value> = ids
            .into_iter()
            .filter_map(|id| read_cloud_media_metadata(&conn, &lib, id))
            .filter(|item| item.get("path").and_then(Value::as_str).is_some_and(is_cloud_metadata_path))
            .collect();
        Ok(json!({ "items": items }))
    };
    reply(run(), 200)
}

/// `isCloudMediaPath(value)` (shared/cloudAccounts.ts).
fn is_cloud_media_path(path: &str) -> bool {
    crate::controllers::media_copies_bulk::parse_cloud_media_path_full(path).is_some()
}

/// POST /media/:mediaId/frame — `saveWebVideoFrame(db, id, WebVideoFrameSchema.parse(body), isCloudMediaPath)`.
pub async fn media_frame(AxPath(id): AxPath<String>, body: Bytes) -> Response {
    let Ok(media_id) = media_param(&id) else { return error_response(invalid()) };
    let Ok((image, target, mark_id)) = crate::controllers::web_video::validate_frame(&body_json(&body)) else {
        return error_response(invalid());
    };
    let Some(db) = runtime::active_db() else { return error_response(fail("cloud_request_failed", 502)) };
    match crate::services::web_video::save_web_video_frame(&db, media_id as f64, &target, mark_id, &image, is_cloud_media_path).await {
        Ok(()) => respond(200, json!({ "ok": true })),
        Err(_) => error_response(fail("cloud_request_failed", 502)),
    }
}

/// GET /:id/files?key&pageToken — one folder page from the provider.
pub async fn list_files(AxPath(id): AxPath<String>, Query(q): Query<HashMap<String, String>>) -> Response {
    let run = async {
        let id = param_id(&id)?;
        let adapter = crate::services::cloud_adapter::adapter(&*open_db()?, &id)?;
        let key = q.get("key").filter(|k| !k.is_empty()).map_or("root", String::as_str);
        if !crate::services::cloud_adapter::is_cloud_key(key) {
            return Err(invalid());
        }
        let page_token = q.get("pageToken").map(String::as_str);
        if page_token.is_some_and(|t| t.encode_utf16().count() > 8192) {
            return Err(invalid());
        }
        adapter.list(key, page_token).await
    };
    reply(run.await, 200)
}

/// GET /:id/metadata?key — one provider object.
pub async fn file_metadata(AxPath(id): AxPath<String>, Query(q): Query<HashMap<String, String>>) -> Response {
    let run = async {
        let id = param_id(&id)?;
        let adapter = crate::services::cloud_adapter::adapter(&*open_db()?, &id)?;
        let key = q.get("key").map(String::as_str).filter(|k| crate::services::cloud_adapter::is_cloud_key(k)).ok_or_else(invalid)?;
        adapter.stat(key).await
    };
    reply(run.await, 200)
}

/// GET /:id/stream?key — proxies a playable provider file (Range-aware).
pub async fn stream_file(
    AxPath(id): AxPath<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: axum::http::HeaderMap,
) -> Response {
    let run = async {
        let id = param_id(&id)?;
        let key = q.get("key").filter(|k| crate::services::cloud_adapter::is_cloud_key(k)).ok_or_else(invalid)?.clone();
        let adapter = crate::services::cloud_adapter::adapter(&*open_db()?, &id)?;
        let file = adapter.stat(&key).await?;
        let content_type = file.get("contentType").and_then(Value::as_str).unwrap_or_default().to_string();
        static PLAYABLE: OnceLock<regex::Regex> = OnceLock::new();
        let playable = PLAYABLE
            .get_or_init(|| regex::Regex::new(r"^(video/|audio/|image/(jpeg|png|gif|webp|avif|bmp)$)").expect("regex"))
            .is_match(&content_type);
        if file.get("isDirectory").and_then(Value::as_bool).unwrap_or(false) || !playable {
            return Err(fail("cloud_request_failed", 415));
        }
        let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok()).map(str::to_string);
        let upstream = adapter.read(&key, range.as_deref()).await?;
        Ok((content_type, upstream))
    };
    match run.await {
        Ok((content_type, upstream)) => proxy_response(upstream, content_type, None, false),
        Err(f) => error_response(f),
    }
}

/// GET /media/:mediaId/playable — offline copy, or a new 6 h playback session.
pub async fn media_playable(AxPath(id): AxPath<String>) -> Response {
    let run = async {
        let media_id = media_param(&id)?;
        let db = runtime::active_db().ok_or_else(|| fail("cloud_request_failed", 502))?;
        let (target, offline, adapter) = {
            let conn = open_db()?;
            let target = crate::controllers::source_catalog::cloud_target(&conn, media_id).map_err(|s| fail("cloud_request_failed", s))?;
            let offline = crate::controllers::source_catalog::offline_playback(&conn, &db, media_id, &target.name);
            let adapter = match offline {
                Some(_) => None,
                None => Some(crate::services::cloud_adapter::adapter(&conn, &target.connection_id)?),
            };
            (target, offline, adapter)
        };
        if let Some(payload) = offline {
            return Ok(payload);
        }
        let Some(adapter) = adapter else { return Err(fail("cloud_request_failed", 502)) };
        let file = adapter.stat(&target.resource_key).await?;
        assert_playback_current(&db, media_id, &target)?;
        let content_type = file.get("contentType").and_then(Value::as_str).unwrap_or_default();
        if file.get("isDirectory").and_then(Value::as_bool).unwrap_or(false) || !is_playable_type(content_type) {
            return Err(fail("unsupported_media", 415));
        }
        let version = file.get("version").and_then(Value::as_str).unwrap_or_default().to_string();
        if version.is_empty() || (!target.version.is_empty() && version != target.version) {
            return Err(fail("source_version_changed", 409));
        }
        let session_id = crate::services::change_history::random_uuid();
        let now = now_ms();
        let session = PlaybackSession {
            media_id,
            connection_id: target.connection_id.clone(),
            version,
            size: file.get("size").cloned().unwrap_or(Value::Null),
            expires: now + 6.0 * 60.0 * 60_000.0,
            adapter,
            db,
            target: target.clone(),
        };
        if let Ok(mut sessions) = playback_sessions().lock() {
            sessions.retain(|(_, s)| s.expires > now);
            while sessions.len() >= 100 {
                sessions.remove(0);
            }
            sessions.push((session_id.clone(), session));
        }
        Ok(json!({ "url": format!("/api/cloud-accounts/media/{media_id}/stream?session={session_id}"), "kind": "mp4",
                   "title": target.name, "qualities": [], "quality": null, "adaptive": false }))
    };
    reply(run.await, 200)
}

/// GET|HEAD /media/:mediaId/stream?session — Range proxy for a playback session.
pub async fn media_stream(
    AxPath(id): AxPath<String>,
    Query(q): Query<HashMap<String, String>>,
    method: axum::http::Method,
    headers: axum::http::HeaderMap,
) -> Response {
    let run = async {
        let media_id = media_param(&id)?;
        let session_id = q.get("session").map(String::as_str).unwrap_or_default();
        param_id(session_id)?;
        let lookup = || playback_sessions().lock().ok().and_then(|s| s.iter().find(|(k, _)| k == session_id).map(|(_, v)| v.clone()));
        let session = lookup().filter(|s| s.expires > now_ms() && s.media_id == media_id).ok_or_else(|| fail("expired_session", 410))?;
        let key = session.target.resource_key.clone();
        let check = || async {
            assert_playback_current(&session.db, media_id, &session.target)?;
            let file = session.adapter.stat(&key).await?;
            assert_playback_current(&session.db, media_id, &session.target)?;
            if lookup().is_none() {
                return Err(fail("expired_session", 410));
            }
            let version = file.get("version").and_then(Value::as_str).unwrap_or_default();
            let size = file.get("size").cloned().unwrap_or(Value::Null);
            if file.get("isDirectory").and_then(Value::as_bool).unwrap_or(false) || version != session.version || size != session.size {
                return Err(fail("source_version_changed", 409));
            }
            Ok(file)
        };
        let file = check().await?;
        let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok()).map(str::to_string);
        let upstream = session.adapter.read(&key, range.as_deref()).await?;
        // Catch a replacement during request setup before sending any bytes.
        check().await?;
        let content_type = file.get("contentType").and_then(Value::as_str).unwrap_or_default().to_string();
        let digest: String = Sha256::digest(session.version.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        Ok(proxy_response(upstream, content_type, Some(format!("\"{digest}\"")), method == axum::http::Method::HEAD))
    };
    run.await.unwrap_or_else(error_response)
}

/// `path.posix.extname(name).slice(1).toLowerCase()`.
pub(crate) fn posix_ext(name: &str) -> String {
    let base = name.rsplit('/').next().unwrap_or(name);
    match base.rfind('.') {
        Some(i) if i > 0 && base[..i].chars().any(|c| c != '.') => base[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// `fillCloudMediaMetadata(db, mediaId, kind, file)` — fills gaps only.
pub(crate) fn fill_cloud_media_metadata(conn: &Connection, media_id: i64, kind: &str, file: &Value) -> Result<(), String> {
    fill_cloud_media_metadata_with(conn, media_id, kind, file, false)
}

/// `fillCloudMediaMetadata(db, mediaId, kind, file, {overwriteTechnical})`: user
/// edits, playback position and known technical fields are retained, unless
/// `overwrite_technical` (an explicit re-probe) replaces the measured fields
/// (codec included) and the file size with new values; title, artist and album stay.
pub(crate) fn fill_cloud_media_metadata_with(
    conn: &Connection,
    media_id: i64,
    kind: &str,
    file: &Value,
    overwrite_technical: bool,
) -> Result<(), String> {
    use crate::repositories::{image_metadata, media, video_metadata};
    use crate::services::cloud_adapter::{positive, text};
    if !matches!(kind, "video" | "audio" | "image") {
        return Ok(());
    }
    let image = kind == "image";
    let current = if image { image_metadata::find_by_media_id(conn, media_id) } else { video_metadata::find_by_media_id(conn, media_id) }
        .map_err(|e| e.to_string())?;
    let fields: &[&str] = if image {
        &["width", "height"]
    } else if kind == "audio" {
        &["duration", "bitrate", "codec", "title", "artist", "album"]
    } else {
        &["duration", "width", "height", "bitrate", "fps", "codec"]
    };
    let meta = file.get("mediaMetadata");
    let mut patch = Map::new();
    for key in fields {
        let value = meta.and_then(|m| m.get(*key));
        let previous = current.get(*key);
        if matches!(*key, "codec" | "title" | "artist" | "album") {
            let blank = !previous.and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty());
            if let Some(v) = text(value) {
                let replace = overwrite_technical && *key == "codec" && previous.and_then(Value::as_str) != Some(v.as_str());
                if blank || replace {
                    patch.insert((*key).into(), json!(v));
                }
            }
        } else if let Some(v) = positive(value) {
            let replace = match positive(previous) {
                None => true,
                Some(p) => overwrite_technical && p != v,
            };
            if replace {
                patch.insert((*key).into(), value.cloned().unwrap_or(Value::Null));
            }
        }
    }
    if image {
        if !patch.is_empty() {
            let mut merged = Map::new();
            merged.insert("mediaId".into(), json!(media_id));
            if let Value::Object(c) = &current {
                merged.extend(c.clone());
            }
            merged.extend(patch);
            image_metadata::upsert(conn, &merged).map_err(|e| e.to_string())?;
        }
    } else if current.is_null() || !patch.is_empty() {
        video_metadata::update_by_media_id(conn, media_id, &patch).map_err(|e| e.to_string())?;
    }
    let filesize: Option<Value> = conn
        .query_row("SELECT filesize FROM media WHERE id = ?1", [media_id], |r| r.get::<_, Option<f64>>(0))
        .optional()
        .map_err(|e| e.to_string())?
        .map(|f| f.map_or(Value::Null, crate::services::cloud_adapter::num_value));
    let size = file.get("size").and_then(Value::as_f64).filter(|s| s.fract() == 0.0 && *s > 0.0 && *s <= 9_007_199_254_740_991.0);
    if let (Some(card_size), Some(size)) = (filesize, size) {
        let replace = match positive(Some(&card_size)) {
            None => true,
            Some(p) => overwrite_technical && p != size,
        };
        if replace {
            let mut data = Map::new();
            data.insert("filesize".into(), crate::services::cloud_adapter::num_value(size));
            media::update_by_id(conn, media_id, &data, false)?;
        }
    }
    Ok(())
}

/// POST /:id/import {key} — `importCloudFile(db, id, key, adapter)`.
pub async fn import_file(AxPath(id): AxPath<String>, body: Bytes) -> Response {
    let run = async {
        let id = param_id(&id)?;
        let body = body_json(&body);
        let key = match body.as_object() {
            Some(o) if o.len() == 1 => o.get("key").and_then(Value::as_str).filter(|k| crate::services::cloud_adapter::is_cloud_key(k)),
            _ => None,
        }
        .ok_or_else(invalid)?
        .to_string();
        let db = runtime::active_db().ok_or_else(|| fail("cloud_request_failed", 502))?;
        let adapter = {
            let conn = open_db()?;
            let adapter = crate::services::cloud_adapter::adapter(&conn, &id)?;
            let provider: Option<String> = conn
                .query_row("SELECT provider FROM sourceConnections WHERE id = ?1", [&id], |r| r.get(0))
                .optional()
                .map_err(|_| fail("cloud_request_failed", 502))?;
            if provider.as_deref() != Some(adapter.provider()) {
                return Err(fail("account_not_found", 404));
            }
            adapter
        };
        let file = adapter.stat(&key).await?;
        if runtime::active_db().as_deref() != Some(db.as_str()) {
            return Err(fail("library_changed", 409));
        }
        let name = file.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
        let kind = crate::controllers::copy_discovery::media_file_kind(&name);
        let content_type = file.get("contentType").and_then(Value::as_str).unwrap_or_default();
        let size = file.get("size").and_then(Value::as_f64).filter(|s| s.fract() == 0.0 && *s > 0.0 && *s <= 9_007_199_254_740_991.0);
        let is_dir = file.get("isDirectory").and_then(Value::as_bool).unwrap_or(false);
        let (Some(kind), Some(size), false) = (kind, size, is_dir) else { return Err(fail("unsupported_media", 415)) };
        if !content_type.starts_with(&format!("{kind}/")) {
            return Err(fail("unsupported_media", 415));
        }
        let resource_key = file.get("resourceKey").and_then(Value::as_str).unwrap_or_default().to_string();
        if !crate::services::cloud_adapter::is_cloud_key(&resource_key) {
            return Err(invalid());
        }
        let version = file.get("version").cloned().unwrap_or(Value::Null);
        let provider = adapter.provider().to_string();
        let db_err = |_| fail("cloud_request_failed", 502);
        let mut conn = open_db()?;
        let type_row = crate::repositories::media_types::find_by_type(&conn, kind).map_err(db_err)?;
        let Some(type_id) = type_row.get("id").and_then(Value::as_i64) else { return Err(fail("media_type_unavailable", 400)) };
        let media_path = format!("{provider}://{id}/{}", crate::services::scraper::encode_uri_component(&resource_key));
        let existing = crate::repositories::media::find_by_path_variants(&conn, &[media_path.to_lowercase()]).map_err(db_err)?;
        let deleted = existing.as_ref().and_then(|r| r.get("deletedAt")).is_some_and(|d| !d.is_null());
        let in_trash: Option<i64> = conn
            .query_row("SELECT id FROM media WHERE trashOriginalPath = ?1", [&media_path], |r| r.get(0))
            .optional()
            .map_err(db_err)?;
        if deleted || in_trash.is_some() {
            return Err(fail("media_in_trash", 409));
        }
        let tx = conn.transaction().map_err(db_err)?;
        let (row, created) = crate::repositories::media::find_or_create_by_path(
            &tx,
            &media_path,
            Some(&name),
            Some(&name),
            Some(&posix_ext(&name)),
            Some(size),
            None,
            Some(type_id),
        )
        .map_err(db_err)?;
        let media_id = row.get("id").and_then(Value::as_i64).ok_or_else(|| fail("cloud_request_failed", 502))?;
        fill_cloud_media_metadata(&tx, media_id, kind, &file).map_err(|_| fail("cloud_request_failed", 502))?;
        let location: Option<String> = tx
            .query_row(
                "SELECT id FROM mediaLocations WHERE connectionId = ?1 AND resourceKey = ?2",
                [&id, &resource_key],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_err)?;
        let version = match &version {
            Value::String(s) => Some(s.clone()),
            Value::Null => None,
            v => Some(v.to_string()),
        };
        let verified = crate::timestamps::now_iso(&tx).map_err(db_err)?;
        match location {
            Some(loc) => tx.execute(
                "UPDATE mediaLocations SET version = ?1, availability = 'available', lastVerifiedAt = ?2 WHERE id = ?3",
                rusqlite::params![version, verified, loc],
            ),
            None => tx.execute(
                "INSERT INTO mediaLocations (id, mediaId, connectionId, resourceKey, version, availability, lastVerifiedAt)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'available', ?6)",
                rusqlite::params![crate::services::change_history::random_uuid(), media_id, id, resource_key, version, verified],
            ),
        }
        .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
        let title = row.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).map_or(name.clone(), str::to_string);
        Ok(json!({ "id": media_id, "title": title, "created": created }))
    };
    reply(run.await, 200)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_overwrites_technical_fields_only_when_asked() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE media (id INTEGER PRIMARY KEY, filesize INTEGER, updatedAt TEXT);
             CREATE TABLE videoMetadata (mediaId INTEGER, duration INTEGER, width INTEGER, height INTEGER, bitrate INTEGER,
               fps INTEGER, time INTEGER, codec TEXT, title TEXT, artist TEXT, album TEXT);
             INSERT INTO media VALUES (1, 100, NULL);
             INSERT INTO videoMetadata VALUES (1, 10, NULL, NULL, 500, NULL, 7, 'mp3', 'Old', 'A', 'B');",
        )
        .unwrap();
        let file = json!({"size": 200, "mediaMetadata": {
            "duration": 12, "bitrate": 0, "codec": " aac ", "title": "New", "artist": "C", "album": "D"
        }});
        let row = |c: &Connection| {
            c.query_row("SELECT m.filesize, v.duration, v.bitrate, v.codec, v.title, v.time FROM media m JOIN videoMetadata v ON v.mediaId = m.id", [], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, i64>(5)?))
            })
            .unwrap()
        };
        // Gap filling keeps every known value.
        fill_cloud_media_metadata(&conn, 1, "audio", &file).unwrap();
        assert_eq!(row(&conn), (100, 10, 500, "mp3".into(), "Old".into(), 7));
        // An explicit re-probe replaces measured fields and the size; a zero never wipes, tags and position stay.
        fill_cloud_media_metadata_with(&conn, 1, "audio", &file, true).unwrap();
        assert_eq!(row(&conn), (200, 12, 500, "aac".into(), "Old".into(), 7));
    }

    #[test]
    fn hold_body_is_strict() {
        assert_eq!(hold_ms(&json!({"ms": 0})).ok(), Some(0));
        assert_eq!(hold_ms(&json!({"ms": 5000})).ok(), Some(5000));
        assert!(hold_ms(&json!({"ms": 5001})).is_err());
        assert!(hold_ms(&json!({"ms": -1})).is_err());
        assert!(hold_ms(&json!({"ms": 1.5})).is_err());
        assert!(hold_ms(&json!({"ms": "10"})).is_err());
        assert!(hold_ms(&json!({})).is_err());
        assert!(hold_ms(&json!({"ms": 10, "x": 1})).is_err());
        assert!(hold_ms(&json!([10])).is_err());
    }

    #[test]
    fn launch_mode_uses_socket_and_forwarded_addresses() {
        let none = HeaderMap::new();
        let local = "http://127.0.0.1:12321/cb";
        assert_eq!(oauth_launch_mode(&none, Some("127.0.0.1"), local), "callback");
        assert_eq!(oauth_launch_mode(&none, Some("::ffff:127.0.0.1"), local), "callback");
        assert_eq!(oauth_launch_mode(&none, Some("192.168.1.5"), local), "paste");
        assert_eq!(oauth_launch_mode(&none, None, local), "paste");
        assert_eq!(oauth_launch_mode(&none, Some("192.168.1.5"), "https://example.com/cb"), "callback");
        let mut fwd = HeaderMap::new();
        fwd.insert("x-forwarded-for", "10.0.0.2, 127.0.0.1".parse().unwrap());
        assert_eq!(oauth_launch_mode(&fwd, Some("127.0.0.1"), local), "paste");
    }

    #[test]
    fn import_name_helpers() {
        assert_eq!(posix_ext("Clip.MP4"), "mp4");
        assert_eq!(posix_ext(".hidden"), "");
        assert_eq!(posix_ext("noext"), "");
        assert_eq!(crate::controllers::copy_discovery::media_file_kind("a.JPG"), Some("image"));
        assert_eq!(crate::controllers::copy_discovery::media_file_kind("a.txt"), None);
    }

    #[test]
    fn input_schema_and_callbacks() {
        let ok = json!({"provider":"dropbox","name":"  Box ","clientId":" a ","redirectUri":"http://127.0.0.1:5/api/cloud-accounts/oauth/callback"});
        let parsed = parse_input(&ok).unwrap();
        assert_eq!(parsed["name"], "Box");
        assert_eq!(parsed.keys().cloned().collect::<Vec<_>>(), ["provider", "name", "clientId", "redirectUri"]);
        let mut bad = ok.clone();
        bad["redirectUri"] = json!("http://127.0.0.1:5/api/other");
        assert!(parse_input(&bad).is_err());
        let mut extra = ok.clone();
        extra["x"] = json!(1);
        assert!(parse_input(&extra).is_err());
        assert!(callback_reaches_api("http://127.0.0.1:5/x", 5));
        assert!(!callback_reaches_api("http://localhost/x", 5));
        assert!(callback_reaches_api("https://example.com/x", 5));
        assert!(is_uuid("57ee4e46-5d80-4b93-81d0-d0e5ee7c2e90"));
    }
}
