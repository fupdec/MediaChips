//! Media routes added in v3.2 — port of part of `api/routes/Media.routes.ts`:
//!
//!   POST /api/Media/copy-paths              verified copy paths per card
//!   POST /api/Media/selection-stats         getSelectionStats
//!   GET  /api/Media/duplicateGroupsProgress duplicateGroupsProgress
//!   GET  /api/Media/catalogSources          listCatalogSources
//!   GET  /api/Media/{id}/subtitles          MediaSubtitles.list
//!   GET  /api/Media/{id}/subtitles/{name}   MediaSubtitles.read
//!   POST /api/Media/deleteMany              deleteMany
//!   POST /api/Media/deleteJob/start|status|stop|resume  server-side bulk delete job
//!
//! The bulk job mirrors `api/services/bulkJobs.ts`: unique ids processed in
//! batches of 500 on a background thread, stoppable between batches, resumable
//! (failed ids retried), and an identical running job is returned instead of
//! duplicated. Finished jobs are kept for 30 minutes.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::controllers::join_common::Issues;
use crate::db;
use crate::http;
use crate::repositories::media as repo;
use crate::services::{locale_collate, media_trash, web_video};
use crate::validation::{js_string_to_number, order_like_js_object, type_name};

type Query_ = HashMap<String, String>;

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

fn db_path(q: &Query_) -> String {
    q.get("path").cloned().unwrap_or_default()
}

fn lib_dir(db_path: &str) -> std::path::PathBuf {
    std::path::Path::new(db_path).parent().map(|p| p.to_path_buf()).unwrap_or_default()
}

fn confirmed(q: &Query_) -> bool {
    q.get("confirm").map(String::as_str) == Some("1")
}

fn root_object(body: Value) -> Result<Map<String, Value>, Issues> {
    match body {
        Value::Object(m) => Ok(m),
        Value::Null => Ok(Map::new()),
        other => Err(vec![("(root)".into(), format!("Expected object, received {}", type_name(&other)))]),
    }
}

/// `z.array(z.number().int().positive())` with optional min/max. Returns
/// `(ids, aborted)`; issues are appended in zod order (length checks first).
fn int_positive_array(
    key: &str,
    v: Option<&Value>,
    min: Option<usize>,
    max: Option<usize>,
    issues: &mut Issues,
) -> (Vec<i64>, bool) {
    let arr = match v {
        None => {
            issues.push((key.into(), "Required".into()));
            return (Vec::new(), true);
        }
        Some(Value::Array(a)) => a,
        Some(other) => {
            issues.push((key.into(), format!("Expected array, received {}", type_name(other))));
            return (Vec::new(), true);
        }
    };
    let mut aborted = false;
    if let Some(m) = min {
        if arr.len() < m {
            issues.push((key.into(), format!("Array must contain at least {m} element(s)")));
        }
    }
    if let Some(m) = max {
        if arr.len() > m {
            issues.push((key.into(), format!("Array must contain at most {m} element(s)")));
        }
    }
    let mut ids = Vec::new();
    for (i, el) in arr.iter().enumerate() {
        match el {
            Value::Number(n) => {
                let f = n.as_f64().unwrap_or(f64::NAN);
                if f.fract() != 0.0 {
                    issues.push((format!("{key}.{i}"), "Expected integer, received float".into()));
                }
                if f <= 0.0 {
                    issues.push((format!("{key}.{i}"), "Number must be greater than 0".into()));
                }
                ids.push(f as i64);
            }
            other => {
                issues.push((format!("{key}.{i}"), format!("Expected number, received {}", type_name(other))));
                aborted = true;
            }
        }
    }
    (ids, aborted)
}

fn dedupe(ids: &[i64]) -> Vec<i64> {
    let mut seen = HashSet::new();
    ids.iter().copied().filter(|id| seen.insert(*id)).collect()
}

// --- catalogSources ---------------------------------------------------------

/// GET /api/Media/catalogSources — `listCatalogSources(db)`.
pub async fn catalog_sources(Query(q): Query<Query_>) -> Response {
    let conn = match db::open_rw(db_path(&q)) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let rows: rusqlite::Result<Vec<Value>> = (|| {
        let mut stmt = conn.prepare(
            "SELECT id, CASE WHEN json_valid(config) THEN json_extract(config, '$.name') END AS name \
             FROM sourceConnections ORDER BY id",
        )?;
        let mapped = stmt.query_map([], |r| {
            let id: rusqlite::types::Value = r.get(0)?;
            let name: rusqlite::types::Value = r.get(1)?;
            Ok((id, name))
        })?;
        let mut out = Vec::new();
        for row in mapped {
            let (id, name) = row?;
            let id_s = sql_to_js_string(&id);
            let name_s = if sql_truthy(&name) { sql_to_js_string(&name) } else { id_s.clone() };
            out.push(json!({ "value": format!("connection:{id_s}"), "name": name_s }));
        }
        Ok(out)
    })();
    match rows {
        Ok(v) => http::send_json(StatusCode::OK, &Value::Array(v)),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

fn sql_truthy(v: &rusqlite::types::Value) -> bool {
    use rusqlite::types::Value as S;
    match v {
        S::Null => false,
        S::Integer(i) => *i != 0,
        S::Real(f) => *f != 0.0 && !f.is_nan(),
        S::Text(t) => !t.is_empty(),
        S::Blob(_) => true,
    }
}

fn sql_to_js_string(v: &rusqlite::types::Value) -> String {
    use rusqlite::types::Value as S;
    match v {
        S::Null => "null".into(),
        S::Integer(i) => i.to_string(),
        S::Real(f) => crate::validation::js_number_to_string(*f),
        S::Text(t) => t.clone(),
        S::Blob(_) => "[object Uint8Array]".into(),
    }
}

// --- copy-paths -------------------------------------------------------------

/// POST /api/Media/copy-paths — `{ids: int positive [1..100]}` -> `{paths: {id: [path]}}`.
pub async fn copy_paths(Query(q): Query<Query_>, body: Bytes) -> Response {
    let obj = match root_object(parse_body(&body)) {
        Ok(o) => o,
        Err(i) => return http::send_validation_error(i),
    };
    let mut issues = Issues::new();
    let (ids, _) = int_positive_array("ids", obj.get("ids"), Some(1), Some(100), &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let ids = dedupe(&ids);
    let conn = match db::open_rw(db_path(&q)) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let mut paths: Map<String, Value> = Map::new();
    for id in &ids {
        paths.insert(id.to_string(), Value::Array(Vec::new()));
    }
    let placeholders = vec!["?"; ids.len()].join(",");
    let sql = format!("SELECT mediaId, path FROM verifiedMediaCopies WHERE mediaId IN ({placeholders})");
    let res: rusqlite::Result<()> = (|| {
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(ids.iter()), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (mid, p) = row?;
            if let Some(Value::Array(a)) = paths.get_mut(&mid.to_string()) {
                a.push(Value::String(p));
            }
        }
        Ok(())
    })();
    if let Err(e) = res {
        return http::send_server_error(e.to_string());
    }
    let mut resp = http::send_ok(&json!({ "paths": Value::Object(order_like_js_object(paths)) }));
    resp.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

// --- selection-stats --------------------------------------------------------

/// `getMediaSelectionStats(db, ids)`.
fn media_selection_stats(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Value> {
    let unique = dedupe(ids);
    let (mut count, mut filesize, mut unknown) = (0i64, 0f64, 0i64);
    let mut multi_copy_cards = 0i64;
    let mut prefixes: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for batch in unique.chunks(500) {
        let placeholders = vec!["?"; batch.len()].join(",");
        let sql = format!(
            "SELECT COUNT(*), COALESCE(SUM(filesize), 0), \
             COALESCE(SUM(CASE WHEN filesize IS NULL THEN 1 ELSE 0 END), 0) \
             FROM media WHERE id IN ({placeholders})"
        );
        let (c, f, u): (i64, f64, i64) = conn.query_row(&sql, rusqlite::params_from_iter(batch.iter()), |r| {
            Ok((r.get(0)?, r.get::<_, f64>(1)?, r.get(2)?))
        })?;
        count += c;
        filesize += f;
        unknown += u;
        // Trashing a card takes every linked copy with it, so the confirmation must say when there is more than one.
        let sql = format!(
            "SELECT mediaId, path FROM verifiedMediaCopies \
             WHERE mediaId IN ({placeholders}) \
               AND mediaId IN (SELECT mediaId FROM verifiedMediaCopies GROUP BY mediaId HAVING COUNT(*) > 1)"
        );
        let mut stmt = conn.prepare(&sql)?;
        let copies: Vec<(i64, Option<String>)> = stmt
            .query_map(rusqlite::params_from_iter(batch.iter()), |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let cards: std::collections::HashSet<i64> = copies.iter().map(|(id, _)| *id).collect();
        multi_copy_cards += cards.len() as i64;
        for (_, path) in &copies {
            if let Some(prefix) = remote_copy_source_prefix(path.as_deref().unwrap_or("")) {
                prefixes.insert(prefix);
            }
        }
    }
    // `multiCopyCards` = selected cards with several file copies; `multiCopyRemotePrefixes` = remote sources among them.
    Ok(json!({
        "count": count,
        "filesize": js_number_value(filesize),
        "missing": unique.len() as i64 - count,
        "unknownSize": unknown,
        "multiCopyCards": multi_copy_cards,
        "multiCopyRemotePrefixes": prefixes.into_iter().collect::<Vec<_>>(),
    }))
}

/// `remoteCopySourcePrefix(path)` (shared/mediaCopiesBulk.ts): the detach prefix
/// covering every copy of the same remote source — one NAS/OneDrive/Dropbox
/// connection, or Google Drive as a whole. Local paths have none.
pub(crate) fn remote_copy_source_prefix(path: &str) -> Option<String> {
    if path.starts_with("gdrive://") {
        return Some("gdrive://".into());
    }
    // `/^(nas|onedrive|dropbox):\/\/([^/]+)\//`
    for scheme in ["nas", "onedrive", "dropbox"] {
        if let Some(rest) = path.strip_prefix(scheme).and_then(|r| r.strip_prefix("://")) {
            let slash = rest.find('/')?;
            if slash == 0 {
                return None;
            }
            return Some(format!("{scheme}://{}", &rest[..slash]));
        }
    }
    None
}

fn js_number_value(f: f64) -> Value {
    if f.fract() == 0.0 && f.abs() < 9.007_199_254_740_992e15 {
        Value::from(f as i64)
    } else {
        Value::from(f)
    }
}

#[derive(Debug)]
enum StatsScope {
    Ids(Vec<i64>),
    Filter(Map<String, Value>),
}

/// `z.union([{ids: int positive max 5000}, {filter: MediaIdsRequestSchema}])`.
/// A valid first option wins (and strips `filter`); a dirty option's issues are
/// reported; otherwise the union fails with a root "Invalid input".
fn validate_selection_stats(body: Value) -> Result<StatsScope, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        Value::Null => Map::new(),
        _ => return Err(vec![("(root)".into(), "Invalid input".into())]),
    };
    let mut issues = Issues::new();
    let (ids, aborted) = int_positive_array("ids", obj.get("ids"), None, Some(5000), &mut issues);
    if issues.is_empty() {
        return Ok(StatsScope::Ids(ids));
    }
    if !aborted && obj.get("ids").is_some_and(Value::is_array) {
        return Err(issues);
    }
    match obj.get("filter") {
        Some(Value::Object(f)) => Ok(StatsScope::Filter(f.clone())),
        _ => Err(vec![("(root)".into(), "Invalid input".into())]),
    }
}

/// POST /api/Media/selection-stats
pub async fn selection_stats(Query(q): Query<Query_>, body: Bytes) -> Response {
    let scope = match validate_selection_stats(parse_body(&body)) {
        Ok(s) => s,
        Err(i) => return http::send_validation_error(i),
    };
    let conn = match db::open_rw(db_path(&q)) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let ids = match scope {
        StatsScope::Ids(ids) => ids,
        StatsScope::Filter(f) => {
            let get = |k: &str| f.get(k).cloned().unwrap_or(Value::Null);
            let dup_by = match f.get("duplicates_by") {
                Some(Value::String(s)) if !s.is_empty() => Value::String(s.clone()),
                _ => Value::String("filesize".into()),
            };
            let join = if f.get("filtersJoin") == Some(&Value::String("or".into())) { "or" } else { "and" };
            let options = json!({
                "mediaTypeId": get("mediaTypeId"),
                "filters": get("filters"),
                "filtersJoin": join,
                "sortBy": get("sortBy"),
                "direction": get("direction"),
                "find_duplicates": get("find_duplicates"),
                "duplicates_by": dup_by,
                "skipTotals": true,
            });
            match crate::services::media_items_loader::load_filtered_media_ids(&conn, &options) {
                Ok(r) => r
                    .get("ids")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(|v| v.as_f64().map(|f| f as i64)).collect())
                    .unwrap_or_default(),
                Err(e) => return http::send_server_error(e),
            }
        }
    };
    match media_selection_stats(&conn, &ids) {
        Ok(v) => http::send_ok(&v),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

// --- duplicateGroupsProgress ------------------------------------------------

struct ProgressEntry {
    progress: Value,
    touched: Instant,
}

fn progress_store() -> &'static Mutex<HashMap<String, ProgressEntry>> {
    static STORE: OnceLock<Mutex<HashMap<String, ProgressEntry>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `reportDuplicateSearchProgress(id, {phase, done, total})` — for the
/// similarity duplicate search.
pub(crate) fn report_duplicate_search_progress(id: &str, phase: &str, done: u64, total: u64) {
    if id.is_empty() {
        return;
    }
    let now = Instant::now();
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let mut store = progress_store().lock().unwrap_or_else(|e| e.into_inner());
    store.retain(|_, e| now.duration_since(e.touched) <= Duration::from_secs(600));
    let started = store
        .get(id)
        .and_then(|e| e.progress.get("startedAt").cloned())
        .unwrap_or(Value::from(now_ms));
    store.insert(
        id.to_string(),
        ProgressEntry {
            progress: json!({ "phase": phase, "done": done, "total": total, "startedAt": started, "updatedAt": now_ms }),
            touched: now,
        },
    );
}

pub(crate) fn clear_duplicate_search_progress(id: &str) {
    if !id.is_empty() {
        progress_store().lock().unwrap_or_else(|e| e.into_inner()).remove(id);
    }
}

/// GET /api/Media/duplicateGroupsProgress?id=
pub async fn duplicate_groups_progress(Query(q): Query<Query_>) -> Response {
    let id = q.get("id").cloned().unwrap_or_default();
    let progress = if id.is_empty() {
        Value::Null
    } else {
        progress_store()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)
            .map(|e| e.progress.clone())
            .unwrap_or(Value::Null)
    };
    http::send_ok(&json!({ "progress": progress }))
}

// --- subtitles --------------------------------------------------------------

const MAX_SUBTITLE_TRACKS: usize = 20;
const MAX_SUBTITLE_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Clone)]
struct SubtitleTrack {
    name: String,
    label: String,
    format: &'static str,
}

impl SubtitleTrack {
    fn to_json(&self) -> Value {
        json!({ "name": self.name, "label": self.label, "format": self.format })
    }
}

/// `matchSubtitleFileName(videoBaseName, fileName)` (`shared/subtitles.ts`).
fn match_subtitle_file_name(video_base: &str, file_name: &str) -> Option<SubtitleTrack> {
    let dot = file_name.rfind('.')?;
    if dot == 0 {
        return None;
    }
    let format = match file_name[dot..].to_lowercase().as_str() {
        ".srt" => "srt",
        ".vtt" => "vtt",
        _ => return None,
    };
    let stem = &file_name[..dot];
    let base = video_base.to_lowercase();
    let lower_stem = stem.to_lowercase();
    if lower_stem == base {
        return Some(SubtitleTrack { name: file_name.into(), label: String::new(), format });
    }
    if lower_stem.starts_with(&format!("{base}.")) {
        // `stem.slice(videoBaseName.length + 1)` in UTF-16 units.
        let units: Vec<u16> = stem.encode_utf16().collect();
        let skip = video_base.encode_utf16().count() + 1;
        let label = String::from_utf16_lossy(units.get(skip..).unwrap_or(&[]));
        return Some(SubtitleTrack { name: file_name.into(), label, format });
    }
    None
}

fn sort_subtitle_tracks(tracks: &mut [SubtitleTrack]) {
    tracks.sort_by(|a, b| {
        let (ae, be) = (a.label.is_empty(), b.label.is_empty());
        if ae != be {
            return if ae { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater };
        }
        locale_collate::locale_compare(&a.label, &b.label).then_with(|| locale_collate::locale_compare(&a.name, &b.name))
    });
}

fn list_subtitle_tracks(media_file: &str) -> Vec<SubtitleTrack> {
    let p = std::path::Path::new(media_file);
    let dir = p.parent().map(|d| d.to_path_buf()).unwrap_or_else(|| ".".into());
    let base = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(_) => return Vec::new(),
    };
    let mut tracks: Vec<SubtitleTrack> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| match_subtitle_file_name(&base, &e.file_name().to_string_lossy()))
        .collect();
    sort_subtitle_tracks(&mut tracks);
    tracks.truncate(MAX_SUBTITLE_TRACKS);
    tracks
}

const CP1251_HIGH: [u16; 128] = [
    0x0402, 0x0403, 0x201A, 0x0453, 0x201E, 0x2026, 0x2020, 0x2021, 0x20AC, 0x2030, 0x0409, 0x2039, 0x040A, 0x040C,
    0x040B, 0x040F, 0x0452, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x0098, 0x2122, 0x0459, 0x203A,
    0x045A, 0x045C, 0x045B, 0x045F, 0x00A0, 0x040E, 0x045E, 0x0408, 0x00A4, 0x0490, 0x00A6, 0x00A7, 0x0401, 0x00A9,
    0x0404, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x0407, 0x00B0, 0x00B1, 0x0406, 0x0456, 0x0491, 0x00B5, 0x00B6, 0x00B7,
    0x0451, 0x2116, 0x0454, 0x00BB, 0x0458, 0x0405, 0x0455, 0x0457, 0x0410, 0x0411, 0x0412, 0x0413, 0x0414, 0x0415,
    0x0416, 0x0417, 0x0418, 0x0419, 0x041A, 0x041B, 0x041C, 0x041D, 0x041E, 0x041F, 0x0420, 0x0421, 0x0422, 0x0423,
    0x0424, 0x0425, 0x0426, 0x0427, 0x0428, 0x0429, 0x042A, 0x042B, 0x042C, 0x042D, 0x042E, 0x042F, 0x0430, 0x0431,
    0x0432, 0x0433, 0x0434, 0x0435, 0x0436, 0x0437, 0x0438, 0x0439, 0x043A, 0x043B, 0x043C, 0x043D, 0x043E, 0x043F,
    0x0440, 0x0441, 0x0442, 0x0443, 0x0444, 0x0445, 0x0446, 0x0447, 0x0448, 0x0449, 0x044A, 0x044B, 0x044C, 0x044D,
    0x044E, 0x044F,
];

const CP1252_80_9F: [u16; 32] = [
    0x20AC, 0x0081, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x008D,
    0x017D, 0x008F, 0x0090, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A,
    0x0153, 0x009D, 0x017E, 0x0178,
];

fn looks_like_cyrillic_legacy(buf: &[u8]) -> bool {
    let (mut high, mut ascii) = (0usize, 0usize);
    for &b in buf {
        if b >= 0x80 {
            high += 1;
        } else if b.is_ascii_alphabetic() {
            ascii += 1;
        }
    }
    high + ascii > 0 && high as f64 / (high + ascii) as f64 >= 0.3
}

/// `decodeSubtitleBuffer(buffer)`: UTF-8 (BOM optional), UTF-16 with BOM,
/// otherwise windows-1251/1252 (WHATWG mappings).
fn decode_subtitle_buffer(buf: &[u8]) -> String {
    if buf.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&buf[3..]).into_owned();
    }
    if buf.starts_with(&[0xFF, 0xFE]) || buf.starts_with(&[0xFE, 0xFF]) {
        let le = buf[0] == 0xFF;
        let units: Vec<u16> = buf[2..]
            .chunks(2)
            .map(|c| {
                if c.len() < 2 {
                    0xFFFD
                } else if le {
                    u16::from_le_bytes([c[0], c[1]])
                } else {
                    u16::from_be_bytes([c[0], c[1]])
                }
            })
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Ok(s) = std::str::from_utf8(buf) {
        // TextDecoder('utf-8') strips a leading BOM; none is present here.
        return s.to_string();
    }
    let cyrillic = looks_like_cyrillic_legacy(buf);
    buf.iter()
        .map(|&b| {
            let cp = if b < 0x80 {
                b as u16
            } else if cyrillic {
                CP1251_HIGH[(b - 0x80) as usize]
            } else if b < 0xA0 {
                CP1252_80_9F[(b - 0x80) as usize]
            } else {
                b as u16
            };
            char::from_u32(cp as u32).unwrap_or('\u{FFFD}')
        })
        .collect()
}

pub(crate) fn is_remote_media_path(p: &str) -> bool {
    let lower = p.to_ascii_lowercase();
    ["nas://", "gdrive://", "onedrive://", "dropbox://"].iter().any(|s| lower.starts_with(s))
        || web_video::is_web_video_path(p)
}

/// `localVideoPath(req)`: Err(response) for a bad id / missing media.
fn local_video_path(conn: &Connection, id: &str) -> Result<Option<String>, Response> {
    let n = js_string_to_number(id).unwrap_or(f64::NAN);
    if !(n.is_finite() && n.fract() == 0.0 && n > 0.0) {
        return Err(http::send_bad_request("Invalid media id"));
    }
    let row = repo::find_by_id(conn, n as i64).map_err(|e| http::send_server_error(e.to_string()))?;
    let row = match row {
        Some(r) if !truthy(r.get("deletedAt")) => r,
        _ => return Err(http::send_not_found("Media not found")),
    };
    let path = row.get("path").and_then(Value::as_str).unwrap_or("");
    if path.is_empty() || is_remote_media_path(path) {
        return Ok(None);
    }
    Ok(crate::services::oshash_backfill::resolve_existing_path(path))
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(_) => true,
    }
}

/// GET /api/Media/{id}/subtitles
pub async fn subtitles_list(AxPath(id): AxPath<String>, Query(q): Query<Query_>) -> Response {
    let conn = match db::open_rw(db_path(&q)) {
        Ok(c) => c,
        Err(_) => return http::send_server_error("Unable to list subtitles"),
    };
    match local_video_path(&conn, &id) {
        Err(r) => r,
        Ok(p) => {
            let tracks: Vec<Value> = p.map(|p| list_subtitle_tracks(&p)).unwrap_or_default().iter().map(SubtitleTrack::to_json).collect();
            http::send_ok(&json!({ "tracks": tracks }))
        }
    }
}

/// GET /api/Media/{id}/subtitles/{name}
pub async fn subtitles_read(AxPath((id, name)): AxPath<(String, String)>, Query(q): Query<Query_>) -> Response {
    let len = name.encode_utf16().count();
    if len == 0 || len > 255 {
        return http::send_bad_request("Invalid subtitle name");
    }
    let conn = match db::open_rw(db_path(&q)) {
        Ok(c) => c,
        Err(_) => return http::send_server_error("Unable to read subtitles"),
    };
    let video = match local_video_path(&conn, &id) {
        Err(r) => return r,
        Ok(v) => v,
    };
    let not_found = || http::send_not_found("Subtitle not found");
    let video = match video {
        Some(v) => v,
        None => return not_found(),
    };
    // `path.basename(name) !== name` (win32 basename splits on both separators).
    if name.contains('/') || name.contains('\\') {
        return not_found();
    }
    let track = match list_subtitle_tracks(&video).into_iter().find(|t| t.name == name) {
        Some(t) => t,
        None => return not_found(),
    };
    let file = std::path::Path::new(&video).parent().map(|d| d.join(&track.name)).unwrap_or_default();
    let info = match std::fs::symlink_metadata(&file) {
        Ok(i) => i,
        Err(_) => return http::send_server_error("Unable to read subtitles"),
    };
    if !info.is_file() {
        return not_found();
    }
    if info.len() > MAX_SUBTITLE_BYTES {
        return http::send_json(StatusCode::PAYLOAD_TOO_LARGE, &json!({ "message": "Subtitle file is too large" }));
    }
    match std::fs::read(&file) {
        Ok(bytes) => http::send_ok(&json!({
            "name": track.name,
            "format": track.format,
            "text": decode_subtitle_buffer(&bytes),
        })),
        Err(_) => http::send_server_error("Unable to read subtitles"),
    }
}

// --- deleteMany / deleteJob --------------------------------------------------

/// `MediaDeleteManyRequestSchema` / `MediaDeleteJobRequestSchema` →
/// `(raw ids, permanent, with_file)`.
fn validate_delete_ids(body: Value, max: usize) -> Result<(Vec<Value>, bool, bool), Issues> {
    let obj = root_object(body)?;
    let mut issues = Issues::new();
    let mut ids = Vec::new();
    match obj.get("ids") {
        None => issues.push(("ids".into(), "Required".into())),
        Some(Value::Array(a)) => {
            if a.is_empty() {
                issues.push(("ids".into(), "Array must contain at least 1 element(s)".into()));
            }
            if a.len() > max {
                issues.push(("ids".into(), format!("Array must contain at most {max} element(s)")));
            }
            for (i, el) in a.iter().enumerate() {
                if !matches!(el, Value::Number(_) | Value::String(_)) {
                    issues.push((format!("ids.{i}"), "Invalid input".into()));
                }
            }
            ids = a.clone();
        }
        Some(other) => issues.push(("ids".into(), format!("Expected array, received {}", type_name(other)))),
    }
    let mut flags = [false, false];
    for (i, key) in ["with_file", "permanent"].iter().enumerate() {
        match obj.get(*key) {
            None => {}
            Some(Value::Bool(b)) => flags[i] = *b,
            Some(other) => issues.push(((*key).into(), format!("Expected boolean, received {}", type_name(other)))),
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok((ids, flags[1], flags[0]))
}

/// `normalizeBulkIds(ids)`: `Number(id)`, integer and > 0, unique, in order.
fn normalize_bulk_ids(ids: &[Value]) -> Vec<i64> {
    let nums = ids.iter().filter_map(|v| {
        let f = match v {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => js_string_to_number(s),
            Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Value::Null => Some(0.0),
            _ => None,
        }?;
        (f.is_finite() && f.fract() == 0.0 && f > 0.0).then_some(f as i64)
    });
    let v: Vec<i64> = nums.collect();
    dedupe(&v)
}

struct ChunkResult {
    deleted: Vec<i64>,
    missing: Vec<i64>,
    failed: Vec<i64>,
    soft: bool,
}

/// `deleteMediaChunk(ids, {permanent, withFile})`.
fn delete_media_chunk(db_path: &str, ids: &[i64], permanent: bool, with_file: bool) -> rusqlite::Result<ChunkResult> {
    let mut conn = db::open_rw(db_path)?;
    let mut res = ChunkResult { deleted: Vec::new(), missing: Vec::new(), failed: Vec::new(), soft: !permanent };
    if !permanent {
        let tx = conn.transaction()?;
        for &id in ids {
            if id <= 0 {
                continue;
            }
            if media_trash::soft_delete_media(&tx, id, with_file)? {
                res.deleted.push(id);
            } else {
                res.missing.push(id);
            }
        }
        tx.commit()?;
        return Ok(res);
    }
    let dir = lib_dir(db_path);
    let mut body = Map::new();
    body.insert("with_file".into(), Value::Bool(with_file));
    for &id in ids {
        body.insert("id".into(), Value::from(id));
        let outcome = (|| -> rusqlite::Result<Option<Vec<i64>>> {
            match repo::find_by_id(&conn, id)? {
                None => Ok(None),
                Some(media) => Ok(Some(crate::controllers::media::hard_delete_targets(&conn, &dir, &[media], &body)?)),
            }
        })();
        match outcome {
            Ok(None) => res.missing.push(id),
            Ok(Some(d)) => res.deleted.extend(d),
            Err(e) => {
                eprintln!("Failed to delete media {id}: {e}");
                res.failed.push(id);
            }
        }
    }
    Ok(res)
}

/// POST /api/Media/deleteMany
pub async fn delete_many(Query(q): Query<Query_>, body: Bytes) -> Response {
    if !confirmed(&q) {
        return http::send_confirm_required("delete media");
    }
    let (ids, permanent, with_file) = match validate_delete_ids(parse_body(&body), 1000) {
        Ok(v) => v,
        Err(i) => return http::send_validation_error(i),
    };
    let ids = normalize_bulk_ids(&ids);
    let path = db_path(&q);
    let res = tokio::task::spawn_blocking(move || delete_media_chunk(&path, &ids, permanent, with_file)).await;
    match res {
        Ok(Ok(r)) => http::send_ok(&json!({
            "deletedIds": r.deleted,
            "missingIds": r.missing,
            "failedIds": r.failed,
            "softDeleted": r.soft,
        })),
        Ok(Err(e)) => http::send_server_error(e.to_string()),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum JobStatus {
    Running,
    Stopping,
    Stopped,
    Completed,
}

impl JobStatus {
    fn as_str(self) -> &'static str {
        match self {
            JobStatus::Running => "running",
            JobStatus::Stopping => "stopping",
            JobStatus::Stopped => "stopped",
            JobStatus::Completed => "completed",
        }
    }
    fn active(self) -> bool {
        matches!(self, JobStatus::Running | JobStatus::Stopping)
    }
}

struct Job {
    id: String,
    kind: &'static str,
    key: String,
    status: JobStatus,
    queue: VecDeque<i64>,
    total: usize,
    processed: usize,
    done: Vec<i64>,
    done_set: HashSet<i64>,
    failed: Vec<i64>,
    failed_set: HashSet<i64>,
    finished_at: Option<Instant>,
    db_path: String,
    permanent: bool,
    with_file: bool,
}

const BATCH_SIZE: usize = 500;
const RETAIN_FINISHED: Duration = Duration::from_secs(30 * 60);

fn jobs() -> &'static Mutex<HashMap<String, Job>> {
    static JOBS: OnceLock<Mutex<HashMap<String, Job>>> = OnceLock::new();
    JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn snapshot(job: &Job, with_ids: bool) -> Value {
    let hide = job.status.active() || !with_ids;
    json!({
        "id": job.id,
        "kind": job.kind,
        "status": job.status.as_str(),
        "total": job.total,
        "processed": job.processed,
        "doneIds": if hide { Vec::new() } else { job.done.clone() },
        "failedIds": if hide { Vec::new() } else { job.failed.clone() },
        "doneCount": job.done_set.len(),
        "failedCount": job.failed_set.len(),
        "remaining": job.queue.len(),
    })
}

fn add_done(job: &mut Job, id: i64) {
    if job.done_set.insert(id) {
        job.done.push(id);
    }
}

fn add_failed(job: &mut Job, id: i64) {
    if job.failed_set.insert(id) {
        job.failed.push(id);
    }
}

/// `drive(job)` — runs batches on a background thread until the queue drains
/// or a stop is requested.
fn drive(id: String) {
    std::thread::spawn(move || loop {
        let (chunk, db_path, permanent, with_file) = {
            let mut map = jobs().lock().unwrap_or_else(|e| e.into_inner());
            let Some(job) = map.get_mut(&id) else { return };
            if job.queue.is_empty() || job.status == JobStatus::Stopping {
                job.status = if job.queue.is_empty() { JobStatus::Completed } else { JobStatus::Stopped };
                job.finished_at = Some(Instant::now());
                return;
            }
            let n = job.queue.len().min(BATCH_SIZE);
            let chunk: Vec<i64> = job.queue.drain(..n).collect();
            (chunk, job.db_path.clone(), job.permanent, job.with_file)
        };
        let result = delete_media_chunk(&db_path, &chunk, permanent, with_file);
        let mut map = jobs().lock().unwrap_or_else(|e| e.into_inner());
        let Some(job) = map.get_mut(&id) else { return };
        match result {
            Ok(r) => {
                let failed: HashSet<i64> = r.failed.into_iter().collect();
                let done: HashSet<i64> = r.deleted.into_iter().chain(r.missing).collect();
                for &cid in &chunk {
                    // Ids the runner did not confirm count as failed.
                    if failed.contains(&cid) || !done.contains(&cid) {
                        add_failed(job, cid);
                    } else {
                        add_done(job, cid);
                    }
                }
            }
            Err(_) => chunk.iter().for_each(|&cid| add_failed(job, cid)),
        }
        job.processed += chunk.len();
    });
}

fn job_key(kind: &str, permanent: bool, with_file: bool, ids: &[i64]) -> String {
    let mut sorted = ids.to_vec();
    sorted.sort_unstable();
    let joined: Vec<String> = sorted.iter().map(i64::to_string).collect();
    format!("{kind}|{{\"permanent\":{permanent},\"withFile\":{with_file}}}|{}", joined.join(","))
}

/// POST /api/Media/deleteJob/start
pub async fn delete_job_start(Query(q): Query<Query_>, body: Bytes) -> Response {
    if !confirmed(&q) {
        return http::send_confirm_required("delete media");
    }
    let (ids, permanent, with_file) = match validate_delete_ids(parse_body(&body), 1_000_000) {
        Ok(v) => v,
        Err(i) => return http::send_validation_error(i),
    };
    let ids = normalize_bulk_ids(&ids);
    let key = job_key("media-delete", permanent, with_file, &ids);
    let mut map = jobs().lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    map.retain(|_, j| j.finished_at.is_none_or(|t| now.duration_since(t) <= RETAIN_FINISHED));
    if let Some(job) = map.values().find(|j| j.key == key && j.status.active()) {
        return http::send_ok(&snapshot(job, true));
    }
    let id = web_video::secure_uuid();
    let job = Job {
        id: id.clone(),
        kind: "media-delete",
        key,
        status: JobStatus::Running,
        total: ids.len(),
        queue: ids.into_iter().collect(),
        processed: 0,
        done: Vec::new(),
        done_set: HashSet::new(),
        failed: Vec::new(),
        failed_set: HashSet::new(),
        finished_at: None,
        db_path: db_path(&q),
        permanent,
        with_file,
    };
    let snap = snapshot(&job, true);
    map.insert(id.clone(), job);
    drop(map);
    drive(id);
    http::send_ok(&snap)
}

/// `BulkJobIdRequestSchema` (+ `with_ids` for status) → (id, with_ids).
fn validate_job_id(body: Value, allow_with_ids: bool) -> Result<(String, bool), Issues> {
    let obj = root_object(body)?;
    let mut issues = Issues::new();
    match obj.get("id") {
        None => issues.push(("id".into(), "Required".into())),
        Some(Value::String(s)) if s.is_empty() => {
            issues.push(("id".into(), "String must contain at least 1 character(s)".into()))
        }
        Some(Value::String(_)) => {}
        Some(other) => issues.push(("id".into(), format!("Expected string, received {}", type_name(other)))),
    }
    let mut with_ids = true;
    if allow_with_ids {
        match obj.get("with_ids") {
            None => {}
            Some(Value::Bool(b)) => with_ids = *b,
            Some(other) => {
                issues.push(("with_ids".into(), format!("Expected boolean, received {}", type_name(other))))
            }
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok((obj["id"].as_str().unwrap_or("").to_string(), with_ids))
}

enum JobAction {
    Status,
    Stop,
    Resume,
}

fn job_action(body: Bytes, action: JobAction) -> Response {
    let (id, with_ids) = match validate_job_id(parse_body(&body), matches!(action, JobAction::Status)) {
        Ok(v) => v,
        Err(i) => return http::send_validation_error(i),
    };
    let mut map = jobs().lock().unwrap_or_else(|e| e.into_inner());
    let Some(job) = map.get_mut(&id) else {
        return http::send_not_found("Job not found");
    };
    match action {
        JobAction::Status => http::send_ok(&snapshot(job, with_ids)),
        JobAction::Stop => {
            if job.status == JobStatus::Running {
                job.status = JobStatus::Stopping;
            }
            http::send_ok(&snapshot(job, true))
        }
        JobAction::Resume => {
            if job.status.active() {
                return http::send_ok(&snapshot(job, true));
            }
            let failed = std::mem::take(&mut job.failed);
            job.failed_set.clear();
            job.total += failed.len();
            job.queue.extend(failed);
            let restart = !job.queue.is_empty();
            if restart {
                job.status = JobStatus::Running;
                job.finished_at = None;
            }
            let snap = snapshot(job, true);
            drop(map);
            if restart {
                drive(id);
            }
            http::send_ok(&snap)
        }
    }
}

/// POST /api/Media/deleteJob/status
pub async fn delete_job_status(body: Bytes) -> Response {
    job_action(body, JobAction::Status)
}

/// POST /api/Media/deleteJob/stop
pub async fn delete_job_stop(body: Bytes) -> Response {
    job_action(body, JobAction::Stop)
}

/// POST /api/Media/deleteJob/resume
pub async fn delete_job_resume(body: Bytes) -> Response {
    job_action(body, JobAction::Resume)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_copy_source_prefixes() {
        assert_eq!(remote_copy_source_prefix("gdrive://abc").as_deref(), Some("gdrive://"));
        assert_eq!(remote_copy_source_prefix("nas://c1/dir/a.mp4").as_deref(), Some("nas://c1"));
        assert_eq!(remote_copy_source_prefix("onedrive://u-1/k").as_deref(), Some("onedrive://u-1"));
        assert_eq!(remote_copy_source_prefix("dropbox://x").as_deref(), None);
        assert_eq!(remote_copy_source_prefix("nas:///a").as_deref(), None);
        assert_eq!(remote_copy_source_prefix("NAS://c1/a").as_deref(), None);
        assert_eq!(remote_copy_source_prefix("C:\\v\\a.mp4").as_deref(), None);
    }

    #[test]
    fn selection_stats_report_multi_copy_cards() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE media (id INTEGER PRIMARY KEY, filesize INTEGER);
             CREATE TABLE verifiedMediaCopies (id TEXT, mediaId INTEGER, path TEXT);
             INSERT INTO media VALUES (1, 10), (2, NULL), (3, 5);
             INSERT INTO verifiedMediaCopies VALUES
               ('a', 1, '/x/1.mp4'), ('b', 1, 'nas://n2/1.mp4'), ('c', 1, 'gdrive://f1'),
               ('d', 2, 'nas://n1/2.mp4'), ('e', 2, '/y/2.mp4'),
               ('f', 3, 'nas://n9/3.mp4'), ('g', 4, '/z'), ('h', 4, '/w');",
        )
        .unwrap();
        let v = media_selection_stats(&c, &[1, 2, 3, 2, 9]).unwrap();
        assert_eq!(
            v,
            json!({
                "count": 3, "filesize": 15, "missing": 1, "unknownSize": 1,
                "multiCopyCards": 2, "multiCopyRemotePrefixes": ["gdrive://", "nas://n1", "nas://n2"],
            })
        );
    }

    #[test]
    fn subtitle_matching_and_sorting() {
        assert!(match_subtitle_file_name("Movie", "Movie.mp4").is_none());
        assert_eq!(match_subtitle_file_name("Movie", "movie.SRT").unwrap().label, "");
        assert_eq!(match_subtitle_file_name("Movie", "Movie.ru.forced.srt").unwrap().label, "ru.forced");
        assert!(match_subtitle_file_name("Movie", "Movies.en.srt").is_none());
        assert!(match_subtitle_file_name("Movie", ".srt").is_none());
        let mut t = vec![
            match_subtitle_file_name("M", "M.ru.srt").unwrap(),
            match_subtitle_file_name("M", "M.en.vtt").unwrap(),
            match_subtitle_file_name("M", "M.srt").unwrap(),
        ];
        sort_subtitle_tracks(&mut t);
        let names: Vec<_> = t.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["M.srt", "M.en.vtt", "M.ru.srt"]);
    }

    #[test]
    fn subtitle_decoding() {
        assert_eq!(decode_subtitle_buffer(&[0xEF, 0xBB, 0xBF, b'h', b'i']), "hi");
        assert_eq!(decode_subtitle_buffer(&[0xFF, 0xFE, b'h', 0, b'i', 0]), "hi");
        assert_eq!(decode_subtitle_buffer("é".as_bytes()), "é");
        // windows-1251 "Привет"
        assert_eq!(decode_subtitle_buffer(&[0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2]), "Привет");
        // windows-1252 "café 1€"
        assert_eq!(decode_subtitle_buffer(b"cafe caf\xe9 1\x80 some more ascii text"), "cafe café 1€ some more ascii text");
    }

    #[test]
    fn bulk_ids_and_validation() {
        assert_eq!(normalize_bulk_ids(&[json!(3), json!("3"), json!("2"), json!(1.5), json!(-1), json!("x")]), vec![3, 2]);
        let e = validate_delete_ids(json!({"ids": [], "permanent": 1}), 1000).unwrap_err();
        assert_eq!(e.len(), 2);
        assert!(validate_delete_ids(json!({"ids": [1, "2"]}), 1000).is_ok());
        assert!(matches!(validate_selection_stats(json!({"ids": [1, 2]})), Ok(StatsScope::Ids(_))));
        assert!(matches!(validate_selection_stats(json!({"filter": {}})), Ok(StatsScope::Filter(_))));
        assert_eq!(validate_selection_stats(json!({"ids": [1.5]})).unwrap_err()[0].0, "ids.0");
        assert_eq!(validate_selection_stats(json!({})).unwrap_err()[0].1, "Invalid input");
    }
}
