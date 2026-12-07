//! Port of the `createImage` task
//! (`api/controllers/tasks/TasksVideoPreview.controller.ts`) plus the pieces it
//! composes: `api/services/imageMedia.ts` `processAndSaveImage`
//! (+`imageGeometry.getCenterCropRect`), `api/services/remoteImageDownload.ts`
//! `downloadRemoteImage`, and `api/utils/publicAssets.ts`
//! `resolveBundledPublicFile`.
//!
//! `createImage` saves an arbitrary image — fetched from a URL, read from an
//! absolute path, resolved from a bundled public asset, or decoded from base64 —
//! to a client-supplied `outputPath`, optionally center-cropping to the target
//! aspect and resizing (fill) to `sizes.{width,height}`.
//!
//! Parity: the written JPEG is NOT byte/pixel-identical (sharp libvips+mozjpeg
//! vs the pure-Rust `image` crate), so it is validated STRUCTURALLY (valid JPEG
//! of deterministic dimensions — the crop/resize geometry is ported exactly).
//! The 201 `{ outputPath }` string (`path.normalize`d) is deterministic and
//! compared exactly, and the deterministic failure path (`"Invalid image URL"`
//! → HTTP 202 `{ message }`) is compared exactly.

use std::io::Cursor;
use std::path::Path;

use serde_json::Value;

use crate::paths::win32_normalize;

const DEFAULT_TIMEOUT_MS: u64 = 30_000;
const DEFAULT_RETRIES: u32 = 3;
const MIN_IMAGE_BYTES: usize = 128;

// ---------------------------------------------------------------------------
// base64 (forgiving, like Node Buffer.from(str, 'base64'))
// ---------------------------------------------------------------------------

/// Decode standard base64, ignoring any non-alphabet byte (whitespace, padding,
/// stray characters) and not requiring padding — matching Node's tolerant
/// `Buffer.from(input, 'base64')`.
pub fn decode_base64_forgiving(input: &str) -> Vec<u8> {
    fn val(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    for &b in input.as_bytes() {
        if let Some(v) = val(b) {
            acc = (acc << 6) | v;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((acc >> bits) as u8);
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// imageGeometry.getCenterCropRect
// ---------------------------------------------------------------------------

/// `getCenterCropRect(width, height, targetAspectRatio)` → `(x, y, w, h)`.
fn get_center_crop_rect(width: f64, height: f64, target_aspect: f64) -> (i64, i64, i64, i64) {
    let aspect = width / height;
    let (mut crop_w, mut crop_h) = if aspect > target_aspect {
        (height * target_aspect, height)
    } else {
        (width, width / target_aspect)
    };
    crop_w = crop_w.min(width);
    crop_h = crop_h.min(height);
    let x = (0.0_f64).max((width - crop_w) / 2.0);
    let y = (0.0_f64).max((height - crop_h) / 2.0);
    let floored_x = x.floor();
    let floored_y = y.floor();
    let w = crop_w.floor().min(width - floored_x);
    let h = crop_h.floor().min(height - floored_y);
    (floored_x as i64, floored_y as i64, w as i64, h as i64)
}

/// Standard EXIF orientation transform baked by `sharp.rotate()`.
fn apply_orientation(img: image::DynamicImage, orientation: i64) -> image::DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

/// `sizes?.width && sizes?.height` as positive finite numbers, else `None`.
fn target_sizes(sizes: Option<&Value>) -> Option<(f64, f64)> {
    let s = sizes?;
    let w = s.get("width").and_then(|v| v.as_f64())?;
    let h = s.get("height").and_then(|v| v.as_f64())?;
    if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
        Some((w, h))
    } else {
        None
    }
}

/// `processAndSaveImage({ buffer, outputPath, sizes })` → the normalized output
/// path. Auto-orient, optional center-crop-to-aspect + fill-resize, JPEG q85,
/// atomic write.
pub fn process_and_save_image(
    buffer: &[u8],
    output_path: &str,
    sizes: Option<&Value>,
) -> Result<String, String> {
    let out = win32_normalize(output_path);

    if let Some(parent) = Path::new(&out).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }

    let decoded = image::ImageReader::new(Cursor::new(buffer))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;
    // Auto-orient first (sharp .rotate()).
    let orientation = crate::services::image_dims::read_exif_orientation(buffer);
    let mut img = apply_orientation(decoded, orientation);

    let mut w = img.width() as f64;
    let mut h = img.height() as f64;
    if w <= 0.0 || h <= 0.0 {
        return Err("Oriented image missing dimensions".to_string());
    }

    if let Some((tw, th)) = target_sizes(sizes) {
        let aspect = w / h;
        let target_aspect = tw / th;
        if (target_aspect - aspect).abs() > 0.01 {
            let (cx, cy, cw, ch) = get_center_crop_rect(w, h, target_aspect);
            img = img.crop_imm(cx as u32, cy as u32, cw as u32, ch as u32);
            w = cw as f64;
            h = ch as f64;
        }
        if tw < w || th < h {
            img = img.resize_exact(
                tw.round() as u32,
                th.round() as u32,
                image::imageops::FilterType::Lanczos3,
            );
        }
    }

    let rgb = img.to_rgb8();
    let (rw, rh) = (rgb.width(), rgb.height());

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = format!("{out}.{nanos:x}.part");
    {
        let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 85);
        if let Err(e) = enc.encode(rgb.as_raw(), rw, rh, image::ExtendedColorType::Rgb8) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.to_string());
        }
    }
    if let Err(e) = std::fs::rename(&tmp, &out) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// remoteImageDownload.downloadRemoteImage
// ---------------------------------------------------------------------------

const MAX_REDIRECTS: u32 = 5;
const MAX_IMAGE_BYTES: usize = 40 * 1024 * 1024;
const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0.0.0 Safari/537.36";

/// `parsePublicImageUrl(raw)`. The URL comes from API callers (tag photos,
/// posters from scrapers), so it must not reach this machine or its network:
/// only public DNS names over http(s), without credentials. IP literals and
/// env proxies are refused because both skip the connect-time DNS check.
pub(crate) fn parse_public_image_url(raw: &str) -> Result<url::Url, String> {
    let url = url::Url::parse(crate::paths::js_trim(raw)).map_err(|_| "Invalid image URL".to_string())?;
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() {
        return Err("Invalid image URL".into());
    }
    if !crate::services::web_video::is_public_web_hostname(url.host_str().unwrap_or("")) {
        return Err("Image URL must point to a public web address".into());
    }
    Ok(url)
}

/// One HTTP response as `fetchImageOnce` sees it (status 200–399; anything
/// else is an error from the fetcher, like axios' `validateStatus`).
#[derive(Debug, Clone, Default)]
pub(crate) struct ImageFetchResponse {
    pub status: u16,
    pub location: Option<String>,
    pub content_type: String,
    pub body: Vec<u8>,
}

/// Resolves every hostname through `resolvePublicHost` (`publicLookup`), so a
/// public name that points into the private network is refused at connect time.
struct PublicImageResolver;

impl reqwest::dns::Resolve for PublicImageResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let addrs = crate::services::web_video::resolve_public_host(&host, 0)
                .await
                .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { e.into() })?;
            let it: reqwest::dns::Addrs = Box::new(addrs.into_iter());
            Ok(it)
        })
    }
}

/// `publicHttpAgent` / `publicHttpsAgent` + `maxRedirects: 0` + `proxy: false`.
fn public_image_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: std::sync::OnceLock<Result<reqwest::Client, String>> = std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .dns_resolver(std::sync::Arc::new(PublicImageResolver))
                .redirect(reqwest::redirect::Policy::none())
                .no_proxy()
                .timeout(std::time::Duration::from_millis(DEFAULT_TIMEOUT_MS))
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// One `axios.get` of `fetchImageOnce`: `validateStatus` 200–399 and
/// `maxContentLength` 40 MiB.
async fn fetch_public_image(url: String, referer: Option<String>) -> Result<ImageFetchResponse, String> {
    let client = public_image_client()?;
    let mut req = client
        .get(&url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .header(reqwest::header::ACCEPT, "image/*,*/*;q=0.8");
    if let Some(r) = referer {
        req = req.header(reqwest::header::REFERER, r);
    }
    let mut resp = req.send().await.map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    if !(200..400).contains(&status) {
        return Err(format!("Request failed with status code {status}"));
    }
    let header = |name: reqwest::header::HeaderName| {
        resp.headers().get(name).map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned())
    };
    let location = header(reqwest::header::LOCATION);
    let content_type = header(reqwest::header::CONTENT_TYPE).unwrap_or_default();
    let mut body = Vec::new();
    if status < 300 {
        while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
            body.extend_from_slice(&chunk);
            if body.len() > MAX_IMAGE_BYTES {
                return Err(format!("maxContentLength size of {MAX_IMAGE_BYTES} exceeded"));
            }
        }
    }
    Ok(ImageFetchResponse { status, location, content_type, body })
}

/// `fetchImageOnce(start, timeoutMs, referer)`: follow up to `MAX_REDIRECTS`
/// redirects by hand, re-validating every hop with `parsePublicImageUrl`.
async fn fetch_image_once<F, Fut>(start: &url::Url, referer: Option<&String>, fetch: &F) -> Result<ImageFetchResponse, String>
where
    F: Fn(String, Option<String>) -> Fut,
    Fut: std::future::Future<Output = Result<ImageFetchResponse, String>>,
{
    let mut url = start.clone();
    for _hop in 0..=MAX_REDIRECTS {
        let response = fetch(url.as_str().to_string(), referer.cloned()).await?;
        if response.status < 300 {
            return Ok(response);
        }
        let location = match response.location.as_deref() {
            Some(l) if !l.is_empty() => l.to_string(),
            _ => return Err(format!("Image redirect without location ({})", response.status)),
        };
        // `new URL(location, url)` throws a TypeError "Invalid URL".
        let next = url.join(&location).map_err(|_| "Invalid URL".to_string())?;
        url = parse_public_image_url(next.as_str())?;
    }
    Err("Too many image redirects".into())
}

/// `downloadRemoteImage(url, {retries})` with an injectable fetcher (the axios
/// call), so the retry / referer / redirect logic is testable offline.
pub(crate) async fn download_remote_image_with<F, Fut>(url: &str, retries: u32, fetch: F) -> Result<Vec<u8>, String>
where
    F: Fn(String, Option<String>) -> Fut,
    Fut: std::future::Future<Output = Result<ImageFetchResponse, String>>,
{
    let parsed = parse_public_image_url(url)?;
    let host = parsed.host_str().unwrap_or("").to_string();
    let origin = parsed.origin().ascii_serialization();
    let candidates = referer_candidates(&host, &origin);

    let mut last_error: Option<String> = None;
    for attempt in 1..=retries {
        for referer in &candidates {
            let result: Result<Vec<u8>, String> = async {
                let response = fetch_image_once(&parsed, referer.as_ref(), &fetch).await?;
                let content_type = response.content_type.to_lowercase();
                if !is_acceptable_image_content_type(&content_type) {
                    return Err(format!("Unexpected content type: {content_type}"));
                }
                if response.body.len() < MIN_IMAGE_BYTES {
                    return Err(format!("Downloaded image is too small ({} bytes)", response.body.len()));
                }
                Ok(response.body)
            }
            .await;
            match result {
                Ok(b) => return Ok(b),
                Err(e) => last_error = Some(e),
            }
        }
        if attempt < retries {
            tokio::time::sleep(std::time::Duration::from_millis(400 * attempt as u64)).await;
        }
    }
    Err(last_error.unwrap_or_else(|| "Failed to download image".into()))
}

fn is_acceptable_image_content_type(content_type: &str) -> bool {
    if content_type.is_empty() {
        return true;
    }
    content_type.starts_with("image/") || content_type.contains("octet-stream")
}

/// `refererCandidatesForUrl(url)`.
fn referer_candidates(host: &str, origin: &str) -> Vec<Option<String>> {
    let h = host.to_ascii_lowercase();
    if h == "tmdb.org" || h.ends_with(".tmdb.org") {
        return vec![None, Some("https://www.themoviedb.org/".to_string())];
    }
    if h == "theporndb.net" || h.ends_with(".theporndb.net") {
        return vec![
            Some("https://theporndb.net/".to_string()),
            Some(format!("{origin}/")),
            None,
        ];
    }
    vec![Some(format!("{origin}/")), None]
}

/// `downloadRemoteImage(url)` — port of the axios retry/referer loop over the
/// public-only, proxy-less client with manual, re-validated redirects.
pub async fn download_remote_image(url: &str) -> Result<Vec<u8>, String> {
    download_remote_image_with(url, DEFAULT_RETRIES, fetch_public_image).await
}

// ---------------------------------------------------------------------------
// publicAssets.resolveBundledPublicFile
// ---------------------------------------------------------------------------

/// `resolveBundledPublicFile(webPath)` — resolve a `/images|/icons|/fonts` web
/// asset to a bundled file on disk, or `None`. Path traversal and non-asset
/// folders are rejected.
pub fn resolve_bundled_public_file(web_path: &str) -> Option<String> {
    let trimmed = web_path.trim();
    if !trimmed.starts_with('/') {
        return None;
    }
    let relative = trimmed.trim_start_matches('/');
    if relative.contains("..")
        || Path::new(relative).is_absolute()
        || !(relative.starts_with("images/")
            || relative.starts_with("icons/")
            || relative.starts_with("fonts/"))
    {
        return None;
    }
    let cwd = std::env::current_dir().ok()?;
    let roots = [cwd.join("public"), cwd.join("dist")];
    for root in roots {
        let candidate = root.join(relative);
        let root_resolved = root.canonicalize().unwrap_or_else(|_| root.clone());
        if let Ok(cand_resolved) = candidate.canonicalize() {
            if !cand_resolved.starts_with(&root_resolved) {
                continue;
            }
            if cand_resolved.is_file() {
                return Some(cand_resolved.to_string_lossy().into_owned());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    type Calls = Arc<Mutex<Vec<(String, Option<String>)>>>;

    /// An axios mock: hands out the queued responses in order (the last one
    /// repeats) and records every `(url, referer)` it was asked for.
    fn fake(
        responses: Vec<Result<ImageFetchResponse, String>>,
    ) -> (Calls, impl Fn(String, Option<String>) -> std::future::Ready<Result<ImageFetchResponse, String>>) {
        let calls: Calls = Arc::default();
        let queue = Arc::new(Mutex::new(responses));
        let recorded = calls.clone();
        let f = move |url: String, referer: Option<String>| {
            recorded.lock().unwrap().push((url, referer));
            let mut q = queue.lock().unwrap();
            let next = if q.len() > 1 { q.remove(0) } else { q[0].clone() };
            std::future::ready(next)
        };
        (calls, f)
    }

    fn ok(len: usize, content_type: &str) -> Result<ImageFetchResponse, String> {
        Ok(ImageFetchResponse { status: 200, location: None, content_type: content_type.into(), body: vec![1; len] })
    }

    fn redirect(location: &str) -> Result<ImageFetchResponse, String> {
        Ok(ImageFetchResponse { status: 302, location: Some(location.into()), ..Default::default() })
    }

    #[tokio::test]
    async fn returns_bytes_for_valid_responses() {
        let (_, f) = fake(vec![ok(256, "image/jpeg")]);
        let buf = download_remote_image_with("https://cdn.example.com/poster.jpg", 1, f).await.unwrap();
        assert_eq!(buf.len(), 256);
    }

    #[tokio::test]
    async fn retries_when_the_first_attempt_fails() {
        let (calls, f) = fake(vec![Err("network".into()), Err("network".into()), ok(256, "image/jpeg")]);
        let buf = download_remote_image_with("https://cdn.example.com/poster.jpg", 2, f).await.unwrap();
        assert_eq!(buf.len(), 256);
        assert_eq!(calls.lock().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn rejects_unsupported_content_types() {
        let (_, f) = fake(vec![ok(256, "text/html")]);
        let err = download_remote_image_with("https://cdn.example.com/poster.jpg", 1, f).await.unwrap_err();
        assert_eq!(err, "Unexpected content type: text/html");
    }

    #[tokio::test]
    async fn rejects_too_small_images() {
        let (_, f) = fake(vec![ok(10, "image/png")]);
        let err = download_remote_image_with("https://cdn.example.com/a.png", 1, f).await.unwrap_err();
        assert_eq!(err, "Downloaded image is too small (10 bytes)");
    }

    #[tokio::test]
    async fn prefers_theporndb_referer_for_tpdb_cdn() {
        let (calls, f) = fake(vec![ok(256, "image/jpeg")]);
        let url = "https://cdn.theporndb.net/scene/aa/bb/cc/hash/background/poster.webp";
        download_remote_image_with(url, 1, f).await.unwrap();
        let calls = calls.lock().unwrap();
        assert_eq!(calls[0], (url.to_string(), Some("https://theporndb.net/".to_string())));
    }

    #[tokio::test]
    async fn refuses_non_public_urls_without_a_request() {
        for url in [
            "http://127.0.0.1/admin.png",
            "http://169.254.169.254/latest/meta-data/",
            "http://192.168.1.1/router.png",
            "http://[::1]/x.png",
            "http://localhost:12321/api/get-file?url=/etc/passwd",
            "http://nas.local/photo.jpg",
            "http://router/photo.jpg",
            "https://user:pass@cdn.example.com/a.jpg",
            "file:///etc/passwd",
            "ftp://cdn.example.com/a.jpg",
            "not a url",
        ] {
            let (calls, f) = fake(vec![ok(256, "image/jpeg")]);
            let err = download_remote_image_with(url, 1, f).await.unwrap_err();
            assert!(err.to_lowercase().contains("image url"), "{url}: {err}");
            assert!(calls.lock().unwrap().is_empty(), "{url}");
        }
        assert_eq!(parse_public_image_url("ftp://cdn.example.com/a.jpg").unwrap_err(), "Invalid image URL");
        assert_eq!(
            parse_public_image_url("http://10.0.0.1/a.jpg").unwrap_err(),
            "Image URL must point to a public web address"
        );
    }

    #[tokio::test]
    async fn follows_a_redirect_to_another_public_host() {
        let (calls, f) = fake(vec![redirect("https://img.example.org/b.jpg"), ok(256, "image/jpeg")]);
        let buf = download_remote_image_with("https://cdn.example.com/a.jpg", 1, f).await.unwrap();
        assert_eq!(buf.len(), 256);
        assert_eq!(calls.lock().unwrap()[1].0, "https://img.example.org/b.jpg");
    }

    #[tokio::test]
    async fn resolves_relative_redirects_against_the_current_url() {
        let (calls, f) = fake(vec![redirect("/img/b.jpg"), ok(256, "image/jpeg")]);
        download_remote_image_with("https://cdn.example.com/a/a.jpg", 1, f).await.unwrap();
        assert_eq!(calls.lock().unwrap()[1].0, "https://cdn.example.com/img/b.jpg");
    }

    #[tokio::test]
    async fn refuses_a_redirect_into_the_private_network() {
        let (calls, f) = fake(vec![redirect("http://169.254.169.254/latest/meta-data/")]);
        let err = download_remote_image_with("https://cdn.example.com/a.jpg", 1, f).await.unwrap_err();
        assert!(err.contains("public web address"), "{err}");
        assert!(calls.lock().unwrap().iter().all(|(u, _)| !u.contains("169.254")));
    }

    #[tokio::test]
    async fn stops_after_five_redirects() {
        let (calls, f) = fake(vec![redirect("https://cdn.example.com/loop.jpg")]);
        let err = download_remote_image_with("https://cdn.example.com/a.jpg", 1, f).await.unwrap_err();
        assert_eq!(err, "Too many image redirects");
        // Two referer candidates, each 1 + MAX_REDIRECTS requests.
        assert_eq!(calls.lock().unwrap().len(), 2 * (1 + MAX_REDIRECTS as usize));
    }

    #[tokio::test]
    async fn redirect_without_location_is_an_error() {
        let (_, f) = fake(vec![Ok(ImageFetchResponse { status: 301, ..Default::default() })]);
        let err = download_remote_image_with("https://cdn.example.com/a.jpg", 1, f).await.unwrap_err();
        assert_eq!(err, "Image redirect without location (301)");
    }
}
