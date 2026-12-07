//! Bulk copy detachment — port of `api/controllers/MediaCopiesBulk.controller.ts`
//! + `api/services/mediaSources/copyBulkDetach.ts` (+ `detachMediaCopy` from
//! `copies.ts`):
//!
//!   POST /api/Media/copies-bulk/detach/preview  {prefix?, onlyUnavailable?, mediaIds?, allExceptPrimary?}
//!   POST /api/Media/copies-bulk/detach/apply    {...the same, expectedCopies}
//!
//! `mediaIds` limits the plan to these cards (omitted = the whole library).
//! `allExceptPrimary` ignores `prefix` and detaches every copy except the card's
//! primary one (the preferred copy, else the copy at the card's own path, else
//! the first); it always needs `mediaIds`.
//!
//! Detaching only forgets verified copy rows (and their location/preference
//! rows); files are never touched. A card always keeps at least one copy.

use std::collections::HashMap;

use axum::body::Bytes;
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::Response;
use rusqlite::{params, Connection};
use serde_json::{json, Map, Value};

use crate::controllers::join_common::Issues;
use crate::controllers::media_relink::{canonical_copy_path, parse_nas_media_path};
use crate::db;
use crate::http;
use crate::validation::type_name;

type Query_ = HashMap<String, String>;

const DETACH_PREVIEW_LIMIT: usize = 500;
const DEFAULT_DRIVE_CONNECTION_ID: &str = "google-drive";

/// `sourceError(code, status)` or an unexpected failure.
#[derive(Debug)]
enum BulkError {
    Source(u16, String),
    Other(String),
}

impl From<rusqlite::Error> for BulkError {
    fn from(e: rusqlite::Error) -> Self {
        BulkError::Other(e.to_string())
    }
}

/// `sendControllerError`: a duck-typed `{code, status}` error answers
/// `{message: code, code}` with its status.
fn send_error(err: BulkError, fallback: &str) -> Response {
    match err {
        BulkError::Source(status, code) => http::send_json(
            StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            &json!({ "message": code, "code": code }),
        ),
        BulkError::Other(msg) => {
            eprintln!("{fallback}: {msg}");
            http::send_server_error(fallback)
        }
    }
}

#[derive(Debug, Clone)]
struct DetachQuery {
    prefix: String,
    only_unavailable: bool,
    media_ids: Option<Vec<i64>>,
    all_except_primary: bool,
    expected_copies: i64,
}

pub(crate) fn js_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `DetachCopiesQuerySchema` / `DetachCopiesApplySchema`:
///
/// ```ts
/// z.object({prefix: z.string().trim().max(4096).optional(), onlyUnavailable: z.boolean().optional(),
///   mediaIds: z.array(z.number().int().positive()).max(500_000).optional(), allExceptPrimary: z.boolean().optional()})
///   .refine(q => q.allExceptPrimary ? Boolean(q.mediaIds) : Boolean(q.prefix), {message: 'prefix or allExceptPrimary with mediaIds is required'})
/// // apply: DetachCopiesQuerySchema.and(z.object({expectedCopies: z.number().int().min(0)}))
/// ```
///
/// zod runs the refinement unless the object parse aborted (a type error);
/// constraint failures (max, int, positive) only make it dirty. The intersection
/// parses both sides and reports the query issues before `expectedCopies`.
fn validate(body: &Value, apply: bool) -> Result<DetachQuery, Issues> {
    let mut issues = Issues::new();
    let obj = match body {
        Value::Object(m) => Some(m),
        other => {
            issues.push(("(root)".into(), format!("Expected object, received {}", type_name(other))));
            None
        }
    };
    let mut query = DetachQuery {
        prefix: String::new(),
        only_unavailable: false,
        media_ids: None,
        all_except_primary: false,
        expected_copies: 0,
    };
    if let Some(obj) = obj {
        let mut aborted = false;
        match obj.get("prefix") {
            None => {}
            Some(Value::String(s)) => {
                let t = s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}').to_string();
                if js_len(&t) > 4096 {
                    issues.push(("prefix".into(), "String must contain at most 4096 character(s)".into()));
                }
                query.prefix = t;
            }
            Some(other) => {
                aborted = true;
                issues.push(("prefix".into(), format!("Expected string, received {}", type_name(other))));
            }
        }
        match obj.get("onlyUnavailable") {
            None => {}
            Some(Value::Bool(b)) => query.only_unavailable = *b,
            Some(other) => {
                aborted = true;
                issues.push(("onlyUnavailable".into(), format!("Expected boolean, received {}", type_name(other))));
            }
        }
        match obj.get("mediaIds") {
            None => {}
            Some(Value::Array(a)) => {
                if a.len() > 500_000 {
                    issues.push(("mediaIds".into(), "Array must contain at most 500000 element(s)".into()));
                }
                let mut ids = Vec::with_capacity(a.len());
                for (i, el) in a.iter().enumerate() {
                    let key = format!("mediaIds.{i}");
                    match el {
                        Value::Number(n) => {
                            let f = n.as_f64().unwrap_or(0.0);
                            if f.fract() != 0.0 {
                                issues.push((key.clone(), "Expected integer, received float".into()));
                            }
                            if f <= 0.0 {
                                issues.push((key, "Number must be greater than 0".into()));
                            }
                            ids.push(f as i64);
                        }
                        other => {
                            aborted = true;
                            issues.push((key, format!("Expected number, received {}", type_name(other))));
                        }
                    }
                }
                query.media_ids = Some(ids);
            }
            Some(other) => {
                aborted = true;
                issues.push(("mediaIds".into(), format!("Expected array, received {}", type_name(other))));
            }
        }
        match obj.get("allExceptPrimary") {
            None => {}
            Some(Value::Bool(b)) => query.all_except_primary = *b,
            Some(other) => {
                aborted = true;
                issues.push(("allExceptPrimary".into(), format!("Expected boolean, received {}", type_name(other))));
            }
        }
        let satisfied = if query.all_except_primary { query.media_ids.is_some() } else { !query.prefix.is_empty() };
        if !aborted && !satisfied {
            issues.push(("(root)".into(), "prefix or allExceptPrimary with mediaIds is required".into()));
        }
    }
    if apply {
        match obj.map(|o| o.get("expectedCopies")) {
            None => issues.push(("(root)".into(), format!("Expected object, received {}", type_name(body)))),
            Some(None) => issues.push(("expectedCopies".into(), "Required".into())),
            Some(Some(Value::Number(n))) => {
                let f = n.as_f64().unwrap_or(0.0);
                if f.fract() != 0.0 {
                    issues.push(("expectedCopies".into(), "Expected integer, received float".into()));
                }
                if f < 0.0 {
                    issues.push(("expectedCopies".into(), "Number must be greater than or equal to 0".into()));
                }
                query.expected_copies = f as i64;
            }
            Some(Some(other)) => {
                issues.push(("expectedCopies".into(), format!("Expected number, received {}", type_name(other))))
            }
        }
    }
    if issues.is_empty() {
        Ok(query)
    } else {
        Err(issues)
    }
}

fn normalize(value: &str) -> String {
    value.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}').replace('\\', "/").trim_end_matches('/').to_string()
}

/// `pathUnderPrefix(path, prefix)` — directory-boundary match; Windows drive
/// roots ignore case.
fn path_under_prefix(path: &str, prefix: &str) -> bool {
    let target = normalize(path);
    let root = normalize(prefix);
    if root.is_empty() {
        return false;
    }
    let rb = root.as_bytes();
    let fold = rb.len() >= 2 && rb[0].is_ascii_alphabetic() && rb[1] == b':' && (rb.len() == 2 || rb[2] == b'/');
    let (a, b) = if fold { (target.to_lowercase(), root.to_lowercase()) } else { (target, root) };
    a == b || a.starts_with(&format!("{b}/"))
}

struct CopyRow {
    id: String,
    path: String,
    availability: String,
    title: Option<String>,
    card_path: String,
}

struct PlanItem {
    media_id: i64,
    title: String,
    detach: Vec<(String, String, String)>,
    keep: Vec<(String, String)>,
}

fn plan(conn: &Connection, q: &DetachQuery) -> Result<(Vec<PlanItem>, i64), BulkError> {
    let missing = if q.all_except_primary { q.media_ids.is_none() } else { normalize(&q.prefix).is_empty() };
    if missing {
        return Err(BulkError::Source(400, "prefix_required".into()));
    }
    let mut stmt = conn.prepare(
        "SELECT vmc.id, vmc.mediaId, vmc.path, vmc.availability, media.name, media.path FROM verifiedMediaCopies vmc \
         INNER JOIN media ON media.id = vmc.mediaId WHERE media.deletedAt IS NULL",
    )?;
    let scope: Option<std::collections::HashSet<i64>> = q.media_ids.as_ref().map(|ids| ids.iter().copied().collect());
    let mut order: Vec<i64> = Vec::new();
    let mut by_card: HashMap<i64, Vec<CopyRow>> = HashMap::new();
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(1)?,
            CopyRow {
                id: r.get(0)?,
                path: r.get(2)?,
                availability: r.get(3)?,
                title: r.get(4)?,
                card_path: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
            },
        ))
    })?;
    for row in rows {
        let (mid, copy) = row?;
        if scope.as_ref().is_some_and(|s| !s.contains(&mid)) {
            continue;
        }
        by_card
            .entry(mid)
            .or_insert_with(|| {
                order.push(mid);
                Vec::new()
            })
            .push(copy);
    }
    let preferred: HashMap<i64, String> = if q.all_except_primary {
        let mut stmt = conn.prepare("SELECT mediaId, copyId FROM mediaCopyPreferences")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        rows.collect::<Result<_, _>>()?
    } else {
        HashMap::new()
    };
    let mut items = Vec::new();
    let mut skipped = 0i64;
    for mid in order {
        let copies = &by_card[&mid];
        let primary = if q.all_except_primary { Some(primary_index(copies, preferred.get(&mid))) } else { None };
        let is_match = |i: usize, c: &CopyRow| {
            let selected = match primary {
                Some(p) => i != p,
                None => path_under_prefix(&c.path, &q.prefix),
            };
            selected && (!q.only_unavailable || c.availability == "unavailable")
        };
        let matching: Vec<&CopyRow> = copies.iter().enumerate().filter(|(i, c)| is_match(*i, c)).map(|(_, c)| c).collect();
        if matching.is_empty() {
            continue;
        }
        let keep: Vec<&CopyRow> = copies.iter().enumerate().filter(|(i, c)| !is_match(*i, c)).map(|(_, c)| c).collect();
        if keep.is_empty() {
            skipped += 1;
            continue;
        }
        items.push(PlanItem {
            media_id: mid,
            title: copies[0].title.clone().unwrap_or_default(),
            detach: matching.iter().map(|c| (c.id.clone(), c.path.clone(), c.availability.clone())).collect(),
            keep: keep.iter().map(|c| (c.path.clone(), c.availability.clone())).collect(),
        });
    }
    items.sort_by_key(|i| i.media_id);
    Ok((items, skipped))
}

/// `primaryOf(mediaId, copies)`: the copy the card keeps in "all except primary"
/// mode — the preferred one, else the card's own path, else the first.
fn primary_index(copies: &[CopyRow], preferred: Option<&String>) -> usize {
    if let Some(i) = preferred.and_then(|p| copies.iter().position(|c| &c.id == p)) {
        return i;
    }
    copies.iter().position(|c| c.path == canonical_copy_path(&c.card_path)).unwrap_or(0)
}

fn item_json(item: &PlanItem) -> Value {
    let mut m = Map::new();
    m.insert("mediaId".into(), Value::from(item.media_id));
    m.insert("title".into(), Value::String(item.title.clone()));
    m.insert(
        "detach".into(),
        Value::Array(
            item.detach
                .iter()
                .map(|(id, p, a)| json!({ "copyId": id, "path": p, "availability": a }))
                .collect(),
        ),
    );
    m.insert(
        "keep".into(),
        Value::Array(item.keep.iter().map(|(p, a)| json!({ "path": p, "availability": a })).collect()),
    );
    Value::Object(m)
}

/// `parseCloudMediaPath(value)` (shared/cloudAccounts.ts) → (connectionId, resourceKey).
fn parse_cloud_media_path(value: &str) -> Option<(String, String)> {
    parse_cloud_media_path_full(value).map(|(_, c, k)| (c, k))
}

/// `parseCloudMediaPath(value)` -> (provider, connectionId, resourceKey).
pub(crate) fn parse_cloud_media_path_full(value: &str) -> Option<(String, String, String)> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r"(?i)^(gdrive|onedrive|dropbox)://([0-9a-f-]{36})/([^?#/]+)$").expect("regex")
    });
    let caps = re.captures(value)?;
    // CloudProviderSchema is a lower-case enum.
    if !matches!(&caps[1], "gdrive" | "onedrive" | "dropbox") {
        return None;
    }
    static UUID: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let uuid = UUID.get_or_init(|| {
        regex::Regex::new(r"(?i)^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$").expect("regex")
    });
    if !uuid.is_match(&caps[2]) {
        return None;
    }
    let key = crate::paths::decode_uri_component(&caps[3])?;
    let len = js_len(&key);
    if len < 1 || len > 2048 || key.chars().any(|c| (c as u32) < 0x20 || c as u32 == 0x7f) {
        return None;
    }
    Some((caps[1].to_string(), caps[2].to_string(), key))
}

/// `parseDriveMediaPath(value)` (shared/cloudDrive.ts).
pub(crate) fn parse_drive_media_path(value: &str) -> Option<String> {
    let id = value.strip_prefix("gdrive://")?;
    let ok = !id.is_empty() && id.len() <= 256 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    ok.then(|| id.to_string())
}

/// `detachMediaCopy` for other controllers: a source failure maps to
/// `(status, code)`; anything else to `(500, message)`.
pub(crate) fn detach_media_copy_code(conn: &Connection, media_id: i64, copy_id: &str) -> Result<(), (u16, String)> {
    detach_media_copy(conn, media_id, copy_id).map_err(|e| match e {
        BulkError::Source(status, code) => (status, code),
        BulkError::Other(message) => (500, message),
    })
}

/// `detachMediaCopy(db, mediaId, copyId)` for a card that has verified copies
/// (the bulk path only reaches those).
fn detach_media_copy(conn: &Connection, media_id: i64, copy_id: &str) -> Result<(), BulkError> {
    let card: Option<(String, Option<Value>)> = conn
        .query_row("SELECT path, deletedAt FROM media WHERE id = ?1", [media_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?.map(Value::from)))
        })
        .map(Some)
        .or_else(|e| if matches!(e, rusqlite::Error::QueryReturnedNoRows) { Ok(None) } else { Err(e) })?;
    let card_path = match card {
        Some((p, None)) => p,
        _ => return Err(BulkError::Source(404, "media_not_found".into())),
    };
    let mut stmt = conn.prepare("SELECT id, path FROM verifiedMediaCopies WHERE mediaId = ?1")?;
    let copies: Vec<(String, String)> =
        stmt.query_map([media_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let Some((_, detached_path)) = copies.iter().find(|(id, _)| id == copy_id).cloned() else {
        return Err(BulkError::Source(404, "copy_not_found".into()));
    };
    if copies.len() <= 1 {
        return Err(BulkError::Source(409, "last_copy".into()));
    }
    conn.execute("DELETE FROM mediaCopyPreferences WHERE mediaId = ?1 AND copyId = ?2", params![media_id, copy_id])?;
    if canonical_copy_path(&card_path) == detached_path {
        if let Some((_, other)) = copies.iter().find(|(id, _)| id != copy_id) {
            conn.execute("UPDATE media SET path = ?1 WHERE id = ?2", params![other, media_id])?;
        }
    }
    let cloud = parse_cloud_media_path(&detached_path);
    let nas = parse_nas_media_path(&detached_path);
    let drive = parse_drive_media_path(&detached_path);
    if nas.is_some() || drive.is_some() || cloud.is_some() {
        let connection = cloud
            .as_ref()
            .map(|c| c.0.clone())
            .or_else(|| nas.as_ref().map(|n| n.0.clone()))
            .unwrap_or_else(|| DEFAULT_DRIVE_CONNECTION_ID.to_string());
        let resource = cloud
            .as_ref()
            .map(|c| c.1.clone())
            .or_else(|| nas.as_ref().map(|n| n.1.clone()))
            .or(drive)
            .unwrap_or_default();
        conn.execute(
            "DELETE FROM mediaLocations WHERE mediaId = ?1 AND connectionId = ?2 AND resourceKey = ?3",
            params![media_id, connection, resource],
        )?;
    }
    conn.execute("DELETE FROM verifiedMediaCopies WHERE mediaId = ?1 AND id = ?2", params![media_id, copy_id])?;
    Ok(())
}

fn apply_detach(conn: &mut Connection, q: &DetachQuery) -> Result<Value, BulkError> {
    let (items, _) = plan(conn, q)?;
    let total: i64 = items.iter().map(|i| i.detach.len() as i64).sum();
    if total != q.expected_copies {
        return Err(BulkError::Source(409, "plan_changed".into()));
    }
    let (mut cards, mut copies) = (0i64, 0i64);
    let mut failed = Vec::new();
    for item in &items {
        let res = (|| -> Result<(), BulkError> {
            let tx = conn.transaction()?;
            for (copy_id, _, _) in &item.detach {
                detach_media_copy(&tx, item.media_id, copy_id)?;
            }
            tx.commit()?;
            Ok(())
        })();
        match res {
            Ok(()) => {
                cards += 1;
                copies += item.detach.len() as i64;
            }
            Err(e) => {
                let code = match e {
                    BulkError::Source(_, code) => code,
                    BulkError::Other(_) => "copy_operation_failed".into(),
                };
                failed.push(json!({ "mediaId": item.media_id, "code": code }));
            }
        }
    }
    Ok(json!({ "cards": cards, "copies": copies, "failed": failed }))
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// POST /api/Media/copies-bulk/detach/preview
pub async fn preview(Query(q): Query<Query_>, body: Bytes) -> Response {
    let query = match validate(&parse_body(&body), false) {
        Ok(v) => v,
        Err(i) => return http::send_validation_error(i),
    };
    let path = q.get("path").cloned().unwrap_or_default();
    let fallback = "Unable to preview copy detachment";
    let res = tokio::task::spawn_blocking(move || -> Result<Value, BulkError> {
        let conn = db::open_rw(&path).map_err(|e| BulkError::Other(e.to_string()))?;
        let (items, skipped) = plan(&conn, &query)?;
        let total_copies: usize = items.iter().map(|i| i.detach.len()).sum();
        let cards: Vec<Value> = items.iter().take(DETACH_PREVIEW_LIMIT).map(item_json).collect();
        Ok(json!({
            "cards": cards,
            "limit": DETACH_PREVIEW_LIMIT,
            "totalCards": items.len(),
            "totalCopies": total_copies,
            "skippedAllMatch": skipped,
        }))
    })
    .await;
    match res {
        Ok(Ok(v)) => http::send_ok(&v),
        Ok(Err(e)) => send_error(e, fallback),
        Err(e) => send_error(BulkError::Other(e.to_string()), fallback),
    }
}

/// POST /api/Media/copies-bulk/detach/apply
pub async fn apply(Query(q): Query<Query_>, body: Bytes) -> Response {
    let query = match validate(&parse_body(&body), true) {
        Ok(v) => v,
        Err(i) => return http::send_validation_error(i),
    };
    let path = q.get("path").cloned().unwrap_or_default();
    let fallback = "Unable to detach copies";
    let res = tokio::task::spawn_blocking(move || -> Result<Value, BulkError> {
        let mut conn = db::open_rw(&path).map_err(|e| BulkError::Other(e.to_string()))?;
        apply_detach(&mut conn, &query)
    })
    .await;
    match res {
        Ok(Ok(v)) => http::send_ok(&v),
        Ok(Err(e)) => send_error(e, fallback),
        Err(e) => send_error(BulkError::Other(e.to_string()), fallback),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_boundary() {
        assert!(path_under_prefix("/a/b/c.mp4", "/a/b"));
        assert!(path_under_prefix("/a/b/c.mp4", "/a/b/"));
        assert!(!path_under_prefix("/a/bc/d.mp4", "/a/b"));
        assert!(path_under_prefix("D:\\Media\\x.mp4", "d:/media"));
        assert!(!path_under_prefix("/A/b/x.mp4", "/a/b"));
        assert!(!path_under_prefix("/a/b/x.mp4", "  /  "));
    }

    fn issue(path: &str, message: &str) -> (String, String) {
        (path.to_string(), message.to_string())
    }

    const REFINE: &str = "prefix or allExceptPrimary with mediaIds is required";

    #[test]
    fn validation_shapes() {
        let e = validate(&json!({}), true).unwrap_err();
        assert_eq!(e, vec![issue("(root)", REFINE), issue("expectedCopies", "Required")]);
        let e = validate(&json!({"prefix": "  ", "expectedCopies": -1.5}), true).unwrap_err();
        assert_eq!(e.len(), 3);
        let ok = validate(&json!({"prefix": " /x ", "onlyUnavailable": true}), false).unwrap();
        assert_eq!(ok.prefix, "/x");
        assert!(ok.only_unavailable);
        // allExceptPrimary needs mediaIds (even an empty list), not a prefix.
        let e = validate(&json!({"allExceptPrimary": true, "prefix": "/x"}), false).unwrap_err();
        assert_eq!(e, vec![issue("(root)", REFINE)]);
        let ok = validate(&json!({"allExceptPrimary": true, "mediaIds": [3, 4]}), false).unwrap();
        assert_eq!(ok.media_ids, Some(vec![3, 4]));
        assert!(validate(&json!({"allExceptPrimary": true, "mediaIds": []}), false).is_ok());
        // A type error aborts the object, so the refinement does not run.
        let e = validate(&json!({"mediaIds": ["1"]}), false).unwrap_err();
        assert_eq!(e, vec![issue("mediaIds.0", "Expected number, received string")]);
        // A constraint failure only dirties it: the refinement still reports.
        let e = validate(&json!({"mediaIds": [0, 1.5]}), false).unwrap_err();
        assert_eq!(
            e,
            vec![
                issue("mediaIds.0", "Number must be greater than 0"),
                issue("mediaIds.1", "Expected integer, received float"),
                issue("(root)", REFINE),
            ]
        );
        let e = validate(&json!([]), true).unwrap_err();
        assert_eq!(e.len(), 2);
    }

    fn copies_db() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE media (id INTEGER PRIMARY KEY, name TEXT, path TEXT, deletedAt TEXT);
             CREATE TABLE verifiedMediaCopies (id TEXT, mediaId INTEGER, path TEXT, availability TEXT);
             CREATE TABLE mediaCopyPreferences (mediaId INTEGER PRIMARY KEY, copyId TEXT);
             INSERT INTO media VALUES (1, 'one', '/b/one.mp4', NULL), (2, 'two', '/z/two.mp4', NULL), (3, 'three', '/a/3.mp4', NULL);
             INSERT INTO verifiedMediaCopies VALUES
               ('c1a', 1, '/a/one.mp4', 'available'), ('c1b', 1, '/b/one.mp4', 'available'), ('c1c', 1, '/c/one.mp4', 'unavailable'),
               ('c2a', 2, '/a/two.mp4', 'available'), ('c2b', 2, '/b/two.mp4', 'available'),
               ('c3a', 3, '/a/3.mp4', 'available'), ('c3b', 3, '/b/3.mp4', 'available');
             INSERT INTO mediaCopyPreferences VALUES (2, 'c2b');",
        )
        .unwrap();
        c
    }

    fn detached(items: &[PlanItem]) -> Vec<(i64, Vec<String>)> {
        items.iter().map(|i| (i.media_id, i.detach.iter().map(|d| d.0.clone()).collect())).collect()
    }

    #[test]
    fn all_except_primary_keeps_preferred_then_card_path_then_first() {
        let c = copies_db();
        let q = validate(&json!({"allExceptPrimary": true, "mediaIds": [1, 2]}), false).unwrap();
        let (items, skipped) = plan(&c, &q).unwrap();
        // Card 1 keeps its own path (c1b), card 2 its preferred copy (c2b); card 3 is out of scope.
        assert_eq!(
            detached(&items),
            vec![(1, vec!["c1a".to_string(), "c1c".to_string()]), (2, vec!["c2a".to_string()])]
        );
        assert_eq!(skipped, 0);
        let q = validate(&json!({"allExceptPrimary": true, "mediaIds": [1], "onlyUnavailable": true}), false).unwrap();
        assert_eq!(detached(&plan(&c, &q).unwrap().0), vec![(1, vec!["c1c".to_string()])]);
        // No preference and no copy at the card path: the first copy stays.
        c.execute("UPDATE media SET path = '/elsewhere.mp4' WHERE id = 3", []).unwrap();
        let q = validate(&json!({"allExceptPrimary": true, "mediaIds": [3]}), false).unwrap();
        assert_eq!(detached(&plan(&c, &q).unwrap().0), vec![(3, vec!["c3b".to_string()])]);
    }

    #[test]
    fn prefix_mode_can_be_scoped_to_media_ids() {
        let c = copies_db();
        let q = validate(&json!({"prefix": "/a"}), false).unwrap();
        assert_eq!(detached(&plan(&c, &q).unwrap().0).len(), 3);
        let q = validate(&json!({"prefix": "/a", "mediaIds": [2]}), false).unwrap();
        assert_eq!(detached(&plan(&c, &q).unwrap().0), vec![(2, vec!["c2a".to_string()])]);
    }

    #[test]
    fn cloud_and_drive_paths() {
        let id = "0123abcd-0000-4000-8000-0123456789ab";
        assert_eq!(parse_cloud_media_path(&format!("onedrive://{id}/a%20b")), Some((id.to_string(), "a b".to_string())));
        assert_eq!(parse_cloud_media_path(&format!("OneDrive://{id}/a")), None);
        assert_eq!(parse_drive_media_path("gdrive://abc_-1"), Some("abc_-1".to_string()));
        assert_eq!(parse_drive_media_path("gdrive://a/b"), None);
    }
}
