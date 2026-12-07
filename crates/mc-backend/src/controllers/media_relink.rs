//! Media relink routes — port of `api/controllers/MediaRelink.controller.ts`
//! + `api/services/mediaRelink.ts`:
//!
//!   POST /api/Media/relink/preview  {id, oldPath, newPath} | {oldRoot, newRoot}
//!   POST /api/Media/relink/apply    {matches: [{id, oldPath, newPath, confirmedOriginal?}]}
//!
//! A card is pointed at a moved file only after its identity is checked: same
//! size, then the stored full sha256 (or the old file's), otherwise the user
//! has to confirm an `unknown` match explicitly.

use std::collections::{HashMap, HashSet};
use std::io::Read;

use axum::body::Bytes;
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::Response;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::controllers::join_common::Issues;
use crate::db;
use crate::http;
use crate::repositories::media as repo;
use crate::services::oshash_backfill::{compute_oshash, resolve_existing_path};
use crate::validation::type_name;

type Query_ = HashMap<String, String>;

/// `HttpError(status, message, body)` or a plain failure (fallback message).
enum RelinkError {
    Http(u16, String, Map<String, Value>),
    Other(String),
}

impl From<rusqlite::Error> for RelinkError {
    fn from(e: rusqlite::Error) -> Self {
        RelinkError::Other(e.to_string())
    }
}

fn http_err(status: u16, msg: &str) -> RelinkError {
    RelinkError::Http(status, msg.into(), Map::new())
}

/// `sendControllerError(res, err, fallback)`.
fn send_error(err: RelinkError, fallback: &str) -> Response {
    match err {
        RelinkError::Http(status, msg, extra) => {
            let mut body = Map::new();
            body.insert("message".into(), Value::String(if msg.is_empty() { fallback.into() } else { msg }));
            body.extend(extra);
            http::send_json(StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR), &Value::Object(body))
        }
        RelinkError::Other(msg) => {
            eprintln!("{fallback}: {msg}");
            http::send_server_error(fallback)
        }
    }
}

#[derive(Clone, Debug)]
struct RelinkInput {
    id: i64,
    old_path: String,
    new_path: String,
    confirmed_original: Option<bool>,
}

fn candidate_json(input: &RelinkInput, status: &str) -> Value {
    let mut m = Map::new();
    m.insert("id".into(), Value::from(input.id));
    m.insert("oldPath".into(), Value::String(input.old_path.clone()));
    m.insert("newPath".into(), Value::String(input.new_path.clone()));
    if let Some(c) = input.confirmed_original {
        m.insert("confirmedOriginal".into(), Value::Bool(c));
    }
    m.insert("status".into(), Value::String(status.into()));
    Value::Object(m)
}

fn sha256_file(path: &str) -> Result<String, RelinkError> {
    use sha2::{Digest, Sha256};
    let mut f = std::fs::File::open(path).map_err(|e| RelinkError::Other(e.to_string()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).map_err(|e| RelinkError::Other(e.to_string()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// `path.resolve(value)`, lowercased on Windows.
fn path_key(value: &str) -> String {
    let resolved = std::path::absolute(value)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| value.to_string());
    if cfg!(windows) {
        resolved.to_lowercase()
    } else {
        resolved
    }
}

fn is_full_hash(v: Option<&Value>) -> Option<String> {
    let s = v?.as_str()?;
    (s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| s.to_string())
}

fn str_field(row: &Value, key: &str) -> String {
    row.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

fn deleted(row: &Value) -> bool {
    !matches!(row.get("deletedAt"), None | Some(Value::Null))
}

/// `inspectMediaRelink(db, input)` → status.
fn inspect_media_relink(conn: &Connection, input: &RelinkInput) -> Result<&'static str, RelinkError> {
    let existing = match repo::find_by_id(conn, input.id)? {
        Some(r) if !deleted(&r) => r,
        _ => return Err(http_err(404, "Media not found")),
    };
    let existing_path = str_field(&existing, "path");
    if existing.get("path").and_then(Value::as_str) != Some(input.old_path.as_str()) {
        return Err(http_err(409, "Media path changed; refresh the preview"));
    }
    let Some(resolved) = resolve_existing_path(&input.new_path) else { return Ok("missing") };
    let target = std::fs::metadata(&resolved).map_err(|e| RelinkError::Other(e.to_string()))?;
    if !target.is_file() {
        return Ok("missing");
    }
    if let Some(owner) = repo::find_by_path_variants(conn, &[input.new_path.clone(), resolved.clone()])? {
        if owner.get("id").and_then(Value::as_i64) != Some(input.id) {
            return Ok("conflict");
        }
    }
    let filesize = existing.get("filesize").and_then(Value::as_f64).unwrap_or(0.0);
    if filesize > 0.0 && filesize != target.len() as f64 {
        return Ok("different");
    }
    if let Some(hash) = is_full_hash(existing.get("contentHash")) {
        return Ok(if sha256_file(&resolved)? == hash.to_lowercase() { "same" } else { "different" });
    }
    if let Some(old) = resolve_existing_path(&existing_path) {
        if path_key(&old) != path_key(&resolved) {
            let is_file = std::fs::metadata(&old).map_err(|e| RelinkError::Other(e.to_string()))?.is_file();
            if !is_file {
                return Ok("unknown");
            }
            return Ok(if sha256_file(&old)? == sha256_file(&resolved)? { "same" } else { "different" });
        }
    }
    if let Some(oshash) = existing.get("oshash").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        return Ok(match compute_oshash(&resolved) {
            Ok(h) if h == oshash => "unknown",
            Ok(_) => "different",
            Err(_) => "unknown",
        });
    }
    Ok("unknown")
}

/// `remapMediaRoot(filePath, oldRoot, newRoot)` (shared/mediaRelink.ts).
fn remap_media_root(file_path: &str, old_root: &str, new_root: &str) -> Option<String> {
    fn normalize(v: &str) -> String {
        v.replace('\\', "/").trim_end_matches('/').to_string()
    }
    let source = normalize(file_path);
    let root = normalize(old_root);
    let destination = normalize(new_root);
    let rb = root.as_bytes();
    let windows = (rb.len() >= 3 && rb[0].is_ascii_alphabetic() && rb[1] == b':' && rb[2] == b'/') || root.starts_with("//");
    let (cs, cr) = if windows { (source.to_lowercase(), root.to_lowercase()) } else { (source.clone(), root.clone()) };
    if old_root.trim().is_empty() || new_root.trim().is_empty() || !cs.starts_with(&format!("{cr}/")) {
        return None;
    }
    // `source.slice(root.length)` in UTF-16 units.
    let units: Vec<u16> = source.encode_utf16().collect();
    let tail = String::from_utf16_lossy(units.get(root.encode_utf16().count()..).unwrap_or(&[]));
    let remapped = format!("{destination}{tail}");
    Some(if new_root.contains('\\') { remapped.replace('/', "\\") } else { remapped })
}

fn preview_media_root_relink(conn: &Connection, old_root: &str, new_root: &str) -> Result<Vec<Value>, RelinkError> {
    if old_root.trim().is_empty() || new_root.trim().is_empty() {
        return Err(http_err(400, "Both root folders are required"));
    }
    let items: Vec<(i64, String)> = {
        let mut stmt = conn.prepare("SELECT id, path FROM media ORDER BY id ASC")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default())))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let mut out = Vec::new();
    for (id, path) in items {
        let Some(new_path) = remap_media_root(&path, old_root, new_root) else { continue };
        if new_path == path {
            continue;
        }
        if repo::find_by_id(conn, id)?.is_some_and(|r| deleted(&r)) {
            continue;
        }
        let input = RelinkInput { id, old_path: path, new_path, confirmed_original: None };
        let status = inspect_media_relink(conn, &input)?;
        out.push(candidate_json(&input, status));
    }
    Ok(out)
}

/// `canonical(value)` in copyPathUpdates.ts — NAS paths drop the revision and
/// are re-encoded; everything else is kept verbatim.
pub(crate) fn canonical_copy_path(value: &str) -> String {
    parse_nas_media_path(value)
        .map(|(conn, rel)| {
            let enc: Vec<String> = rel.split('/').map(crate::services::scraper::encode_uri_component).collect();
            format!("nas://{conn}/{}", enc.join("/"))
        })
        .unwrap_or_else(|| value.to_string())
}

/// `parseNasMediaPath(value)` (shared/remoteMedia.ts).
pub(crate) fn parse_nas_media_path(value: &str) -> Option<(String, String)> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r"(?i)^nas://([0-9a-f-]{36})/([^?#]+)(?:\?v=[0-9a-f]{64})?$").expect("regex")
    });
    let caps = re.captures(value)?;
    let parts: Option<Vec<String>> = caps[2].split('/').map(crate::paths::decode_uri_component).collect();
    let rel = parts?.join("/");
    let bad_part = rel.split('/').any(|p| p.is_empty() || p == "." || p == "..");
    let bad_char = rel.chars().any(|c| c == '\\' || (c as u32) < 0x20 || c as u32 == 0x7f);
    if rel.is_empty() || rel.starts_with('/') || bad_part || bad_char {
        return None;
    }
    Some((caps[1].to_string(), rel))
}

/// `applyMediaRelinks(db, inputs)`.
fn apply_media_relinks(db_path: &str, inputs: &[RelinkInput]) -> Result<Value, RelinkError> {
    let mut conn = db::open_rw(db_path).map_err(|e| RelinkError::Other(e.to_string()))?;
    let mut ids = HashSet::new();
    let mut paths = HashSet::new();
    let mut checked: Vec<(RelinkInput, String)> = Vec::new();
    for input in inputs {
        if input.id <= 0 || input.old_path.is_empty() || input.new_path.is_empty() {
            return Err(http_err(400, "Invalid relink request"));
        }
        let key = path_key(&input.new_path);
        if ids.contains(&input.id) || paths.contains(&key) {
            return Err(http_err(409, "Choose one file per media card"));
        }
        ids.insert(input.id);
        paths.insert(key);
        let status = inspect_media_relink(&conn, input)?;
        if status != "same" && !(status == "unknown" && input.confirmed_original == Some(true)) {
            let mut extra = Map::new();
            extra.insert("candidate".into(), candidate_json(input, status));
            return Err(RelinkError::Http(
                409,
                "Original file identity must be confirmed; different content must be imported separately".into(),
                extra,
            ));
        }
        let existing_hash = repo::find_by_id(&conn, input.id)?.and_then(|r| is_full_hash(r.get("contentHash")));
        let Some(resolved) = resolve_existing_path(&input.new_path) else {
            return Err(http_err(409, "Selected file disappeared; refresh the preview"));
        };
        let content_hash = match existing_hash {
            Some(h) => h,
            None => sha256_file(&resolved)?,
        };
        checked.push((input.clone(), content_hash));
    }
    let rows: Vec<Value> = checked.iter().map(|(i, _)| json!({ "id": i.id, "path": i.old_path })).collect();
    let inherited = crate::services::media_items_loader::load_inherited_folder_tags_for_media_rows(&conn, &rows)?;
    let tx = conn.transaction()?;
    for (c, hash) in &checked {
        let current = repo::find_by_id(&tx, c.id)?;
        if current.as_ref().and_then(|r| r.get("path")).and_then(Value::as_str) != Some(c.old_path.as_str()) {
            return Err(http_err(409, "Media path changed; refresh the preview"));
        }
        let parsed = crate::controllers::media::parse_media_file_path(&c.new_path);
        let new_path = parsed.get("path").and_then(Value::as_str).unwrap_or("").to_string();
        if c.old_path != new_path {
            tx.execute(
                "UPDATE OR IGNORE verifiedMediaCopies SET path = ?1, availability = 'unknown' WHERE mediaId = ?2 AND path = ?3",
                rusqlite::params![canonical_copy_path(&new_path), c.id, canonical_copy_path(&c.old_path)],
            )?;
        }
        tx.execute(
            "UPDATE media SET path = ?1, basename = ?2, ext = ?3, contentHash = ?4 WHERE id = ?5",
            rusqlite::params![
                new_path,
                parsed.get("basename").and_then(Value::as_str).unwrap_or(""),
                parsed.get("ext").and_then(Value::as_str).unwrap_or(""),
                hash,
                c.id
            ],
        )?;
    }
    for (media_id, tag_id, meta_id) in inherited {
        tx.execute(
            "INSERT OR IGNORE INTO tagsInMedia (mediaId, tagId, metaId) VALUES (?1, ?2, ?3)",
            rusqlite::params![media_id, tag_id, meta_id],
        )?;
    }
    tx.commit()?;
    Ok(json!({ "updated": checked.len() }))
}

// --- validation -------------------------------------------------------------

/// `relinkItem` object (optionally without `confirmedOriginal`). Returns the
/// parsed item, issues (paths prefixed) and whether any issue aborted.
fn validate_relink_item(v: &Value, prefix: &str, with_confirmed: bool, issues: &mut Issues) -> (Option<RelinkInput>, bool) {
    let key = |k: &str| if prefix.is_empty() { k.to_string() } else { format!("{prefix}.{k}") };
    let obj = match v {
        Value::Object(m) => m,
        other => {
            let p = if prefix.is_empty() { "(root)".to_string() } else { prefix.to_string() };
            issues.push((p, format!("Expected object, received {}", type_name(other))));
            return (None, true);
        }
    };
    let start = issues.len();
    let mut aborted = false;
    let mut id = 0i64;
    match obj.get("id") {
        None => {
            issues.push((key("id"), "Required".into()));
            aborted = true;
        }
        Some(Value::Number(n)) => {
            let f = n.as_f64().unwrap_or(f64::NAN);
            if f.fract() != 0.0 {
                issues.push((key("id"), "Expected integer, received float".into()));
            }
            if f <= 0.0 {
                issues.push((key("id"), "Number must be greater than 0".into()));
            }
            id = f as i64;
        }
        Some(other) => {
            issues.push((key("id"), format!("Expected number, received {}", type_name(other))));
            aborted = true;
        }
    }
    let mut strings = [String::new(), String::new()];
    for (i, k) in ["oldPath", "newPath"].iter().enumerate() {
        match obj.get(*k) {
            None => {
                issues.push((key(k), "Required".into()));
                aborted = true;
            }
            Some(Value::String(s)) => {
                if s.is_empty() {
                    issues.push((key(k), "String must contain at least 1 character(s)".into()));
                }
                strings[i] = s.clone();
            }
            Some(other) => {
                issues.push((key(k), format!("Expected string, received {}", type_name(other))));
                aborted = true;
            }
        }
    }
    let mut confirmed = None;
    if with_confirmed {
        match obj.get("confirmedOriginal") {
            None => {}
            Some(Value::Bool(b)) => confirmed = Some(*b),
            Some(other) => {
                issues.push((key("confirmedOriginal"), format!("Expected boolean, received {}", type_name(other))));
                aborted = true;
            }
        }
    }
    if issues.len() > start {
        return (None, aborted);
    }
    let [old_path, new_path] = strings;
    (Some(RelinkInput { id, old_path, new_path, confirmed_original: confirmed }), false)
}

#[derive(Debug)]
enum PreviewScope {
    Item(RelinkInput),
    Roots(String, String),
}

/// `z.union([relinkItem.omit({confirmedOriginal}), {oldRoot, newRoot: trim().min(1)}])`.
fn validate_preview(body: &Value) -> Result<PreviewScope, Issues> {
    let mut item_issues = Issues::new();
    let (item, item_aborted) = validate_relink_item(body, "", false, &mut item_issues);
    if let Some(i) = item {
        return Ok(PreviewScope::Item(i));
    }
    let mut root_issues = Issues::new();
    let mut root_aborted = false;
    let mut roots = [String::new(), String::new()];
    if let Value::Object(obj) = body {
        for (i, k) in ["oldRoot", "newRoot"].iter().enumerate() {
            match obj.get(*k) {
                None => {
                    root_issues.push(((*k).into(), "Required".into()));
                    root_aborted = true;
                }
                Some(Value::String(s)) => {
                    let t = s.trim().to_string();
                    if t.is_empty() {
                        root_issues.push(((*k).into(), "String must contain at least 1 character(s)".into()));
                    }
                    roots[i] = t;
                }
                Some(other) => {
                    root_issues.push(((*k).into(), format!("Expected string, received {}", type_name(other))));
                    root_aborted = true;
                }
            }
        }
    } else {
        root_aborted = true;
    }
    if root_issues.is_empty() && !root_aborted {
        let [o, n] = roots;
        return Ok(PreviewScope::Roots(o, n));
    }
    if !item_aborted {
        return Err(item_issues);
    }
    if !root_aborted {
        return Err(root_issues);
    }
    Err(vec![("(root)".into(), "Invalid input".into())])
}

fn validate_apply(body: &Value) -> Result<Vec<RelinkInput>, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => return Err(vec![("(root)".into(), format!("Expected object, received {}", type_name(other)))]),
    };
    let mut issues = Issues::new();
    let mut out = Vec::new();
    match obj.get("matches") {
        None => issues.push(("matches".into(), "Required".into())),
        Some(Value::Array(a)) => {
            if a.is_empty() {
                issues.push(("matches".into(), "Array must contain at least 1 element(s)".into()));
            }
            for (i, el) in a.iter().enumerate() {
                if let (Some(item), _) = validate_relink_item(el, &format!("matches.{i}"), true, &mut issues) {
                    out.push(item);
                }
            }
        }
        Some(other) => issues.push(("matches".into(), format!("Expected array, received {}", type_name(other)))),
    }
    if issues.is_empty() {
        Ok(out)
    } else {
        Err(issues)
    }
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// POST /api/Media/relink/preview
pub async fn preview(Query(q): Query<Query_>, body: Bytes) -> Response {
    let scope = match validate_preview(&parse_body(&body)) {
        Ok(s) => s,
        Err(i) => return http::send_validation_error(i),
    };
    let path = q.get("path").cloned().unwrap_or_default();
    let res = tokio::task::spawn_blocking(move || -> Result<Vec<Value>, RelinkError> {
        let conn = db::open_rw(&path).map_err(|e| RelinkError::Other(e.to_string()))?;
        match scope {
            PreviewScope::Item(input) => {
                let status = inspect_media_relink(&conn, &input)?;
                Ok(vec![candidate_json(&input, status)])
            }
            PreviewScope::Roots(o, n) => preview_media_root_relink(&conn, &o, &n),
        }
    })
    .await;
    match res {
        Ok(Ok(candidates)) => http::send_ok(&json!({ "candidates": candidates })),
        Ok(Err(e)) => send_error(e, "Unable to preview file locations"),
        Err(e) => send_error(RelinkError::Other(e.to_string()), "Unable to preview file locations"),
    }
}

/// POST /api/Media/relink/apply
pub async fn apply(Query(q): Query<Query_>, body: Bytes) -> Response {
    let matches = match validate_apply(&parse_body(&body)) {
        Ok(m) => m,
        Err(i) => return http::send_validation_error(i),
    };
    let path = q.get("path").cloned().unwrap_or_default();
    match tokio::task::spawn_blocking(move || apply_media_relinks(&path, &matches)).await {
        Ok(Ok(v)) => http::send_ok(&v),
        Ok(Err(e)) => send_error(e, "Unable to restore file locations"),
        Err(e) => send_error(RelinkError::Other(e.to_string()), "Unable to restore file locations"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remap_root() {
        assert_eq!(remap_media_root("D:\\Media\\a\\b.mp4", "d:\\media", "E:\\New").as_deref(), Some("E:\\New\\a\\b.mp4"));
        assert_eq!(remap_media_root("/srv/media/x.mp4", "/srv/media/", "/mnt/m").as_deref(), Some("/mnt/m/x.mp4"));
        assert_eq!(remap_media_root("/srv/mediax/x.mp4", "/srv/media", "/mnt/m"), None);
        assert_eq!(remap_media_root("/srv/Media/x.mp4", "/srv/media", "/mnt/m"), None);
        assert_eq!(remap_media_root("/srv/media/x.mp4", " ", "/mnt/m"), None);
    }

    #[test]
    fn preview_validation() {
        assert!(matches!(validate_preview(&json!({"id": 1, "oldPath": "a", "newPath": "b"})), Ok(PreviewScope::Item(_))));
        assert!(matches!(validate_preview(&json!({"oldRoot": " a ", "newRoot": "b"})), Ok(PreviewScope::Roots(ref o, _)) if o == "a"));
        assert_eq!(validate_preview(&json!({"id": 1.5, "oldPath": "a", "newPath": "b"})).unwrap_err()[0].0, "id");
        assert_eq!(validate_preview(&json!({"oldRoot": " ", "newRoot": "b"})).unwrap_err()[0].0, "oldRoot");
        assert_eq!(validate_preview(&json!({})).unwrap_err()[0].1, "Invalid input");
        assert_eq!(validate_apply(&json!({"matches": [{"id": 1, "oldPath": "", "newPath": "b"}]})).unwrap_err()[0].0, "matches.0.oldPath");
    }

    #[test]
    fn nas_canonical() {
        let id = "0123456789abcdef0123456789abcdef0123";
        let p = format!("nas://{id}/a%20b/c.mp4?v={}", "0".repeat(64));
        assert_eq!(canonical_copy_path(&p), format!("nas://{id}/a%20b/c.mp4"));
        assert_eq!(canonical_copy_path("C:/x.mp4"), "C:/x.mp4");
    }
}
