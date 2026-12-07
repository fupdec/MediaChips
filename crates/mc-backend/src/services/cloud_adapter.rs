//! Port of `api/services/cloudAccounts/providers.ts` (`createCloudAdapter`)
//! and `mediaMetadata.ts`: read-only Google Drive / OneDrive / Dropbox access
//! for a connected cloud account.

use serde_json::{json, Map, Value};

use crate::controllers::cloud_accounts::{self as accounts, fail, Account, Fail};

const GDRIVE: &str = "https://www.googleapis.com/drive/v3";
const ONEDRIVE: &str = "https://graph.microsoft.com/v1.0/me/drive";
const DROPBOX: &str = "https://api.dropboxapi.com/2";

/// `CloudKeySchema`: 1..=2048 UTF-16 units, no control characters.
pub(crate) fn is_cloud_key(v: &str) -> bool {
    let n = v.encode_utf16().count();
    (1..=2048).contains(&n) && !v.chars().any(|c| (c as u32) < 0x20 || c as u32 == 0x7f)
}

fn key_or_invalid(v: &str) -> Result<(), Fail> {
    if is_cloud_key(v) { Ok(()) } else { Err(accounts::invalid()) }
}

fn str_of<'a>(a: &'a Account, k: &str) -> &'a str {
    a.get(k).and_then(Value::as_str).unwrap_or("")
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// JS `a || b || ...` over optional values.
fn first<'a>(vals: &[Option<&'a Value>]) -> Option<&'a Value> {
    vals.iter().copied().find(|v| truthy(*v)).flatten()
}

/// JS `Number(value)`.
fn js_number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => crate::validation::js_string_to_number(s).unwrap_or(f64::NAN),
        Some(_) => f64::NAN,
    }
}

/// A JS number as JSON (integers without `.0`, NaN/Infinity -> null).
pub(crate) fn num_value(f: f64) -> Value {
    if !f.is_finite() {
        Value::Null
    } else if f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0 {
        json!(f as i64)
    } else {
        json!(f)
    }
}

/// JS `String(value)` for scalars.
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.as_f64().map(fmt_num).unwrap_or_default(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        _ => "[object Object]".into(),
    }
}

fn fmt_num(f: f64) -> String {
    match num_value(f) {
        Value::Null => if f.is_nan() { "NaN".into() } else if f > 0.0 { "Infinity".into() } else { "-Infinity".into() },
        v => v.to_string(),
    }
}

// ---------------------------------------------------------------- mediaMetadata.ts

pub(crate) fn positive(v: Option<&Value>) -> Option<f64> {
    let n = js_number(v);
    (n.is_finite() && n > 0.0).then_some(n)
}

pub(crate) fn text(v: Option<&Value>) -> Option<String> {
    let s = v?.as_str()?.trim();
    if s.is_empty() {
        return None;
    }
    let units: Vec<u16> = s.encode_utf16().take(1000).collect();
    Some(String::from_utf16_lossy(&units))
}

/// `cloudMediaMetadata(provider, item)`.
pub(crate) fn cloud_media_metadata(provider: &str, item: &Value) -> Option<Value> {
    let data = match provider {
        "gdrive" => first(&[item.get("videoMediaMetadata"), item.get("imageMediaMetadata")]),
        "onedrive" => first(&[item.get("video"), item.get("audio"), item.get("image")]),
        _ => item.get("media_info").and_then(|m| m.get("metadata")).filter(|v| truthy(Some(v))),
    }?;
    let dims = data.get("dimensions");
    let pick = |k: &str| match data.get(k) {
        None | Some(Value::Null) => dims.and_then(|d| d.get(k)),
        v => v,
    };
    let ms = positive(data.get(if provider == "gdrive" { "durationMillis" } else { "duration" }));
    let codec_src = data.get("fourCC").filter(|v| truthy(Some(v))).or_else(|| {
        if truthy(item.get("video")) { None } else { data.get("audioFormat") }
    });
    let mut out = Map::new();
    let mut put_num = |k: &str, v: Option<f64>| {
        if let Some(v) = v {
            out.insert(k.into(), num_value(v));
        }
    };
    put_num("duration", ms.map(|m| m / 1000.0));
    put_num("width", positive(pick("width")));
    put_num("height", positive(pick("height")));
    put_num("bitrate", positive(data.get("bitrate")));
    put_num("fps", positive(data.get("frameRate")));
    for (k, v) in [
        ("codec", text(codec_src)),
        ("title", text(data.get("title"))),
        ("artist", text(first(&[data.get("artist"), data.get("albumArtist")]))),
        ("album", text(data.get("album"))),
    ] {
        if let Some(v) = v {
            out.insert(k.into(), json!(v));
        }
    }
    (!out.is_empty()).then_some(Value::Object(out))
}

// ---------------------------------------------------------------- providers.ts

const BINARY_VIDEO_TYPES: [&str; 10] = [
    "", "application/octet-stream", "binary/octet-stream", "application/x-matroska", "application/x-ms-asf",
    "application/vnd.ms-asf", "application/vnd.rn-realmedia", "application/vnd.rn-realmedia-vbr", "application/mxf", "application/ogg",
];

/// `driveMediaContentType(name, mimeType)`.
pub(crate) fn drive_media_content_type(name: &str, mime: &str) -> String {
    let t = mime.trim().to_lowercase();
    let ext = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    if BINARY_VIDEO_TYPES.contains(&t.as_str()) {
        if let Some((_, ct)) = crate::controllers::copy_discovery::VIDEO_TYPES.iter().find(|(e, _)| *e == ext) {
            return ct.to_string();
        }
    }
    t
}

/// `object(provider, item)` -> SourceObject.
fn object(provider: &str, item: &Value) -> Result<Value, Fail> {
    let folder = match provider {
        "gdrive" => item.get("mimeType").and_then(Value::as_str) == Some("application/vnd.google-apps.folder"),
        "onedrive" => truthy(item.get("folder")),
        _ => item.get(".tag").and_then(Value::as_str) == Some("folder"),
    };
    let name = match item.get("name") {
        Some(v) if truthy(Some(v)) => js_string(v),
        _ => String::new(),
    };
    let modified = first(&[item.get("modifiedTime"), item.get("lastModifiedDateTime"), item.get("server_modified")]);
    let key = item.get("id").and_then(Value::as_str).filter(|k| is_cloud_key(k)).ok_or_else(accounts::invalid)?;
    let size = first(&[item.get("size")]);
    let mut out = Map::new();
    out.insert("resourceKey".into(), json!(key));
    out.insert("name".into(), json!(name));
    out.insert("size".into(), num_value(size.map_or(0.0, |v| js_number(Some(v)))));
    out.insert("isDirectory".into(), json!(folder));
    if let Some(m) = modified {
        let ms = m.as_str().and_then(crate::services::ffprobe::parse_date_ms).unwrap_or(f64::NAN);
        out.insert("modifiedAt".into(), num_value(ms));
    }
    let mime = first(&[item.get("mimeType"), item.get("file").and_then(|f| f.get("mimeType"))]);
    let content_type = if folder {
        "inode/directory".to_string()
    } else if let Some(m) = mime {
        drive_media_content_type(&name, &js_string(m))
    } else {
        crate::controllers::copy_discovery::media_file_content_type(&name).unwrap_or("application/octet-stream").to_string()
    };
    out.insert("contentType".into(), json!(content_type));
    if let Some(meta) = cloud_media_metadata(provider, item) {
        out.insert("mediaMetadata".into(), meta);
    }
    let version = match first(&[item.get("cTag"), item.get("rev"), item.get("etag"), item.get("eTag")]) {
        Some(v) => js_string(v),
        None => format!("{}:{}", size.map_or("0".into(), js_string), modified.map_or(String::new(), js_string)),
    };
    out.insert("version".into(), json!(version));
    Ok(Value::Object(out))
}

/// `safePage(url, prefix)`: OneDrive continuation links stay on Graph `/children`.
fn safe_page(raw: &str) -> Result<String, Fail> {
    let candidate = url::Url::parse(raw).map_err(|_| fail("cloud_request_failed", 502))?;
    let base = url::Url::parse(ONEDRIVE).expect("url");
    let path = candidate.path();
    if candidate.origin() != base.origin()
        || !candidate.username().is_empty()
        || candidate.password().is_some()
        || !path.starts_with("/v1.0/")
        || !path.ends_with("/children")
    {
        return Err(fail("cloud_request_failed", 400));
    }
    Ok(candidate.to_string())
}

/// `sourceRetryAfter`: delta-seconds or an HTTP date.
fn retry_after(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    let raw = headers.get("retry-after")?.to_str().ok()?.trim().to_string();
    let seconds = if regex::Regex::new(r"^\d+(?:\.\d+)?$").expect("regex").is_match(&raw) {
        raw.parse::<f64>().ok()?
    } else {
        let at = httpdate_ms(&raw)?;
        (at - accounts::now_ms()) / 1000.0
    };
    (seconds.is_finite() && seconds >= 0.0).then(|| seconds.ceil().min(2_147_483_647.0) as u64)
}

/// IMF-fixdate (`Sun, 06 Nov 1994 08:49:37 GMT`) -> epoch ms.
fn httpdate_ms(raw: &str) -> Option<f64> {
    let caps = regex::Regex::new(r"^[A-Za-z]{3}, (\d{2}) ([A-Za-z]{3}) (\d{4}) (\d{2}):(\d{2}):(\d{2}) GMT$").expect("regex").captures(raw)?;
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let month = MONTHS.iter().position(|m| *m == &caps[2])? as u8 + 1;
    let n = |i: usize| caps[i].parse::<i32>().ok();
    let date = time::Date::from_calendar_date(n(3)?, time::Month::try_from(month).ok()?, n(1)? as u8).ok()?;
    let at = date.with_hms(n(4)? as u8, n(5)? as u8, n(6)? as u8).ok()?.assume_utc();
    Some((at.unix_timestamp_nanos() / 1_000_000) as f64)
}

#[derive(Clone)]
pub(crate) struct CloudAdapter {
    pub provider: String,
    id: String,
    generation: String,
}

/// `accounts.adapter(db, id)`.
/// `Dropbox-API-Arg`: ASCII JSON, every UTF-16 unit >= 0x7f escaped as `\\uXXXX`.
fn dropbox_arg(key: &str) -> String {
    ascii_json(&json!({ "path": key }))
}

/// JSON with every UTF-16 unit >= 0x7f escaped (HTTP header safe).
fn ascii_json(value: &Value) -> String {
    let raw = value.to_string();
    let mut out = String::with_capacity(raw.len());
    for unit in raw.encode_utf16() {
        if unit < 0x7f {
            out.push(char::from(unit as u8));
        } else {
            out.push_str(&format!("\\u{unit:04x}"));
        }
    }
    out
}

pub(crate) fn adapter(conn: &rusqlite::Connection, id: &str) -> Result<CloudAdapter, Fail> {
    let provider = accounts::row(conn, id)?;
    let initial = accounts::get(id)?;
    Ok(CloudAdapter { provider, id: id.to_string(), generation: str_of(&initial, "generation").to_string() })
}

pub(crate) struct Reply {
    pub body: Vec<u8>,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

impl CloudAdapter {
    /// The access token, refreshed a minute before expiry.
    async fn token(&self) -> Result<String, Fail> {
        let value = accounts::get(&self.id)?;
        let access = str_of(&value, "accessToken");
        if str_of(&value, "generation") != self.generation || access.is_empty() {
            return Err(fail("auth_required", 409));
        }
        if js_number(value.get("expiresAt")).max(0.0) > accounts::now_ms() + 60_000.0 {
            return Ok(access.to_string());
        }
        let refresh = str_of(&value, "refreshToken").to_string();
        if refresh.is_empty() {
            return Err(fail("auth_required", 409));
        }
        accounts::exchange(&self.id, &value, &[("grant_type", "refresh_token"), ("refresh_token", &refresh)]).await
    }

    /// Bearer request; upstream failures map to sanitized codes.
    async fn api(&self, method: reqwest::Method, url: &str, body: Option<&Value>) -> Result<Reply, Fail> {
        let access = self.token().await?;
        let mut req = accounts::http_client().request(method, url).bearer_auth(access);
        if let Some(b) = body {
            req = req.header("Content-Type", "application/json").body(serde_json::to_vec(b).unwrap_or_default());
        }
        let response = Self::send(req).await?;
        let body = response.bytes().await.map_err(|_| fail("network_error", 502))?.to_vec();
        Ok(Reply { body })
    }

    /// Sends a request; non-2xx statuses map to sanitized failures.
    async fn send(req: reqwest::RequestBuilder) -> Result<reqwest::Response, Fail> {
        let response = req.send().await.map_err(|_| fail("network_error", 502))?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            let headers = response.headers();
            let mut f = match status {
                401 => fail("auth_required", 409),
                429 => fail("rate_limited", 429),
                403 => fail("permission_denied", 403),
                404 => fail("not_found", 404),
                s => fail("cloud_request_failed", s),
            };
            if status == 429 {
                f.retry_after = retry_after(headers);
            }
            return Err(f);
        }
        Ok(response)
    }

    /// `read(key, rangeHeader)` — the upstream download response (200/206), body unread.
    pub(crate) async fn read(&self, key: &str, range: Option<&str>) -> Result<reqwest::Response, Fail> {
        static RANGE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        if range.is_some_and(|r| !RANGE.get_or_init(|| regex::Regex::new(r"^bytes=(?:\d+-\d*|-\d+)$").expect("regex")).is_match(r)) {
            return Err(fail("cloud_request_failed", 416));
        }
        // Like axios with maxRedirects 0 and a 30 s timeout that ends once headers arrive.
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(std::time::Duration::from_secs(30))
            .build()
            .unwrap_or_default();
        let mut req = if self.provider == "onedrive" {
            let file = self.meta(key).await?;
            let raw = file.get("@microsoft.graph.downloadUrl").and_then(Value::as_str).unwrap_or_default();
            let url = url::Url::parse(raw).map_err(|_| fail("cloud_request_failed", 502))?;
            if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
                return Err(fail("cloud_request_failed", 502));
            }
            // Preauthenticated URL: never forward the Graph bearer token.
            client.get(url)
        } else if self.provider == "dropbox" {
            key_or_invalid(key)?;
            let access = self.token().await?;
            client
                .post("https://content.dropboxapi.com/2/files/download")
                .bearer_auth(access)
                .header("Dropbox-API-Arg", dropbox_arg(key))
                .header("Content-Type", "application/octet-stream")
        } else {
            key_or_invalid(key)?;
            let access = self.token().await?;
            client
                .get(format!("{GDRIVE}/files/{}?alt=media", crate::services::scraper::encode_uri_component(key)))
                .bearer_auth(access)
        };
        if let Some(r) = range {
            req = req.header("Range", r);
        }
        let response = tokio::time::timeout(std::time::Duration::from_secs(30), Self::send(req))
            .await
            .map_err(|_| fail("network_error", 502))??;
        if !matches!(response.status().as_u16(), 200 | 206) {
            return Err(fail("cloud_request_failed", 502));
        }
        Ok(response)
    }

    async fn dropbox(&self, route: &str, data: &Value) -> Result<Value, Fail> {
        Ok(self.api(reqwest::Method::POST, &format!("{DROPBOX}/{route}"), Some(data)).await?.json())
    }

    fn item_url(key: &str) -> String {
        if key == "root" {
            format!("{ONEDRIVE}/root")
        } else {
            format!("{ONEDRIVE}/items/{}", crate::services::scraper::encode_uri_component(key))
        }
    }

    async fn meta(&self, key: &str) -> Result<Value, Fail> {
        key_or_invalid(key)?;
        if self.provider == "dropbox" {
            return self.dropbox("files/get_metadata", &json!({ "path": key, "include_media_info": true })).await;
        }
        let url = if self.provider == "onedrive" {
            Self::item_url(key)
        } else {
            format!(
                "{GDRIVE}/files/{}?fields=id,name,mimeType,size,modifiedTime,version,md5Checksum,videoMediaMetadata,imageMediaMetadata(width,height)",
                crate::services::scraper::encode_uri_component(key)
            )
        };
        Ok(self.api(reqwest::Method::GET, &url, None).await?.json())
    }

    /// `list(key, pageToken)` -> `{entries, nextPageToken?}`.
    pub(crate) async fn list(&self, key: &str, page_token: Option<&str>) -> Result<Value, Fail> {
        key_or_invalid(key)?;
        let page = match self.provider.as_str() {
            "dropbox" => match page_token {
                Some(cursor) => self.dropbox("files/list_folder/continue", &json!({ "cursor": cursor })).await?,
                None => {
                    let path = if key == "root" { "" } else { key };
                    self.dropbox("files/list_folder", &json!({ "path": path, "limit": 200, "include_media_info": true })).await?
                }
            },
            "onedrive" => {
                let url = match page_token {
                    Some(t) => safe_page(t)?,
                    None => format!("{}/children?$top=200", Self::item_url(key)),
                };
                self.api(reqwest::Method::GET, &url, None).await?.json()
            }
            _ => {
                let q = format!("'{}' in parents and trashed = false", key.replace('\\', "\\\\").replace('\'', "\\'"));
                let url = {
                    let mut query = url::form_urlencoded::Serializer::new(String::new());
                    query.append_pair("q", &q);
                    query.append_pair("fields", "nextPageToken,files(id,name,mimeType,size,modifiedTime,videoMediaMetadata,imageMediaMetadata(width,height))");
                    query.append_pair("pageSize", "200");
                    if let Some(t) = page_token {
                        query.append_pair("pageToken", t);
                    }
                    format!("{GDRIVE}/files?{}", query.finish())
                };
                self.api(reqwest::Method::GET, &url, None).await?.json()
            }
        };
        let items = first(&[page.get("entries"), page.get("value"), page.get("files")]);
        let entries: Vec<Value> = match items {
            Some(Value::Array(a)) => a.iter().map(|f| object(&self.provider, f)).collect::<Result<_, _>>()?,
            _ => Vec::new(),
        };
        let next = if self.provider == "dropbox" {
            if truthy(page.get("has_more")) { page.get("cursor").cloned() } else { None }
        } else {
            first(&[page.get("@odata.nextLink"), page.get("nextPageToken")]).cloned()
        };
        let mut out = Map::new();
        out.insert("entries".into(), Value::Array(entries));
        if let Some(n) = next.filter(|n| !n.is_null()) {
            out.insert("nextPageToken".into(), n);
        }
        Ok(Value::Object(out))
    }

    /// `stat(key)` -> SourceObject.
    pub(crate) fn provider(&self) -> &str {
        &self.provider
    }

    pub(crate) async fn stat(&self, key: &str) -> Result<Value, Fail> {
        let item = self.meta(key).await?;
        object(&self.provider, &item)
    }

    /// `thumbnail(key, signal)`: the provider's preview image, if it has one.
    pub(crate) async fn thumbnail(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        key_or_invalid(key).map_err(|f| f.code.clone())?;
        if self.provider == "dropbox" {
            let access = self.token().await.map_err(|f| f.code.clone())?;
            let req = accounts::http_client()
                .post("https://content.dropboxapi.com/2/files/get_thumbnail_v2")
                .timeout(std::time::Duration::from_secs(30))
                .bearer_auth(access)
                .header("Dropbox-API-Arg", ascii_json(&json!({
                    "resource": { ".tag": "path", "path": key },
                    "format": "jpeg",
                    "size": "w640h480",
                    "mode": "strict"
                })))
                .header("Content-Type", "application/octet-stream");
            let response = Self::send(req).await.map_err(|f| f.code.clone())?;
            return crate::services::web_video::read_capped(response, 8 * 1024 * 1024).await.map(Some);
        }
        if self.provider == "onedrive" {
            let data = self
                .api(reqwest::Method::GET, &format!("{}/thumbnails", Self::item_url(key)), None)
                .await
                .map_err(|f| f.code.clone())?
                .json();
            let first = data.get("value").and_then(Value::as_array).and_then(|v| v.first()).cloned().unwrap_or(Value::Null);
            let url = ["large", "medium"]
                .iter()
                .filter_map(|size| first.get(size).and_then(|s| s.get("url")).and_then(Value::as_str))
                .find(|u| !u.is_empty());
            let Some(url) = url else { return Ok(None) };
            return crate::services::web_video::download_remote_thumbnail(url, &[]).await.map(Some);
        }
        let data = self
            .api(
                reqwest::Method::GET,
                &format!("{GDRIVE}/files/{}?fields=thumbnailLink", crate::services::scraper::encode_uri_component(key)),
                None,
            )
            .await
            .map_err(|f| f.code.clone())?
            .json();
        let Some(link) = data.get("thumbnailLink").and_then(Value::as_str).filter(|l| !l.is_empty()) else { return Ok(None) };
        if !google_thumbnail_host(link) {
            return Ok(None);
        }
        let access = self.token().await.map_err(|f| f.code.clone())?;
        crate::services::web_video::download_remote_thumbnail(link, &[("Authorization".into(), format!("Bearer {access}"))])
            .await
            .map(Some)
    }
}

/// Google Drive `thumbnailLink` hosts that may receive the bearer token.
pub(crate) fn google_thumbnail_host(link: &str) -> bool {
    static HOST: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    url::Url::parse(link).ok().and_then(|u| u.host_str().map(str::to_ascii_lowercase)).is_some_and(|h| {
        HOST.get_or_init(|| regex::Regex::new(r"(^|\.)(googleusercontent\.com|googleapis\.com|google\.com)$").expect("regex")).is_match(&h)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_provider_objects() {
        let item = json!({"id": "abc", "name": "clip.mkv", "mimeType": "application/octet-stream", "size": "2048",
            "modifiedTime": "2024-01-02T03:04:05.678Z", "videoMediaMetadata": {"durationMillis": "1500", "width": 1920, "height": 1080}});
        let o = object("gdrive", &item).unwrap();
        assert_eq!(o["size"], json!(2048));
        assert_eq!(o["contentType"], json!("video/x-matroska"));
        assert_eq!(o["modifiedAt"], json!(1704164645678i64));
        assert_eq!(o["mediaMetadata"], json!({"duration": 1.5, "width": 1920, "height": 1080}));
        assert_eq!(o["version"], json!("2048:2024-01-02T03:04:05.678Z"));
        let folder = object("dropbox", &json!({"id": "id:1", ".tag": "folder", "name": "x", "rev": "r1"})).unwrap();
        assert_eq!(folder["contentType"], json!("inode/directory"));
        assert_eq!(folder["version"], json!("r1"));
        assert!(folder.get("mediaMetadata").is_none() && folder.get("modifiedAt").is_none());
        assert!(object("gdrive", &json!({"name": "x"})).is_err());
        let audio = json!({"id": "a", "name": "s.mp3", "audio": {"duration": 3000, "title": " T ", "albumArtist": "AA", "audioFormat": "mp3"}});
        assert_eq!(object("onedrive", &audio).unwrap()["mediaMetadata"], json!({"duration": 3, "codec": "mp3", "title": "T", "artist": "AA"}));
    }

    #[test]
    fn dropbox_arg_is_ascii() {
        assert_eq!(dropbox_arg("/a/é😀"), r#"{"path":"/a/\u00e9\ud83d\ude00"}"#);
    }

    #[test]
    fn continuation_links_stay_on_graph() {
        assert!(safe_page("https://graph.microsoft.com/v1.0/drives/x/items/y/children?$skiptoken=1").is_ok());
        assert_eq!(safe_page("https://evil.example/v1.0/me/drive/root/children").unwrap_err().status, 400);
        assert_eq!(safe_page("https://graph.microsoft.com/v1.0/me/drive/items/y").unwrap_err().status, 400);
        assert_eq!(safe_page("not a url").unwrap_err().status, 502);
        assert!(is_cloud_key("root") && !is_cloud_key("") && !is_cloud_key("a\nb"));
    }
}
