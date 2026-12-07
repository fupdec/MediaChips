//! Per-item media copies — port of `api/routes/MediaCopies.routes.ts` +
//! `api/services/mediaSources/copies.ts`:
//!
//!   GET    /api/Media/{id}/copies
//!   PUT    /api/Media/{id}/copies/preferred
//!   POST   /api/Media/{id}/copies/local
//!   DELETE /api/Media/{id}/copies/{copyId}
//!   GET    /api/Media/{id}/copies/playable
//!   GET    /api/Media/{id}/copies/stream
//!
//! Nested under `copy_discovery` so playback reuses its source snapshots and
//! bounded fingerprints; remote reads go through `remote_source` / NAS pool /
//! Drive transport. Detach reuses `media_copies_bulk::detach_media_copy_code`.
//! Files on disk are never modified.
use super::*;
use axum::http::{HeaderMap, Method};
use serde::Serialize;
use crate::services::scraper::encode_uri_component;
use crate::controllers::media_relink::canonical_copy_path;
use crate::paths::js_trim;
use crate::services::{nas_transport as nt, remote_source::Source};

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Copy {
    id: String,
    path: String,
    provider: String,
    availability: String,
    verified_at: Option<String>,
    verified: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    relationship: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    verification_method: Option<String>,
    #[serde(skip)]
    version: String,
    #[serde(skip)]
    size: i64,
    #[serde(skip)]
    sha256: String,
    #[serde(skip)]
    oshash: Option<String>,
}

fn address(path: &str) -> (String, Option<String>) {
    if let Some((provider, id, _)) = parse_cloud_media_path_full(path) { return (provider, Some(id)); }
    if let Some((id, _)) = parse_nas_media_path(path) { return ("nas".into(), Some(id)); }
    if parse_drive_media_path(path).is_some() { return ("gdrive".into(), Some("google-drive".into())); }
    ("local".into(), None)
}

fn candidates(conn: &Connection, id: i64) -> Result<Vec<Copy>, CdError> {
    let path: String = conn.query_row("SELECT path FROM media WHERE id=?1 AND deletedAt IS NULL", [id], |r| r.get(0))
        .optional()?.ok_or_else(|| err("media_not_found", 404))?;
    let mut stmt = conn.prepare("SELECT id,path,availability,verifiedAt,relationship,verificationMethod,version,size,sha256,oshash FROM verifiedMediaCopies WHERE mediaId=?1 ORDER BY rowid")?;
    let mut out = stmt.query_map([id], |r| {
        let path: String = r.get(1)?;
        Ok(Copy {id: r.get(0)?, provider: address(&path).0, path, availability: r.get(2)?, verified_at: r.get(3)?,
            verified: true, relationship: r.get(4)?, verification_method: r.get(5)?, version: r.get(6)?, size: r.get(7)?, sha256: r.get(8)?, oshash: r.get(9)?})
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    if !out.is_empty() { return Ok(out); }
    let mut stmt = conn.prepare("SELECT l.id,c.id,c.provider,l.resourceKey,l.version,l.availability,l.lastVerifiedAt FROM mediaLocations l JOIN sourceConnections c ON c.id=l.connectionId WHERE l.mediaId=?1")?;
    let rows = stmt.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?, r.get::<_, Option<String>>(6)?)))?;
    for row in rows {
        let (location, connection, provider, key, version, availability, verified_at) = row?;
        let path = if provider == "nas" { format!("nas://{connection}/{}", key.split('/').map(encode_uri_component).collect::<Vec<_>>().join("/")) }
            else if connection == "google-drive" { format!("gdrive://{key}") }
            else { format!("{provider}://{connection}/{}", encode_uri_component(&key)) };
        if out.iter().any(|c: &Copy| c.path == path) { continue; }
        out.push(Copy {id: format!("location:{location}"), path, provider, version, availability, verified_at,
            verified: false, relationship: None, verification_method: None, size: 0, sha256: String::new(), oshash: None});
    }
    if out.is_empty() || address(&path).0 == "local" {
        out.push(Copy {id: "original".into(), provider: address(&path).0, path, version: String::new(), availability: "unknown".into(),
            verified_at: None, verified: false, relationship: None, verification_method: None, size: 0, sha256: String::new(), oshash: None});
    }
    Ok(out)
}

fn preferred(conn: &Connection, id: i64) -> rusqlite::Result<Option<String>> {
    conn.query_row("SELECT copyId FROM mediaCopyPreferences WHERE mediaId=?1", [id], |r| r.get(0)).optional()
}

fn listing(conn: &Connection, id: i64) -> Result<Value, CdError> {
    Ok(json!({"copies": candidates(conn, id)?, "preferredId": preferred(conn, id)?}))
}

fn observe(conn: &Connection, id: i64, copy: &Copy, available: bool) -> Result<(), CdError> {
    let state = if available { "available" } else { "unavailable" };
    if copy.verified {
        conn.execute("UPDATE verifiedMediaCopies SET availability=?1 WHERE mediaId=?2 AND id=?3 AND version=?4", params![state, id, copy.id, copy.version])?;
    } else if let Some(location) = copy.id.strip_prefix("location:") {
        conn.execute("UPDATE mediaLocations SET availability=?1 WHERE id=?2 AND mediaId=?3", params![state, location, id])?;
    }
    crate::services::media_cache_invalidation::invalidate_media_derived_caches();
    Ok(())
}

fn eligible(conn: &Connection, id: i64, copies: &[Copy], copy: &Copy) -> Result<bool, CdError> {
    if copies.iter().any(|c| c.verified) { return Ok(copy.verified); }
    let path: String = conn.query_row("SELECT path FROM media WHERE id=?1", [id], |r| r.get(0))?;
    Ok(copies.len() == 1 || canonical_copy_path(&copy.path) == canonical_copy_path(&path))
}

fn matches(copy: &Copy, version: &str) -> bool {
    copy.version.is_empty() || if copy.provider == "nas" { nt::version_matches(&copy.version, version) } else { copy.version == version }
}

fn current(conn: &Connection, id: i64, copy: &Copy) -> Result<(), CdError> {
    if candidates(conn, id)?.iter().any(|c| c == copy) { Ok(()) } else { Err(err("media_changed", 409)) }
}

fn source_info(conn: &Connection, path: &str) -> Value {
    let (provider, connection) = address(path);
    let name = connection.and_then(|id| conn.query_row("SELECT config FROM sourceConnections WHERE id=?1", [id], |r| r.get::<_, String>(0)).ok())
        .and_then(|config| serde_json::from_str::<Value>(&config).ok())
        .and_then(|v| v.get("name").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string));
    json!({"provider": provider, "name": name, "offline": false})
}

fn check_copy(ctx: &Ctx, id: i64, copy: &mut Copy, copies: &[Copy]) -> Result<SrcFile, WErr> {
    let mut file = if let Some(opened) = remote_source::open_address(ctx.conn, &copy.path) {
        remote(ctx, |_| {
            let (source, key) = opened?;
            remote_source::block_on(source.probe(&key)).map(src_of)
        })?
    } else {
        let file = stat_copy(ctx, &copy.path)?;
        let mut input = std::fs::File::open(&file.key).map_err(|_| wcode("copy_read_failed"))?;
        if file.size > 0 { input.read_exact(&mut [0u8; 1]).map_err(|_| wcode("copy_read_failed"))?; }
        file
    };
    if file.size < 0 { return Err(wcode("invalid_file")); }
    if !matches(copy, &file.version) {
        if !copy.verified { return Err(wcode("source_version_changed")); }
        let full = verification_method(ctx.conn)? == "sha256" && !copy.sha256.is_empty();
        let trusted = copy.version == "unverified:trusted";
        let size = if trusted && copy.size == 0 { file.size } else { copy.size };
        let expected = copy.oshash.clone().or_else(|| copies.iter().find(|c| c.id != copy.id && c.size == size && c.oshash.is_some()).and_then(|c| c.oshash.clone()));
        if !full && expected.is_none() && file.size > 8 && !trusted { return Err(wcode("copy_not_verified")); }
        let checked = fingerprint_copy(ctx, &copy.path, if full { "sha256" } else { "oshash" })?;
        if checked.file.size != size || (checked.method == "sha256" && checked.sha256 != copy.sha256)
            || (checked.method == "oshash" && expected.as_ref().is_some_and(|hash| Some(hash) != checked.oshash.as_ref())) {
            return Err(wcode("copy_content_mismatch"));
        }
        current(ctx.conn, id, copy)?;
        ctx.assert_current()?;
        let date = now(ctx.conn)?;
        ctx.conn.execute("UPDATE verifiedMediaCopies SET version=?1,size=?2,sha256=?3,oshash=?4,verificationMethod=?5,verifiedAt=?6 WHERE mediaId=?7 AND id=?8",
            params![checked.file.version, checked.file.size, checked.sha256, checked.oshash, checked.method, date, id, copy.id])?;
        copy.version = checked.file.version.clone(); copy.size = checked.file.size; copy.sha256 = checked.sha256;
        copy.oshash = checked.oshash; copy.verification_method = Some(checked.method.into()); copy.verified_at = Some(date);
        file = checked.file;
    }
    ctx.assert_current()?;
    current(ctx.conn, id, copy)?;
    Ok(file)
}

fn select(conn: &Connection, id: i64, flag: &AtomicBool) -> Result<Value, CdError> {
    let copies = candidates(conn, id)?;
    let preference = preferred(conn, id)?;
    let mut ordered = copies.iter().filter_map(|c| match eligible(conn, id, &copies, c) { Ok(true) => Some(Ok(c.clone())), Ok(false) => None, Err(e) => Some(Err(e)) }).collect::<Result<Vec<_>, _>>()?;
    ordered.sort_by_key(|c| (Some(&c.id) != preference.as_ref(), c.provider != "local"));
    let ctx = Ctx {conn, flag, connections: connections_snapshot(conn)?};
    for mut copy in ordered {
        ctx.assert_current().map_err(|e| err(&error_code(&e), 409))?;
        match check_copy(&ctx, id, &mut copy, &copies) {
            Ok(file) => {
                observe(conn, id, &copy, true)?;
                return Ok(json!({"url": format!("/api/Media/{id}/copies/stream?copyId={}&version={}", encode_uri_component(&copy.id), encode_uri_component(&file.version)),
                    "kind": "mp4", "title": "", "qualities": [], "quality": null, "adaptive": false, "source": source_info(conn, &copy.path)}));
            }
            Err(_) => {
                ctx.assert_current().map_err(|e| err(&error_code(&e), 409))?;
                observe(conn, id, &copy, false)?;
            }
        }
    }
    Err(err("no_available_copy", 409))
}

fn media_id(id: &str) -> Result<i64, CdError> { id.parse::<i64>().ok().filter(|n| *n > 0).ok_or_else(zod) }

fn map_werr(e: WErr) -> CdError {
    err(&error_code(&e), 409)
}

fn card_snapshot(conn: &Connection, id: i64) -> Result<String, CdError> {
    let path: String = conn.query_row("SELECT path FROM media WHERE id=?1", [id], |r| r.get(0))?;
    let mut out = path;
    for copy in candidates(conn, id)? {
        out.push('\0');
        out.push_str(&copy.id);
        out.push('\0');
        out.push_str(&copy.path);
        out.push('\0');
        out.push_str(&copy.version);
        out.push('\0');
        out.push_str(&copy.sha256);
        out.push('\0');
        out.push_str(copy.oshash.as_deref().unwrap_or(""));
    }
    Ok(out)
}

/// One verified row ready to upsert — Node's `verifyCopiesForMerge` result for a single card.
struct VerifiedRow {
    id: String,
    path: String,
    relationship: String,
    sha256: String,
    oshash: Option<String>,
    verification_method: String,
    version: String,
    size: i64,
    content_type: String,
    verified_at: String,
}

fn verify_card(ctx: &Ctx, id: i64) -> Result<(Vec<VerifiedRow>, &'static str), CdError> {
    let method = verification_method(ctx.conn).map_err(CdError::from)?;
    let copies = candidates(ctx.conn, id)?;
    let mut result = Vec::new();
    let mut expected: Option<String> = None;
    for copy in &copies {
        let checked = fingerprint_copy(ctx, &copy.path, method).map_err(map_werr)?;
        if !matches(copy, &checked.file.version) && !copy.verified {
            return Err(err("source_version_changed", 409));
        }
        let stored_mismatch = copy.verified
            && (copy.size != checked.file.size
                || (checked.method == "sha256" && !copy.sha256.is_empty() && copy.sha256 != checked.sha256)
                || (checked.method == "oshash"
                    && copy.oshash.as_ref().is_some_and(|hash| Some(hash.as_str()) != checked.oshash.as_deref())));
        let key = format!(
            "{}:{}:{}",
            checked.method,
            checked.file.size,
            checked.oshash.as_deref().filter(|h| !h.is_empty()).unwrap_or(&checked.sha256)
        );
        let is_version = copy.relationship.as_deref() == Some("version");
        if stored_mismatch || (!is_version && expected.as_ref().is_some_and(|e| e != &key)) {
            return Err(err("copy_content_mismatch", 409));
        }
        if !is_version {
            expected = Some(key);
        }
        let path = canonical_copy_path(&copy.path);
        if result.iter().any(|row: &VerifiedRow| row.path == path) {
            continue;
        }
        let retained_sha = if !checked.sha256.is_empty() {
            checked.sha256.clone()
        } else if copy.version == checked.file.version {
            copy.sha256.clone()
        } else {
            String::new()
        };
        let date = now(ctx.conn)?;
        let verified_at = if checked.sha256.is_empty() && !retained_sha.is_empty() && copy.verified {
            copy.verified_at.clone().unwrap_or_else(|| date.clone())
        } else {
            date
        };
        result.push(VerifiedRow {
            id: if copy.verified { copy.id.clone() } else { random_uuid() },
            path,
            relationship: copy.relationship.clone().unwrap_or_else(|| "copy".into()),
            sha256: retained_sha.clone(),
            oshash: checked.oshash,
            verification_method: if retained_sha.is_empty() { checked.method.to_string() } else { "sha256".into() },
            version: checked.file.version,
            size: checked.file.size,
            content_type: media_file_content_type(&checked.file.name)
                .unwrap_or(checked.file.content_type.as_str())
                .to_string(),
            verified_at,
        });
    }
    if result.is_empty() {
        return Err(err("copy_not_found", 404));
    }
    Ok((result, method))
}

fn cataloged_elsewhere(conn: &Connection, media_id: i64, path: &str) -> Result<bool, CdError> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM media WHERE path = ?1 AND id != ?2
             UNION SELECT 1 FROM verifiedMediaCopies WHERE path = ?1 AND mediaId != ?2
             LIMIT 1",
            params![path, media_id],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

fn upsert_verified(conn: &Connection, media_id: i64, rows: &[VerifiedRow]) -> Result<(), CdError> {
    for row in rows {
        conn.execute(
            "INSERT INTO verifiedMediaCopies (id, mediaId, relationship, path, version, size, sha256, oshash, verificationMethod, contentType, availability, verifiedAt)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'available', ?11)
             ON CONFLICT(mediaId, path) DO UPDATE SET
               sha256 = excluded.sha256, oshash = excluded.oshash, verificationMethod = excluded.verificationMethod,
               version = excluded.version, size = excluded.size, verifiedAt = excluded.verifiedAt, availability = excluded.availability",
            params![
                row.id,
                media_id,
                row.relationship,
                row.path,
                row.version,
                row.size,
                row.sha256,
                row.oshash,
                row.verification_method,
                row.content_type,
                row.verified_at
            ],
        )?;
    }
    Ok(())
}

/// `attachLocalMediaCopy(db, mediaId, path, signal)`.
fn attach(conn: &Connection, id: i64, raw_path: &str) -> Result<Value, CdError> {
    let path = local_original_key(raw_path)?;
    if cataloged_elsewhere(conn, id, &path)? {
        return Err(err("copy_already_cataloged", 409));
    }
    let flag = AtomicBool::new(false);
    let ctx = Ctx { conn, flag: &flag, connections: connections_snapshot(conn)? };
    let initial = card_snapshot(conn, id)?;
    let (mut rows, method) = verify_card(&ctx, id)?;
    if rows.iter().any(|row| row.path == path) {
        return listing(conn, id);
    }
    let checked = fingerprint_copy(&ctx, &path, method).map_err(map_werr)?;
    let reference = rows.iter().find(|row| {
        row.size == checked.file.size
            && if checked.method == "sha256" {
                row.sha256 == checked.sha256
            } else {
                row.oshash.as_deref() == checked.oshash.as_deref()
            }
    });
    let Some(reference) = reference else {
        return Err(err("copy_content_mismatch", 409));
    };
    let relationship = reference.relationship.clone();
    let date = now(conn)?;
    rows.push(VerifiedRow {
        id: random_uuid(),
        path: path.clone(),
        relationship,
        sha256: checked.sha256,
        oshash: checked.oshash,
        verification_method: checked.method.to_string(),
        version: checked.file.version,
        size: checked.file.size,
        content_type: media_file_content_type(&checked.file.name)
            .unwrap_or(checked.file.content_type.as_str())
            .to_string(),
        verified_at: date,
    });
    let tx = conn.unchecked_transaction()?;
    ctx.assert_current().map_err(map_werr)?;
    if card_snapshot(&tx, id)? != initial {
        return Err(err("media_changed", 409));
    }
    if cataloged_elsewhere(&tx, id, &path)? {
        return Err(err("copy_already_cataloged", 409));
    }
    upsert_verified(&tx, id, &rows)?;
    tx.commit()?;
    crate::services::media_cache_invalidation::invalidate_media_derived_caches();
    listing(conn, id)
}

/// `detachMediaCopy(db, mediaId, copyId)` — returns the refreshed listing.
fn detach(conn: &Connection, id: i64, copy_id: &str) -> Result<Value, CdError> {
    let copies = candidates(conn, id)?;
    if !copies.iter().any(|c| c.id == copy_id && c.verified) {
        return Err(err("copy_not_found", 404));
    }
    detach_media_copy_code(conn, id, copy_id).map_err(|(status, code)| err(&code, status))?;
    crate::services::media_cache_invalidation::invalidate_media_derived_caches();
    listing(conn, id)
}

pub async fn list(AxPath(id): AxPath<String>, Query(q): Query<Query_>) -> Response {
    reply(StatusCode::OK, blocking(move || { let conn = open(&db_path(&q))?; listing(&conn, media_id(&id)?) }).await)
}

pub async fn prefer(AxPath(id): AxPath<String>, Query(q): Query<Query_>, body: Bytes) -> Response {
    reply(StatusCode::OK, blocking(move || {
        let id = media_id(&id)?; let conn = open(&db_path(&q))?;
        let value = parse_body(&body).ok_or_else(zod)?;
        let copy_id = match value.get("copyId") { Some(Value::Null) => None, Some(Value::String(s)) if !s.is_empty() => Some(s), _ => return Err(zod()) };
        let copies = candidates(&conn, id)?;
        if let Some(copy_id) = copy_id {
            if !copies.iter().any(|c| c.id == *copy_id && c.verified) { return Err(err("copy_not_verified", 409)); }
            conn.execute("INSERT INTO mediaCopyPreferences (mediaId,copyId) VALUES (?1,?2) ON CONFLICT(mediaId) DO UPDATE SET copyId=excluded.copyId", params![id, copy_id])?;
        } else { conn.execute("DELETE FROM mediaCopyPreferences WHERE mediaId=?1", [id])?; }
        listing(&conn, id)
    }).await)
}

pub async fn attach_local(AxPath(id): AxPath<String>, Query(q): Query<Query_>, body: Bytes) -> Response {
    reply(StatusCode::OK, blocking(move || {
        let id = media_id(&id)?;
        let conn = open(&db_path(&q))?;
        let value = parse_body(&body).ok_or_else(zod)?;
        let path = match value.get("path") {
            Some(Value::String(s)) => {
                let trimmed = js_trim(s);
                if trimmed.is_empty() {
                    return Err(zod());
                }
                trimmed.to_string()
            }
            _ => return Err(zod()),
        };
        attach(&conn, id, &path)
    }).await)
}

pub async fn detach_copy(AxPath((id, copy_id)): AxPath<(String, String)>, Query(q): Query<Query_>) -> Response {
    reply(StatusCode::OK, blocking(move || {
        let id = media_id(&id)?;
        if copy_id.is_empty() {
            return Err(zod());
        }
        let conn = open(&db_path(&q))?;
        detach(&conn, id, &copy_id)
    }).await)
}

struct CancelOnDrop(Arc<AtomicBool>);
impl Drop for CancelOnDrop {
    fn drop(&mut self) { self.0.store(true, Ordering::SeqCst); }
}

pub async fn playable(AxPath(id): AxPath<String>, Query(q): Query<Query_>) -> Response {
    let guard = CancelOnDrop(Arc::new(AtomicBool::new(false)));
    let cancelled = guard.0.clone();
    reply(StatusCode::OK, blocking(move || { let conn = open(&db_path(&q))?; select(&conn, media_id(&id)?, &cancelled) }).await)
}

pub async fn stream(AxPath(id): AxPath<String>, Query(q): Query<Query_>, method: Method, headers: HeaderMap) -> Response {
    let result = stream_inner(id, q, method, headers).await;
    match result { Ok(res) => no_store(res), Err(e) => reply(StatusCode::OK, Err(e)) }
}

async fn stream_inner(id: String, q: Query_, method: Method, headers: HeaderMap) -> Result<Response, CdError> {
    let db = db_path(&q);
    let guard = CancelOnDrop(Arc::new(AtomicBool::new(false)));
    let cancelled = guard.0.clone();
    let task_db = db.clone();
    let (file, source) = blocking(move || {
        let conn = open(&task_db)?; let id = media_id(&id)?;
        let (copy_id, version) = if let Some(copy_id) = q.get("copyId") { (copy_id.clone(), q.get("version").cloned().unwrap_or_default()) }
            else {
                let plan = select(&conn, id, &cancelled)?;
                let url = url::Url::parse(&format!("http://localhost{}", plan["url"].as_str().unwrap_or_default())).map_err(|_| zod())?;
                let params: Query_ = url.query_pairs().into_owned().collect();
                (params["copyId"].clone(), params["version"].clone())
            };
        let copies = candidates(&conn, id)?;
        let copy = copies.iter().find(|c| c.id == copy_id).ok_or_else(|| err("copy_not_found", 404))?.clone();
        if !eligible(&conn, id, &copies, &copy)? { return Err(err("copy_not_verified", 409)); }
        let flag = AtomicBool::new(false);
        let ctx = Ctx {conn: &conn, flag: &flag, connections: connections_snapshot(&conn)?};
        let file = stat_copy(&ctx, &copy.path).map_err(|e| err(&error_code(&e), 409))?;
        if file.size < 0 || version.is_empty() || file.version != version || !matches(&copy, &version) { return Err(err("source_version_changed", 412)); }
        let source = remote_source::open_address(&conn, &copy.path).transpose().map_err(|_| err("copy_read_failed", 409))?;
        Ok((file, source))
    }).await?;
    let etag = format!("\"{}\"", sha256_hex(file.version.as_bytes()));
    let range = if headers.get(header::IF_RANGE).is_some_and(|h| h != etag.as_str()) { None } else { headers.get(header::RANGE).and_then(|h| h.to_str().ok()) };
    let (start, end, partial) = if file.size == 0 && range.is_none() { (0, 0, false) }
        else { nt::parse_range(range, file.size as u64).ok_or_else(|| err("invalid_range", 416))? };
    let mut builder = Response::builder().status(if partial {206} else {200})
        .header(header::ETAG, etag).header(header::ACCEPT_RANGES, "bytes").header("X-Content-Type-Options", "nosniff")
        .header(header::CONTENT_TYPE, &file.content_type).header(header::CONTENT_LENGTH, if file.size == 0 {0} else {end-start+1});
    if partial { builder = builder.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{}", file.size)); }
    if method == Method::HEAD || file.size == 0 { return builder.body(Body::empty()).map_err(|_| err("copy_read_failed", 500)); }
    let range = partial.then(|| format!("bytes={start}-{end}"));
    // Pooled SFTP/WebDAV: hold the playable→Range session until the body ends.
    let mut nas_session: Option<crate::controllers::nas::NasSession> = None;
    let body = if let Some((source, key)) = source {
        let (body, held) = tokio::time::timeout(std::time::Duration::from_secs(30), async {
            match &source {
                Source::Cloud(adapter) => {
                    let body = live_body(adapter.read(&key, range.as_deref()).await.map_err(|_| err("copy_read_failed", 502))?, partial).await?;
                    let after = source.stat(&key).await.map_err(|_| err("copy_read_failed", 502))?;
                    if after.version != file.version || after.size != file.size { return Err(err("source_version_changed", 412)); }
                    Ok((body, None))
                }
                Source::Drive(config) => {
                    let body = match crate::services::drive_transport::download(config, &key, range.as_deref()).await.map_err(|_| err("copy_read_failed", 502))? {
                        crate::services::drive_transport::Download::Live(response) => live_body(response, partial).await?,
                        crate::services::drive_transport::Download::Mock {status, body, ..} => {
                            if status != if partial {206} else {200} { return Err(err("copy_read_failed", 502)); }
                            Body::from(body)
                        }
                    };
                    let after = source.stat(&key).await.map_err(|_| err("copy_read_failed", 502))?;
                    if after.version != file.version || after.size != file.size { return Err(err("source_version_changed", 412)); }
                    Ok((body, None))
                }
                Source::Nas(ctx) => {
                    use futures_util::TryStreamExt;
                    let (stream, session) = crate::controllers::nas::copies_stream_session(
                        ctx, &key, start, end, &file.version, file.size,
                    ).await.map_err(|e| {
                        if e.code == "source_version_changed" { err("source_version_changed", 412) }
                        else { err("copy_read_failed", 502) }
                    })?;
                    // FTP (no held session): re-stat on a fresh connect like Node's adapter.close path.
                    if session.is_none() {
                        let after = source.stat(&key).await.map_err(|_| err("copy_read_failed", 502))?;
                        if after.version != file.version || after.size != file.size {
                            return Err(err("source_version_changed", 412));
                        }
                    }
                    Ok((Body::from_stream(stream.map_err(|_| std::io::Error::other("copy_read_failed"))), session))
                }
            }
        }).await.map_err(|_| err("network_error", 504))??;
        nas_session = held;
        body
    } else {
        use tokio::io::{AsyncReadExt, AsyncSeekExt};
        let mut input = tokio::fs::File::open(&file.key).await.map_err(|_| err("copy_read_failed", 404))?;
        // Recheck after opening so replacement between stat and open cannot change the representation.
        let task_path = file.key.clone();
        let after = blocking(move || local_stat(&task_path).map_err(|e| err(&error_code(&e), 409))).await?;
        if after.version != file.version { return Err(err("source_version_changed", 412)); }
        input.seek(std::io::SeekFrom::Start(start)).await.map_err(|_| err("copy_read_failed", 500))?;
        Body::from_stream(tokio_util::io::ReaderStream::new(input.take(end-start+1)))
    };
    // Keep the library identity attached to the body; switching libraries cancels old reads.
    // Reclaim the pooled NAS session when the player drops the response (seek) or finishes.
    let chunks = futures_util::stream::unfold(Some((body.into_data_stream(), db, nas_session)), |state| async move {
        use futures_util::StreamExt;
        let (mut body, db, session) = state?;
        if runtime::active_db().is_some_and(|active| identity(&active) != identity(&db)) {
            if let Some(s) = session { s.release(true); }
            return None;
        }
        match body.next().await {
            Some(Ok(chunk)) => Some((Ok(chunk), Some((body, db, session)))),
            Some(Err(e)) => {
                if let Some(s) = session { s.release(false); }
                Some((Err(e), None))
            }
            None => {
                if let Some(s) = session { s.release(true); }
                None
            }
        }
    });
    builder.body(Body::from_stream(chunks)).map_err(|_| err("copy_read_failed", 500))
}

async fn live_body(response: reqwest::Response, partial: bool) -> Result<Body, CdError> {
    if response.status().as_u16() != if partial {206} else {200} { return Err(err("copy_read_failed", 502)); }
    let chunks = futures_util::stream::unfold(response, |mut response| async move {
        match response.chunk().await { Ok(Some(bytes)) => Some((Ok(bytes), response)), Ok(None) => None, Err(e) => Some((Err(e), response)) }
    });
    Ok(Body::from_stream(chunks))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture { dir: PathBuf, conn: Connection }
    impl Drop for Fixture { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }
    impl Fixture {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("mc-copy-playback-{}", random_uuid()));
            std::fs::create_dir_all(&dir).unwrap();
            let conn = Connection::open(dir.join("library.db")).unwrap();
            conn.execute_batch("CREATE TABLE media(id INTEGER PRIMARY KEY,path TEXT,deletedAt TEXT);
                CREATE TABLE verifiedMediaCopies(id TEXT PRIMARY KEY,mediaId INTEGER,path TEXT NOT NULL,availability TEXT,verifiedAt TEXT,relationship TEXT,verificationMethod TEXT,version TEXT,size INTEGER,sha256 TEXT,oshash TEXT,contentType TEXT NOT NULL DEFAULT 'application/octet-stream');
                CREATE UNIQUE INDEX verified_media_copies_path_idx ON verifiedMediaCopies(mediaId, path);
                CREATE TABLE mediaCopyPreferences(mediaId INTEGER PRIMARY KEY,copyId TEXT);
                CREATE TABLE sourceConnections(id TEXT PRIMARY KEY,provider TEXT,config TEXT,credentialRef TEXT);
                CREATE TABLE mediaLocations(id TEXT,mediaId INTEGER,connectionId TEXT,resourceKey TEXT,version TEXT,availability TEXT,lastVerifiedAt TEXT);
                CREATE TABLE settings(option TEXT PRIMARY KEY,value TEXT);").unwrap();
            conn.execute("INSERT INTO media VALUES(1,?1,NULL)", [dir.join("original.mp4").to_string_lossy().as_ref()]).unwrap();
            Self {dir, conn}
        }
        fn copy(&self, id: &str, contents: &[u8]) -> PathBuf {
            let path = self.dir.join(format!("{id}.mp4"));
            std::fs::write(&path, contents).unwrap();
            let flag = AtomicBool::new(false);
            let ctx = Ctx {conn: &self.conn, flag: &flag, connections: connections_snapshot(&self.conn).unwrap()};
            let checked = fingerprint_copy(&ctx, path.to_str().unwrap(), "oshash").unwrap();
            self.conn.execute(
                "INSERT INTO verifiedMediaCopies (id,mediaId,path,availability,verifiedAt,relationship,verificationMethod,version,size,sha256,oshash,contentType)
                 VALUES(?1,1,?2,'unknown',NULL,'copy',?3,?4,?5,?6,?7,'video/mp4')",
                params![id, path.to_str().unwrap(), checked.method, checked.file.version, checked.file.size, checked.sha256, checked.oshash],
            ).unwrap();
            path
        }
        fn select(&self) -> Result<Value, CdError> { select(&self.conn, 1, &AtomicBool::new(false)) }
        fn query(&self) -> Query_ { HashMap::from([("path".into(), self.dir.join("library.db").to_string_lossy().into_owned())]) }
    }

    #[test]
    fn lists_verified_copies_and_falls_back_from_unreadable_preference() {
        let f = Fixture::new();
        let first = f.copy("preferred", b"video bytes for testing");
        f.copy("fallback", b"video bytes for testing");
        f.conn.execute("INSERT INTO mediaCopyPreferences VALUES(1,'preferred')", []).unwrap();
        assert_eq!(listing(&f.conn, 1).unwrap()["copies"].as_array().unwrap().len(), 2);
        std::fs::remove_file(first).unwrap();
        let plan = f.select().unwrap();
        assert!(plan["url"].as_str().unwrap().contains("copyId=fallback&version="));
        assert_eq!(plan["source"]["provider"], "local");
        let copies = candidates(&f.conn, 1).unwrap();
        assert_eq!(copies[0].availability, "unavailable");
        assert_eq!(copies[1].availability, "available");
    }

    #[test]
    fn revalidates_unchanged_content_and_rejects_replaced_content() {
        let f = Fixture::new();
        let path = f.copy("one", b"video bytes for testing");
        f.conn.execute("UPDATE verifiedMediaCopies SET version='old-provider-version'", []).unwrap();
        assert!(f.select().is_ok());
        assert_ne!(candidates(&f.conn, 1).unwrap()[0].version, "old-provider-version");
        std::fs::write(path, b"other bytes for testing").unwrap();
        assert_eq!(f.select().unwrap_err().code, "no_available_copy");
    }

    #[test]
    fn never_promotes_an_unverified_alternative_or_reads_after_cancellation() {
        let f = Fixture::new();
        let path = f.dir.join("alternative.mp4");
        std::fs::write(&path, b"video").unwrap();
        f.conn.execute("INSERT INTO sourceConnections VALUES('drive','gdrive','{}','drive')", []).unwrap();
        f.conn.execute("INSERT INTO mediaLocations VALUES('remote',1,'drive','key','','unknown',NULL)", []).unwrap();
        let copies = candidates(&f.conn, 1).unwrap();
        assert_eq!(copies.len(), 2);
        assert!(!eligible(&f.conn, 1, &copies, &copies[0]).unwrap());
        assert!(eligible(&f.conn, 1, &copies, &copies[1]).unwrap());
        assert!(select(&f.conn, 1, &AtomicBool::new(true)).is_err());
        assert_eq!(candidates(&f.conn, 1).unwrap()[0].availability, "unknown");
    }

    #[test]
    fn attaches_a_matching_local_copy_and_refuses_detach_of_the_last() {
        let f = Fixture::new();
        f.copy("one", b"video bytes for testing");
        let added = f.dir.join("extra.mp4");
        std::fs::write(&added, b"video bytes for testing").unwrap();
        let listed = attach(&f.conn, 1, added.to_str().unwrap()).unwrap();
        assert_eq!(listed["copies"].as_array().unwrap().len(), 2);
        let mismatch = f.dir.join("other.mp4");
        std::fs::write(&mismatch, b"different payload!!!").unwrap();
        assert_eq!(attach(&f.conn, 1, mismatch.to_str().unwrap()).unwrap_err().code, "copy_content_mismatch");
        let keep = listed["copies"].as_array().unwrap()[0]["id"].as_str().unwrap().to_string();
        let drop = listed["copies"].as_array().unwrap()[1]["id"].as_str().unwrap().to_string();
        assert_eq!(detach(&f.conn, 1, &drop).unwrap()["copies"].as_array().unwrap().len(), 1);
        assert_eq!(detach(&f.conn, 1, &keep).unwrap_err().code, "last_copy");
    }

    #[tokio::test]
    async fn routes_return_a_pinned_range_and_reject_a_stale_version() {
        use tower::ServiceExt;
        use axum::{Router, routing::get};
        let f = Fixture::new();
        f.copy("one", b"0123456789abcdefgh");
        let router = Router::new()
            .route("/api/Media/{id}/copies", get(list))
            .route("/api/Media/{id}/copies/playable", get(playable))
            .route("/api/Media/{id}/copies/stream", get(stream));
        let db = encode_uri_component(f.query()["path"].as_str());
        let response = router.clone().oneshot(axum::http::Request::builder().uri(format!("/api/Media/1/copies?path={db}")).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        let response = router.clone().oneshot(axum::http::Request::builder().uri(format!("/api/Media/1/copies/playable?path={db}")).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        let bytes = axum::body::to_bytes(response.into_body(), 16384).await.unwrap();
        let plan: Value = serde_json::from_slice(&bytes).unwrap();
        let uri = format!("{}&path={db}", plan["url"].as_str().unwrap());
        let response = router.clone().oneshot(axum::http::Request::builder().uri(&uri).header("Range", "bytes=2-5").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 206);
        assert_eq!(response.headers()[header::CONTENT_RANGE], "bytes 2-5/18");
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(axum::body::to_bytes(response.into_body(), 100).await.unwrap().as_ref(), b"2345");
        f.conn.execute("UPDATE verifiedMediaCopies SET version='changed'", []).unwrap();
        let response = router.oneshot(axum::http::Request::builder().uri(uri).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 412);
    }
}
