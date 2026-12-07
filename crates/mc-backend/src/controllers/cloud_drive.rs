//! `/api/drive/*` — port of `api/routes/CloudDrive.routes.ts`,
//! `api/controllers/CloudDrive.controller.ts` and `api/services/cloudDrive/*`
//! (the single legacy Google Drive connection).
//!
//! Connection settings live in the `<data>/google-drive/configuration` vault and
//! OAuth tokens in `<tokenStorePath>.vault` (Node `createNasCredentialStore`,
//! stored as `{"password": "<json>"}`).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use axum::{
    body::Bytes,
    extract::{Path as AxPath, Query},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};
use sha2::Digest;

use crate::controllers::cloud_accounts::{api_port, callback_reaches_api, local_callback, now_ms};
use crate::services::secret_vault::{self, Vault};

const CONFIG_ID: &str = "57ee4e46-5d80-4b93-81d0-d0e5ee7c2e90";
const TOKEN_ID: &str = "df489adc-cdd5-41ea-8b86-b77600682914";
const DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive";

fn env_flag(name: &str) -> bool {
    std::env::var(name).is_ok_and(|raw| ["1", "true", "yes", "on"].contains(&raw.trim().to_lowercase().as_str()))
}

fn env_trim(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn drive_data_directory() -> PathBuf {
    secret_vault::data_root().join("google-drive")
}

fn config_vault() -> Vault {
    Vault::new(drive_data_directory().join("configuration"))
}

/// The `password` field of a vault credential, parsed as JSON.
fn vault_json(vault: &Vault, id: &str) -> Option<Value> {
    if !vault.has(id).unwrap_or(false) {
        return None;
    }
    let raw: Value = serde_json::from_str(&vault.get(id).ok()?).ok()?;
    serde_json::from_str(raw.get("password").and_then(Value::as_str).unwrap_or("null")).ok()
}

fn vault_put(vault: &Vault, id: &str, value: &Value) -> Result<(), secret_vault::VaultError> {
    vault.set(id, &json!({ "password": value.to_string() }).to_string())
}

fn saved_config() -> Value {
    vault_json(&config_vault(), CONFIG_ID).filter(Value::is_object).unwrap_or_else(|| json!({}))
}

pub(crate) fn normalize_client_secret(value: &str) -> String {
    value.chars().filter(|c| !c.is_whitespace()).collect()
}

/// `GOOGLE_OAUTH_REDIRECT_URI`, ignored when it is a loopback address on another port.
fn env_redirect() -> Option<String> {
    env_trim("GOOGLE_OAUTH_REDIRECT_URI").filter(|v| callback_reaches_api(v, api_port()))
}

fn saved_redirect() -> Option<String> {
    vault_json(&config_vault(), CONFIG_ID)?.get("redirectUri").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)
}

#[derive(Debug, Clone)]
pub(crate) struct DriveConfig {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
    pub mock: bool,
    pub configured: bool,
    pub token_store_path: PathBuf,
}

fn token_store_path() -> PathBuf {
    match env_trim("MEDIA_CHIPS_DRIVE_TOKEN_PATH") {
        Some(p) => std::path::absolute(&p).unwrap_or_else(|_| PathBuf::from(p)),
        None => drive_data_directory().join("tokens.json"),
    }
}

/// `getDriveConfig()` — saved settings, falling back to the environment.
pub(crate) fn drive_config() -> DriveConfig {
    let saved = saved_config();
    let field = |k: &str| saved.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    let client_id = field("clientId").or_else(|| std::env::var("GOOGLE_OAUTH_CLIENT_ID").ok()).unwrap_or_default().trim().to_string();
    let client_secret =
        normalize_client_secret(&field("clientSecret").or_else(|| std::env::var("GOOGLE_OAUTH_CLIENT_SECRET").ok()).unwrap_or_default());
    let redirect_uri = field("redirectUri").or_else(env_redirect).unwrap_or_else(|| local_callback("drive")).trim().to_string();
    let mock = env_flag("MEDIA_CHIPS_DRIVE_MOCK");
    let configured = mock || (!client_id.is_empty() && !client_secret.is_empty());
    DriveConfig { client_id, client_secret, redirect_uri, mock, configured, token_store_path: token_store_path() }
}

pub(crate) fn has_saved_configuration() -> bool {
    config_vault().has(CONFIG_ID).unwrap_or(false)
}

pub(crate) fn uses_automatic_redirect() -> bool {
    saved_redirect().is_none() && env_redirect().is_none()
}

// ---------------------------------------------------------------- token store

fn token_vault(config: &DriveConfig) -> Vault {
    let mut dir = config.token_store_path.clone().into_os_string();
    dir.push(".vault");
    Vault::new(PathBuf::from(dir))
}

/// `createTokenStore(path).get()` — vault first, then a legacy plain `tokens.json` (migrated).
pub(crate) fn tokens(config: &DriveConfig) -> Option<Value> {
    let vault = token_vault(config);
    if vault.has(TOKEN_ID).unwrap_or(false) {
        return vault_json(&vault, TOKEN_ID).filter(|v| !v.is_null());
    }
    let legacy: Value = serde_json::from_str(&std::fs::read_to_string(&config.token_store_path).ok()?).ok()?;
    if !legacy.get("accessToken").is_some_and(|t| t.as_str().is_some_and(|s| !s.is_empty())) {
        return None;
    }
    let _ = vault_put(&vault, TOKEN_ID, &legacy);
    let _ = std::fs::remove_file(&config.token_store_path);
    Some(legacy)
}

pub(crate) fn set_tokens(config: &DriveConfig, value: &Value) -> Result<(), secret_vault::VaultError> {
    vault_put(&token_vault(config), TOKEN_ID, value)
}

pub(crate) fn clear_tokens(config: &DriveConfig) {
    let _ = token_vault(config).delete(TOKEN_ID);
    let _ = std::fs::remove_file(&config.token_store_path);
}

// ---------------------------------------------------------------- OAuth state

#[derive(Default)]
pub(crate) struct OAuthState {
    pub generation: u64,
    pub pending: HashMap<String, f64>,
    pub verifiers: HashMap<String, String>,
    /// state -> (result, expires, error)
    pub completed: HashMap<String, (&'static str, f64, Option<String>)>,
}

impl OAuthState {
    pub(crate) fn clear(&mut self) {
        self.generation += 1;
        self.pending.clear();
        self.verifiers.clear();
        self.completed.clear();
    }

    fn result(&self, state: &str) -> &'static str {
        let now = now_ms();
        if self.pending.get(state).copied().unwrap_or(0.0) > now {
            return "waiting";
        }
        match self.completed.get(state) {
            Some((result, expires, _)) if *expires > now => result,
            _ => "expired",
        }
    }
}

pub(crate) fn oauth() -> &'static Mutex<OAuthState> {
    static STATE: OnceLock<Mutex<OAuthState>> = OnceLock::new();
    STATE.get_or_init(Default::default)
}

fn capabilities(full: bool) -> Value {
    json!({ "view": true, "seek": true, "download": true, "move": full, "delete": full })
}

/// `service.status()`.
pub(crate) fn service_status(config: &DriveConfig) -> serde_json::Map<String, Value> {
    let tokens = tokens(config);
    let scope_full = tokens
        .as_ref()
        .and_then(|t| t.get("scope"))
        .and_then(Value::as_str)
        .is_some_and(|s| s.split_whitespace().any(|x| x == DRIVE_SCOPE));
    let authenticated = config.mock
        || tokens.as_ref().is_some_and(|t| {
            let access = t.get("accessToken").and_then(Value::as_str).is_some_and(|s| !s.is_empty());
            let expiry = t.get("expiryDate").and_then(Value::as_f64).filter(|e| *e != 0.0);
            let refresh = t.get("refreshToken").and_then(Value::as_str).is_some_and(|s| !s.is_empty());
            access && (expiry.is_none() || expiry.is_some_and(|e| e > now_ms()) || refresh)
        });
    let mut out = serde_json::Map::new();
    out.insert("configured".into(), json!(config.configured));
    out.insert("capabilities".into(), capabilities(config.mock || scope_full));
    out.insert("mock".into(), json!(config.mock));
    out.insert("authenticated".into(), json!(authenticated));
    out.insert("redirectUri".into(), json!(config.redirect_uri));
    out.insert("scopes".into(), json!([DRIVE_SCOPE]));
    out.insert("hasClientId".into(), json!(!config.client_id.is_empty()));
    out.insert("clientId".into(), json!(config.client_id));
    out
}

// ---------------------------------------------------------------- OAuth client

const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

/// `checkOAuthClient(config)` — probes the client with a deliberately invalid refresh token.
pub(crate) async fn check_oauth_client(config: &DriveConfig) -> Value {
    if config.client_id.is_empty() || config.client_secret.is_empty() {
        return json!({ "reachable": true, "valid": false, "code": "invalid_client" });
    }
    let form = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("grant_type", "refresh_token")
        .append_pair("refresh_token", "mediachips-invalid-refresh-token")
        .append_pair("client_id", &config.client_id)
        .append_pair("client_secret", &config.client_secret)
        .finish();
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(8)).build().unwrap_or_default();
    let send = || {
        client
            .post(GOOGLE_TOKEN_URL)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(form.clone())
            .send()
    };
    // A harmless probe: any failure before a response is retried once.
    let response = match send().await {
        Ok(r) => Ok(r),
        Err(_) => {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            send().await
        }
    };
    let response = match response {
        Ok(r) => r,
        Err(e) => {
            let mut out = json!({ "reachable": false, "valid": false, "code": "network_error" });
            if e.is_timeout() {
                out["networkCode"] = json!("ECONNABORTED");
            }
            return out;
        }
    };
    let status = response.status().as_u16();
    let data: Value = response.bytes().await.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let error = data.get("error").and_then(Value::as_str);
    if status == 400 && error == Some("invalid_grant") {
        return json!({ "reachable": true, "valid": true, "status": status });
    }
    if error == Some("invalid_client") || status == 401 {
        return json!({ "reachable": true, "valid": false, "status": status, "code": "invalid_client" });
    }
    json!({ "reachable": status < 500, "valid": false, "status": status, "code": "unknown" })
}

// ---------------------------------------------------------------- responses

pub(crate) const INVALID: &str = "Invalid Google Drive request.";

/// `failure(res, err)` body: `{code, message}` with `Cache-Control` left to the caller.
pub(crate) fn drive_error(status: u16, code: &str, message: &str) -> Response {
    let status = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (status, Json(json!({ "code": code, "message": message }))).into_response()
}

fn body_json(body: &Bytes) -> Value {
    serde_json::from_slice(body).unwrap_or(Value::Null)
}

/// `logout()` + `playback.invalidate()` + `markCatalogSourceDisconnected(db, 'google-drive')`.
fn disconnect(config: &DriveConfig) -> Result<(), String> {
    oauth().lock().unwrap_or_else(|e| e.into_inner()).clear();
    clear_tokens(config);
    crate::controllers::cloud_accounts::invalidate_playback("google-drive");
    invalidate_drive_playback();
    if crate::runtime::active_db().is_some() {
        let conn = crate::controllers::cloud_accounts::open_db().map_err(|f| f.code)?;
        crate::controllers::cloud_accounts::mark_catalog_source_disconnected(&conn, "google-drive").map_err(|f| f.code)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- handlers

/// GET /status
pub async fn status(Query(q): Query<HashMap<String, String>>) -> Response {
    let config = drive_config();
    let mut out = service_status(&config);
    out.insert("hasSavedConfiguration".into(), json!(has_saved_configuration()));
    out.insert("automaticRedirectUri".into(), json!(uses_automatic_redirect()));
    out.insert("suggestedRedirectUri".into(), json!(local_callback("drive")));
    out.insert("redirectUriMismatch".into(), json!(!callback_reaches_api(&config.redirect_uri, api_port())));
    if let Some(state) = q.get("oauthState") {
        let guard = oauth().lock().unwrap_or_else(|e| e.into_inner());
        out.insert("oauthResult".into(), json!(guard.result(state)));
        if let Some(error) = guard.completed.get(state).and_then(|c| c.2.clone()) {
            out.insert("oauthError".into(), json!(error));
        }
    }
    out.insert("approach".into(), json!("server-side-range-proxy"));
    out.insert("note".into(), json!("Remote library import and streaming; files remain on Google Drive."));
    ([(header::CACHE_CONTROL, "no-store")], Json(Value::Object(out))).into_response()
}

/// `DriveFileIdSchema`: 1-256 chars of `[A-Za-z0-9_-]`.
pub(crate) fn is_drive_file_id(id: &str) -> bool {
    (1..=256).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// `isDriveMediaPath`: `gdrive://<fileId>`.
pub(crate) fn is_drive_media_path(path: &str) -> bool {
    path.strip_prefix("gdrive://").is_some_and(is_drive_file_id)
}

/// `z.coerce.number().int().positive()` on a route param.
fn positive_id(raw: &str) -> Option<f64> {
    crate::validation::js_string_to_number(raw).filter(|n| n.fract() == 0.0 && *n > 0.0)
}

/// POST /media/:id/frame
pub async fn frame(AxPath(id): AxPath<String>, body: Bytes) -> Response {
    let Some(media_id) = positive_id(&id) else { return drive_error(400, "unknown", INVALID) };
    let Ok((image, target, mark_id)) = crate::controllers::web_video::validate_frame(&body_json(&body)) else {
        return drive_error(400, "unknown", INVALID);
    };
    let Some(db) = crate::runtime::active_db() else { return drive_error(500, "unknown", "Web video not found.") };
    match crate::services::web_video::save_web_video_frame(&db, media_id, &target, mark_id, &image, is_drive_media_path).await {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(message) => drive_error(500, "unknown", &message),
    }
}

/// `DriveConfigurationSchema.parse(body)` -> (clientId, clientSecret?, redirectUri?).
fn parse_configuration(body: &Value) -> Option<(String, Option<String>, Option<String>)> {
    let o = body.as_object()?;
    if o.keys().any(|k| !["clientId", "clientSecret", "redirectUri"].contains(&k.as_str())) {
        return None;
    }
    let client_id = o.get("clientId")?.as_str()?.trim().to_string();
    if client_id.is_empty() || client_id.encode_utf16().count() > 1024 {
        return None;
    }
    let secret = match o.get("clientSecret") {
        None => None,
        Some(v) => {
            let t = v.as_str()?.trim();
            if t.encode_utf16().count() > 4096 {
                return None;
            }
            Some(normalize_client_secret(t))
        }
    };
    let redirect = match o.get("redirectUri") {
        None => None,
        Some(v) => {
            let raw = v.as_str()?;
            let url = url::Url::parse(raw).ok()?;
            let ok = raw.encode_utf16().count() <= 2048
                && ["http", "https"].contains(&url.scheme())
                && url.username().is_empty()
                && url.password().is_none()
                && url.path() == "/api/drive/oauth/callback"
                && url.query().unwrap_or("").is_empty()
                && url.fragment().unwrap_or("").is_empty();
            if !ok {
                return None;
            }
            Some(raw.to_string())
        }
    };
    Some((client_id, secret, redirect))
}

/// `DriveOAuthError(code)` through `failure()`.
fn oauth_error_response(code: &str) -> Response {
    if code == "network_error" {
        return drive_error(502, "network_error", "Google Drive could not be reached. Check the server network.");
    }
    drive_error(400, code, &format!("Google Drive OAuth: {code}"))
}

/// PUT /configuration — `saveDriveConfiguration(body, localPort)` then the status.
pub async fn configure(body: Bytes) -> Response {
    let Some((client_id, secret, redirect)) = parse_configuration(&body_json(&body)) else {
        return drive_error(400, "unknown", INVALID);
    };
    if redirect.as_deref().is_some_and(|r| !callback_reaches_api(r, api_port())) {
        return oauth_error_response("redirect_uri_mismatch");
    }
    let previous = drive_config();
    let client_secret = match secret.clone().filter(|s| !s.is_empty()) {
        Some(s) => s,
        None if client_id == previous.client_id => previous.client_secret.clone(),
        None => String::new(),
    };
    if client_secret.is_empty() {
        return drive_error(400, "unknown", "Enter the Google OAuth client secret.");
    }
    let mut candidate = previous.clone();
    candidate.client_id = client_id.clone();
    candidate.client_secret = client_secret.clone();
    if let Some(r) = &redirect {
        candidate.redirect_uri = r.clone();
    }
    let check = check_oauth_client(&candidate).await;
    if check.get("valid") != Some(&Value::Bool(true)) {
        return oauth_error_response(check.get("code").and_then(Value::as_str).unwrap_or("unknown"));
    }
    let mut saved = serde_json::Map::new();
    saved.insert("clientId".into(), json!(client_id));
    if let Some(r) = redirect {
        saved.insert("redirectUri".into(), json!(r));
    }
    saved.insert("clientSecret".into(), json!(client_secret));
    if vault_put(&config_vault(), CONFIG_ID, &Value::Object(saved)).is_err() {
        return drive_error(500, "unknown", "NAS secret storage is unavailable.");
    }
    // Credentials changed: the previous account authorization cannot be reused.
    clear_tokens(&previous);
    crate::controllers::cloud_accounts::invalidate_playback("google-drive");
    invalidate_drive_playback();
    oauth().lock().unwrap_or_else(|e| e.into_inner()).clear();
    status(Query(HashMap::new())).await
}

const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";

/// `buildAuthUrl(config, state, challenge)`.
fn build_auth_url(config: &DriveConfig, state: &str, challenge: &str) -> String {
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("client_id", &config.client_id)
        .append_pair("redirect_uri", &config.redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", DRIVE_SCOPE)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .append_pair("include_granted_scopes", "true")
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state)
        .finish();
    format!("{GOOGLE_AUTH_URL}?{query}")
}

/// GET /oauth/start
pub async fn oauth_start(headers: axum::http::HeaderMap, ext: axum::http::Extensions) -> Response {
    let fail = |code: &str, message: &str| {
        let mut r = drive_error(400, code, message);
        r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
        r
    };
    let config = drive_config();
    if !callback_reaches_api(&config.redirect_uri, api_port()) {
        return fail("redirect_uri_mismatch", "Google Drive OAuth: redirect_uri_mismatch");
    }
    if !config.mock {
        let check = check_oauth_client(&config).await;
        if check.get("valid") != Some(&Value::Bool(true)) {
            let code = check.get("code").and_then(Value::as_str).unwrap_or("unknown");
            return fail(code, &format!("Google Drive OAuth: {code}"));
        }
    }
    if config.mock {
        return fail("unknown", "Drive is in mock mode; set GOOGLE_OAUTH_CLIENT_ID/SECRET and unset MEDIA_CHIPS_DRIVE_MOCK");
    }
    if config.client_id.is_empty() || config.client_secret.is_empty() {
        return fail("unknown", "Google OAuth client id/secret not configured");
    }
    let state = secret_vault::hex(&secret_vault::random_bytes::<32>());
    let verifier = secret_vault::base64url(&secret_vault::random_bytes::<48>());
    let challenge = secret_vault::base64url(&sha2::Sha256::digest(verifier.as_bytes()));
    {
        let mut guard = oauth().lock().unwrap_or_else(|e| e.into_inner());
        guard.clear();
        guard.pending.insert(state.clone(), now_ms() + 600_000.0);
        guard.verifiers.insert(state.clone(), verifier);
    }
    let url = build_auth_url(&config, &state, &challenge);
    crate::controllers::cloud_accounts::invalidate_playback("google-drive");
    invalidate_drive_playback();
    let mode = crate::controllers::cloud_accounts::oauth_launch_mode(&headers, crate::controllers::cloud_accounts::remote_address(&ext).as_deref(), &config.redirect_uri);
    (
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({ "url": url, "oauthState": state, "redirectUri": config.redirect_uri, "scopes": [DRIVE_SCOPE], "mode": mode })),
    )
        .into_response()
}

/// `driveOAuthErrorMessages`.
fn oauth_error_message(code: &str) -> &'static str {
    match code {
        "cancelled" => "Google sign-in was cancelled. / Вход отменён.",
        "expired" => "The sign-in session expired or the server restarted. Start sign-in again. / Сеанс входа истёк или сервер перезапустился. Начните вход заново.",
        "access_denied" => "Google Drive access was not granted. / Доступ к Google Drive не предоставлен.",
        "invalid_client" => "Check the Google OAuth Client ID and Client Secret. / Проверьте Google OAuth Client ID и Client Secret.",
        "invalid_grant" => "Google rejected the authorization code. Start sign-in again. / Google отклонил код авторизации. Начните вход заново.",
        "redirect_uri_mismatch" => "The OAuth redirect URI does not match the Google client settings. / Адрес возврата OAuth не совпадает с настройками клиента Google.",
        "network_error" => "MediaChips could not connect to Google to finish sign-in. Check the server network or proxy. / MediaChips не удалось связаться с Google для завершения входа. Проверьте сеть или прокси сервера.",
        "token_storage_error" => "MediaChips could not save the Google authorization. Check storage permissions and free space. / MediaChips не удалось сохранить подключение Google. Проверьте права на папку данных и свободное место.",
        _ => "Google sign-in could not be completed. / Не удалось завершить подключение Google.",
    }
}

/// `ownsOAuthState(state)`.
pub(crate) fn owns_oauth_state(state: &str) -> bool {
    oauth().lock().unwrap_or_else(|e| e.into_inner()).pending.get(state).is_some_and(|e| *e > now_ms())
}

/// `consumeOAuthState(state, error)`.
fn consume_oauth_state(guard: &mut OAuthState, state: &str, error: &str) -> bool {
    match guard.pending.remove(state) {
        Some(expires) if expires > now_ms() => {
            guard.completed.insert(state.to_string(), ("failed", expires, Some(error.to_string())));
            true
        }
        _ => false,
    }
}

/// `exchangeCode(config, code, verifier)` + `mapTokenResponse`; errors are `driveOAuthErrorCode`s.
async fn exchange_code(config: &DriveConfig, code: &str, verifier: Option<&str>) -> Result<Value, &'static str> {
    let form = {
        let mut form = url::form_urlencoded::Serializer::new(String::new());
        form.append_pair("code", code)
        .append_pair("client_id", &config.client_id)
        .append_pair("client_secret", &config.client_secret)
        .append_pair("redirect_uri", &config.redirect_uri)
        .append_pair("grant_type", "authorization_code");
        if let Some(v) = verifier {
            form.append_pair("code_verifier", v);
        }
        form.finish()
    };
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(30)).build().unwrap_or_default();
    let send = || client.post(GOOGLE_TOKEN_URL).header("Content-Type", "application/x-www-form-urlencoded").body(form.clone()).send();
    // Never replay a real code after a timeout/reset: retry only connection failures.
    let response = match send().await {
        Err(e) if e.is_connect() => {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            send().await
        }
        other => other,
    }
    .map_err(|_| "network_error")?;
    let ok = response.status().is_success();
    let data: Value = response.bytes().await.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    if !ok {
        return Err(match data.get("error").and_then(Value::as_str) {
            Some("access_denied") => "access_denied",
            Some("invalid_client") => "invalid_client",
            Some("invalid_grant") => "invalid_grant",
            Some("redirect_uri_mismatch") => "redirect_uri_mismatch",
            _ => "unknown",
        });
    }
    let mut tokens = serde_json::Map::new();
    if let Some(t) = data.get("access_token").filter(|v| !v.is_null()) {
        tokens.insert("accessToken".into(), t.clone());
    }
    if let Some(t) = data.get("refresh_token").and_then(Value::as_str).filter(|t| !t.is_empty()) {
        tokens.insert("refreshToken".into(), json!(t));
    }
    if let Some(e) = data.get("expires_in").and_then(Value::as_f64) {
        tokens.insert("expiryDate".into(), json!((now_ms() + e * 1000.0) as i64));
    }
    let token_type = data.get("token_type").and_then(Value::as_str).filter(|t| !t.is_empty()).unwrap_or("Bearer");
    tokens.insert("tokenType".into(), json!(token_type));
    if let Some(t) = data.get("scope").and_then(Value::as_str).filter(|t| !t.is_empty()) {
        tokens.insert("scope".into(), json!(t));
    }
    Ok(Value::Object(tokens))
}

/// The Drive handler registered with `completeOAuth` (`handleOAuthCallback`).
pub(crate) async fn complete_oauth(state: &str, code: Option<&str>, error: Option<&str>) -> Result<(), (String, String)> {
    let failed = |code: &str| Err((code.to_string(), oauth_error_message(code).to_string()));
    let code = code.filter(|c| !c.is_empty());
    let (Some(code), None) = (code, error.filter(|e| !e.is_empty())) else {
        let failed_code = if error == Some("access_denied") { "access_denied" } else { "unknown" };
        consume_oauth_state(&mut oauth().lock().unwrap_or_else(|e| e.into_inner()), state, failed_code);
        return failed(failed_code);
    };
    let config = drive_config();
    // `pinSourceDb(db)` before the exchange: authentication may finish after a
    // library switch, and the old library must not receive the event.
    let auto_target = crate::runtime::active_db();
    let (current, verifier) = {
        let mut guard = oauth().lock().unwrap_or_else(|e| e.into_inner());
        if !consume_oauth_state(&mut guard, state, "unknown") {
            return failed("expired");
        }
        if config.mock {
            return failed("unknown");
        }
        guard.completed.insert(state.to_string(), ("waiting", now_ms() + 600_000.0, None));
        (guard.generation, guard.verifiers.remove(state))
    };
    let outcome = match exchange_code(&config, code, verifier.as_deref()).await {
        Err(c) => Err(c),
        Ok(tokens) => {
            let still_live = {
                let guard = oauth().lock().unwrap_or_else(|e| e.into_inner());
                guard.generation == current && guard.completed.contains_key(state)
            };
            if still_live {
                set_tokens(&config, &tokens).map_err(|_| "token_storage_error")
            } else {
                Err("cancelled")
            }
        }
    };
    let mut guard = oauth().lock().unwrap_or_else(|e| e.into_inner());
    let live = guard.generation == current && guard.completed.contains_key(state);
    match outcome {
        Ok(()) => {
            guard.completed.insert(state.to_string(), ("connected", now_ms() + 600_000.0, None));
            drop(guard);
            if let Some(db_path) = auto_target.filter(|d| crate::runtime::active_db().as_deref() == Some(d.as_str())) {
                if let Ok(conn) = crate::db::open_rw(&db_path) {
                    crate::controllers::copy_discovery::notify_copy_source_connected(&conn, "google-drive");
                }
            }
            Ok(())
        }
        Err(c) => {
            if live {
                guard.completed.insert(state.to_string(), ("failed", now_ms() + 600_000.0, Some(c.to_string())));
            }
            eprintln!("[drive] OAuth callback failed: {c}");
            failed(c)
        }
    }
}

/// GET /oauth/health
pub async fn oauth_health() -> Response {
    let check = check_oauth_client(&drive_config()).await;
    ([(header::CACHE_CONTROL, "no-store")], Json(check)).into_response()
}

/// POST /oauth/cancel {oauthState}
pub async fn oauth_cancel(body: Bytes) -> Response {
    let body = body_json(&body);
    let state = match body.as_object() {
        Some(o) if o.len() == 1 => o.get("oauthState").and_then(Value::as_str).filter(|s| {
            s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }),
        _ => None,
    };
    let Some(state) = state else { return drive_error(400, "unknown", INVALID) };
    let mut guard = oauth().lock().unwrap_or_else(|e| e.into_inner());
    guard.pending.remove(state);
    guard.verifiers.remove(state);
    guard.completed.remove(state);
    Json(json!({ "ok": true })).into_response()
}

/// POST /oauth/logout
pub async fn logout() -> Response {
    match disconnect(&drive_config()) {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(_) => drive_error(500, "unknown", "Google Drive request failed."),
    }
}

/// DELETE /configuration
pub async fn remove_configuration() -> Response {
    let config = drive_config();
    oauth().lock().unwrap_or_else(|e| e.into_inner()).clear();
    clear_tokens(&config);
    let _ = config_vault().delete(CONFIG_ID);
    if disconnect(&config).is_err() {
        return drive_error(500, "unknown", "Google Drive request failed.");
    }
    status(Query(HashMap::new())).await
}

// ---------------------------------------------------------------- library

use crate::services::drive_transport::{self, DriveErr};

fn db_fail<E: std::fmt::Display>(e: E) -> DriveErr {
    DriveErr::plain(500, &e.to_string())
}

/// The active library path and a connection to it.
fn drive_db() -> Result<(String, crate::db::DbConn), DriveErr> {
    let db = crate::runtime::active_db().ok_or_else(|| DriveErr::plain(500, "No active library."))?;
    let conn = crate::controllers::cloud_accounts::open_db().map_err(|f| DriveErr::plain(500, &f.code))?;
    Ok((db, conn))
}

fn library_changed(db: &str) -> Result<(), DriveErr> {
    if crate::runtime::active_db().as_deref() != Some(db) {
        return Err(DriveErr::plain(409, "The active library changed."));
    }
    Ok(())
}

fn connect_first(config: &DriveConfig) -> Result<(), DriveErr> {
    if service_status(config).get("authenticated").and_then(Value::as_bool) != Some(true) {
        return Err(DriveErr::coded("auth_required", 409, "Connect Google Drive first."));
    }
    Ok(())
}

/// `ensureDriveConnection(db)`.
pub(crate) fn ensure_drive_connection(conn: &rusqlite::Connection) -> Result<String, DriveErr> {
    use rusqlite::OptionalExtension;
    let created = crate::timestamps::now_iso(conn).map_err(db_fail)?;
    conn.execute(
        "INSERT INTO sourceConnections (id, provider, config, credentialRef, createdAt)
         VALUES ('google-drive', 'gdrive', '{}', 'google-drive:default', ?1) ON CONFLICT DO NOTHING",
        [&created],
    )
    .map_err(db_fail)?;
    let provider: Option<String> = conn
        .query_row("SELECT provider FROM sourceConnections WHERE id = 'google-drive'", [], |r| r.get(0))
        .optional()
        .map_err(db_fail)?;
    if provider.as_deref() != Some("gdrive") {
        return Err(DriveErr::plain(409, "Conflicting Drive connection identity."));
    }
    Ok("google-drive".into())
}

/// `recordDriveLocation(db, mediaId, resourceKey, version)`.
fn record_drive_location(conn: &rusqlite::Connection, media_id: i64, key: &str, version: &str) -> Result<(), DriveErr> {
    use rusqlite::OptionalExtension;
    let connection_id = ensure_drive_connection(conn)?;
    let previous: Option<String> = conn
        .query_row(
            "SELECT id FROM mediaLocations WHERE mediaId = ?1 AND connectionId = ?2 AND resourceKey = ?3",
            rusqlite::params![media_id, connection_id, key],
            |r| r.get(0),
        )
        .optional()
        .map_err(db_fail)?;
    let verified = crate::timestamps::now_iso(conn).map_err(db_fail)?;
    match previous {
        Some(id) => conn.execute(
            "UPDATE mediaLocations SET version = ?1, availability = 'available', lastVerifiedAt = ?2 WHERE id = ?3",
            rusqlite::params![version, verified, id],
        ),
        None => conn.execute(
            "INSERT INTO mediaLocations (id, mediaId, connectionId, resourceKey, version, availability, lastVerifiedAt)
             VALUES (?1, ?2, ?3, ?4, ?5, 'available', ?6)",
            rusqlite::params![crate::services::change_history::random_uuid(), media_id, connection_id, key, version, verified],
        ),
    }
    .map_err(db_fail)?;
    Ok(())
}

/// `new Date(ms).toISOString()`.
fn iso_from_ms(ms: f64) -> Option<String> {
    let nanos = (ms.floor() as i128).checked_mul(1_000_000)?;
    let t = time::OffsetDateTime::from_unix_timestamp_nanos(nanos).ok()?;
    Some(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second(),
        t.millisecond()
    ))
}

fn drive_reply(result: Result<Value, DriveErr>) -> Response {
    match result {
        Ok(v) => Json(v).into_response(),
        Err(e) => drive_transport::failure(&e),
    }
}

/// POST /import {fileId} — `importDriveFile(db, service, fileId)`.
pub async fn import_file(body: Bytes) -> Response {
    let run = async {
        let body = body_json(&body);
        let file_id = match body.as_object() {
            Some(o) if o.len() == 1 => o.get("fileId").and_then(Value::as_str).filter(|s| is_drive_file_id(s)),
            _ => None,
        }
        .ok_or_else(DriveErr::zod)?
        .to_string();
        let config = drive_config();
        connect_first(&config)?;
        let db = crate::runtime::active_db().ok_or_else(|| DriveErr::plain(500, "No active library."))?;
        let file = drive_transport::stat(&config, &file_id).await?;
        library_changed(&db)?;
        let name = file.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
        let kind = crate::controllers::copy_discovery::media_file_kind(&name);
        let content_type = file.get("contentType").and_then(Value::as_str).unwrap_or_default();
        let size = file.get("size").and_then(Value::as_f64).filter(|s| s.fract() == 0.0 && *s > 0.0 && *s <= 9_007_199_254_740_991.0);
        let (Some(kind), Some(size)) = (kind, size) else {
            return Err(DriveErr::plain(415, "Select a supported non-empty video, audio or image file."));
        };
        if !content_type.starts_with(&format!("{kind}/")) {
            return Err(DriveErr::plain(415, "Select a supported non-empty video, audio or image file."));
        }
        let (_, mut conn) = drive_db()?;
        let type_row = crate::repositories::media_types::find_by_type(&conn, kind).map_err(db_fail)?;
        let Some(type_id) = type_row.get("id").and_then(Value::as_i64) else {
            return Err(DriveErr::plain(400, "This media type is unavailable in the library."));
        };
        let media_path = format!("gdrive://{file_id}");
        let in_trash: Option<i64> = {
            use rusqlite::OptionalExtension;
            conn.query_row("SELECT id FROM media WHERE trashOriginalPath = ?1", [&media_path], |r| r.get(0)).optional().map_err(db_fail)?
        };
        let previous = crate::repositories::media::find_by_path_variants(&conn, &[media_path.to_lowercase()]).map_err(db_fail)?;
        if in_trash.is_some() || previous.as_ref().and_then(|r| r.get("deletedAt")).is_some_and(|d| !d.is_null()) {
            return Err(DriveErr::plain(409, "Restore this file from Trash before importing it again."));
        }
        let version = file.get("version").and_then(Value::as_str).unwrap_or_default().to_string();
        let tx = conn.transaction().map_err(db_fail)?;
        let (row, created) = crate::repositories::media::find_or_create_by_path(
            &tx,
            &media_path,
            Some(&name),
            Some(&name),
            Some(&crate::controllers::cloud_accounts::posix_ext(&name)),
            Some(size),
            None,
            Some(type_id),
        )
        .map_err(db_fail)?;
        let media_id = row.get("id").and_then(Value::as_i64).ok_or_else(|| DriveErr::plain(500, "Media row has no id."))?;
        crate::controllers::cloud_accounts::fill_cloud_media_metadata(&tx, media_id, kind, &file).map_err(db_fail)?;
        record_drive_location(&tx, media_id, &file_id, &version)?;
        tx.commit().map_err(db_fail)?;
        crate::controllers::copy_discovery::request_automatic_copy_discovery(
            &conn,
            &[crate::controllers::copy_discovery::AutoRootInput::remote("google-drive", &file_id)],
            "import",
            false,
        );
        let title = row.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).map_or(name.clone(), str::to_string);
        Ok(json!({ "id": media_id, "title": title, "created": created }))
    };
    drive_reply(run.await)
}

/// GET /folders/:folderId?pageToken= — `listDriveFolder(db, service, folderId, pageToken)`.
pub async fn list_folder(AxPath(folder_id): AxPath<String>, Query(q): Query<HashMap<String, String>>) -> Response {
    let run = async {
        let folder_id = if folder_id.is_empty() { "root".to_string() } else { folder_id };
        let page_token = q.get("pageToken").cloned();
        let config = drive_config();
        connect_first(&config)?;
        let db = crate::runtime::active_db().ok_or_else(|| DriveErr::plain(500, "No active library."))?;
        let (entries, next) = drive_transport::list(&config, &folder_id, page_token.as_deref()).await?;
        let mut files = Vec::with_capacity(entries.len());
        for file in &entries {
            let modified = match file.get("modifiedAt") {
                None => None,
                Some(v) => Some(v.as_f64().and_then(iso_from_ms).ok_or_else(|| DriveErr::plain(500, "Invalid time value"))?),
            };
            let mut o = serde_json::Map::new();
            o.insert("id".into(), file.get("resourceKey").cloned().unwrap_or(Value::Null));
            o.insert("name".into(), file.get("name").cloned().unwrap_or(Value::Null));
            o.insert("mimeType".into(), file.get("contentType").cloned().unwrap_or(Value::Null));
            o.insert("size".into(), file.get("size").cloned().unwrap_or(Value::Null));
            if let Some(m) = modified {
                o.insert("modifiedTime".into(), json!(m));
            }
            o.insert("isFolder".into(), file.get("isDirectory").cloned().unwrap_or(json!(false)));
            files.push(o);
        }
        library_changed(&db)?;
        let (_, conn) = drive_db()?;
        let mut imported: HashMap<String, i64> = HashMap::new();
        let paths: Vec<String> = files
            .iter()
            .filter(|f| f.get("isFolder") != Some(&json!(true)))
            .filter_map(|f| f.get("id").and_then(Value::as_str))
            .filter(|id| is_drive_file_id(id))
            .map(|id| format!("gdrive://{id}"))
            .collect();
        if !paths.is_empty() {
            let marks = vec!["?"; paths.len()].join(",");
            let mut stmt = conn.prepare(&format!("SELECT id, path, deletedAt FROM media WHERE path IN ({marks})")).map_err(db_fail)?;
            let rows = stmt
                .query_map(rusqlite::params_from_iter(paths.iter()), |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?))
                })
                .map_err(db_fail)?;
            for row in rows {
                let (id, path, deleted) = row.map_err(db_fail)?;
                if deleted.is_none_or(|d| d.is_empty()) {
                    imported.insert(path, id);
                }
            }
        }
        if page_token.is_none() {
            ensure_drive_connection(&conn)?;
        }
        let files: Vec<Value> = files
            .into_iter()
            .map(|mut f| {
                let media_id = f.get("id").and_then(Value::as_str).and_then(|id| imported.get(&format!("gdrive://{id}"))).copied();
                f.insert("mediaId".into(), json!(media_id));
                Value::Object(f)
            })
            .collect();
        let mut out = serde_json::Map::new();
        out.insert("folderId".into(), json!(folder_id));
        if let Some(n) = next {
            out.insert("nextPageToken".into(), json!(n));
        }
        out.insert("mock".into(), json!(config.mock));
        out.insert("files".into(), Value::Array(files));
        Ok(Value::Object(out))
    };
    drive_reply(run.await)
}

// ---------------------------------------------------------------- playback

use crate::controllers::source_catalog::CloudTarget;

/// A Drive playback session (`createCloudPlaybackSessions`): one card, one observed version.
#[derive(Clone)]
struct DriveSession {
    media_id: i64,
    version: String,
    size: Value,
    expires: f64,
    db: String,
    target: CloudTarget,
}

fn drive_sessions() -> &'static Mutex<Vec<(String, DriveSession)>> {
    static SESSIONS: OnceLock<Mutex<Vec<(String, DriveSession)>>> = OnceLock::new();
    SESSIONS.get_or_init(|| Mutex::new(Vec::new()))
}

/// `playback.invalidate()`.
pub(crate) fn invalidate_drive_playback() {
    if let Ok(mut sessions) = drive_sessions().lock() {
        sessions.clear();
    }
}

fn source_error(code: &str, status: u16) -> DriveErr {
    DriveErr::coded(code, status, code)
}

fn drive_target(conn: &rusqlite::Connection, media_id: i64) -> Result<CloudTarget, DriveErr> {
    crate::controllers::source_catalog::drive_target(conn, media_id).map_err(|(s, m)| DriveErr::plain(s, m))
}

/// `assertCurrent()`: same library, same card, location and connection.
fn assert_drive_current(db: &str, media_id: i64, target: &CloudTarget) -> Result<(), DriveErr> {
    if crate::runtime::active_db().as_deref() != Some(db) {
        return Err(source_error("library_changed", 409));
    }
    let (_, conn) = drive_db()?;
    let current = drive_target(&conn, media_id)?;
    if current != *target {
        return Err(source_error("source_changed", 409));
    }
    Ok(())
}

fn is_playable_type(content_type: &str) -> bool {
    static PLAYABLE: OnceLock<regex::Regex> = OnceLock::new();
    PLAYABLE
        .get_or_init(|| regex::Regex::new(r"^(video/|audio/|image/(jpeg|png|gif|webp|avif|bmp)$)").expect("regex"))
        .is_match(content_type)
}

fn reconnect_drive() -> Response {
    drive_error(409, "auth_required", "Reconnect Google Drive in Settings → Sources.")
}

/// A Drive download as an HTTP response with the proxy headers.
fn download_response(download: drive_transport::Download, content_type: String, etag: Option<String>, head: bool, session: bool) -> Response {
    let (upstream_status, length, range) = match &download {
        drive_transport::Download::Live(r) => {
            let get = |n: header::HeaderName| r.headers().get(n).and_then(|v| v.to_str().ok()).map(str::to_string);
            (r.status().as_u16(), get(header::CONTENT_LENGTH), get(header::CONTENT_RANGE))
        }
        drive_transport::Download::Mock { status, headers, .. } => {
            let get = |n: &str| headers.iter().find(|(k, _)| *k == n).map(|(_, v)| v.clone());
            (*status, get("content-length"), get("content-range"))
        }
    };
    let status = if session || upstream_status == 206 || range.is_none() { upstream_status } else { 206 };
    let status = if !session && range.is_none() && upstream_status != 206 { 200 } else { status };
    let mut builder = Response::builder()
        .status(status)
        .header(header::CACHE_CONTROL, "private, no-store")
        .header(header::CONTENT_TYPE, content_type)
        .header("X-Content-Type-Options", "nosniff")
        .header(header::ACCEPT_RANGES, "bytes");
    if let Some(tag) = etag {
        builder = builder.header(header::ETAG, tag);
    }
    if let Some(v) = length.filter(|v| !v.is_empty()) {
        builder = builder.header(header::CONTENT_LENGTH, v);
    }
    if let Some(v) = range.filter(|v| !v.is_empty()) {
        builder = builder.header(header::CONTENT_RANGE, v);
    }
    let body = if head {
        axum::body::Body::empty()
    } else {
        match download {
            drive_transport::Download::Mock { body, .. } => axum::body::Body::from(body),
            drive_transport::Download::Live(upstream) => {
                axum::body::Body::from_stream(futures_util::stream::unfold(Some(upstream), |state| async move {
                    let mut r = state?;
                    match r.chunk().await {
                        Ok(Some(b)) => Some((Ok::<_, std::io::Error>(b), Some(r))),
                        Ok(None) => None,
                        Err(e) => Some((Err(std::io::Error::other(e)), None)),
                    }
                }))
            }
        }
    };
    builder.body(body).unwrap_or_else(|_| drive_transport::failure(&DriveErr::plain(500, "Stream failed.")))
}

/// GET /media/:id/playable — offline copy, or a new 6 h Drive playback session.
pub async fn playable(AxPath(id): AxPath<String>) -> Response {
    let run = async {
        let media_id = positive_id(&id).ok_or_else(DriveErr::zod)? as i64;
        let (db, target, offline) = {
            let (db, conn) = drive_db()?;
            let target = drive_target(&conn, media_id)?;
            let title = conn
                .query_row("SELECT name FROM media WHERE id = ?1", [media_id], |r| r.get::<_, Option<String>>(0))
                .ok()
                .flatten()
                .unwrap_or_default();
            let offline = crate::controllers::source_catalog::offline_playback(&conn, &db, media_id, &title);
            (db, target, offline)
        };
        if let Some(payload) = offline {
            return Ok(Ok(payload));
        }
        let config = drive_config();
        if service_status(&config).get("authenticated").and_then(Value::as_bool) != Some(true) {
            return Ok(Err(reconnect_drive()));
        }
        let file = drive_transport::stat(&config, &target.resource_key).await?;
        assert_drive_current(&db, media_id, &target)?;
        let content_type = file.get("contentType").and_then(Value::as_str).unwrap_or_default();
        if file.get("isDirectory").and_then(Value::as_bool).unwrap_or(false) || !is_playable_type(content_type) {
            return Err(source_error("unsupported_media", 415));
        }
        let version = file.get("version").and_then(Value::as_str).unwrap_or_default().to_string();
        if version.is_empty() || (!target.version.is_empty() && version != target.version) {
            return Err(source_error("source_version_changed", 409));
        }
        let session_id = crate::services::change_history::random_uuid();
        let now = now_ms();
        let key = target.resource_key.clone();
        let basename = target.path.rsplit('/').next().unwrap_or_default().to_string();
        let title = if target.name.is_empty() { basename } else { target.name.clone() };
        let session = DriveSession {
            media_id,
            version,
            size: file.get("size").cloned().unwrap_or(Value::Null),
            expires: now + 6.0 * 60.0 * 60_000.0,
            db,
            target,
        };
        if let Ok(mut sessions) = drive_sessions().lock() {
            sessions.retain(|(_, s)| s.expires > now);
            while sessions.len() >= 100 {
                sessions.remove(0);
            }
            sessions.push((session_id.clone(), session));
        }
        Ok(Ok(json!({ "url": format!("/api/drive/files/{key}/stream?mediaId={media_id}&session={session_id}"), "kind": "mp4",
                      "title": title, "qualities": [], "quality": null, "adaptive": false })))
    };
    match run.await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(r)) => r,
        Err(e) => drive_transport::failure(&e),
    }
}

fn is_uuid(s: &str) -> bool {
    static UUID: OnceLock<regex::Regex> = OnceLock::new();
    UUID.get_or_init(|| {
        regex::Regex::new(r"(?i)^([0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}|00000000-0000-0000-0000-000000000000|ffffffff-ffff-ffff-ffff-ffffffffffff)$")
            .expect("regex")
    })
    .is_match(s)
}

/// `playback.stream(req, res, mediaId, session, fileId)`.
async fn session_stream(media: Option<&String>, session: Option<&String>, file_id: &str, range: Option<String>, head: bool) -> Result<Response, DriveErr> {
    let media_id = media.and_then(|m| positive_id(m)).ok_or_else(DriveErr::zod)? as i64;
    let session_id = session.filter(|s| is_uuid(s)).ok_or_else(DriveErr::zod)?.clone();
    if !drive_transport::valid_file_id(file_id) {
        return Err(DriveErr::zod());
    }
    let lookup = || drive_sessions().lock().ok().and_then(|s| s.iter().find(|(k, _)| *k == session_id).map(|(_, v)| v.clone()));
    let session = lookup()
        .filter(|s| s.expires > now_ms() && s.media_id == media_id && s.target.resource_key == file_id)
        .ok_or_else(|| source_error("expired_session", 410))?;
    let config = drive_config();
    let key = session.target.resource_key.clone();
    let check = || async {
        assert_drive_current(&session.db, media_id, &session.target)?;
        let file = drive_transport::stat(&config, &key).await?;
        assert_drive_current(&session.db, media_id, &session.target)?;
        if lookup().is_none() {
            return Err(source_error("expired_session", 410));
        }
        let version = file.get("version").and_then(Value::as_str).unwrap_or_default();
        let size = file.get("size").cloned().unwrap_or(Value::Null);
        if file.get("isDirectory").and_then(Value::as_bool).unwrap_or(false) || version != session.version || size != session.size {
            return Err(source_error("source_version_changed", 409));
        }
        Ok(file)
    };
    let file = check().await?;
    let download = drive_transport::download(&config, &key, range.as_deref()).await?;
    // Catch a replacement during request setup before sending any bytes.
    check().await?;
    let content_type = file.get("contentType").and_then(Value::as_str).unwrap_or_default().to_string();
    let digest: String = sha2::Sha256::digest(session.version.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    Ok(download_response(download, content_type, Some(format!("\"{digest}\"")), head, true))
}

/// `streamDriveFile(req, res, transport, fileId)`.
async fn plain_stream(config: &DriveConfig, file_id: &str, range: Option<String>, head: bool) -> Result<Response, DriveErr> {
    let meta = match drive_transport::stat(config, file_id).await {
        Ok(m) => m,
        Err(e) => {
            let status = e.status.unwrap_or(404);
            let status = if status == 401 { 409 } else { status };
            let code = axum::http::StatusCode::from_u16(status).unwrap_or(axum::http::StatusCode::NOT_FOUND);
            return Ok((code, Json(json!({ "message": e.message }))).into_response());
        }
    };
    let content_type = meta.get("contentType").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("application/octet-stream").to_string();
    if content_type.starts_with("application/vnd.google-apps.") {
        return Ok((
            axum::http::StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Json(json!({ "message": "Google Docs/Sheets/etc. are not streamable as binary media; only binary media can be streamed", "mimeType": content_type })),
        )
            .into_response());
    }
    if !is_playable_type(&content_type) {
        return Ok((
            axum::http::StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Json(json!({ "message": "Only video, audio and supported raster images can be streamed." })),
        )
            .into_response());
    }
    let download = drive_transport::download(config, file_id, range.as_deref()).await?;
    Ok(download_response(download, content_type, None, head, false))
}

/// GET /files/:fileId/stream — session Range proxy, offline copy or direct Drive proxy.
pub async fn stream_file(
    AxPath(file_id): AxPath<String>,
    Query(q): Query<HashMap<String, String>>,
    method: axum::http::Method,
    headers: axum::http::HeaderMap,
) -> Response {
    let head = method == axum::http::Method::HEAD;
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok()).map(str::to_string);
    if q.contains_key("session") || q.contains_key("mediaId") {
        return session_stream(q.get("mediaId"), q.get("session"), &file_id, range, head)
            .await
            .unwrap_or_else(|e| drive_transport::failure(&e));
    }
    if !drive_transport::valid_file_id(&file_id) {
        return drive_transport::failure(&DriveErr::zod());
    }
    let cached = drive_db().ok().and_then(|(db, conn)| {
        use rusqlite::OptionalExtension;
        let row: Option<(i64, Option<String>)> = conn
            .query_row("SELECT id, deletedAt FROM media WHERE path = ?1", [format!("gdrive://{file_id}")], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .ok()
            .flatten();
        let (id, _) = row.filter(|(_, d)| d.is_none())?;
        crate::controllers::source_catalog::offline_playback(&conn, &db, id, "").map(|_| (db, id))
    });
    if let Some((db, id)) = cached {
        return crate::controllers::source_catalog::send_offline_file(db, id, headers).await;
    }
    let config = drive_config();
    if !config.mock && !tokens(&config).and_then(|t| t.get("accessToken").and_then(Value::as_str).map(|s| !s.is_empty())).unwrap_or(false) {
        return reconnect_drive();
    }
    plain_stream(&config, &file_id, range, head).await.unwrap_or_else(|e| drive_transport::failure(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configuration_schema() {
        let ok = parse_configuration(&json!({"clientId": " id ", "clientSecret": " a b "})).unwrap();
        assert_eq!(ok, ("id".into(), Some("ab".into()), None));
        assert!(parse_configuration(&json!({"clientId": "id", "extra": 1})).is_none());
        assert!(parse_configuration(&json!({"clientId": "  "})).is_none());
        assert!(parse_configuration(&json!({"clientId": "id", "redirectUri": "http://x/api/drive/oauth/callback?a=1"})).is_none());
        assert!(parse_configuration(&json!({"clientId": "id", "redirectUri": "https://x.test/api/drive/oauth/callback"})).is_some());
    }

    #[test]
    fn drive_media_paths() {
        assert!(is_drive_media_path("gdrive://abc_-9"));
        assert!(!is_drive_media_path("gdrive://a/b"));
        assert!(!is_drive_media_path("gdrive://"));
        assert!(!is_drive_media_path("onedrive://x"));
    }

    #[test]
    fn secret_whitespace_is_removed() {
        assert_eq!(normalize_client_secret(" ab c\n d\t"), "abcd");
    }

    #[test]
    fn consuming_a_state_records_the_failure() {
        let mut s = OAuthState::default();
        assert!(!consume_oauth_state(&mut s, "x", "unknown"));
        s.pending.insert("x".into(), now_ms() + 60_000.0);
        assert!(consume_oauth_state(&mut s, "x", "access_denied"));
        assert!(s.pending.is_empty());
        assert_eq!(s.result("x"), "failed");
        assert_eq!(s.completed["x"].2.as_deref(), Some("access_denied"));
        assert!(!consume_oauth_state(&mut s, "x", "unknown"));
        assert_eq!(oauth_error_message("nope"), oauth_error_message("unknown"));
    }

    #[test]
    fn oauth_result_expires() {
        let mut s = OAuthState::default();
        assert_eq!(s.result("x"), "expired");
        s.pending.insert("x".into(), now_ms() + 60_000.0);
        assert_eq!(s.result("x"), "waiting");
        s.pending.clear();
        s.completed.insert("x".into(), ("connected", now_ms() + 60_000.0, None));
        assert_eq!(s.result("x"), "connected");
    }
}

