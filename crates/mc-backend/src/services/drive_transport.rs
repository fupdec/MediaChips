//! Google Drive transport for the single default Drive connection
//! (`services/cloudDrive/{driveClient,mockTransport,oauth}.ts` +
//! `mediaSources/driveAdapter.ts`) and the controller's `failure()` mapping.

use axum::{
    http::header,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Map, Value};

use crate::controllers::cloud_accounts::now_ms;
use crate::controllers::cloud_drive::{clear_tokens, set_tokens, tokens, DriveConfig};

const DRIVE_API: &str = "https://www.googleapis.com/drive/v3";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const FOLDER_MIME: &str = "application/vnd.google-apps.folder";
const META_FIELDS: &str = "id,name,mimeType,size,modifiedTime,parents,md5Checksum,trashed,videoMediaMetadata,imageMediaMetadata(width,height),capabilities(canEdit,canDelete,canAddChildren)";
pub(crate) const MOCK_FILE_SIZE: u64 = 64 * 1024;

// ---------------------------------------------------------------- errors

/// The parts of a Node error object that `failure()` inspects.
#[derive(Debug, Default, Clone)]
pub(crate) struct DriveErr {
    pub zod: bool,
    /// `DriveOAuthError.code`.
    pub oauth: Option<String>,
    /// `err.status` / `err.response.status`.
    pub status: Option<u16>,
    /// `err.code` / `err.response.data.code`.
    pub code: Option<String>,
    /// `err.response.data.error` when it is a string (OAuth endpoints).
    pub data_error: Option<String>,
    pub rate_reason: bool,
    pub retry_after: Option<u64>,
    /// An axios error (`axios.isAxiosError`).
    pub axios: bool,
    pub has_response: bool,
    pub message: String,
}

impl DriveErr {
    pub(crate) fn zod() -> Self {
        DriveErr { zod: true, message: "Invalid Google Drive request.".into(), ..Default::default() }
    }
    pub(crate) fn plain(status: u16, message: &str) -> Self {
        DriveErr { status: Some(status), message: message.into(), ..Default::default() }
    }
    pub(crate) fn coded(code: &str, status: u16, message: &str) -> Self {
        DriveErr { status: Some(status), code: Some(code.into()), message: message.into(), ..Default::default() }
    }
    fn auth_required() -> Self {
        Self::coded("auth_required", 409, "Sign in to Google Drive again.")
    }
    /// An axios error for a request that got no response.
    fn network(e: &reqwest::Error, timeout_ms: u64) -> Self {
        let (code, message) = if e.is_timeout() {
            ("ECONNABORTED", format!("timeout of {timeout_ms}ms exceeded"))
        } else if e.is_connect() {
            ("ECONNREFUSED", "connect ECONNREFUSED".to_string())
        } else {
            ("ERR_NETWORK", "Network Error".to_string())
        };
        DriveErr { code: Some(code.into()), axios: true, message, ..Default::default() }
    }
    /// An axios error for a non-2xx response.
    fn http(status: u16, headers: &reqwest::header::HeaderMap, data: &Value) -> Self {
        let reasons = data
            .get("error")
            .and_then(|e| e.get("errors"))
            .and_then(Value::as_array)
            .is_some_and(|items| {
                items.iter().any(|i| {
                    matches!(
                        i.get("reason").and_then(Value::as_str),
                        Some("rateLimitExceeded" | "userRateLimitExceeded" | "dailyLimitExceeded" | "downloadQuotaExceeded")
                    )
                })
            });
        let retry = headers.get("retry-after").and_then(|v| v.to_str().ok()).map(str::to_string).or_else(|| match data.get("retryAfter") {
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Number(n)) => Some(n.to_string()),
            _ => None,
        });
        DriveErr {
            status: Some(status),
            code: data.get("code").and_then(Value::as_str).map(str::to_string),
            data_error: data.get("error").and_then(Value::as_str).map(str::to_string),
            rate_reason: reasons,
            retry_after: retry.as_deref().and_then(retry_after_seconds),
            axios: true,
            has_response: true,
            message: format!("Request failed with status code {status}"),
            ..Default::default()
        }
    }
}

/// `sourceRetryAfter`: only a delay, never upstream header text.
fn retry_after_seconds(raw: &str) -> Option<u64> {
    let raw = raw.trim();
    let seconds = if !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit() || b == b'.') && raw.matches('.').count() <= 1 && !raw.starts_with('.') && !raw.ends_with('.') {
        raw.parse::<f64>().ok()?
    } else {
        (crate::services::ffprobe::parse_date_ms(raw)? - now_ms()) / 1000.0
    };
    (seconds.is_finite() && seconds >= 0.0).then(|| seconds.ceil().min(2_147_483_647.0) as u64)
}

fn rate_limited(e: &DriveErr) -> bool {
    e.status == Some(429) || e.code.as_deref() == Some("rate_limited") || e.rate_reason
}

/// `driveOAuthErrorCode(err)`.
fn oauth_error_code(e: &DriveErr) -> String {
    if let Some(c) = &e.oauth {
        return c.clone();
    }
    if e.axios {
        if let Some(c) = e.data_error.as_deref().filter(|c| ["access_denied", "invalid_client", "invalid_grant", "redirect_uri_mismatch"].contains(c)) {
            return c.to_string();
        }
        if !e.has_response {
            return "network_error".into();
        }
    }
    if matches!(e.code.as_deref(), Some("EACCES" | "EPERM" | "EROFS" | "ENOSPC")) {
        return "token_storage_error".into();
    }
    "unknown".into()
}

/// `sourceFailure(err)`.
pub(crate) fn source_failure(e: &DriveErr) -> Option<&'static str> {
    let code = e.code.as_deref().unwrap_or("");
    if ["auth_required", "credentials_required", "credentials_missing", "invalid_grant", "expired", "authentication_failed"].contains(&code)
        || e.data_error.as_deref() == Some("invalid_grant")
        || e.status == Some(401)
    {
        return Some("auth_required");
    }
    if rate_limited(e) {
        return None;
    }
    if ["permission_denied", "access_denied", "outside_root", "EACCES", "EPERM"].contains(&code) || e.status == Some(403) {
        return Some("permission_denied");
    }
    if ["network_error", "ERR_NETWORK", "ECONNABORTED", "ETIMEDOUT", "ECONNREFUSED", "ECONNRESET", "ENOTFOUND", "EAI_AGAIN", "EHOSTUNREACH", "ENETUNREACH", "connection_closed"].contains(&code) {
        return Some("network_error");
    }
    None
}

/// The Drive controller's `failure(res, err)`.
pub(crate) fn failure(e: &DriveErr) -> Response {
    let send = |status: u16, body: Value| {
        (axum::http::StatusCode::from_u16(status).unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR), Json(body)).into_response()
    };
    let status = match &e.oauth {
        Some(c) => if c == "network_error" { 502 } else { 400 },
        None if e.zod => 400,
        None => e.status.unwrap_or(500),
    };
    if rate_limited(e) {
        let mut r = send(429, json!({ "code": "rate_limited", "message": "Google Drive request limit reached. Try again later." }));
        if let Some(delay) = e.retry_after {
            r.headers_mut().insert(header::RETRY_AFTER, delay.into());
        }
        return r;
    }
    let code = oauth_error_code(e);
    let category = source_failure(e).or((code == "network_error").then_some("network_error"));
    if let Some(category) = category {
        let (status, message) = match category {
            "network_error" => (502, "Google Drive could not be reached. Check the server network."),
            "permission_denied" => (403, "This account does not have permission to read the Google Drive folder."),
            _ => (409, "Sign in to Google Drive again."),
        };
        return send(status, json!({ "code": category, "message": message }));
    }
    send(if status == 401 { 409 } else { status }, json!({ "code": code, "message": e.message }))
}

// ---------------------------------------------------------------- tokens

fn token_form(pairs: &[(&str, &str)]) -> String {
    let mut form = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        form.append_pair(k, v);
    }
    form.finish()
}

/// `mapTokenResponse(data, previous)`.
fn map_token_response(data: &Value, previous: Option<&Value>) -> Value {
    let prev = |k: &str| previous.and_then(|p| p.get(k)).filter(|v| !v.is_null()).cloned();
    let text = |k: &str| data.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(|s| json!(s));
    let mut out = Map::new();
    if let Some(t) = data.get("access_token").filter(|v| !v.is_null()) {
        out.insert("accessToken".into(), t.clone());
    }
    if let Some(v) = text("refresh_token").or_else(|| prev("refreshToken")) {
        out.insert("refreshToken".into(), v);
    }
    let expiry = data.get("expires_in").and_then(Value::as_f64).map(|e| json!((now_ms() + e * 1000.0) as i64)).or_else(|| prev("expiryDate"));
    if let Some(v) = expiry {
        out.insert("expiryDate".into(), v);
    }
    out.insert("tokenType".into(), text("token_type").or_else(|| prev("tokenType")).unwrap_or_else(|| json!("Bearer")));
    if let Some(v) = text("scope").or_else(|| prev("scope")) {
        out.insert("scope".into(), v);
    }
    Value::Object(out)
}

/// `getValidAccessToken(config, store)`.
async fn access_token(config: &DriveConfig) -> Result<String, DriveErr> {
    let current = tokens(config);
    let access = current
        .as_ref()
        .and_then(|t| t.get("accessToken"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(DriveErr::auth_required)?;
    let current = current.unwrap_or(Value::Null);
    let expiry = current.get("expiryDate").and_then(Value::as_f64).filter(|e| *e != 0.0);
    if expiry.is_none_or(|e| now_ms() < e - 60_000.0) {
        return Ok(access);
    }
    let Some(refresh) = current.get("refreshToken").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
        if tokens(config).as_ref() == Some(&current) {
            clear_tokens(config);
        }
        return Err(DriveErr::auth_required());
    };
    let form = token_form(&[
        ("client_id", &config.client_id),
        ("client_secret", &config.client_secret),
        ("refresh_token", refresh),
        ("grant_type", "refresh_token"),
    ]);
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(30)).build().unwrap_or_default();
    let send = || client.post(GOOGLE_TOKEN_URL).header("Content-Type", "application/x-www-form-urlencoded").body(form.clone()).send();
    let response = match send().await {
        Err(e) if e.is_connect() => {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            send().await
        }
        other => other,
    }
    .map_err(|e| DriveErr::network(&e, 30_000))?;
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let data: Value = response.bytes().await.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        let err = DriveErr::http(status, &headers, &data);
        if oauth_error_code(&err) == "invalid_grant" && tokens(config).as_ref() == Some(&current) {
            clear_tokens(config);
            return Err(DriveErr::auth_required());
        }
        return Err(err);
    }
    let refreshed = map_token_response(&data, Some(&current));
    if tokens(config).as_ref() != Some(&current) {
        return Err(DriveErr::plain(500, "Google Drive authorization changed. Try again."));
    }
    set_tokens(config, &refreshed).map_err(|_| DriveErr::plain(500, "Google Drive authorization could not be saved."))?;
    Ok(refreshed.get("accessToken").and_then(Value::as_str).unwrap_or_default().to_string())
}

/// Authorized GET against the Drive API, JSON response.
async fn api_get(config: &DriveConfig, url: &str) -> Result<(Value, reqwest::header::HeaderMap), DriveErr> {
    let token = access_token(config).await?;
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(30)).build().unwrap_or_default();
    let response = client.get(url).bearer_auth(token).send().await.map_err(|e| DriveErr::network(&e, 30_000))?;
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let data: Value = response.bytes().await.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        return Err(DriveErr::http(status, &headers, &data));
    }
    Ok((data, headers))
}

// ---------------------------------------------------------------- mock transport

fn mock_files() -> Vec<Value> {
    vec![
        json!({ "id": "root", "name": "My Drive", "size": 0, "mimeType": FOLDER_MIME, "parents": [] }),
        json!({ "id": "mock-folder-clips", "name": "Clips", "mimeType": FOLDER_MIME, "size": 0, "parents": ["root"] }),
        json!({ "id": "mock-video-sample", "name": "sample-spike.mp4", "mimeType": "video/mp4", "size": MOCK_FILE_SIZE,
                "modifiedTime": "2026-09-16T12:00:00.000Z", "parents": ["root", "mock-folder-clips"] }),
    ]
}

// ---------------------------------------------------------------- transport

fn js_size(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) if s.trim().is_empty() => 0.0,
        Some(Value::String(s)) => s.trim().parse().unwrap_or(f64::NAN),
        _ => 0.0,
    }
}

fn fmt_js_number(f: f64) -> String {
    if f.is_nan() {
        "NaN".into()
    } else if f.fract() == 0.0 && f.abs() < 1e21 {
        format!("{}", f as i64)
    } else {
        f.to_string()
    }
}

/// `object(file)` in `driveAdapter.ts` -> SourceObject.
pub(crate) fn drive_object(file: &Value) -> Value {
    let name = file.get("name").and_then(Value::as_str).unwrap_or_default();
    let mime = file.get("mimeType").and_then(Value::as_str).unwrap_or_default();
    let size = js_size(file.get("size"));
    let size = if size.is_nan() || size == 0.0 { 0.0 } else { size };
    let modified = file.get("modifiedTime").and_then(Value::as_str).filter(|s| !s.is_empty());
    let mut out = Map::new();
    out.insert("resourceKey".into(), file.get("id").cloned().unwrap_or(Value::Null));
    out.insert("name".into(), json!(name));
    out.insert("size".into(), crate::services::cloud_adapter::num_value(size));
    out.insert("isDirectory".into(), json!(mime == FOLDER_MIME));
    if let Some(m) = modified {
        out.insert("modifiedAt".into(), crate::services::ffprobe::parse_date_ms(m).map_or(Value::Null, crate::services::cloud_adapter::num_value));
        out.insert("modifiedTime".into(), json!(m));
    }
    if let Some(meta) = crate::services::cloud_adapter::cloud_media_metadata("gdrive", file) {
        out.insert("mediaMetadata".into(), meta);
    }
    out.insert("contentType".into(), json!(crate::services::cloud_adapter::drive_media_content_type(name, mime)));
    out.insert("version".into(), json!(format!("{}:{}", fmt_js_number(size), modified.unwrap_or(""))));
    Value::Object(out)
}

/// `DriveFileIdSchema`.
pub(crate) fn valid_file_id(id: &str) -> bool {
    crate::controllers::cloud_drive::is_drive_file_id(id)
}

/// `adapter.list(folder, pageToken)` -> (SourceObjects, nextPageToken).
pub(crate) async fn list(config: &DriveConfig, folder: &str, page_token: Option<&str>) -> Result<(Vec<Value>, Option<String>), DriveErr> {
    if !valid_file_id(folder) {
        return Err(DriveErr::zod());
    }
    if config.mock {
        let files = mock_files().into_iter().filter(|f| f["parents"].as_array().is_some_and(|p| p.iter().any(|x| x == folder))).map(|f| drive_object(&f)).collect();
        return Ok((files, None));
    }
    let url = {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query
        .append_pair("q", &format!("'{}' in parents and trashed = false", folder.replace('\'', "\\'")))
        .append_pair("fields", "nextPageToken, files(id, name, mimeType, size, modifiedTime, videoMediaMetadata, imageMediaMetadata(width,height))")
        .append_pair("pageSize", "100")
        .append_pair("supportsAllDrives", "true")
        .append_pair("includeItemsFromAllDrives", "true");
    if let Some(p) = page_token {
        query.append_pair("pageToken", p);
    }
    format!("{DRIVE_API}/files?{}", query.finish())
    };
    let (data, _) = api_get(config, &url).await?;
    let files = data.get("files").and_then(Value::as_array).map(|a| a.iter().map(drive_object).collect()).unwrap_or_default();
    let next = data.get("nextPageToken").and_then(Value::as_str).map(str::to_string);
    Ok((files, next))
}

/// `adapter.stat(key)` (`getFileMeta`).
pub(crate) async fn stat(config: &DriveConfig, id: &str) -> Result<Value, DriveErr> {
    if !valid_file_id(id) {
        return Err(DriveErr::zod());
    }
    if config.mock {
        return mock_files()
            .into_iter()
            .find(|f| f["id"] == id)
            .map(|f| drive_object(&f))
            .ok_or_else(|| DriveErr::plain(404, &format!("Mock file not found: {id}")));
    }
    let url = format!(
        "{DRIVE_API}/files/{}?fields={}&supportsAllDrives=true",
        crate::services::scraper::encode_uri_component(id),
        crate::services::scraper::encode_uri_component(META_FIELDS)
    );
    let (data, _) = api_get(config, &url).await?;
    if data.get("trashed").and_then(Value::as_bool).unwrap_or(false) {
        return Err(DriveErr::plain(404, "File is in Drive Trash."));
    }
    Ok(drive_object(&data))
}

/// `client.thumbnail(id)`: Drive's `thumbnailLink`, downloaded with the
/// bearer token only when it points at a Google host. The mock has none.
pub(crate) async fn thumbnail(config: &DriveConfig, id: &str) -> Result<Option<Vec<u8>>, String> {
    if !valid_file_id(id) {
        return Err("Invalid Drive file id.".into());
    }
    if config.mock {
        return Ok(None);
    }
    let url = format!("{DRIVE_API}/files/{}?fields=thumbnailLink&supportsAllDrives=true", crate::services::scraper::encode_uri_component(id));
    let (data, _) = api_get(config, &url).await.map_err(|e| e.message)?;
    let Some(link) = data.get("thumbnailLink").and_then(Value::as_str).filter(|l| !l.is_empty()) else { return Ok(None) };
    if !crate::services::cloud_adapter::google_thumbnail_host(link) {
        return Ok(None);
    }
    let token = access_token(config).await.map_err(|e| e.message)?;
    crate::services::web_video::download_remote_thumbnail(link, &[("Authorization".into(), format!("Bearer {token}"))]).await.map(Some)
}

/// A download: a live Drive response or the mock's in-memory bytes.
pub(crate) enum Download {
    Live(reqwest::Response),
    Mock { status: u16, headers: Vec<(&'static str, String)>, body: Vec<u8> },
}

/// `mockTransport.parseRange`.
fn mock_range(range: Option<&str>, size: u64) -> Option<(u64, u64)> {
    let raw = range?.trim();
    let rest = raw.get(..6).filter(|p| p.eq_ignore_ascii_case("bytes="))?;
    let _ = rest;
    let (a, b) = raw[6..].split_once('-')?;
    if !a.bytes().all(|c| c.is_ascii_digit()) || !b.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let start: u64 = if a.is_empty() { 0 } else { a.parse().ok()? };
    let end: u64 = if b.is_empty() { size.checked_sub(1)? } else { b.parse().ok()? };
    if start > end || start >= size {
        return None;
    }
    Some((start, end.min(size - 1)))
}

/// `adapter.read(key, range)` (`downloadFile`).
pub(crate) async fn download(config: &DriveConfig, id: &str, range: Option<&str>) -> Result<Download, DriveErr> {
    if !valid_file_id(id) {
        return Err(DriveErr::zod());
    }
    if config.mock {
        let file = mock_files().into_iter().find(|f| f["id"] == id).ok_or_else(|| DriveErr::plain(404, &format!("Mock file not found: {id}")))?;
        let size = file["size"].as_u64().unwrap_or(0);
        let mime = file["mimeType"].as_str().unwrap_or_default().to_string();
        return Ok(match mock_range(range, size) {
            Some((start, end)) => {
                let len = end - start + 1;
                Download::Mock {
                    status: 206,
                    headers: vec![
                        ("content-type", mime),
                        ("content-length", len.to_string()),
                        ("content-range", format!("bytes {start}-{end}/{size}")),
                        ("accept-ranges", "bytes".into()),
                    ],
                    body: vec![0; len as usize],
                }
            }
            None => Download::Mock {
                status: 200,
                headers: vec![("content-type", mime), ("content-length", size.to_string()), ("accept-ranges", "bytes".into())],
                body: vec![0; size as usize],
            },
        });
    }
    let token = access_token(config).await?;
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(120)).build().unwrap_or_default();
    let mut request = client
        .get(format!("{DRIVE_API}/files/{}?alt=media&supportsAllDrives=true", crate::services::scraper::encode_uri_component(id)))
        .bearer_auth(token);
    if let Some(r) = range {
        request = request.header(reqwest::header::RANGE, r);
    }
    let response = request.send().await.map_err(|e| DriveErr::network(&e, 120_000))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        let headers = response.headers().clone();
        let data: Value = response.bytes().await.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
        return Err(DriveErr::http(status, &headers, &data));
    }
    Ok(Download::Live(response))
}

// ---------------------------------------------------------------- originals (writes)
//
// `driveClient.ts` `transport.originals` + `getFileMeta`/`listFolder` as the
// original-operations worker (`originals/driveOperation.ts`) consumes them.
// The worker wires these next; until then they are only exercised by tests.

const GOOGLE_API_ORIGIN: &str = "https://www.googleapis.com";
const DRIVE_WRITE_SCOPE: &str = "https://www.googleapis.com/auth/drive";
/// Bytes per resumable PUT. Node streams the remainder in one PUT; reqwest is
/// built without its `stream` feature, so the remainder is sent in chunks of
/// this size (a multiple of the 256 KiB Drive requires for non-final chunks)
/// instead of buffering a whole original in memory. A remainder that fits in
/// one chunk is sent exactly like Node.
const UPLOAD_CHUNK: usize = 32 * 1024 * 1024;

#[cfg(test)]
thread_local! {
    static ORIGIN_OVERRIDE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// `https://www.googleapis.com`; tests point it at a local fake server.
fn google_origin() -> String {
    #[cfg(test)]
    if let Some(origin) = ORIGIN_OVERRIDE.with(|o| o.borrow().clone()) {
        return origin;
    }
    GOOGLE_API_ORIGIN.to_string()
}

fn drive_api() -> String {
    format!("{}/drive/v3", google_origin())
}

impl DriveErr {
    /// A plain `new Error(message)` (no status, no code).
    pub(crate) fn message(message: &str) -> Self {
        DriveErr { message: message.into(), ..Default::default() }
    }
    /// `missing(err)` in `driveOperation.ts`: `err.status`/`err.response.status` is 404.
    pub(crate) fn is_not_found(&self) -> bool {
        self.status == Some(404)
    }
}

/// `DriveFileMeta.capabilities`.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct DriveCapabilities {
    pub can_edit: Option<bool>,
    pub can_delete: Option<bool>,
    pub can_add_children: Option<bool>,
}

/// `DriveFileMeta` (`toMeta(data, etag)`).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct DriveFileMeta {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    /// `Number(data.size || 0)` (a non-numeric size maps to 0).
    pub size: u64,
    pub modified_time: Option<String>,
    pub video_media_metadata: Option<Value>,
    pub image_media_metadata: Option<Value>,
    pub parents: Option<Vec<String>>,
    pub md5_checksum: Option<String>,
    pub capabilities: Option<DriveCapabilities>,
    /// The response `ETag` header.
    pub etag: Option<String>,
}

impl DriveFileMeta {
    /// `driveFileVersion(file)`.
    pub(crate) fn version(&self) -> String {
        drive_file_version(self.size, self.modified_time.as_deref())
    }
    pub(crate) fn is_folder(&self) -> bool {
        self.mime_type == FOLDER_MIME
    }
}

/// One `listFolder` entry (`toEntry(file)`).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct DriveFileEntry {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub size: Option<u64>,
    pub modified_time: Option<String>,
    pub is_folder: bool,
    pub video_media_metadata: Option<Value>,
    pub image_media_metadata: Option<Value>,
}

/// `DriveListResult` (without the `mock` flag).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct DriveListResult {
    pub folder_id: String,
    pub files: Vec<DriveFileEntry>,
    pub next_page_token: Option<String>,
}

/// `driveFileVersion(file)` = `${size || 0}:${modifiedTime || ''}`.
pub(crate) fn drive_file_version(size: u64, modified_time: Option<&str>) -> String {
    format!("{size}:{}", modified_time.unwrap_or(""))
}

/// A byte source for an upload, read from its current position.
pub(crate) type UploadReader = Box<dyn tokio::io::AsyncRead + Unpin + Send>;

/// The `recovery` argument of `originals.create`: the journaled resumable
/// session plus the local spool it uploads from.
pub(crate) trait DriveUploadRecovery: Send {
    /// `recovery.session`: the persisted upload session URL, if any.
    fn session(&self) -> Option<String>;
    /// `recovery.save(session, bytes)`: persist the session and the provider-
    /// confirmed byte count. An error (e.g. the worker's cancellation guard)
    /// aborts the upload, as a throw in Node's `save` does.
    fn save(&mut self, session: Option<&str>, bytes: u64) -> Result<(), DriveErr>;
    /// `recovery.open(offset)`: the spool file from `offset`.
    fn open(&mut self, offset: u64) -> Result<UploadReader, DriveErr>;
}

fn opt_str(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_string)
}

fn opt_obj(v: &Value, key: &str) -> Option<Value> {
    v.get(key).filter(|x| !x.is_null()).cloned()
}

/// `Number(x || 0)` as a byte count.
fn meta_size(v: Option<&Value>) -> u64 {
    let n = js_size(v);
    if n.is_finite() && n > 0.0 { n as u64 } else { 0 }
}

/// `toMeta(data, etag)`.
fn to_meta(data: &Value, etag: Option<String>) -> DriveFileMeta {
    let capabilities = data.get("capabilities").filter(|c| c.is_object()).map(|c| DriveCapabilities {
        can_edit: c.get("canEdit").and_then(Value::as_bool),
        can_delete: c.get("canDelete").and_then(Value::as_bool),
        can_add_children: c.get("canAddChildren").and_then(Value::as_bool),
    });
    DriveFileMeta {
        id: opt_str(data, "id").unwrap_or_default(),
        name: opt_str(data, "name").unwrap_or_default(),
        mime_type: opt_str(data, "mimeType").unwrap_or_default(),
        size: meta_size(data.get("size")),
        modified_time: opt_str(data, "modifiedTime"),
        video_media_metadata: opt_obj(data, "videoMediaMetadata"),
        image_media_metadata: opt_obj(data, "imageMediaMetadata"),
        parents: data.get("parents").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()),
        md5_checksum: opt_str(data, "md5Checksum"),
        capabilities,
        etag,
    }
}

/// `toEntry(file)`.
fn to_entry(file: &Value) -> DriveFileEntry {
    let mime_type = opt_str(file, "mimeType").unwrap_or_default();
    let size = match file.get("size") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.is_empty() => None,
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => None,
        other => Some(meta_size(other)),
    };
    DriveFileEntry {
        id: opt_str(file, "id").unwrap_or_default(),
        name: opt_str(file, "name").unwrap_or_default(),
        is_folder: mime_type == FOLDER_MIME,
        mime_type,
        size,
        modified_time: opt_str(file, "modifiedTime"),
        video_media_metadata: opt_obj(file, "videoMediaMetadata"),
        image_media_metadata: opt_obj(file, "imageMediaMetadata"),
    }
}

/// The mock transport's metadata for its fixed files.
fn mock_meta(id: &str) -> Result<DriveFileMeta, DriveErr> {
    let file = mock_files().into_iter().find(|f| f["id"] == id).ok_or_else(|| DriveErr::plain(404, &format!("Mock file not found: {id}")))?;
    let mut meta = to_meta(&file, None);
    meta.capabilities = Some(if id == "root" {
        DriveCapabilities { can_add_children: Some(true), can_edit: Some(true), can_delete: Some(false) }
    } else {
        DriveCapabilities { can_edit: Some(true), can_delete: Some(true), can_add_children: Some(meta.is_folder()) }
    });
    Ok(meta)
}

fn mock_read_only() -> DriveErr {
    DriveErr::coded("read_only", 409, "The Google Drive mock cannot manage originals.")
}

enum Payload {
    Json(Value),
    Bytes(Vec<u8>),
}

fn with_query(base: &str, pairs: &[(&str, &str)]) -> String {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        query.append_pair(k, v);
    }
    format!("{base}?{}", query.finish())
}

fn file_url(id: &str) -> String {
    format!("{}/files/{}", drive_api(), crate::services::scraper::encode_uri_component(id))
}

fn header_text(headers: &reqwest::header::HeaderMap, name: &str) -> Option<String> {
    headers.get(name).and_then(|v| v.to_str().ok()).map(str::to_string)
}

/// An authorized Drive request (fresh token, no redirects). `accept` is the
/// axios `validateStatus` (default: 2xx); anything else is an axios HTTP error.
async fn drive_request(
    config: &DriveConfig,
    method: reqwest::Method,
    url: &str,
    payload: Option<Payload>,
    headers: &[(&str, String)],
    timeout_ms: u64,
    accept: Option<&[u16]>,
) -> Result<(u16, Value, reqwest::header::HeaderMap), DriveErr> {
    let token = access_token(config).await?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(timeout_ms))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap_or_default();
    let mut request = client.request(method, url).bearer_auth(token);
    for (name, value) in headers {
        request = request.header(*name, value);
    }
    request = match payload {
        None => request,
        Some(Payload::Json(body)) => {
            request.header(reqwest::header::CONTENT_TYPE, "application/json").body(serde_json::to_vec(&body).unwrap_or_default())
        }
        Some(Payload::Bytes(bytes)) => request.body(bytes),
    };
    let response = request.send().await.map_err(|e| DriveErr::network(&e, timeout_ms))?;
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let data: Value = response.bytes().await.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let ok = match accept {
        Some(list) => list.contains(&status),
        None => (200..300).contains(&status),
    };
    if !ok {
        return Err(DriveErr::http(status, &headers, &data));
    }
    Ok((status, data, headers))
}

/// `requireWrite()`: managing originals needs the full `drive` scope.
fn require_write(config: &DriveConfig) -> Result<(), DriveErr> {
    let granted = tokens(config)
        .and_then(|t| t.get("scope").and_then(Value::as_str).map(str::to_string))
        .is_some_and(|scope| scope.split_whitespace().any(|s| s == DRIVE_WRITE_SCOPE));
    if granted {
        Ok(())
    } else {
        Err(DriveErr::coded("drive_write_authorization", 409, "Reconnect Google Drive to authorize managing originals."))
    }
}

/// `requireCapability(allowed)`.
fn require_capability(allowed: Option<bool>) -> Result<(), DriveErr> {
    if allowed == Some(true) {
        Ok(())
    } else {
        Err(DriveErr::coded("permission_denied", 403, "The Drive account cannot change this file."))
    }
}

fn source_changed() -> DriveErr {
    DriveErr::coded("source_changed", 409, "Source changed")
}

/// `transport.getFileMeta(DriveFileIdSchema.parse(id))`. A trashed or missing
/// file fails with status 404 (`DriveErr::is_not_found`).
pub(crate) async fn get_file_meta(config: &DriveConfig, id: &str) -> Result<DriveFileMeta, DriveErr> {
    if !valid_file_id(id) {
        return Err(DriveErr::zod());
    }
    if config.mock {
        return mock_meta(id);
    }
    let url = with_query(&file_url(id), &[("fields", META_FIELDS), ("supportsAllDrives", "true")]);
    let (_, data, headers) = drive_request(config, reqwest::Method::GET, &url, None, &[], 30_000, None).await?;
    if data.get("trashed").and_then(Value::as_bool).unwrap_or(false) {
        return Err(DriveErr::plain(404, "File is in Drive Trash."));
    }
    Ok(to_meta(&data, header_text(&headers, "etag")))
}

/// `transport.listFolder(folderId, pageToken)` (an empty id means `root`).
pub(crate) async fn list_folder(config: &DriveConfig, folder_id: &str, page_token: Option<&str>) -> Result<DriveListResult, DriveErr> {
    let parent = if folder_id.is_empty() { "root" } else { folder_id };
    if config.mock {
        let files = mock_files()
            .into_iter()
            .filter(|f| f["parents"].as_array().is_some_and(|p| p.iter().any(|x| x == parent)))
            .map(|f| to_entry(&f))
            .collect();
        return Ok(DriveListResult { folder_id: parent.to_string(), files, next_page_token: None });
    }
    let q = format!("'{}' in parents and trashed = false", parent.replace('\'', "\\'"));
    let mut pairs = vec![
        ("q", q.as_str()),
        ("fields", "nextPageToken, files(id, name, mimeType, size, modifiedTime, videoMediaMetadata, imageMediaMetadata(width,height))"),
        ("pageSize", "100"),
        ("supportsAllDrives", "true"),
        ("includeItemsFromAllDrives", "true"),
    ];
    if let Some(token) = page_token.filter(|t| !t.is_empty()) {
        pairs.push(("pageToken", token));
    }
    let url = with_query(&format!("{}/files", drive_api()), &pairs);
    let (_, data, _) = drive_request(config, reqwest::Method::GET, &url, None, &[], 30_000, None).await?;
    let files = data.get("files").and_then(Value::as_array).map(|a| a.iter().map(to_entry).collect()).unwrap_or_default();
    Ok(DriveListResult { folder_id: parent.to_string(), files, next_page_token: opt_str(&data, "nextPageToken") })
}

/// `originals.generateId()`: one reserved Drive file id.
pub(crate) async fn generate_id(config: &DriveConfig) -> Result<String, DriveErr> {
    if config.mock {
        return Err(mock_read_only());
    }
    require_write(config)?;
    let url = with_query(&format!("{}/files/generateIds", drive_api()), &[("count", "1"), ("space", "drive"), ("type", "files")]);
    let (_, data, _) = drive_request(config, reqwest::Method::GET, &url, None, &[], 30_000, None).await?;
    data.get("ids")
        .and_then(Value::as_array)
        .and_then(|ids| ids.first())
        .and_then(Value::as_str)
        .filter(|id| valid_file_id(id))
        .map(str::to_string)
        .ok_or_else(DriveErr::zod)
}

/// `sessionUrl(value)`: authorization is only ever sent to Google's upload path.
fn session_url(value: &str) -> Result<String, DriveErr> {
    let invalid = || DriveErr::message("Invalid Drive upload session");
    let url = url::Url::parse(value).map_err(|_| invalid())?;
    if url.origin().ascii_serialization() != google_origin()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some_and(|f| !f.is_empty())
        || !url.path().starts_with("/upload/drive/")
    {
        return Err(invalid());
    }
    Ok(url.as_str().to_string())
}

/// The confirmed offset from a 308 `Range` header (`bytes=0-N` -> N + 1).
fn confirmed_offset(range: Option<&str>) -> Result<u64, DriveErr> {
    let invalid = || DriveErr::message("Invalid Drive upload range");
    let Some(range) = range else { return Ok(0) };
    let digits = range.strip_prefix("bytes=0-").filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())).ok_or_else(invalid)?;
    let last: u64 = digits.parse().map_err(|_| invalid())?;
    let offset = last.checked_add(1).ok_or_else(invalid)?;
    // `Number.isSafeInteger(offset)`.
    if offset > 9_007_199_254_740_991 {
        return Err(invalid());
    }
    Ok(offset)
}

async fn fill(reader: &mut UploadReader, buf: &mut Vec<u8>, want: usize) -> Result<(), DriveErr> {
    use tokio::io::AsyncReadExt;
    let mut filled = buf.len();
    if filled >= want {
        return Ok(());
    }
    buf.resize(want, 0);
    while filled < want {
        let n = reader.read(&mut buf[filled..]).await.map_err(|e| DriveErr::message(&e.to_string()))?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    buf.truncate(filled);
    Ok(())
}

/// `originals.create(id, parent, name, input, size, signal, contentType, recovery)`.
///
/// Without `input` and `recovery` it creates a folder (plain metadata create).
/// Otherwise it uploads through a resumable session under the reserved `id`:
/// a journaled `recovery.session` is queried first (`Content-Range: bytes */size`;
/// 200/201 = already committed, 404/410 = expired -> new session, 308 = resume
/// after the confirmed `Range`); a new session is saved (`save(url, 0)`) before
/// any byte is read, and `save(None, size)` marks completion.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn create(
    config: &DriveConfig,
    id: &str,
    parent: &str,
    name: &str,
    input: Option<UploadReader>,
    size: Option<u64>,
    content_type: Option<&str>,
    recovery: Option<&mut dyn DriveUploadRecovery>,
) -> Result<DriveFileMeta, DriveErr> {
    create_chunked(config, id, parent, name, input, size, content_type, recovery, UPLOAD_CHUNK).await
}

#[allow(clippy::too_many_arguments)]
async fn create_chunked(
    config: &DriveConfig,
    id: &str,
    parent: &str,
    name: &str,
    input: Option<UploadReader>,
    size: Option<u64>,
    content_type: Option<&str>,
    mut recovery: Option<&mut dyn DriveUploadRecovery>,
    chunk: usize,
) -> Result<DriveFileMeta, DriveErr> {
    if config.mock {
        return Err(mock_read_only());
    }
    require_write(config)?;
    if !valid_file_id(id) {
        return Err(DriveErr::zod());
    }
    require_capability(get_file_meta(config, parent).await?.capabilities.and_then(|c| c.can_add_children))?;
    let content_type = content_type.unwrap_or("application/octet-stream");
    let upload = input.is_some() || recovery.is_some();
    let body = json!({ "id": id, "name": name, "parents": [parent], "mimeType": if upload { content_type } else { FOLDER_MIME } });
    let params: [(&str, &str); 2] = [("supportsAllDrives", "true"), ("fields", META_FIELDS)];
    if !upload {
        let url = with_query(&format!("{}/files", drive_api()), &params);
        let (_, data, headers) = drive_request(config, reqwest::Method::POST, &url, Some(Payload::Json(body)), &[], 30_000, None).await?;
        return Ok(to_meta(&data, header_text(&headers, "etag")));
    }
    let size = size.ok_or_else(|| DriveErr::message("Drive upload size is required"))?;
    let mut url = match recovery.as_ref().and_then(|r| r.session()).filter(|s| !s.is_empty()) {
        Some(session) => Some(session_url(&session)?),
        None => None,
    };
    let mut offset = 0u64;
    if let Some(session) = url.clone() {
        let (status, data, headers) = drive_request(
            config,
            reqwest::Method::PUT,
            &session,
            Some(Payload::Bytes(Vec::new())),
            &[("Content-Length", "0".to_string()), ("Content-Range", format!("bytes */{size}"))],
            30_000,
            Some(&[200, 201, 308, 404, 410]),
        )
        .await?;
        let recovery = recovery.as_mut().expect("a saved session implies recovery");
        if status == 200 || status == 201 {
            recovery.save(None, size)?;
            return Ok(to_meta(&data, header_text(&headers, "etag")));
        }
        if status == 404 || status == 410 {
            url = None;
            recovery.save(None, 0)?;
        } else {
            offset = confirmed_offset(header_text(&headers, "range").as_deref())?;
            if offset >= size {
                return Err(DriveErr::message("Invalid Drive upload range"));
            }
            recovery.save(Some(&session), offset)?;
        }
    }
    let url = match url {
        Some(url) => url,
        None => {
            let start = with_query(&format!("{}/upload/drive/v3/files", google_origin()), &[params[0], params[1], ("uploadType", "resumable")]);
            let (_, _, headers) = drive_request(
                config,
                reqwest::Method::POST,
                &start,
                Some(Payload::Json(body)),
                &[("X-Upload-Content-Type", content_type.to_string()), ("X-Upload-Content-Length", size.to_string())],
                30_000,
                None,
            )
            .await?;
            let url = session_url(&header_text(&headers, "location").unwrap_or_else(|| "undefined".into()))?;
            if let Some(recovery) = recovery.as_mut() {
                recovery.save(Some(&url), 0)?;
            }
            url
        }
    };
    let mut reader = match recovery.as_mut() {
        Some(recovery) => recovery.open(offset)?,
        None => input.expect("an upload has input or recovery"),
    };
    let chunk = chunk.max(1);
    let mut sent = offset;
    let mut pending: Vec<u8> = Vec::new();
    loop {
        let want = usize::try_from(size - sent).unwrap_or(usize::MAX).min(chunk);
        let mut buf = std::mem::take(&mut pending);
        fill(&mut reader, &mut buf, want).await?;
        if buf.len() < want {
            return Err(DriveErr::message("Drive upload incomplete"));
        }
        let end = sent + want as u64;
        let last = end == size;
        let mut headers = vec![("Content-Type", content_type.to_string())];
        // Node sends one PUT and adds `Content-Range` only when resuming.
        if !(last && sent == offset && offset == 0) {
            headers.push(("Content-Range", format!("bytes {sent}-{}/{size}", end - 1)));
        }
        let (status, data, response_headers) = drive_request(
            config,
            reqwest::Method::PUT,
            &url,
            Some(Payload::Bytes(buf.clone())),
            &headers,
            2 * 60 * 60_000,
            Some(&[200, 201, 308]),
        )
        .await?;
        if status != 308 {
            if let Some(recovery) = recovery.as_mut() {
                recovery.save(None, size)?;
            }
            return Ok(to_meta(&data, header_text(&response_headers, "etag")));
        }
        if last {
            return Err(DriveErr::message("Drive upload incomplete"));
        }
        let confirmed = confirmed_offset(header_text(&response_headers, "range").as_deref())?;
        if confirmed < sent || confirmed > end {
            return Err(DriveErr::message("Invalid Drive upload range"));
        }
        pending = buf[(confirmed - sent) as usize..].to_vec();
        sent = confirmed;
        if let Some(recovery) = recovery.as_mut() {
            recovery.save(Some(&url), sent)?;
        }
    }
}

/// `originals.update(id, name, parent, etag)`: rename and/or move. A parent
/// not yet in `parents` replaces all current parents (`addParents` +
/// `removeParents`); a known `etag` is checked first and sent as `If-Match`.
pub(crate) async fn update(config: &DriveConfig, id: &str, name: &str, parent: Option<&str>, etag: Option<&str>) -> Result<DriveFileMeta, DriveErr> {
    if config.mock {
        return Err(mock_read_only());
    }
    require_write(config)?;
    let etag = etag.filter(|e| !e.is_empty());
    let before = get_file_meta(config, id).await?;
    require_capability(before.capabilities.as_ref().and_then(|c| c.can_edit))?;
    if let (Some(expected), Some(current)) = (etag, before.etag.as_deref().filter(|e| !e.is_empty())) {
        if expected != current {
            return Err(source_changed());
        }
    }
    let mut pairs: Vec<(&str, String)> = vec![("supportsAllDrives", "true".into()), ("fields", META_FIELDS.into())];
    if let Some(parent) = parent.filter(|p| !p.is_empty()) {
        let parents = before.parents.clone().unwrap_or_default();
        if !parents.iter().any(|p| p == parent) {
            require_capability(get_file_meta(config, parent).await?.capabilities.and_then(|c| c.can_add_children))?;
            pairs.push(("addParents", parent.to_string()));
            if !parents.is_empty() {
                pairs.push(("removeParents", parents.join(",")));
            }
        }
    }
    let pairs: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let url = with_query(&file_url(id), &pairs);
    let headers: Vec<(&str, String)> = etag.map(|e| ("If-Match", e.to_string())).into_iter().collect();
    let (_, data, response_headers) =
        drive_request(config, reqwest::Method::PATCH, &url, Some(Payload::Json(json!({ "name": name }))), &headers, 30_000, None).await?;
    Ok(to_meta(&data, header_text(&response_headers, "etag")))
}

/// `originals.remove(id, etag)`: a permanent, conditional delete (not Trash),
/// exactly as Node.
pub(crate) async fn remove(config: &DriveConfig, id: &str, etag: Option<&str>) -> Result<(), DriveErr> {
    if config.mock {
        return Err(mock_read_only());
    }
    require_write(config)?;
    let etag = etag.filter(|e| !e.is_empty());
    let before = get_file_meta(config, id).await?;
    require_capability(before.capabilities.as_ref().and_then(|c| c.can_delete))?;
    if let (Some(expected), Some(current)) = (etag, before.etag.as_deref().filter(|e| !e.is_empty())) {
        if expected != current {
            return Err(source_changed());
        }
    }
    let url = with_query(&file_url(id), &[("supportsAllDrives", "true")]);
    let headers: Vec<(&str, String)> = etag.map(|e| ("If-Match", e.to_string())).into_iter().collect();
    drive_request(config, reqwest::Method::DELETE, &url, None, &headers, 30_000, None).await?;
    Ok(())
}

#[cfg(test)]
mod originals_tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    #[derive(Debug, Clone)]
    struct Seen {
        method: String,
        path: String,
        query: Vec<(String, String)>,
        headers: axum::http::HeaderMap,
        body: Vec<u8>,
    }

    impl Seen {
        fn header(&self, name: &str) -> Option<&str> {
            self.headers.get(name).and_then(|v| v.to_str().ok())
        }
        fn param(&self, name: &str) -> Option<&str> {
            self.query.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
        }
        fn json(&self) -> Value {
            serde_json::from_slice(&self.body).unwrap_or(Value::Null)
        }
    }

    type Reply = (u16, Vec<(&'static str, String)>, Value);

    struct Fake {
        origin: String,
        seen: Arc<Mutex<Vec<Seen>>>,
        replies: Arc<Mutex<VecDeque<Reply>>>,
        _dir: TempDir,
        config: DriveConfig,
    }

    impl Fake {
        fn reply(&self, status: u16, headers: Vec<(&'static str, String)>, body: Value) {
            self.replies.lock().unwrap().push_back((status, headers, body));
        }
        fn seen(&self) -> Vec<Seen> {
            self.seen.lock().unwrap().clone()
        }
    }

    struct TempDir(std::path::PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn fake(scope: &str) -> Fake {
        let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
        let replies: Arc<Mutex<VecDeque<Reply>>> = Arc::default();
        let (log, queue) = (seen.clone(), replies.clone());
        let app = axum::Router::new().fallback(move |req: axum::extract::Request| {
            let (log, queue) = (log.clone(), queue.clone());
            async move {
                let (parts, body) = req.into_parts();
                let body = axum::body::to_bytes(body, usize::MAX).await.unwrap().to_vec();
                let query = url::form_urlencoded::parse(parts.uri.query().unwrap_or("").as_bytes()).into_owned().collect();
                log.lock().unwrap().push(Seen { method: parts.method.to_string(), path: parts.uri.path().to_string(), query, headers: parts.headers, body });
                let (status, headers, body) = queue.lock().unwrap().pop_front().unwrap_or((500, vec![], json!({ "error": "unexpected" })));
                let mut response = (axum::http::StatusCode::from_u16(status).unwrap(), Json(body)).into_response();
                for (k, v) in headers {
                    response.headers_mut().insert(k, v.parse().unwrap());
                }
                response
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        ORIGIN_OVERRIDE.with(|o| *o.borrow_mut() = Some(origin.clone()));
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!("mc-drive-originals-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
        std::fs::create_dir_all(&dir).unwrap();
        let config = DriveConfig {
            client_id: "id".into(),
            client_secret: "secret".into(),
            redirect_uri: "http://localhost/api/drive/oauth/callback".into(),
            mock: false,
            configured: true,
            token_store_path: dir.join("tokens.json"),
        };
        set_tokens(&config, &json!({ "accessToken": "test-access-token", "scope": scope })).unwrap();
        Fake { origin, seen, replies, _dir: TempDir(dir), config }
    }

    async fn writable() -> Fake {
        fake(DRIVE_WRITE_SCOPE).await
    }

    fn folder() -> Value {
        json!({ "id": "parent", "name": "Parent", "mimeType": FOLDER_MIME, "parents": [], "capabilities": { "canAddChildren": true } })
    }

    fn file() -> Value {
        json!({ "id": "file", "name": "old.mp4", "mimeType": "video/mp4", "size": "4", "parents": ["old-parent"],
                "capabilities": { "canEdit": true, "canDelete": true }, "md5Checksum": "digest", "modifiedTime": "2026-01-01T00:00:00.000Z" })
    }

    fn etag(v: &str) -> Vec<(&'static str, String)> {
        vec![("etag", v.to_string())]
    }

    #[derive(Default)]
    struct Spool {
        session: Option<String>,
        data: Vec<u8>,
        saves: Vec<(Option<String>, u64)>,
        opens: Vec<u64>,
    }

    impl DriveUploadRecovery for Spool {
        fn session(&self) -> Option<String> {
            self.session.clone()
        }
        fn save(&mut self, session: Option<&str>, bytes: u64) -> Result<(), DriveErr> {
            self.saves.push((session.map(str::to_string), bytes));
            Ok(())
        }
        fn open(&mut self, offset: u64) -> Result<UploadReader, DriveErr> {
            assert!(self.saves.iter().any(|(s, _)| s.is_some()) || self.session.is_some(), "session journaled before bytes are read");
            self.opens.push(offset);
            Ok(Box::new(std::io::Cursor::new(self.data[offset as usize..].to_vec())))
        }
    }

    fn spool(session: Option<String>) -> Spool {
        Spool { session, data: b"data".to_vec(), ..Default::default() }
    }

    #[tokio::test]
    async fn refuses_writes_with_a_read_only_authorization() {
        let f = fake("https://www.googleapis.com/auth/drive.readonly").await;
        let err = generate_id(&f.config).await.unwrap_err();
        assert_eq!((err.code.as_deref(), err.status), (Some("drive_write_authorization"), Some(409)));
        assert_eq!(err.message, "Reconnect Google Drive to authorize managing originals.");
        assert_eq!(remove(&f.config, "file", None).await.unwrap_err().code.as_deref(), Some("drive_write_authorization"));
        assert_eq!(update(&f.config, "file", "x", None, None).await.unwrap_err().code.as_deref(), Some("drive_write_authorization"));
        assert!(f.seen().is_empty());
    }

    #[tokio::test]
    async fn reserves_ids() {
        let f = writable().await;
        f.reply(200, vec![], json!({ "ids": ["reserved-id"] }));
        assert_eq!(generate_id(&f.config).await.unwrap(), "reserved-id");
        let seen = &f.seen()[0];
        assert_eq!((seen.method.as_str(), seen.path.as_str()), ("GET", "/drive/v3/files/generateIds"));
        assert_eq!((seen.param("count"), seen.param("space"), seen.param("type")), (Some("1"), Some("drive"), Some("files")));
        assert_eq!(seen.header("authorization"), Some("Bearer test-access-token"));
        f.reply(200, vec![], json!({ "ids": ["bad id"] }));
        assert!(generate_id(&f.config).await.unwrap_err().zod);
    }

    #[tokio::test]
    async fn reads_metadata_and_reports_missing_files() {
        let f = writable().await;
        f.reply(200, etag("v1"), file());
        let meta = get_file_meta(&f.config, "file").await.unwrap();
        assert_eq!((meta.size, meta.etag.as_deref(), meta.md5_checksum.as_deref()), (4, Some("v1"), Some("digest")));
        assert_eq!(meta.parents, Some(vec!["old-parent".to_string()]));
        assert_eq!(meta.version(), "4:2026-01-01T00:00:00.000Z");
        assert_eq!(f.seen()[0].param("fields"), Some(META_FIELDS));
        f.reply(404, vec![], json!({ "error": { "code": 404 } }));
        assert!(get_file_meta(&f.config, "gone").await.unwrap_err().is_not_found());
        f.reply(200, vec![], json!({ "id": "t", "name": "t", "mimeType": "video/mp4", "trashed": true }));
        assert!(get_file_meta(&f.config, "t").await.unwrap_err().is_not_found());
        assert_eq!(drive_file_version(0, None), "0:");
    }

    #[tokio::test]
    async fn lists_folders() {
        let f = writable().await;
        f.reply(200, vec![], json!({ "files": [folder(), file()], "nextPageToken": "next" }));
        let page = list_folder(&f.config, "", Some("tok")).await.unwrap();
        assert_eq!((page.folder_id.as_str(), page.next_page_token.as_deref()), ("root", Some("next")));
        assert!(page.files[0].is_folder && page.files[0].size.is_none());
        assert_eq!(page.files[1].size, Some(4));
        let seen = &f.seen()[0];
        assert_eq!(seen.param("q"), Some("'root' in parents and trashed = false"));
        assert_eq!(seen.param("pageToken"), Some("tok"));
    }

    #[tokio::test]
    async fn creates_folders_with_a_metadata_request() {
        let f = writable().await;
        f.reply(200, etag("p"), folder());
        f.reply(200, etag("f1"), json!({ "id": "new-folder", "name": "Clips", "mimeType": FOLDER_MIME }));
        let meta = create(&f.config, "new-folder", "parent", "Clips", None, None, None, None).await.unwrap();
        assert_eq!((meta.id.as_str(), meta.etag.as_deref()), ("new-folder", Some("f1")));
        let seen = f.seen();
        assert_eq!((seen[1].method.as_str(), seen[1].path.as_str()), ("POST", "/drive/v3/files"));
        assert_eq!(seen[1].json(), json!({ "id": "new-folder", "name": "Clips", "parents": ["parent"], "mimeType": FOLDER_MIME }));
        assert_eq!(seen[1].param("supportsAllDrives"), Some("true"));
    }

    #[tokio::test]
    async fn streams_uploads_via_a_new_resumable_session() {
        let f = writable().await;
        let location = format!("{}/upload/drive/v3/files?upload_id=example", f.origin);
        f.reply(200, etag("p"), folder());
        f.reply(200, vec![("location", location.clone())], Value::Null);
        let mut uploaded = file();
        uploaded["id"] = json!("reserved-id");
        f.reply(200, etag("v2"), uploaded);
        let mut recovery = spool(None);
        let meta = create(&f.config, "reserved-id", "parent", ".mediachips-unique.part", None, Some(4), None, Some(&mut recovery)).await.unwrap();
        assert_eq!((meta.id.as_str(), meta.size, meta.etag.as_deref()), ("reserved-id", 4, Some("v2")));
        let seen = f.seen();
        assert_eq!((seen[1].method.as_str(), seen[1].path.as_str()), ("POST", "/upload/drive/v3/files"));
        assert_eq!(seen[1].param("uploadType"), Some("resumable"));
        assert_eq!(seen[1].json(), json!({ "id": "reserved-id", "name": ".mediachips-unique.part", "parents": ["parent"], "mimeType": "application/octet-stream" }));
        assert_eq!((seen[1].header("x-upload-content-length"), seen[1].header("x-upload-content-type")), (Some("4"), Some("application/octet-stream")));
        assert_eq!((seen[2].method.as_str(), seen[2].body.as_slice()), ("PUT", b"data".as_slice()));
        assert_eq!((seen[2].header("content-length"), seen[2].header("content-range")), (Some("4"), None));
        assert_eq!(recovery.saves, vec![(Some(location), 0), (None, 4)]);
        assert_eq!(recovery.opens, vec![0]);
    }

    #[tokio::test]
    async fn uploads_plain_input_without_recovery() {
        let f = writable().await;
        f.reply(200, etag("p"), folder());
        f.reply(200, vec![("location", format!("{}/upload/drive/v3/files?upload_id=x", f.origin))], Value::Null);
        f.reply(201, vec![], file());
        let input: UploadReader = Box::new(std::io::Cursor::new(b"data".to_vec()));
        create(&f.config, "reserved-id", "parent", "f", Some(input), Some(4), Some("video/mp4"), None).await.unwrap();
        let seen = f.seen();
        assert_eq!(seen[2].body, b"data");
        assert_eq!(seen[2].header("content-type"), Some("video/mp4"));
    }

    #[tokio::test]
    async fn never_sends_authorization_to_an_untrusted_session_url() {
        let f = writable().await;
        f.reply(200, etag("p"), folder());
        f.reply(200, vec![("location", "https://other.invalid/upload".into())], Value::Null);
        let err = create(&f.config, "reserved-id", "parent", "f", None, Some(4), None, Some(&mut spool(None))).await.unwrap_err();
        assert_eq!(err.message, "Invalid Drive upload session");
        assert_eq!(f.seen().len(), 2);
        let mut journaled = spool(Some("https://www.googleapis.com.evil/upload/drive/v3/files".into()));
        f.reply(200, etag("p"), folder());
        assert_eq!(create(&f.config, "reserved-id", "parent", "f", None, Some(4), None, Some(&mut journaled)).await.unwrap_err().message, "Invalid Drive upload session");
        assert_eq!(f.seen().len(), 3);
    }

    #[tokio::test]
    async fn resumes_a_saved_session_after_the_confirmed_offset() {
        let f = writable().await;
        let session = format!("{}/upload/drive/v3/files?upload_id=saved", f.origin);
        f.reply(200, etag("p"), folder());
        f.reply(308, vec![("range", "bytes=0-1".into())], Value::Null);
        f.reply(200, vec![], file());
        let mut recovery = spool(Some(session.clone()));
        create(&f.config, "reserved-id", "parent", "f", None, Some(4), Some("video/mp4"), Some(&mut recovery)).await.unwrap();
        let seen = f.seen();
        assert_eq!(seen.len(), 3, "no new session is started");
        assert_eq!((seen[1].method.as_str(), seen[1].header("content-range"), seen[1].header("content-length")), ("PUT", Some("bytes */4"), Some("0")));
        assert_eq!(seen[2].body, b"ta");
        assert_eq!((seen[2].header("content-range"), seen[2].header("content-length")), (Some("bytes 2-3/4"), Some("2")));
        assert_eq!(recovery.opens, vec![2]);
        assert_eq!(recovery.saves, vec![(Some(session), 2), (None, 4)]);
    }

    #[tokio::test]
    async fn journals_a_new_session_and_keeps_it_after_interruption() {
        let f = writable().await;
        f.reply(200, etag("p"), folder());
        f.reply(200, vec![("location", format!("{}/upload/drive/v3/files?upload_id=new", f.origin))], Value::Null);
        f.reply(503, vec![], json!({ "error": "down" }));
        let mut recovery = spool(None);
        let err = create(&f.config, "reserved-id", "parent", "f", None, Some(4), None, Some(&mut recovery)).await.unwrap_err();
        assert_eq!(err.status, Some(503));
        assert_eq!(recovery.saves.len(), 1);
    }

    #[tokio::test]
    async fn restarts_an_expired_session_under_the_same_id() {
        let f = writable().await;
        f.reply(200, etag("p"), folder());
        f.reply(410, vec![], Value::Null);
        f.reply(200, vec![("location", format!("{}/upload/drive/v3/files?upload_id=new", f.origin))], Value::Null);
        f.reply(200, vec![], file());
        let mut recovery = spool(Some(format!("{}/upload/drive/v3/files?upload_id=expired", f.origin)));
        create(&f.config, "reserved-id", "parent", "f", None, Some(4), None, Some(&mut recovery)).await.unwrap();
        assert_eq!(recovery.opens, vec![0]);
        assert_eq!(recovery.saves[0], (None, 0));
        assert_eq!(f.seen()[2].json()["id"], "reserved-id");
    }

    #[tokio::test]
    async fn recovers_a_completed_session_without_reopening_the_spool() {
        let f = writable().await;
        f.reply(200, etag("p"), folder());
        f.reply(201, etag("v3"), file());
        let mut recovery = spool(Some(format!("{}/upload/drive/v3/files?upload_id=complete", f.origin)));
        let meta = create(&f.config, "reserved-id", "parent", "f", None, Some(4), None, Some(&mut recovery)).await.unwrap();
        assert_eq!(meta.etag.as_deref(), Some("v3"));
        assert!(recovery.opens.is_empty());
        assert_eq!(recovery.saves, vec![(None, 4)]);
        assert_eq!(f.seen().len(), 2);
    }

    #[tokio::test]
    async fn rejects_invalid_confirmed_offsets() {
        let f = writable().await;
        for range in ["bytes=1-2", "bytes=0-4", "bytes=0-999999999999999999999", "bytes=0-9007199254740991"] {
            f.reply(200, etag("p"), folder());
            f.reply(308, vec![("range", range.into())], Value::Null);
            let mut recovery = spool(Some(format!("{}/upload/drive/v3/files?upload_id=saved", f.origin)));
            let err = create(&f.config, "reserved-id", "parent", "f", None, Some(4), None, Some(&mut recovery)).await.unwrap_err();
            assert_eq!(err.message, "Invalid Drive upload range", "{range}");
            assert!(recovery.opens.is_empty());
        }
    }

    #[tokio::test]
    async fn uploads_in_chunks_and_resends_unconfirmed_bytes() {
        let f = writable().await;
        f.reply(200, etag("p"), folder());
        f.reply(200, vec![("location", format!("{}/upload/drive/v3/files?upload_id=c", f.origin))], Value::Null);
        f.reply(308, vec![("range", "bytes=0-1".into())], Value::Null);
        f.reply(308, vec![("range", "bytes=0-2".into())], Value::Null);
        f.reply(200, vec![], file());
        let mut recovery = Spool { data: b"abcde".to_vec(), ..Default::default() };
        create_chunked(&f.config, "reserved-id", "parent", "f", None, Some(5), None, Some(&mut recovery), 2).await.unwrap();
        let puts: Vec<_> = f.seen().into_iter().skip(2).map(|s| (String::from_utf8(s.body.clone()).unwrap(), s.header("content-range").map(str::to_string))).collect();
        assert_eq!(
            puts,
            vec![
                ("ab".to_string(), Some("bytes 0-1/5".to_string())),
                ("cd".to_string(), Some("bytes 2-3/5".to_string())),
                ("de".to_string(), Some("bytes 3-4/5".to_string())),
            ]
        );
        assert_eq!(recovery.saves.last(), Some(&(None, 5)));
        assert_eq!(recovery.saves[1].1, 2);
        assert_eq!(recovery.saves[2].1, 3);
    }

    #[tokio::test]
    async fn checks_capability_before_creating() {
        let f = writable().await;
        f.reply(200, etag("p"), json!({ "id": "parent", "name": "P", "mimeType": FOLDER_MIME, "capabilities": { "canAddChildren": false } }));
        let err = create(&f.config, "reserved-id", "parent", "f", None, Some(4), None, Some(&mut spool(None))).await.unwrap_err();
        assert_eq!((err.code.as_deref(), err.status), (Some("permission_denied"), Some(403)));
        assert_eq!(f.seen().len(), 1);
    }

    #[tokio::test]
    async fn moves_with_explicit_parents_and_the_observed_etag() {
        let f = writable().await;
        f.reply(200, etag("v1"), file());
        f.reply(200, etag("p"), folder());
        let mut renamed = file();
        renamed["name"] = json!("new.mp4");
        renamed["parents"] = json!(["parent"]);
        f.reply(200, etag("v2"), renamed);
        let meta = update(&f.config, "file", "new.mp4", Some("parent"), Some("v1")).await.unwrap();
        assert_eq!((meta.name.as_str(), meta.etag.as_deref()), ("new.mp4", Some("v2")));
        let seen = &f.seen()[2];
        assert_eq!((seen.method.as_str(), seen.path.as_str()), ("PATCH", "/drive/v3/files/file"));
        assert_eq!((seen.param("addParents"), seen.param("removeParents")), (Some("parent"), Some("old-parent")));
        assert_eq!(seen.header("if-match"), Some("v1"));
        assert_eq!(seen.json(), json!({ "name": "new.mp4" }));
        // A rename inside the current parent sends no parent changes.
        f.reply(200, etag("v1"), file());
        f.reply(200, etag("v2"), file());
        update(&f.config, "file", "x.mp4", Some("old-parent"), None).await.unwrap();
        let seen = &f.seen()[4];
        assert_eq!((seen.param("addParents"), seen.header("if-match")), (None, None));
    }

    #[tokio::test]
    async fn refuses_changed_etags_and_denied_capabilities() {
        let f = writable().await;
        f.reply(200, etag("v1"), file());
        assert_eq!(remove(&f.config, "file", Some("old-etag")).await.unwrap_err().code.as_deref(), Some("source_changed"));
        let mut denied = file();
        denied["capabilities"] = json!({ "canEdit": false, "canDelete": false });
        f.reply(200, etag("v1"), denied.clone());
        assert_eq!(remove(&f.config, "file", Some("v1")).await.unwrap_err().code.as_deref(), Some("permission_denied"));
        f.reply(200, etag("v1"), denied);
        assert_eq!(update(&f.config, "file", "new.mp4", None, None).await.unwrap_err().code.as_deref(), Some("permission_denied"));
        assert!(f.seen().iter().all(|s| s.method == "GET"));
    }

    #[tokio::test]
    async fn permanently_removes_with_a_conditional_request() {
        let f = writable().await;
        f.reply(200, etag("v1"), file());
        f.reply(204, vec![], Value::Null);
        remove(&f.config, "file", Some("v1")).await.unwrap();
        let seen = &f.seen()[1];
        assert_eq!((seen.method.as_str(), seen.path.as_str()), ("DELETE", "/drive/v3/files/file"));
        assert_eq!(seen.query, vec![("supportsAllDrives".to_string(), "true".to_string())]);
        assert_eq!(seen.header("if-match"), Some("v1"));
    }

    #[test]
    fn parses_confirmed_offsets() {
        assert_eq!(confirmed_offset(None).unwrap(), 0);
        assert_eq!(confirmed_offset(Some("bytes=0-1")).unwrap(), 2);
        assert!(confirmed_offset(Some("bytes=0-")).is_err());
        assert!(confirmed_offset(Some("bytes=0-1x")).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body_of(r: Response) -> (u16, Value) {
        let status = r.status().as_u16();
        let bytes = futures_body(r);
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    fn futures_body(r: Response) -> Vec<u8> {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async { axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap().to_vec() })
    }

    #[test]
    fn failure_matches_node_mapping() {
        assert_eq!(body_of(failure(&DriveErr::zod())), (400, json!({ "code": "unknown", "message": "Invalid Google Drive request." })));
        assert_eq!(body_of(failure(&DriveErr::plain(415, "x"))), (415, json!({ "code": "unknown", "message": "x" })));
        assert_eq!(body_of(failure(&DriveErr::auth_required())).0, 409);
        let net = DriveErr { code: Some("ECONNABORTED".into()), axios: true, message: "t".into(), ..Default::default() };
        assert_eq!(body_of(failure(&net)).1["code"], "network_error");
        let mut forbidden = DriveErr::http(403, &Default::default(), &Value::Null);
        assert_eq!(body_of(failure(&forbidden)).1["code"], "permission_denied");
        forbidden.rate_reason = true;
        assert_eq!(body_of(failure(&forbidden)).0, 429);
        let missing = DriveErr::http(404, &Default::default(), &json!({ "error": { "code": 404 } }));
        assert_eq!(body_of(failure(&missing)), (404, json!({ "code": "unknown", "message": "Request failed with status code 404" })));
    }

    #[test]
    fn maps_drive_objects() {
        let o = drive_object(&json!({ "id": "a", "name": "v.mkv", "mimeType": "application/octet-stream", "size": "12", "modifiedTime": "2026-01-01T00:00:00.000Z",
            "videoMediaMetadata": { "durationMillis": "1500", "width": 640, "height": 360 } }));
        assert_eq!(o["size"], 12);
        assert_eq!(o["contentType"], "video/x-matroska");
        assert_eq!(o["version"], "12:2026-01-01T00:00:00.000Z");
        assert_eq!(o["mediaMetadata"]["duration"], 1.5);
        assert_eq!(drive_object(&json!({ "id": "f", "name": "F", "mimeType": FOLDER_MIME }))["version"], "0:");
    }

    #[test]
    fn mock_ranges() {
        assert_eq!(mock_range(Some("bytes=0-9"), 100), Some((0, 9)));
        assert_eq!(mock_range(Some("bytes=90-"), 100), Some((90, 99)));
        assert_eq!(mock_range(Some("bytes=100-"), 100), None);
        assert_eq!(mock_range(Some("items=0-1"), 100), None);
        assert_eq!(retry_after_seconds("3"), Some(3));
        assert_eq!(retry_after_seconds("1.2"), Some(2));
    }
}
