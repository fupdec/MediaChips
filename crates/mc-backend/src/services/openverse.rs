//! Openverse photo search and import: port of `api/services/openverse.ts` and
//! the download part of `api/services/remoteThumbnailDownload.ts` (v3.2).
//!
//! Only openly licensed pictures (CC0, public domain, CC BY, CC BY-SA) are
//! offered; the import re-reads the provider record so the client cannot slip
//! in another URL or license.

use std::net::{IpAddr, ToSocketAddrs};
use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;
use serde_json::{json, Value};

use crate::services::tag_photos::PhotoError;

const API: &str = "https://api.openverse.org/v1/images/";
const LICENSES: [&str; 4] = ["cc0", "pdm", "by", "by-sa"];
/// Wikimedia refuses requests without a descriptive User-Agent (HTTP 403).
const USER_AGENT: &str = "MediaChips (https://github.com/fupdec/MediaChips)";
/// Wikimedia serves thumbnails only in fixed widths; 500 px is one of them.
const WIKIMEDIA_THUMB_WIDTH: u32 = 500;
const API_MAX_BYTES: usize = 2 * 1024 * 1024;
const IMAGE_MAX_BYTES: usize = 8 * 1024 * 1024;

fn uuid_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$").unwrap())
}

pub fn is_uuid(value: &str) -> bool {
    uuid_re().is_match(value)
}

/// `webUrl(value)`: an https URL without credentials, normalized, else `None`.
fn web_url(value: &Value) -> Option<String> {
    let url = url::Url::parse(value.as_str()?).ok()?;
    (url.scheme() == "https" && url.username().is_empty() && url.password().is_none()).then(|| url.to_string())
}

fn js_slice(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// `plainText(value, max)`: some titles and credits come with HTML.
pub fn plain_text(value: &Value, max: usize) -> String {
    static TAGS: OnceLock<Regex> = OnceLock::new();
    static APOS: OnceLock<Regex> = OnceLock::new();
    static WS: OnceLock<Regex> = OnceLock::new();
    let raw = match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let s = TAGS.get_or_init(|| Regex::new(r"<[^>]*>").unwrap()).replace_all(&raw, " ");
    let s = s
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"");
    let s = APOS.get_or_init(|| Regex::new(r"&#0?39;").unwrap()).replace_all(&s, "'");
    let s = WS.get_or_init(|| Regex::new(r"\s+").unwrap()).replace_all(&s, " ");
    js_slice(s.trim(), max)
}

/// `wikimediaThumbnail(url)`: a small preview straight from Wikimedia.
pub fn wikimedia_thumbnail(url: Option<&str>) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)^https://upload\.wikimedia\.org/wikipedia/([a-z-]+)/([0-9a-f])/([0-9a-f]{2})/([^/?#]+\.(?:jpe?g|png|gif|webp))$").unwrap()
    });
    let c = re.captures(url?)?;
    let (project, a, ab, file) = (&c[1], &c[2], &c[3], &c[4]);
    Some(format!(
        "https://upload.wikimedia.org/wikipedia/{project}/thumb/{a}/{ab}/{file}/{WIKIMEDIA_THUMB_WIDTH}px-{file}"
    ))
}

/// `parseOpenverseImage(data)`.
pub fn parse_openverse_image(data: &Value) -> Option<Value> {
    let id = data.get("id")?.as_str().filter(|id| is_uuid(id))?;
    let source_url = web_url(data.get("foreign_landing_url")?)?;
    let license_url = web_url(data.get("license_url")?)?;
    let thumbnail = web_url(data.get("thumbnail")?)?;
    let license = data.get("license")?.as_str().filter(|l| LICENSES.contains(l))?;
    let label = match license {
        "pdm" => "Public Domain".to_string(),
        "cc0" => "CC0".to_string(),
        other => format!("CC {}", other.to_uppercase()),
    };
    let version = match data.get("license_version") {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        Some(Value::Number(n)) if n.as_f64() != Some(0.0) => Some(n.to_string()),
        _ => None,
    };
    let license_text = std::iter::once(label).chain(version).collect::<Vec<_>>().join(" ");
    let attribution_text = match data.get("attribution") {
        Some(Value::String(s)) => js_slice(s, 10000),
        Some(Value::Null) | None | Some(Value::Bool(false)) => String::new(),
        Some(other) => js_slice(&other.to_string(), 10000),
    };
    let fallback = data.get("url").and_then(web_url);
    Some(json!({
        "id": id,
        "title": plain_text(data.get("title").unwrap_or(&Value::Null), 500),
        "thumbnail": thumbnail,
        "fallbackThumbnail": wikimedia_thumbnail(fallback.as_deref()),
        "attribution": {
            "provider": "openverse",
            "identifier": id,
            "creator": plain_text(data.get("creator").unwrap_or(&Value::Null), 1000),
            "creatorUrl": data.get("creator_url").and_then(web_url),
            "sourceUrl": source_url,
            "license": license_text,
            "licenseUrl": license_url,
            "attribution": attribution_text,
        },
    }))
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .build()
        .map_err(|e| e.to_string())
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_unspecified()
                || v4.is_multicast()
                || o[0] == 0
                || (o[0] == 100 && (64..128).contains(&o[1])))
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ip(IpAddr::V4(v4));
            }
            let s = v6.segments();
            !(v6.is_loopback() || v6.is_unspecified() || v6.is_multicast() || (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xffc0) == 0xfe80)
        }
    }
}

/// `isPublicWebHostname` + `publicLookup`: a named host that resolves only to
/// public addresses.
async fn ensure_public_host(url: &url::Url) -> Result<(), String> {
    let host = url.host_str().ok_or("Invalid URL.")?.to_string();
    if host.parse::<IpAddr>().is_ok() || host.starts_with('[') || !host.contains('.') || host.ends_with(".localhost") || host.ends_with(".local") {
        return Err("Invalid URL.".into());
    }
    let addrs = tokio::task::spawn_blocking(move || (host.as_str(), 443).to_socket_addrs().map(|a| a.collect::<Vec<_>>()))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    if addrs.is_empty() || addrs.iter().any(|a| !is_public_ip(a.ip())) {
        return Err("Invalid URL.".into());
    }
    Ok(())
}

async fn read_limited(mut response: reqwest::Response, max: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        out.extend_from_slice(&chunk);
        if out.len() > max {
            return Err("maxContentLength exceeded".into());
        }
    }
    Ok(out)
}

/// `request(endpoint, params)`: a JSON GET to the Openverse API.
async fn request(endpoint: &str, params: &[(&str, String)]) -> Result<Value, String> {
    let response = client()?
        .get(endpoint)
        .query(params)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("Request failed with status code {}", response.status().as_u16()));
    }
    let bytes = read_limited(response, API_MAX_BYTES).await?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

/// `searchOpenverse(query, page)` -> `{results, hasNext}`.
pub async fn search(query: &str, page: i64) -> Result<Value, String> {
    let data = request(
        API,
        &[
            ("q", query.to_string()),
            ("page", page.to_string()),
            ("page_size", "20".into()),
            ("license", "cc0,pdm,by,by-sa".into()),
            ("mature", "false".into()),
        ],
    )
    .await?;
    let results: Vec<Value> = data
        .get("results")
        .and_then(|r| r.as_array())
        .map(|items| items.iter().filter_map(parse_openverse_image).collect())
        .unwrap_or_default();
    let page_count = match data.get("page_count") {
        Some(Value::Number(n)) => n.as_f64().filter(|f| *f != 0.0 && f.is_finite()).unwrap_or(1.0),
        Some(Value::String(s)) => crate::validation::js_string_to_number(s).filter(|f| *f != 0.0 && f.is_finite()).unwrap_or(1.0),
        _ => 1.0,
    };
    Ok(json!({ "results": results, "hasNext": (page as f64) < page_count.min(20.0) }))
}

/// `downloadRemoteThumbnail(url, undefined, HEADERS)`: https only, public
/// hosts, at most 3 redirects, 8 MiB.
async fn download_thumbnail(input: &str) -> Result<Vec<u8>, String> {
    let mut url = url::Url::parse(input).map_err(|e| e.to_string())?;
    let mut send_agent = true;
    for _ in 0..=3 {
        if url.scheme() != "https" || url.port().is_some() || !url.username().is_empty() || url.password().is_some() {
            return Err("Invalid thumbnail URL.".into());
        }
        ensure_public_host(&url).await.map_err(|_| "Invalid thumbnail URL.".to_string())?;
        let mut req = client()?.get(url.as_str());
        if send_agent {
            req = req.header(reqwest::header::USER_AGENT, USER_AGENT);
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
                .ok_or("Invalid thumbnail redirect.")?
                .to_string();
            url = url.join(&location).map_err(|e| e.to_string())?;
            send_agent = false;
            continue;
        }
        return read_limited(response, IMAGE_MAX_BYTES).await;
    }
    Err("Too many thumbnail redirects.".into())
}

/// The original, or the Openverse preview when the source no longer serves it.
async fn download_image(url: &str, thumbnail: &str) -> Result<Vec<u8>, PhotoError> {
    if let Ok(bytes) = download_thumbnail(url).await {
        return Ok(bytes);
    }
    download_thumbnail(thumbnail)
        .await
        .map_err(|_| PhotoError::new("This image is no longer available at its source.", 502))
}

/// The provider part of `importOpenversePhoto`: re-reads the record and
/// downloads the picture -> (bytes, attribution JSON).
pub async fn fetch_for_import(id: &str) -> Result<(Vec<u8>, Value), PhotoError> {
    if !is_uuid(id) {
        return Err(PhotoError::new("Invalid Openverse image id.", 400));
    }
    let data = request(&format!("{API}{id}/"), &[]).await.map_err(|e| PhotoError::new(e, 500))?;
    let item = parse_openverse_image(&data);
    let url = data.get("url").and_then(web_url);
    let (Some(item), Some(url)) = (item, url) else {
        return Err(PhotoError::new("This image is not available for import.", 400));
    };
    if item["id"].as_str() != Some(id) {
        return Err(PhotoError::new("This image is not available for import.", 400));
    }
    let bytes = download_image(&url, item["thumbnail"].as_str().unwrap_or("")).await?;
    Ok((bytes, item["attribution"].clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_records_like_node() {
        assert_eq!(plain_text(&json!("<div class='fn'>A &amp; B</div>  &#039;x&#39; "), 500), "A & B 'x'");
        assert_eq!(
            wikimedia_thumbnail(Some("https://upload.wikimedia.org/wikipedia/commons/a/ab/Foo_bar.jpg")).as_deref(),
            Some("https://upload.wikimedia.org/wikipedia/commons/thumb/a/ab/Foo_bar.jpg/500px-Foo_bar.jpg")
        );
        let rec = json!({
            "id": "0aff3595-8168-440b-83ff-7a80b65dea42",
            "title": "Cat", "creator": "Ann", "creator_url": "http://x.org",
            "foreign_landing_url": "https://example.org/p", "license_url": "https://creativecommons.org/licenses/by/4.0/",
            "thumbnail": "https://api.openverse.org/t.jpg", "license": "by-sa", "license_version": "4.0",
        });
        let item = parse_openverse_image(&rec).unwrap();
        assert_eq!(item["attribution"]["license"], "CC BY-SA 4.0");
        assert_eq!(item["attribution"]["creatorUrl"], Value::Null);
        assert_eq!(item["fallbackThumbnail"], Value::Null);
        assert!(parse_openverse_image(&json!({"id": "x"})).is_none());
    }
}
