//! Read side of the remote source adapters (`openSource` + `list`/`stat`/`read`
//! in api/services/mediaSources), for synchronous workers such as copy
//! discovery. Every call runs on a per-thread current-thread runtime, so the
//! caller's thread is never inside another runtime.

use std::future::Future;

use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;

use crate::controllers::cloud_accounts::Fail;
use crate::controllers::cloud_drive::DriveConfig;
use crate::services::cloud_adapter::CloudAdapter;
use crate::services::drive_transport::{self, Download, DriveErr};
use crate::services::nas_transport::{self as nt, NasError};

/// `CHUNK_SIZE` of the oshash algorithm.
const OSHASH_CHUNK: u64 = 65536;
const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

#[derive(Debug)]
pub(crate) enum RemoteErr {
    /// The caller's `assertCurrent` failed with its own reason (kept by the caller).
    Stop,
    Code(String),
}

fn code(c: &str) -> RemoteErr {
    RemoteErr::Code(c.to_string())
}

impl From<NasError> for RemoteErr {
    fn from(e: NasError) -> Self {
        RemoteErr::Code(e.code)
    }
}

impl From<Fail> for RemoteErr {
    fn from(e: Fail) -> Self {
        RemoteErr::Code(e.code)
    }
}

impl From<DriveErr> for RemoteErr {
    fn from(e: DriveErr) -> Self {
        RemoteErr::Code(e.code.or(e.oauth).unwrap_or_else(|| "copy_check_failed".into()))
    }
}

thread_local! {
    static RT: tokio::runtime::Runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
}

/// Drive a future to completion on this thread's runtime.
pub(crate) fn block_on<F: Future>(f: F) -> F::Output {
    RT.with(|rt| rt.block_on(f))
}

async fn bounded<T>(f: impl Future<Output = Result<T, RemoteErr>>) -> Result<T, RemoteErr> {
    tokio::time::timeout(TIMEOUT, f).await.unwrap_or_else(|_| Err(code("timeout")))
}

/// `SourceObject` fields the workers use.
#[derive(Clone, Debug)]
pub(crate) struct RemoteFile {
    pub key: String,
    pub name: String,
    /// -1 when the provider size is not a safe integer.
    pub size: i64,
    pub is_dir: bool,
    pub version: String,
    pub content_type: String,
    /// The provider's `SourceObject` (for `mediaMetadata`).
    pub raw: Value,
}

fn safe_size(v: Option<&Value>) -> i64 {
    match v.and_then(Value::as_f64) {
        Some(n) if n.fract() == 0.0 && n.abs() <= 9_007_199_254_740_991.0 => n as i64,
        _ => -1,
    }
}

fn file_of(v: &Value) -> RemoteFile {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    RemoteFile {
        key: s("resourceKey"),
        name: s("name"),
        size: safe_size(v.get("size")),
        is_dir: v.get("isDirectory").and_then(Value::as_bool).unwrap_or(false),
        version: s("version"),
        content_type: s("contentType"),
        raw: v.clone(),
    }
}

fn nas_file(f: &nt::NasFile) -> RemoteFile {
    file_of(&Value::Object(f.object_json()))
}

pub(crate) enum Source {
    Cloud(CloudAdapter),
    Drive(DriveConfig),
    Nas(crate::controllers::nas::Ctx),
}

/// `openSource(db, connectionId)`.
pub(crate) fn open(conn: &Connection, connection_id: &str) -> Result<Source, RemoteErr> {
    let row: Option<(String, String)> = conn
        .query_row("SELECT provider, credentialRef FROM sourceConnections WHERE id = ?1", [connection_id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()
        .map_err(|_| code("copy_check_failed"))?;
    let Some((provider, credential_ref)) = row else { return Err(code("connection_not_found")) };
    if provider != "nas" && credential_ref == connection_id {
        return Ok(Source::Cloud(crate::services::cloud_adapter::adapter(conn, connection_id)?));
    }
    if provider == "gdrive" {
        let config = crate::controllers::cloud_drive::drive_config();
        let status = crate::controllers::cloud_drive::service_status(&config);
        if status.get("authenticated").and_then(Value::as_bool) != Some(true) {
            return Err(code("auth_required"));
        }
        return Ok(Source::Drive(config));
    }
    Ok(Source::Nas(crate::controllers::nas::context(connection_id)?))
}

/// `openCopySource(db, path)` for a remote address -> (source, key); `None` for local paths.
pub(crate) fn open_address(conn: &Connection, value: &str) -> Option<Result<(Source, String), RemoteErr>> {
    use crate::controllers::media_copies_bulk::{parse_cloud_media_path_full, parse_drive_media_path};
    use crate::controllers::media_relink::parse_nas_media_path;
    if let Some((_, id, key)) = parse_cloud_media_path_full(value) {
        return Some(open(conn, &id).map(|s| (s, key)));
    }
    if let Some((id, rel)) = parse_nas_media_path(value) {
        return Some(open(conn, &id).map(|s| (s, rel)));
    }
    parse_drive_media_path(value).map(|id| open(conn, "google-drive").map(|s| (s, id)))
}

impl Source {
    pub(crate) fn provider(&self) -> &str {
        match self {
            Source::Cloud(a) => a.provider(),
            Source::Drive(_) => "gdrive",
            Source::Nas(_) => "nas",
        }
    }

    /// The media address of `key` (`cloudMediaPath` / `driveMediaPath` / `nasMediaPath`).
    pub(crate) fn address(&self, connection_id: &str, key: &str) -> String {
        let enc = crate::services::scraper::encode_uri_component;
        match self {
            Source::Cloud(a) => format!("{}://{connection_id}/{}", a.provider(), enc(key)),
            Source::Drive(_) => format!("gdrive://{key}"),
            Source::Nas(_) => format!("nas://{connection_id}/{}", key.split('/').map(enc).collect::<Vec<_>>().join("/")),
        }
    }

    pub(crate) async fn stat(&self, key: &str) -> Result<RemoteFile, RemoteErr> {
        bounded(async {
            Ok(match self {
                Source::Cloud(a) => file_of(&a.stat(key).await?),
                Source::Drive(c) => file_of(&drive_transport::stat(c, key).await?),
                Source::Nas(ctx) => {
                    // Background probe/hash/thumbs: pool + unreachable cool-down (`openSource`).
                    nas_file(&crate::controllers::nas::pooled_stat(ctx, true, key).await?)
                }
            })
        })
        .await
    }

    /// One `list(key, pageToken)` page.
    pub(crate) async fn list(&self, key: &str, token: Option<&str>) -> Result<(Vec<RemoteFile>, Option<String>), RemoteErr> {
        bounded(async {
            Ok(match self {
                Source::Cloud(a) => {
                    let page = a.list(key, token).await?;
                    let files = page.get("entries").and_then(Value::as_array).map(|a| a.iter().map(file_of).collect()).unwrap_or_default();
                    let next = page.get("nextPageToken").and_then(Value::as_str).map(str::to_string);
                    (files, next)
                }
                Source::Drive(c) => {
                    let (files, next) = drive_transport::list(c, key, token).await?;
                    (files.iter().map(file_of).collect(), next)
                }
                Source::Nas(ctx) => {
                    let (files, next) = crate::controllers::nas::pooled_list(ctx, true, key, token).await?;
                    (files.iter().map(nas_file).collect(), next)
                }
            })
        })
        .await
    }

    /// `readSample`: a bounded range read that never falls back to a complete GET.
    async fn read_sample(&self, key: &str, start: u64, length: u64, size: u64) -> Result<Vec<u8>, RemoteErr> {
        let end = start + length - 1;
        let range = format!("bytes={start}-{end}");
        let expected_range = format!("bytes {start}-{end}/{size}");
        let check_headers = |status: u16, header: &dyn Fn(&str) -> Option<String>| -> Result<(), RemoteErr> {
            let length_ok = header("content-length").is_none_or(|l| l.trim().parse::<f64>().ok() == Some(length as f64));
            let encoding_ok = header("content-encoding").is_none_or(|e| e.is_empty() || e == "identity");
            if status != 206 || header("content-range").as_deref() != Some(expected_range.as_str()) || !length_ok || !encoding_ok {
                return Err(code("range_not_supported"));
            }
            Ok(())
        };
        let mut out = Vec::with_capacity(length as usize);
        let mut push = |chunk: &[u8]| -> Result<(), RemoteErr> {
            if out.len() + chunk.len() > length as usize {
                return Err(code("invalid_range_response"));
            }
            out.extend_from_slice(chunk);
            Ok(())
        };
        let live = |resp: reqwest::Response| async move {
            let headers = resp.headers().clone();
            let get = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
            check_headers(resp.status().as_u16(), &get)?;
            Ok::<_, RemoteErr>(resp)
        };
        match self {
            Source::Cloud(a) => {
                let mut resp = live(a.read(key, Some(&range)).await?).await?;
                while let Some(chunk) = resp.chunk().await.map_err(|_| code("network_error"))? {
                    push(&chunk)?;
                }
            }
            Source::Drive(c) => match drive_transport::download(c, key, Some(&range)).await? {
                Download::Live(resp) => {
                    let mut resp = live(resp).await?;
                    while let Some(chunk) = resp.chunk().await.map_err(|_| code("network_error"))? {
                        push(&chunk)?;
                    }
                }
                Download::Mock { status, headers, body } => {
                    let get = |name: &str| headers.iter().find(|(k, _)| *k == name).map(|(_, v)| v.clone());
                    check_headers(status, &get)?;
                    push(&body)?;
                }
            },
            Source::Nas(ctx) => {
                let bytes = crate::controllers::nas::pooled_read_bytes(ctx, true, key, start, end).await?;
                push(&bytes)?;
            }
        }
        if out.len() as u64 != length {
            return Err(code("incomplete_stream"));
        }
        Ok(out)
    }

    /// Check read permission without downloading the original; bound both metadata and first-byte I/O.
    pub(crate) async fn probe(&self, key: &str) -> Result<RemoteFile, RemoteErr> {
        bounded(async {
            let file = self.stat(key).await?;
            if file.is_dir || file.size < 0 || file.version.is_empty() {
                return Err(code("invalid_file"));
            }
            if file.size > 0 { self.read_sample(key, 0, 1, file.size as u64).await?; }
            Ok(file)
        }).await
    }

    /// `adapter.read(key)` streamed to `on_chunk`; anything but a 200 is `copy_read_failed`.
    pub(crate) async fn read_all(&self, key: &str, size: u64, on_chunk: &mut dyn FnMut(&[u8]) -> Result<(), RemoteErr>) -> Result<(), RemoteErr> {
        match self {
            Source::Cloud(a) => {
                let mut resp = a.read(key, None).await?;
                if resp.status().as_u16() != 200 {
                    return Err(code("copy_read_failed"));
                }
                while let Some(chunk) = resp.chunk().await.map_err(|_| code("network_error"))? {
                    on_chunk(&chunk)?;
                }
            }
            Source::Drive(c) => match drive_transport::download(c, key, None).await? {
                Download::Live(mut resp) => {
                    if resp.status().as_u16() != 200 {
                        return Err(code("copy_read_failed"));
                    }
                    while let Some(chunk) = resp.chunk().await.map_err(|_| code("network_error"))? {
                        on_chunk(&chunk)?;
                    }
                }
                Download::Mock { status, body, .. } => {
                    if status != 200 {
                        return Err(code("copy_read_failed"));
                    }
                    on_chunk(&body)?;
                }
            },
            Source::Nas(ctx) => {
                if size > 0 {
                    let bytes = crate::controllers::nas::pooled_read_bytes(ctx, true, key, 0, size - 1).await?;
                    on_chunk(&bytes)?;
                }
            }
        }
        Ok(())
    }

    /// `computeSourceOshash(open, key, {assertCurrent, validate})`. Stateless providers
    /// read both samples in parallel; NAS stats and reads through fresh sessions.
    pub(crate) async fn oshash(
        &self,
        key: &str,
        check: &dyn Fn() -> Result<(), RemoteErr>,
        validate: &dyn Fn(&RemoteFile) -> Result<(), RemoteErr>,
    ) -> Result<(String, RemoteFile), RemoteErr> {
        check()?;
        let before = self.stat(key).await?;
        check()?;
        if before.is_dir || before.size < 0 || before.version.is_empty() {
            return Err(code("invalid_file"));
        }
        if before.size <= 8 {
            return Err(code("file_too_small"));
        }
        validate(&before)?;
        let size = before.size as u64;
        let chunk = if size < OSHASH_CHUNK { size / 8 * 8 } else { OSHASH_CHUNK };
        let unchanged = |current: &RemoteFile| -> Result<(), RemoteErr> {
            check()?;
            if current.is_dir || current.size != before.size || current.version != before.version {
                return Err(code("source_version_changed"));
            }
            Ok(())
        };
        let (head, tail) = if matches!(self, Source::Nas(_)) {
            let head = bounded(self.read_sample(key, 0, chunk, size)).await?;
            check()?;
            unchanged(&self.stat(key).await?)?;
            let tail = bounded(self.read_sample(key, size - chunk, chunk, size)).await?;
            (head, tail)
        } else {
            let (head, tail) = tokio::join!(
                bounded(self.read_sample(key, 0, chunk, size)),
                bounded(self.read_sample(key, size - chunk, chunk, size))
            );
            (head?, tail?)
        };
        unchanged(&self.stat(key).await?)?;
        check()?;
        Ok((crate::services::oshash_backfill::compute_from_chunks(size, &head, &tail), before))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_object_fields() {
        let f = file_of(&serde_json::json!({"resourceKey": "k", "name": "a.mp4", "size": 12.5, "isDirectory": false, "version": "v"}));
        assert_eq!(f.size, -1);
        let f = file_of(&serde_json::json!({"resourceKey": "k", "name": "a.mp4", "size": 12, "version": "v", "contentType": "video/mp4"}));
        assert_eq!((f.size, f.key.as_str(), f.content_type.as_str()), (12, "k", "video/mp4"));
    }

    fn mock_drive() -> Source {
        Source::Drive(DriveConfig {
            client_id: String::new(),
            client_secret: String::new(),
            redirect_uri: String::new(),
            mock: true,
            configured: true,
            token_store_path: std::path::PathBuf::new(),
        })
    }

    #[test]
    fn lists_stats_and_fingerprints_a_mock_drive() {
        let source = mock_drive();
        let (files, next) = block_on(source.list("root", None)).unwrap();
        assert!(next.is_none());
        assert_eq!(files.iter().map(|f| (f.key.as_str(), f.is_dir)).collect::<Vec<_>>(), vec![("mock-folder-clips", true), ("mock-video-sample", false)]);
        let file = block_on(source.stat("mock-video-sample")).unwrap();
        let size = drive_transport::MOCK_FILE_SIZE as i64;
        assert_eq!((file.size, file.name.as_str()), (size, "sample-spike.mp4"));
        assert_eq!(source.address("google-drive", &file.key), "gdrive://mock-video-sample");
        // Zero-filled samples: the hash is the size.
        let (hash, before) = block_on(source.oshash("mock-video-sample", &|| Ok(()), &|_| Ok(()))).unwrap();
        assert_eq!(hash, format!("{size:016x}"));
        assert_eq!(before.version, file.version);
        let rejected = block_on(source.oshash("mock-video-sample", &|| Ok(()), &|_| Err(code("source_version_changed"))));
        assert!(matches!(rejected, Err(RemoteErr::Code(c)) if c == "source_version_changed"));
        let mut read = 0usize;
        block_on(source.read_all("mock-video-sample", size as u64, &mut |b| {
            read += b.len();
            Ok(())
        }))
        .unwrap();
        assert_eq!(read as i64, size);
    }

    #[test]
    fn runs_futures_on_the_thread_runtime() {
        assert_eq!(block_on(async { 2 + 2 }), 4);
    }
}
