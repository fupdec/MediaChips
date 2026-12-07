//! ThePornDB scraper plugin server — faithful port (paso 61) of
//! `packages/plugin-adult/src/server/theporndbApi.js` + `tpdbApiKey.js`, for the
//! ThePornDB-backed routes wired in `controllers::scraper`:
//!   GET  /api/scraper/performers
//!   GET  /api/scraper/scenes/status
//!   POST /api/scraper/scenes/search
//!   POST /api/scraper/scenes/match
//!   POST /api/scraper/scenes/markers
//!
//! The outward axios calls (GraphQL `theporndb.net/graphql`, REST
//! `api.theporndb.net`) are made deterministic in the parity harness through the
//! `TPDB_GRAPHQL_URL` / `TPDB_REST_URL` env seams (default: the real URLs); the
//! Node oracle patches `axios.post` / `axios.get` onto the same local mock. axios
//! uses `validateStatus: status >= 200 && status < 300`, so a non-2xx response
//! throws `"Request failed with status code <status>"`; a GraphQL 200 carrying
//! `body.errors[]` throws `errors.map(e => e.message).filter(Boolean).join('; ')
//! || 'GraphQL error'`. Both are reproduced here.
//!
//! The FS `computeOshashForPath` branch of `resolveMediaOshash` lives in the
//! controller (it reuses `oshash_backfill`); `applySceneMarkers` and
//! `searchCamGirlFinder` live in their own services.

use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::HashSet;

use crate::repositories::settings as settings_repo;
use crate::validation::js_string_to_number;

const DEFAULT_TPDB_GRAPHQL_URL: &str = "https://theporndb.net/graphql";
const DEFAULT_TPDB_REST_URL: &str = "https://api.theporndb.net";
pub const ADULT_PLUGIN_ID: &str = "mediachips.adult";

// GraphQL operation text. The outward response does not depend on it, but the
// operation field names (`searchScene`, `findScenesBySceneFingerprints`) mirror
// Node's so the request shape is faithful and distinguishable.
const SEARCH_SCENE_QUERY: &str =
    "query SearchScene($term: String!, $limit: Int) { searchScene(term: $term, limit: $limit) { id } }";
const FIND_SCENES_BY_FINGERPRINTS_QUERY: &str =
    "query FindScenesByFingerprints($fingerprints: [[FingerprintQueryInput!]!]) { findScenesBySceneFingerprints(fingerprints: $fingerprints) { id } }";

fn tpdb_graphql_url() -> String {
    match std::env::var("TPDB_GRAPHQL_URL") {
        Ok(s) if !s.is_empty() => s,
        _ => DEFAULT_TPDB_GRAPHQL_URL.to_string(),
    }
}

fn tpdb_rest_url() -> String {
    match std::env::var("TPDB_REST_URL") {
        Ok(s) if !s.is_empty() => s,
        _ => DEFAULT_TPDB_REST_URL.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Settings / gates (tpdbApiKey.js)
// ---------------------------------------------------------------------------

/// The raw `value` text of a settings row, or `None` when absent / non-string
/// (matches `row?.value`, used with `?? <default>` by the callers).
fn setting_raw(conn: &Connection, option: &str) -> Option<String> {
    settings_repo::find_by_option(conn, option)
        .ok()
        .and_then(|row| row.get("value").and_then(Value::as_str).map(str::to_string))
}

/// `resolveTpdbApiKey(db)` — config (no-op standalone) -> db setting -> env.
/// Returns `(key, source)` where source is `Some("settings")`, `Some("env")`, or
/// `None`.
pub fn resolve_tpdb_api_key(conn: &Connection) -> (String, Option<&'static str>) {
    // `readGlobalConfigTpdbApiKey()` is always null in the standalone backend.
    let from_db = setting_raw(conn, "tpdbApiKey").unwrap_or_default();
    let from_db = from_db.trim();
    if !from_db.is_empty() {
        return (from_db.to_string(), Some("settings"));
    }
    let from_env = std::env::var("TPDB_API_KEY").unwrap_or_default();
    let from_env = from_env.trim();
    if !from_env.is_empty() {
        return (from_env.to_string(), Some("env"));
    }
    (String::new(), None)
}

/// `isTpdbConfigured(db)`.
pub fn is_tpdb_configured(conn: &Connection) -> bool {
    !resolve_tpdb_api_key(conn).0.is_empty()
}

/// `isAdultPluginEnabled(db)`: setting `enabledPlugins` (default
/// `'["mediachips.adult"]'`); JSON-parse — an array includes 'mediachips.adult'
/// (members `String()`-coerced), a value that parses but is not an array -> false,
/// a parse error -> raw string contains 'mediachips.adult'.
pub fn is_adult_plugin_enabled(conn: &Connection) -> bool {
    let raw =
        setting_raw(conn, "enabledPlugins").unwrap_or_else(|| "[\"mediachips.adult\"]".to_string());
    let raw = raw.trim();
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::Array(items)) => items.iter().any(|v| js_string_scalar(v) == ADULT_PLUGIN_ID),
        Ok(_) => false,
        Err(_) => raw.contains(ADULT_PLUGIN_ID),
    }
}

pub fn tpdb_key_missing_message() -> &'static str {
    "ThePornDB API key is not configured. Add it in Settings \u{2192} Adult, or set TPDB_API_KEY in the environment."
}

pub fn adult_plugin_disabled_message() -> &'static str {
    "Adult plugin is disabled. Enable mediachips.adult in Settings \u{2192} Plugins."
}

// ---------------------------------------------------------------------------
// JS value helpers
// ---------------------------------------------------------------------------

/// JS truthiness.
pub fn value_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// `String(value)` for a scalar; objects/arrays are not expected where this is
/// used to produce an equality key, so they map to "" (never a real id/plugin).
fn js_string_scalar(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".to_string(),
        Value::Number(n) => js_number_to_string(n),
        _ => String::new(),
    }
}

/// `Number(value)` for the JSON types reached here.
fn js_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => js_string_to_number(s).unwrap_or(f64::NAN),
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::Null => 0.0,
        Value::Array(a) => match a.len() {
            0 => 0.0,
            1 => js_number(&a[0]),
            _ => f64::NAN,
        },
        Value::Object(_) => f64::NAN,
    }
}

fn ecma_f64(x: f64) -> String {
    let mut buf = ryu_js::Buffer::new();
    buf.format_finite(x).to_string()
}

/// `String(number)` V8-style: integers plain, other finite values via ryu-js.
fn js_number_to_string(n: &serde_json::Number) -> String {
    if let Some(u) = n.as_u64() {
        u.to_string()
    } else if let Some(i) = n.as_i64() {
        i.to_string()
    } else {
        ecma_f64(n.as_f64().unwrap_or(0.0))
    }
}

/// `JSON.stringify(value)` as V8 renders it (no whitespace): preserve object key
/// order, format numbers like V8 (integers plain, floats via ryu-js), escape
/// strings via serde_json (same escaping as V8). Used for pass-through payloads.
pub fn v8_stringify(v: &Value) -> String {
    let mut out = String::new();
    write_v8(&mut out, v);
    out
}

fn write_v8(out: &mut String, v: &Value) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&js_number_to_string(n)),
        Value::String(s) => out.push_str(&serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())),
        Value::Array(a) => {
            out.push('[');
            for (i, e) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_v8(out, e);
            }
            out.push(']');
        }
        Value::Object(m) => {
            out.push('{');
            let mut first = true;
            for (k, val) in m {
                if !first {
                    out.push(',');
                }
                first = false;
                out.push_str(&serde_json::to_string(k).unwrap_or_else(|_| "\"\"".into()));
                out.push(':');
                write_v8(out, val);
            }
            out.push('}');
        }
    }
}

// ---------------------------------------------------------------------------
// axios clients (theporndbApi.js)
// ---------------------------------------------------------------------------

/// `postTpdbGraphql(query, variables, ctx)`.
async fn post_tpdb_graphql(api_key: &str, query: &str, variables: Value) -> Result<Value, String> {
    // resolveApiKey happens in the controller's gate; theporndbApi re-resolves and
    // throws when empty — reproduce that guard.
    if api_key.is_empty() {
        return Err("ThePornDB API key is not configured".to_string());
    }
    let url = tpdb_graphql_url();
    let client = reqwest::Client::new();
    let body = json!({ "query": query, "variables": variables });
    let resp = client
        .post(&url)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header(reqwest::header::AUTHORIZATION, format!("Bearer {api_key}"))
        .body(serde_json::to_string(&body).unwrap_or_default())
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!("Request failed with status code {status}"));
    }
    let text = resp.text().await.map_err(|e| e.to_string())?;
    let data: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if let Some(Value::Array(errs)) = data.get("errors") {
        if !errs.is_empty() {
            let parts: Vec<String> = errs
                .iter()
                .filter_map(|e| e.get("message"))
                .filter(|m| value_truthy(m))
                .map(js_string_scalar)
                .collect();
            let joined = parts.join("; ");
            return Err(if joined.is_empty() {
                "GraphQL error".to_string()
            } else {
                joined
            });
        }
    }
    Ok(data)
}

/// `getTpdbRest(path, ctx)`.
async fn get_tpdb_rest(api_key: &str, path: &str) -> Result<Value, String> {
    if api_key.is_empty() {
        return Err("ThePornDB API key is not configured".to_string());
    }
    let url = format!("{}{}", tpdb_rest_url(), path);
    let client = reqwest::Client::new();
    let resp = client
        .get(&url)
        .header(reqwest::header::AUTHORIZATION, format!("Bearer {api_key}"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!("Request failed with status code {status}"));
    }
    let text = resp.text().await.map_err(|e| e.to_string())?;
    serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Scenes (GraphQL)
// ---------------------------------------------------------------------------

/// `searchTpdbScenes(term, { limit }, ctx)` -> `body.data.searchScene || []`.
pub async fn search_tpdb_scenes(
    api_key: &str,
    term: &str,
    limit: f64,
) -> Result<Vec<Value>, String> {
    let data = post_tpdb_graphql(
        api_key,
        SEARCH_SCENE_QUERY,
        json!({ "term": term, "limit": limit }),
    )
    .await?;
    Ok(data
        .get("data")
        .and_then(|d| d.get("searchScene"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default())
}

/// `findTpdbScenesByOshash(oshash, ctx)`.
pub async fn find_tpdb_scenes_by_oshash(
    api_key: &str,
    oshash: &str,
) -> Result<Vec<Value>, String> {
    let hash = oshash.trim().to_lowercase();
    if hash.is_empty() {
        return Ok(Vec::new());
    }
    let variables = json!({
        "fingerprints": [[{ "hash": hash, "algorithm": "OSHASH" }]]
    });
    let data =
        post_tpdb_graphql(api_key, FIND_SCENES_BY_FINGERPRINTS_QUERY, variables).await?;
    Ok(flatten_fingerprint_matches(
        data.get("data")
            .and_then(|d| d.get("findScenesBySceneFingerprints")),
    ))
}

/// `findTpdbScenesByOshashBatch(oshashes, ctx)`: one request for many files;
/// result index i belongs to `oshashes[i]`; `None` = unknown (any empty hash, an
/// empty list, or a response without exactly one group per hash).
pub async fn find_tpdb_scenes_by_oshash_batch(
    api_key: &str,
    oshashes: &[String],
) -> Result<Option<Vec<Value>>, String> {
    let hashes: Vec<String> = oshashes.iter().map(|h| h.trim().to_lowercase()).collect();
    if hashes.is_empty() || hashes.iter().any(String::is_empty) {
        return Ok(None);
    }
    let fingerprints: Vec<Value> = hashes
        .iter()
        .map(|h| json!([{ "hash": h, "algorithm": "OSHASH" }]))
        .collect();
    let data = post_tpdb_graphql(
        api_key,
        FIND_SCENES_BY_FINGERPRINTS_QUERY,
        json!({ "fingerprints": fingerprints }),
    )
    .await?;
    // alignFingerprintGroups(groups, expected)
    let groups = match data.get("data").and_then(|d| d.get("findScenesBySceneFingerprints")) {
        Some(Value::Array(g)) if g.len() == hashes.len() => g,
        _ => return Ok(None),
    };
    Ok(Some(
        groups
            .iter()
            .map(|group| {
                let group = if value_truthy(group) { group.clone() } else { json!([]) };
                Value::Array(flatten_fingerprint_matches(Some(&json!([group]))))
            })
            .collect(),
    ))
}

/// `flattenFingerprintMatches(groups)`: flatten group arrays of scenes, dedup by
/// `scene.id` (skipping falsy ids), preserving first-seen order.
fn flatten_fingerprint_matches(groups: Option<&Value>) -> Vec<Value> {
    let arr = match groups {
        Some(Value::Array(a)) => a,
        _ => return Vec::new(),
    };
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<Value> = Vec::new();
    for group in arr {
        let scenes = match group {
            Value::Array(s) => s,
            _ => continue,
        };
        for scene in scenes {
            let id = scene.get("id");
            if !id.map(value_truthy).unwrap_or(false) {
                continue;
            }
            let key = dedup_key(id.unwrap());
            if seen.insert(key) {
                out.push(scene.clone());
            }
        }
    }
    out
}

fn dedup_key(v: &Value) -> String {
    match v {
        Value::String(s) => format!("s:{s}"),
        Value::Number(n) => format!("n:{}", js_number_to_string(n)),
        Value::Bool(b) => format!("b:{b}"),
        _ => format!("o:{v}"),
    }
}

// ---------------------------------------------------------------------------
// Performers (REST)
// ---------------------------------------------------------------------------

/// `URLSearchParams` value encoding: space -> '+', unreserved
/// (`A-Za-z0-9` and `*-._`) verbatim, everything else percent-encoded (UTF-8,
/// uppercase hex).
fn form_urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b' ' => out.push('+'),
            b'*' | b'-' | b'.' | b'_'
            | b'0'..=b'9'
            | b'A'..=b'Z'
            | b'a'..=b'z' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// `buildTpdbPerformersPath(params)` — insertion order q, gender, page, per_page.
/// q/gender set only when non-empty (re-trimmed). page set when finite > 0
/// (floored). per_page set when finite > 0 (floored, clamped to [1, 100]).
pub fn build_tpdb_performers_path(
    q: &str,
    gender: &str,
    page: Option<f64>,
    per_page: Option<f64>,
) -> String {
    let q = q.trim();
    let gender = gender.trim();
    let mut parts: Vec<String> = Vec::new();
    if !q.is_empty() {
        parts.push(format!("q={}", form_urlencode(q)));
    }
    if !gender.is_empty() {
        parts.push(format!("gender={}", form_urlencode(gender)));
    }
    if let Some(p) = page {
        if p.is_finite() && p > 0.0 {
            parts.push(format!("page={}", p.floor() as i64));
        }
    }
    if let Some(pp) = per_page {
        if pp.is_finite() && pp > 0.0 {
            let v = (pp.floor() as i64).max(1).min(100);
            parts.push(format!("per_page={v}"));
        }
    }
    if parts.is_empty() {
        "/performers".to_string()
    } else {
        format!("/performers?{}", parts.join("&"))
    }
}

/// `searchTpdbPerformers(params, ctx)` -> whole REST body (pass-through).
pub async fn search_tpdb_performers(
    api_key: &str,
    q: &str,
    gender: &str,
    page: Option<f64>,
    per_page: Option<f64>,
) -> Result<Value, String> {
    let path = build_tpdb_performers_path(q, gender, page, per_page);
    get_tpdb_rest(api_key, &path).await
}

// ---------------------------------------------------------------------------
// Scene markers (REST)
// ---------------------------------------------------------------------------

/// `encodeURIComponent(id)`: unreserved `A-Za-z0-9` and `-_.!~*'()` verbatim,
/// everything else UTF-8 percent-encoded (uppercase hex).
pub(crate) fn encode_uri_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// `normalizeTpdbMarkerTime(value)` -> seconds, or None.
fn normalize_tpdb_marker_time(value: Option<&Value>) -> Option<i64> {
    let v = match value {
        None => return None,                                    // undefined
        Some(Value::Null) => return None,                       // null
        Some(Value::String(s)) if s.is_empty() => return None,  // ''
        Some(x) => x,
    };
    let numeric = js_number(v);
    if numeric.is_finite() {
        let floored = numeric.floor();
        return Some(if floored < 0.0 { 0 } else { floored as i64 });
    }
    // parts = String(value).trim().split(':').map(Number)
    let s = js_string_scalar(v);
    let parts: Vec<f64> = s
        .trim()
        .split(':')
        .map(|p| js_string_to_number(p).unwrap_or(f64::NAN))
        .collect();
    if parts.iter().any(|p| !p.is_finite()) {
        return None;
    }
    let total = match parts.len() {
        3 => parts[0] * 3600.0 + parts[1] * 60.0 + parts[2],
        2 => parts[0] * 60.0 + parts[1],
        _ => return None,
    };
    let floored = total.floor();
    Some(if floored < 0.0 { 0 } else { floored as i64 })
}

/// `parseTpdbMarkers(markers)`.
pub fn parse_tpdb_markers(markers: Option<&Value>) -> Vec<Value> {
    let arr = match markers {
        Some(Value::Array(a)) => a.as_slice(),
        _ => &[],
    };
    let mut out: Vec<Value> = Vec::new();
    for marker in arr {
        let time = match normalize_tpdb_marker_time(marker.get("start_time")) {
            Some(t) => t,
            None => continue,
        };
        // title = String(marker.title || '').trim() || 'Marker'
        let base = match marker.get("title") {
            Some(v) if value_truthy(v) => js_string_scalar(v),
            _ => String::new(),
        };
        let trimmed = base.trim();
        let title = if trimmed.is_empty() {
            "Marker".to_string()
        } else {
            trimmed.to_string()
        };
        let end_value = normalize_tpdb_marker_time(marker.get("end_time"));
        let end = match end_value {
            Some(e) if e > time => Value::from(e),
            _ => Value::Null,
        };
        out.push(json!({ "title": title, "time": time, "end": end }));
    }
    out
}

/// `fetchTpdbSceneMarkers(sceneId, ctx)`.
pub async fn fetch_tpdb_scene_markers(
    api_key: &str,
    scene_id: &str,
) -> Result<Vec<Value>, String> {
    let id = scene_id.trim();
    if id.is_empty() {
        return Ok(Vec::new());
    }
    let data = get_tpdb_rest(api_key, &format!("/scenes/{}", encode_uri_component(id))).await?;
    Ok(parse_tpdb_markers(
        data.get("data").and_then(|d| d.get("markers")),
    ))
}
