//! CamGirlFinder plugin client — faithful port (paso 73) of
//! `packages/plugin-adult/src/server/camgirlfinderApi.js`, for the route wired in
//! `controllers::scraper`:
//!   POST /api/scraper/camgirlfinder/search -> searchCamGirlFinder
//!
//! The outward axios calls (`https://api.camgirlfinder.to`) are made
//! deterministic in the parity harness through the `CAMGIRLFINDER_API_BASE` env
//! seam (default: the real URL); the Node oracle patches `axios.create` onto the
//! same local mock. axios uses `validateStatus: status >= 200 && status < 300`,
//! so a non-2xx response throws, and `wrapApiError` rewrites every thrown error
//! through `apiErrorMessage` (`response.data.error.message || response.data.message
//! || err.message || 'CamGirlFinder request failed'`). The controller then renders
//! `apiErrorMessage(err) || '<default>'`. Both layers are reproduced here: each
//! client fn returns `Err(message)` carrying exactly the string Node's thrown
//! `Error.message` would hold.

use serde_json::Value;
use std::time::{Duration, Instant};

use crate::validation::js_number_to_string;

const DEFAULT_API_BASE: &str = "https://api.camgirlfinder.to";
pub const USER_AGENT: &str = "MediaChips/1.0 (+https://github.com/fupdec/MediaChips)";

fn api_base() -> String {
    match std::env::var("CAMGIRLFINDER_API_BASE") {
        Ok(s) if !s.is_empty() => s,
        _ => DEFAULT_API_BASE.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Small JS-value helpers (shared shape with camgirlfinder_map)
// ---------------------------------------------------------------------------

/// JS truthiness.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// `String(value)` for a scalar; arrays join with ',' (null/undefined -> ''),
/// objects -> "[object Object]".
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".to_string(),
        Value::Number(n) => js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Value::Array(a) => a
            .iter()
            .map(|e| match e {
                Value::Null => String::new(),
                other => js_string(other),
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

/// `String(value || '').trim()`.
fn coerce_trim(v: Option<&Value>) -> String {
    match v {
        Some(x) if truthy(x) => js_string(x).trim().to_string(),
        _ => String::new(),
    }
}

/// `encodeURIComponent(value)`.
fn encode_uri_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        let keep = b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')');
        if keep {
            out.push(b as char);
        } else {
            out.push('%');
            out.push_str(&format!("{b:02X}"));
        }
    }
    out
}

/// `job.status === expected`.
fn status_is(job: &Value, expected: &str) -> bool {
    matches!(job.get("status"), Some(Value::String(s)) if s == expected)
}

// ---------------------------------------------------------------------------
// Platform labels (`CAMGIRLFINDER_PLATFORMS`, `platformLabel`)
// ---------------------------------------------------------------------------

fn platform_name(key: &str) -> Option<&'static str> {
    Some(match key {
        "atv" => "AmateurTV",
        "bc" => "BongaCams",
        "c4" => "Cam4",
        "cb" => "Chaturbate",
        "cs" => "CamSoda",
        "ctv" => "CherryTV",
        "f4f" => "Flirt4Free",
        "im" => "ImLive",
        "lj" => "LiveJasmin",
        "mfc" => "MyFreeCams",
        "sc" => "StripChat",
        "sm" => "Streamate",
        "sr" => "StreamRay",
        "stv" => "ShowUpTV",
        "xl" => "XloveCam",
        _ => return None,
    })
}

/// `platformLabel(platform)`: `CAMGIRLFINDER_PLATFORMS[key] || String(platform||'').trim() || 'Unknown'`.
pub fn platform_label(v: Option<&Value>) -> String {
    let s = match v {
        Some(x) if truthy(x) => js_string(x),
        _ => String::new(),
    };
    let trimmed = s.trim();
    let key = trimmed.to_lowercase();
    if let Some(label) = platform_name(&key) {
        return label.to_string();
    }
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    "Unknown".to_string()
}

// ---------------------------------------------------------------------------
// HTTP (axios createClient + apiErrorMessage/wrapApiError)
// ---------------------------------------------------------------------------

fn client() -> reqwest::Client {
    reqwest::Client::new()
}

/// `apiErrorMessage(err)` for a non-2xx response body plus a status fallback.
/// `data?.error?.message || data?.message`, kept only when a non-empty string;
/// otherwise axios's default `"Request failed with status code <status>"`.
fn error_from_response(status: u16, body: &str) -> String {
    let data: Option<Value> = serde_json::from_str(body).ok();
    let a = data
        .as_ref()
        .and_then(|d| d.get("error"))
        .and_then(|e| e.get("message"))
        .cloned();
    let chosen = match &a {
        Some(v) if truthy(v) => a.clone(),
        _ => data.as_ref().and_then(|d| d.get("message")).cloned(),
    };
    if let Some(Value::String(s)) = &chosen {
        if !s.trim().is_empty() {
            return s.trim().to_string();
        }
    }
    format!("Request failed with status code {status}")
}

/// Parse a 2xx response body as JSON (axios `response.data`).
async fn ok_json(resp: reqwest::Response) -> Result<Value, String> {
    let status = resp.status().as_u16();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !(200..300).contains(&status) {
        return Err(error_from_response(status, &text));
    }
    serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Jobs
// ---------------------------------------------------------------------------

/// `getCamGirlFinderJob(jobId)` -> GET `/jobs/{enc(id)}`.
async fn get_job(job_id: &str) -> Result<Value, String> {
    let id = job_id.trim();
    if id.is_empty() {
        return Err("jobId is required".to_string());
    }
    let url = format!("{}/jobs/{}", api_base(), encode_uri_component(id));
    let resp = client()
        .get(&url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    ok_json(resp).await
}

/// `waitForCamGirlFinderJob(jobId, { timeoutMs: 30000, intervalMs: 400 })`.
async fn wait_for_job(job_id: &str) -> Result<Value, String> {
    let started = Instant::now();
    let mut job = get_job(job_id).await?;
    while status_is(&job, "active") {
        if started.elapsed() > Duration::from_millis(30_000) {
            return Err("CamGirlFinder search timed out".to_string());
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
        job = get_job(job_id).await?;
    }
    Ok(job)
}

/// `searchCamGirlFinderByImage(image)` -> POST `/search` (octet-stream); an
/// `active` job is awaited to completion.
pub async fn search_by_image(image: &[u8]) -> Result<Value, String> {
    if image.is_empty() {
        return Err("image data is required".to_string());
    }
    let url = format!("{}/search", api_base());
    let resp = client()
        .post(&url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .header(reqwest::header::ACCEPT, "application/json")
        .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
        .body(image.to_vec())
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let job = ok_json(resp).await?;
    if status_is(&job, "active") {
        return wait_for_job(&coerce_trim(job.get("id"))).await;
    }
    Ok(job)
}

/// `searchCamGirlFinderByUrl(imageUrl)` -> GET `/search?url=...`; an `active` job
/// is awaited to completion.
pub async fn search_by_url(image_url: &str) -> Result<Value, String> {
    let url = image_url.trim();
    if url.is_empty() {
        return Err("url is required".to_string());
    }
    let full = format!(
        "{}/search?url={}",
        api_base(),
        encode_uri_component(url)
    );
    let resp = client()
        .get(&full)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let job = ok_json(resp).await?;
    if status_is(&job, "active") {
        return wait_for_job(&coerce_trim(job.get("id"))).await;
    }
    Ok(job)
}

// ---------------------------------------------------------------------------
// Models
// ---------------------------------------------------------------------------

/// `searchCamGirlFinderModels({ model, platform, gender })` -> GET
/// `/models/search`; returns the array body or `[]`.
pub async fn search_models(model: &str, platform: &str, gender: &str) -> Result<Vec<Value>, String> {
    let model = model.trim();
    // `.length` is a UTF-16 code-unit count.
    let len = model.encode_utf16().count();
    if len < 3 || len > 50 {
        return Err("model must be between 3 and 50 characters".to_string());
    }
    let platform = platform.trim();
    let gender = gender.trim();
    let mut query = format!("model={}", encode_uri_component(model));
    if !platform.is_empty() {
        query.push_str(&format!("&platform={}", encode_uri_component(platform)));
    }
    if !gender.is_empty() {
        query.push_str(&format!("&gender={}", encode_uri_component(gender)));
    }
    let url = format!("{}/models/search?{}", api_base(), query);
    let resp = client()
        .get(&url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let data = ok_json(resp).await?;
    match data {
        Value::Array(a) => Ok(a),
        _ => Ok(Vec::new()),
    }
}

/// `getCamGirlFinderSimilar(platform, model)` -> GET
/// `/models/{enc}/{enc}/similar`; returns the object body or `{}`.
pub async fn get_similar(platform: &str, model: &str) -> Result<Value, String> {
    let platform_key = platform.trim();
    let model_name = model.trim();
    if platform_key.is_empty() || model_name.is_empty() {
        return Err("platform and model are required".to_string());
    }
    let url = format!(
        "{}/models/{}/{}/similar",
        api_base(),
        encode_uri_component(platform_key),
        encode_uri_component(model_name)
    );
    let resp = client()
        .get(&url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let data = ok_json(resp).await?;
    // Node: `data && typeof data === 'object' ? data : {}` — `typeof` is
    // 'object' for non-null objects AND arrays (null is falsy -> {}).
    match data {
        Value::Object(_) | Value::Array(_) => Ok(data),
        _ => Ok(Value::Object(serde_json::Map::new())),
    }
}
