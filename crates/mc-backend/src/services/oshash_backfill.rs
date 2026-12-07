//! Port of the NDJSON backfill *stream* engines registered by `Task.routes.js`
//! and handled in `api/controllers/tasks/TasksMaintenance.controller.js`:
//!
//!   POST /api/Task/streamOshashBackfill       (kind = 'oshash')
//!   POST /api/Task/streamFingerprintBackfill  (kind = 'all')
//!   POST /api/Task/streamContentHashBackfill   (kind = 'contentHash')
//!
//! Faithful to `api/services/mediaFingerprintBackfill.ts`: a single pure
//! FS + arithmetic + DB loop that walks `media INNER JOIN mediaTypes` in `id`
//! order, computes the OpenSubtitles-style oshash (`api/services/oshash.ts`),
//! and stamps `media.oshash`. Fingerprinting is oshash-only now, so `kind='all'`
//! and `kind='oshash'` behave identically and `kind='contentHash'` selects
//! nothing (`AND 0 = 1`). The event stream is identical byte-for-byte to Node's
//! generator; only the resulting oshash *values* require a real file on disk.
//!
//! The streams are buffered through `http::send_ndjson` (all events built up
//! front, flushed at the 200), which matches Node's framing. `shouldStop()` is
//! always false here (no mid-stream abort signal in the migration shim).
//!
//! Remote cards (cloud, Google Drive, NAS) are hashed through their source
//! (`computeRemoteMediaOshash`): two 64 KiB range reads, 30 s budget, the stored
//! version must still match. The remote reads block on a per-thread runtime, so
//! callers run this off the async workers.

use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::repositories::media;
use crate::services::zip_gallery::is_virtual_zip_path;

/// `resolveExistingPath(pathToFile)` (`api/services/contentHash.ts`): virtual-zip
/// paths are never real files; otherwise the first existing `pathVariants`
/// entry (original / NFC / NFD).
pub(crate) fn resolve_existing_path(raw: &str) -> Option<String> {
    if raw.contains("!/") && is_virtual_zip_path(raw) {
        return None;
    }
    for variant in crate::paths::path_variants(raw) {
        if std::fs::metadata(&variant).is_ok() {
            return Some(variant);
        }
    }
    None
}

/// `sumBytes` — sum the little-endian u64 words of a chunk whose length is a
/// multiple of 8, modulo 2^64.
fn sum_u64_le(buf: &[u8]) -> u64 {
    let mut sum: u64 = 0;
    let mut i = 0;
    while i + 8 <= buf.len() {
        let word = u64::from_le_bytes(buf[i..i + 8].try_into().unwrap());
        sum = sum.wrapping_add(word);
        i += 8;
    }
    sum
}

/// `computeOshashFromChunks(fileSize, head, tail)` → `(headSum + tailSum +
/// fileSize) & 0xFFFF_FFFF_FFFF_FFFF` formatted as 16 lowercase hex digits.
pub(crate) fn compute_from_chunks(file_size: u64, head: &[u8], tail: &[u8]) -> String {
    let result = sum_u64_le(head)
        .wrapping_add(sum_u64_le(tail))
        .wrapping_add(file_size);
    format!("{result:016x}")
}

/// Fill `buf` from the current file position, tolerating a short final read
/// (leftover bytes stay zero, matching Node's zero-filled `Buffer.alloc`).
fn read_fill(f: &mut std::fs::File, buf: &mut [u8]) -> std::io::Result<()> {
    use std::io::Read;
    let mut filled = 0;
    while filled < buf.len() {
        let n = f.read(&mut buf[filled..])?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    Ok(())
}

/// `computeOshash(resolvedPath)` (`api/services/oshash.ts`): stat for the real
/// size, reject `size <= 8`, read a 64 KiB head and tail (or `floor(size/8)*8`
/// when the file is smaller), then sum. Errors surface as the message Node
/// throws so the caller can classify `size <= 8` as `skipped`.
pub(crate) fn compute_oshash(resolved: &str) -> Result<String, String> {
    use std::io::{Seek, SeekFrom};
    let meta = std::fs::metadata(resolved).map_err(|e| e.to_string())?;
    let file_size: u64 = meta.len();
    if file_size <= 8 {
        return Err(format!(
            "cannot calculate oshash where size <= 8 ({file_size})"
        ));
    }
    let mut chunk: u64 = 65536;
    if file_size < chunk {
        chunk = (file_size / 8) * 8;
    }
    let chunk_len = chunk as usize;
    let mut f = std::fs::File::open(resolved).map_err(|e| e.to_string())?;

    let mut head = vec![0u8; chunk_len];
    f.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    read_fill(&mut f, &mut head).map_err(|e| e.to_string())?;

    let mut tail = vec![0u8; chunk_len];
    f.seek(SeekFrom::Start(file_size - chunk))
        .map_err(|e| e.to_string())?;
    read_fill(&mut f, &mut tail).map_err(|e| e.to_string())?;

    Ok(compute_from_chunks(file_size, &head, &tail))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Status {
    Hashed,
    Missing,
    Skipped,
    Failed,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Status::Hashed => "hashed",
            Status::Missing => "missing",
            Status::Skipped => "skipped",
            Status::Failed => "failed",
        }
    }
}

struct ItemResult {
    status: Status,
    path: String,
}

pub(crate) struct MediaRow {
    pub id: i64,
    pub path: String,
    pub filesize: f64,
}

/// The `pendingFilterForKind(kind, force)` WHERE fragment.
fn pending_filter(content_hash: bool, force: bool) -> &'static str {
    if content_hash {
        "AND 0 = 1"
    } else if force {
        "AND (m.filesize > 8)"
    } else {
        "AND (m.filesize > 8) AND (m.oshash IS NULL OR m.oshash = '')"
    }
}

fn count_rows(conn: &Connection, filter: &str) -> Result<i64, String> {
    let sql = format!(
        "SELECT COUNT(*) AS count FROM media m \
         INNER JOIN mediaTypes mt ON m.mediaTypeId = mt.id WHERE 1 = 1 {filter}"
    );
    conn.query_row(&sql, [], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())
}

fn find_next(conn: &Connection, last_id: i64, filter: &str) -> Result<Option<MediaRow>, String> {
    let sql = format!(
        "SELECT m.id, m.path, m.filesize FROM media m \
         INNER JOIN mediaTypes mt ON m.mediaTypeId = mt.id \
         WHERE m.id > ?1 {filter} ORDER BY m.id LIMIT 1"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows = stmt.query([last_id]).map_err(|e| e.to_string())?;
    match rows.next().map_err(|e| e.to_string())? {
        Some(row) => {
            let id: i64 = row.get(0).map_err(|e| e.to_string())?;
            let path: Option<String> = row.get(1).map_err(|e| e.to_string())?;
            let filesize: Option<f64> = row.get(2).map_err(|e| e.to_string())?;
            Ok(Some(MediaRow {
                id,
                path: path.unwrap_or_default(),
                filesize: filesize.unwrap_or(0.0),
            }))
        }
        None => Ok(None),
    }
}

fn is_remote_media_path(path: &str) -> bool {
    crate::controllers::media_copies_bulk::parse_cloud_media_path_full(path).is_some()
        || crate::controllers::media_relink::parse_nas_media_path(path).is_some()
        || crate::controllers::media_copies_bulk::parse_drive_media_path(path).is_some()
}

fn remote_code(e: crate::services::remote_source::RemoteErr) -> String {
    match e {
        crate::services::remote_source::RemoteErr::Code(c) => c,
        crate::services::remote_source::RemoteErr::Stop => "aborted".into(),
    }
}

/// `computeRemoteMediaOshash(db, mediaId, expectedPath, {assertCurrent})`.
pub(crate) fn compute_remote_oshash(
    conn: &Connection,
    id: i64,
    expected_path: &str,
    extra_check: &dyn Fn() -> Result<(), String>,
) -> Result<String, String> {
    use crate::controllers::source_catalog::resolve_location;
    use crate::services::remote_source::{self, RemoteErr, RemoteFile};
    let resolved = resolve_location(conn, id)?;
    if resolved.provider == "local" {
        return Err("unsupported_source".into());
    }
    // `JSON.stringify([card.path, location, connection])`.
    let identity = || -> Result<String, String> {
        let current = resolve_location(conn, id)?;
        let Some(location) = current.location.filter(|_| current.provider != "local") else {
            return Err("media_changed".into());
        };
        let connection: Option<(String, Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT provider, config, credentialRef FROM sourceConnections WHERE id = ?1",
                [&location.connection_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .ok();
        Ok(json!([
            current.path,
            [location.id, location.connection_id, location.resource_key, location.version],
            connection.map(|(p, c, r)| json!([p, c, r])),
        ])
        .to_string())
    };
    if resolved.path != expected_path {
        return Err("media_changed".into());
    }
    let initial = identity()?;
    let location = resolved.location.ok_or_else(|| "media_changed".to_string())?;
    let check = || -> Result<(), RemoteErr> {
        extra_check().map_err(RemoteErr::Code)?;
        if identity().map_err(RemoteErr::Code)? != initial {
            return Err(RemoteErr::Code("media_changed".into()));
        }
        Ok(())
    };
    let nas = resolved.provider == "nas";
    let validate = |file: &RemoteFile| -> Result<(), RemoteErr> {
        let matches = if nas {
            crate::services::nas_transport::version_matches(&location.version, &file.version)
        } else {
            location.version == file.version
        };
        if !location.version.is_empty() && !matches {
            return Err(RemoteErr::Code("source_version_changed".into()));
        }
        Ok(())
    };
    let source = remote_source::open(conn, &location.connection_id).map_err(remote_code)?;
    let (hash, _) = remote_source::block_on(async {
        tokio::time::timeout(std::time::Duration::from_secs(30), source.oshash(&location.resource_key, &check, &validate))
            .await
            .unwrap_or_else(|_| Err(RemoteErr::Code("timeout".into())))
    })
    .map_err(remote_code)?;
    Ok(hash)
}

/// `backfillMediaFingerprint(db, media)`: resolve → (missing) → kind check →
/// compute oshash → update, classifying `size <= 8` as `skipped`.
fn backfill_one(conn: &Connection, row: &MediaRow) -> ItemResult {
    ItemResult { status: backfill_media_fingerprint(conn, row, &|| Ok(())), path: row.path.clone() }
}

/// `backfillMediaFingerprint(db, media, {assertCurrent})` → the item status.
pub(crate) fn backfill_media_fingerprint(
    conn: &Connection,
    row: &MediaRow,
    extra_check: &dyn Fn() -> Result<(), String>,
) -> Status {
    let media_path = row.path.as_str();
    let remote = is_remote_media_path(media_path);
    let resolved = if remote { Some(media_path.to_string()) } else { resolve_existing_path(media_path) };
    let Some(resolved) = resolved else { return Status::Missing };
    let assert_current = || -> Result<(), String> {
        extra_check()?;
        let card: Option<(Option<String>, Option<String>)> =
            conn.query_row("SELECT path, deletedAt FROM media WHERE id = ?1", [row.id], |r| Ok((r.get(0)?, r.get(1)?))).ok();
        match card {
            Some((Some(path), deleted)) if path == media_path && deleted.as_deref().unwrap_or("").is_empty() => Ok(()),
            _ => Err("media_changed".into()),
        }
    };
    let run = || -> Result<Status, String> {
        assert_current()?;
        // computeFingerprint → resolveFingerprintKind(filesize): null when <= 8.
        if row.filesize <= 8.0 {
            return Ok(Status::Skipped);
        }
        let value = if remote {
            compute_remote_oshash(conn, row.id, media_path, &assert_current)?
        } else {
            compute_oshash(&resolved)?
        };
        assert_current()?;
        let mut patch = Map::new();
        patch.insert("oshash".into(), Value::String(value));
        media::update_by_id(conn, row.id, &patch, false)?;
        Ok(Status::Hashed)
    };
    run().unwrap_or_else(|msg| classify_error(&msg))
}

/// `code === 'file_too_small' || /size <= 8/i.test(message)` → `skipped`, else `failed`.
fn classify_error(message: &str) -> Status {
    if message == "file_too_small" || message.to_ascii_lowercase().contains("size <= 8") {
        Status::Skipped
    } else {
        Status::Failed
    }
}

fn progress_initial(total: i64) -> Value {
    let mut m = Map::new();
    m.insert("type".into(), json!("progress"));
    m.insert("processed".into(), json!(0));
    m.insert("total".into(), json!(total));
    m.insert("remaining".into(), json!(total));
    m.insert("hashed".into(), json!(0));
    m.insert("missing".into(), json!(0));
    m.insert("failed".into(), json!(0));
    m.insert("skipped".into(), json!(0));
    Value::Object(m)
}

#[allow(clippy::too_many_arguments)]
fn progress_item(
    processed: i64,
    total: i64,
    hashed: i64,
    missing: i64,
    failed: i64,
    skipped: i64,
    result: &ItemResult,
) -> Value {
    let remaining = (total - processed).max(0);
    let mut m = Map::new();
    m.insert("type".into(), json!("progress"));
    m.insert("processed".into(), json!(processed));
    m.insert("total".into(), json!(total));
    m.insert("remaining".into(), json!(remaining));
    m.insert("hashed".into(), json!(hashed));
    m.insert("missing".into(), json!(missing));
    m.insert("failed".into(), json!(failed));
    m.insert("skipped".into(), json!(skipped));
    m.insert("current".into(), json!(result.path));
    m.insert("lastStatus".into(), json!(result.status.as_str()));
    // `kind: 'kind' in result ? result.kind : undefined` — present (and always
    // 'oshash') only for a hashed item; a JSON `undefined` is omitted otherwise.
    if result.status == Status::Hashed {
        m.insert("kind".into(), json!("oshash"));
    }
    Value::Object(m)
}

fn complete_event(
    processed: i64,
    total: i64,
    hashed: i64,
    missing: i64,
    failed: i64,
    skipped: i64,
) -> Value {
    let mut m = Map::new();
    m.insert("type".into(), json!("complete"));
    m.insert("processed".into(), json!(processed));
    m.insert("total".into(), json!(total));
    m.insert("hashed".into(), json!(hashed));
    m.insert("missing".into(), json!(missing));
    m.insert("failed".into(), json!(failed));
    m.insert("skipped".into(), json!(skipped));
    m.insert("stopped".into(), json!(false));
    Value::Object(m)
}

fn error_event(message: &str) -> Value {
    json!({ "type": "error", "message": message })
}

/// Run the full backfill and return the buffered NDJSON event sequence,
/// mirroring `iterateFingerprintBackfill`. `content_hash` picks the
/// `kind='contentHash'` filter (which selects nothing).
pub fn run_backfill(conn: &Connection, force: bool, content_hash: bool) -> Vec<Value> {
    let filter = pending_filter(content_hash, force);

    let total = match count_rows(conn, filter) {
        Ok(n) => n,
        Err(e) => return vec![error_event(&e)],
    };

    let mut events: Vec<Value> = Vec::new();
    let (mut processed, mut hashed, mut missing, mut failed, mut skipped) = (0i64, 0i64, 0i64, 0i64, 0i64);
    let mut last_id = 0i64;

    events.push(progress_initial(total));

    loop {
        let row = match find_next(conn, last_id, filter) {
            Ok(Some(r)) => r,
            Ok(None) => break,
            Err(e) => {
                events.push(error_event(&e));
                return events;
            }
        };
        last_id = row.id;
        let result = backfill_one(conn, &row);
        processed += 1;
        match result.status {
            Status::Hashed => hashed += 1,
            Status::Missing => missing += 1,
            Status::Skipped => skipped += 1,
            Status::Failed => failed += 1,
        }
        events.push(progress_item(
            processed, total, hashed, missing, failed, skipped, &result,
        ));
    }

    events.push(complete_event(processed, total, hashed, missing, failed, skipped));
    events
}
