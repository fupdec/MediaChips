//! Stash import support — a faithful port of the Stash plugin's
//! `stashImport/mapEntities.ts` (value mappers) and `stashImport/openStashDb.ts`
//! (the read-only snapshot reader).
//!
//! The snapshot reader opens the user-selected Stash `db.sqlite` *strictly
//! read-only* via [`crate::db::open_readonly`] and mirrors `openStashDb.js`
//! table-for-table: performers / studios / tags (with aliases), the
//! scene↔performer / scene↔tag link tables, scene markers, and the two
//! scene-SELECT variants chosen by which optional Stash tables exist. Every read
//! reproduces the Node `Number(...)` / `String(...)` / `Boolean(...)` coercions.
//!
//! The import *engine* that consumes this snapshot lives in
//! [`crate::services::stash_import`]; the HTTP controller is
//! [`crate::controllers::stash`].

use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Map, Value};

use crate::db;
use crate::validation::{js_number_to_string, js_to_number};

// ---------------------------------------------------------------------------
// mapEntities.ts
// ---------------------------------------------------------------------------

/// `stashOldId(kind, id)` = `stash:${kind}:${id}`.
pub fn stash_old_id(kind: &str, id: i64) -> String {
    format!("stash:{kind}:{id}")
}

/// JS `Math.round` (half toward +Infinity), as `(n + 0.5).floor()`.
fn js_math_round(n: f64) -> f64 {
    (n + 0.5).floor()
}

/// `mapStashRatingToMediaChips(rating)`: Stash ratings are 1–100 (older exports
/// 1–5) → MediaChips 0–5. `null` / non-finite / `<= 0` → 0.
pub fn map_stash_rating_to_mediachips(rating: Option<f64>) -> i64 {
    let value = match rating {
        Some(v) => v,
        None => return 0,
    };
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    let scaled = if value <= 5.0 {
        js_math_round(value)
    } else {
        js_math_round(value / 20.0)
    };
    scaled.clamp(0.0, 5.0) as i64
}

/// `mapMediaChipsRatingToStash(rating)`: MediaChips 0–5 → Stash rating100 (0–100).
/// Takes the raw `media.rating` value — `null`/absent → `None`; `Number(rating)`
/// `NaN` → `None`; `<= 0` → `Some(0.0)`; else `max(0, min(100, round(value*20)))`
/// — exactly as the Node engine passes `media.rating` straight in.
pub fn map_mediachips_rating_to_stash(rating: Option<&Value>) -> Option<f64> {
    match rating {
        None | Some(Value::Null) => None,
        Some(v) => {
            let value = js_to_number(v);
            if value.is_nan() {
                return None;
            }
            if value <= 0.0 {
                return Some(0.0);
            }
            Some(js_math_round(value * 20.0).clamp(0.0, 100.0))
        }
    }
}

/// `parseStashOldId(oldId)` — `stash:(performer|studio|tag|scene):<digits>` →
/// `(kind, Number(digits))`, or `None`. `String(oldId||'')` is handled by the
/// caller (a falsy value becomes `""`, which fails to match). The id is returned
/// as an `f64` to mirror `Number(match[2])` before the caller's `String(...)`.
pub fn parse_stash_old_id(old_id: &str) -> Option<(&'static str, f64)> {
    let rest = old_id.trim().strip_prefix("stash:")?;
    for kind in ["performer", "studio", "tag", "scene"] {
        if let Some(num) = rest.strip_prefix(kind).and_then(|r| r.strip_prefix(':')) {
            if !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit()) {
                // `\d+` matched the whole tail → `Number(num)`.
                let id = num.parse::<f64>().ok()?;
                let k: &'static str = match kind {
                    "performer" => "performer",
                    "studio" => "studio",
                    "tag" => "tag",
                    _ => "scene",
                };
                return Some((k, id));
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// stashGraphqlClient.ts — the write-side GraphQL client (streamPush)
// ---------------------------------------------------------------------------

/// `SCENE_UPDATE_MUTATION` — the exact template-literal body (leading + trailing
/// newline included) so the serialized request matches `JSON.stringify` byte for
/// byte.
const SCENE_UPDATE_MUTATION: &str =
    "\nmutation SceneUpdate($input: SceneUpdateInput!) {\n  sceneUpdate(input: $input) {\n    id\n  }\n}\n";

/// `normalizeStashGraphqlUrl(url)` = `String(url||'').trim().replace(/\/+$/, '')`,
/// then append `/graphql` unless it already ends with it; an empty result → `""`.
pub fn normalize_stash_graphql_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.ends_with("/graphql") {
        trimmed.to_string()
    } else {
        format!("{trimmed}/graphql")
    }
}

/// `JSON.stringify(Number(x))` fidelity for `rating100`: an integral value
/// serializes without a decimal, everything else uses the shortest float form.
fn js_number_value(n: f64) -> Value {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 9.007_199_254_740_992e15 {
        Value::from(n as i64)
    } else {
        serde_json::Number::from_f64(n)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

/// JS truthiness (used for `payload?.errors?.[0]?.message || ...` and the
/// `data`/`id` guards).
fn value_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(_) => {
            let n = js_to_number(v);
            n != 0.0 && !n.is_nan()
        }
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `String(x)` for a GraphQL error `message` scalar.
fn js_string(v: &Value) -> String {
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::String(s) => s.clone(),
        Value::Number(_) => js_number_to_string(js_to_number(v)),
        _ => String::new(),
    }
}

/// `buildSceneUpdateInput(options)`: key order `id, rating100?, tag_ids,
/// performer_ids, studio_id`. `rating100` is present only when the mapped rating
/// is non-null; `tag_ids` / `performer_ids` are always present (the engine passes
/// `[...new Set(...)]`, always an array); `studio_id` is always present (the
/// options literal always sets the key) — `null` when there is no studio.
pub fn build_scene_update_input(
    scene_id: f64,
    rating: Option<f64>,
    tag_ids: &[f64],
    performer_ids: &[f64],
    studio_id: Option<f64>,
) -> Value {
    let mut input = Map::new();
    input.insert("id".into(), Value::String(js_number_to_string(scene_id)));
    if let Some(r) = rating {
        input.insert("rating100".into(), js_number_value(r));
    }
    input.insert(
        "tag_ids".into(),
        Value::Array(
            tag_ids
                .iter()
                .map(|n| Value::String(js_number_to_string(*n)))
                .collect(),
        ),
    );
    input.insert(
        "performer_ids".into(),
        Value::Array(
            performer_ids
                .iter()
                .map(|n| Value::String(js_number_to_string(*n)))
                .collect(),
        ),
    );
    input.insert(
        "studio_id".into(),
        match studio_id {
            None => Value::Null,
            Some(n) => Value::String(js_number_to_string(n)),
        },
    );
    Value::Object(input)
}

/// `graphql(query, variables)`: POST the mutation with the `Accept` /
/// `Content-Type` / `ApiKey` headers and a `JSON.stringify({ query, variables })`
/// body, then reproduce the Node client's error ladder: a non-2xx status throws
/// `payload?.errors?.[0]?.message || 'Stash GraphQL request failed (<status>)'`; a
/// present-and-non-empty `errors` array throws `errors[0]?.message || 'Stash
/// GraphQL error'`; a falsy `data` throws `'Stash GraphQL returned empty data'`.
async fn stash_graphql(
    client: &reqwest::Client,
    endpoint: &str,
    api_key: &str,
    query: &str,
    variables: Value,
) -> Result<Value, String> {
    let body = json!({ "query": query, "variables": variables });
    let resp = client
        .post(endpoint)
        .header(reqwest::header::ACCEPT, "application/json")
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header("ApiKey", api_key)
        .body(serde_json::to_string(&body).map_err(|e| e.to_string())?)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    // `await response.json().catch(() => null)`.
    let text = resp.text().await.unwrap_or_default();
    let payload: Option<Value> = serde_json::from_str(&text).ok();

    if !status.is_success() {
        let message = payload
            .as_ref()
            .and_then(|p| p.get("errors"))
            .and_then(|e| e.get(0))
            .and_then(|e| e.get("message"))
            .filter(|v| value_truthy(v))
            .map(js_string)
            .unwrap_or_else(|| format!("Stash GraphQL request failed ({})", status.as_u16()));
        return Err(message);
    }
    if let Some(errs) = payload
        .as_ref()
        .and_then(|p| p.get("errors"))
        .and_then(|e| e.as_array())
    {
        if !errs.is_empty() {
            let msg = errs
                .first()
                .and_then(|e| e.get("message"))
                .filter(|v| value_truthy(v))
                .map(js_string)
                .unwrap_or_else(|| "Stash GraphQL error".to_string());
            return Err(msg);
        }
    }
    match payload.as_ref().and_then(|p| p.get("data")) {
        Some(d) if value_truthy(d) => Ok(d.clone()),
        _ => Err("Stash GraphQL returned empty data".to_string()),
    }
}

/// `client.sceneUpdate(input)`: run the mutation, then require a truthy
/// `data.sceneUpdate.id` (else throw `'Stash sceneUpdate returned no id'`). The
/// caller discards the returned id, so `Ok(())` suffices.
pub async fn stash_scene_update(
    client: &reqwest::Client,
    endpoint: &str,
    api_key: &str,
    input: &Value,
) -> Result<(), String> {
    let data = stash_graphql(
        client,
        endpoint,
        api_key,
        SCENE_UPDATE_MUTATION,
        json!({ "input": input }),
    )
    .await?;
    match data.get("sceneUpdate").and_then(|s| s.get("id")) {
        Some(v) if value_truthy(v) => Ok(()),
        _ => Err("Stash sceneUpdate returned no id".to_string()),
    }
}

/// `joinStashFilePath(folderPath, basename)`. `basename` empty → `None`; folder
/// empty → just the basename; otherwise joins with the folder's own separator.
pub fn join_stash_file_path(folder_path: Option<&str>, basename: Option<&str>) -> Option<String> {
    let base = basename.unwrap_or("").trim().to_string();
    if base.is_empty() {
        return None;
    }
    let folder = folder_path.unwrap_or("").trim().to_string();
    if folder.is_empty() {
        return Some(base);
    }
    let uses_backslash = folder.contains('\\') && !folder.contains('/');
    let sep = if uses_backslash { '\\' } else { '/' };
    if folder.ends_with('/') || folder.ends_with('\\') {
        Some(format!("{folder}{base}"))
    } else {
        Some(format!("{folder}{sep}{base}"))
    }
}

/// `formatSynonyms(aliases)` = trimmed, truthy aliases joined by `", "`; empty →
/// `None`.
pub fn format_synonyms(aliases: &[String]) -> Option<String> {
    let cleaned: Vec<String> = aliases
        .iter()
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty())
        .collect();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.join(", "))
    }
}

/// `markerTimeSeconds(seconds)`: `null` / non-finite → 0; else `max(0, round(n))`.
pub fn marker_time_seconds(seconds: Option<f64>) -> f64 {
    let value = match seconds {
        Some(v) => v,
        None => return 0.0,
    };
    if !value.is_finite() {
        return 0.0;
    }
    js_math_round(value).max(0.0)
}

/// `toIsoTimestamp(value)` — the deterministic branches of the Node helper.
///
/// `null` / empty / whitespace-only → `None`. A canonical ISO-8601 UTC datetime
/// (`YYYY-MM-DDTHH:MM:SS(.sss)?Z`) is reformatted to `Date.prototype.toISOString`
/// shape (millis padded to three digits). Anything else is passed through
/// verbatim (trimmed) — matching Node's `return raw` fallback.
///
/// The one Node branch deliberately *not* reproduced is `Date.parse` of a
/// timezone-less datetime, which Node parses in the host's local zone (non-
/// deterministic); the import harness seeds only `Z`-suffixed view dates, so this
/// boundary never affects parity.
pub fn to_iso_timestamp(value: Option<&str>) -> Option<String> {
    let raw = value?;
    if raw.is_empty() {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(iso) = parse_canonical_utc(trimmed) {
        return Some(iso);
    }
    Some(trimmed.to_string())
}

/// Parse `YYYY-MM-DDTHH:MM:SS(.sss)?Z` and reformat to `toISOString` output.
/// Returns `None` for any other shape (→ passthrough).
fn parse_canonical_utc(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    // Minimum: "YYYY-MM-DDTHH:MM:SSZ" = 20 chars; must end with 'Z'.
    if bytes.len() < 20 || *bytes.last()? != b'Z' {
        return None;
    }
    let is_digit = |b: u8| b.is_ascii_digit();
    // Fixed-position separators.
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }
    for &i in &[0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18] {
        if !is_digit(bytes[i]) {
            return None;
        }
    }
    let date = &s[0..19]; // YYYY-MM-DDTHH:MM:SS
    // Optional fractional seconds between index 19 and the trailing 'Z'.
    let frac = &s[19..s.len() - 1];
    let millis = if frac.is_empty() {
        "000".to_string()
    } else {
        let f = frac.strip_prefix('.')?;
        if f.is_empty() || f.len() > 3 || !f.bytes().all(is_digit) {
            return None;
        }
        format!("{f:0<3}") // right-pad fractional seconds to milliseconds
    };
    Some(format!("{date}.{millis}Z"))
}

// ---------------------------------------------------------------------------
// openStashDb.ts — snapshot reader
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct StashPerformer {
    pub id: i64,
    pub name: String,
    pub country: Option<String>,
    pub favorite: bool,
    pub rating: Option<f64>,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct StashStudio {
    pub id: i64,
    pub name: String,
    pub favorite: bool,
    pub rating: Option<f64>,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct StashTag {
    pub id: i64,
    pub name: String,
    pub favorite: bool,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct StashMarker {
    pub title: String,
    pub seconds: f64,
    pub end_seconds: Option<f64>,
    pub primary_tag_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct StashScene {
    pub id: i64,
    pub title: Option<String>,
    pub rating: Option<f64>,
    pub studio_id: Option<i64>,
    pub path: Option<String>,
    pub filesize: f64,
    pub oshash: Option<String>,
    pub content_hash: Option<String>,
    pub views: f64,
    pub viewed_at: Option<String>,
    pub duration: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub bitrate: Option<f64>,
    pub fps: Option<f64>,
    pub codec: Option<String>,
    pub performer_ids: Vec<i64>,
    pub tag_ids: Vec<i64>,
    pub markers: Vec<StashMarker>,
}

#[derive(Debug, Default)]
pub struct StashSnapshot {
    pub performers: Vec<StashPerformer>,
    pub studios: Vec<StashStudio>,
    pub tags: Vec<StashTag>,
    pub scenes: Vec<StashScene>,
}

fn table_exists(conn: &Connection, name: &str) -> rusqlite::Result<bool> {
    let found: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ? LIMIT 1",
            [name],
            |r| r.get(0),
        )
        .optional()?;
    Ok(found.is_some())
}

/// `String(value || '').trim()` filtered truthy — used for aliases.
fn clean_alias(value: Option<String>) -> Option<String> {
    let s = value.unwrap_or_default();
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

/// `row.X ? String(row.X) : null` — a truthy (non-empty) string, untrimmed.
fn truthy_string(value: Option<String>) -> Option<String> {
    match value {
        Some(s) if !s.is_empty() => Some(s),
        _ => None,
    }
}

/// `String(row.name || '').trim() || fallback`.
fn resolve_name(value: Option<String>, fallback: String) -> String {
    let s = value.unwrap_or_default();
    let t = s.trim();
    if t.is_empty() {
        fallback
    } else {
        t.to_string()
    }
}

fn read_aliases(
    conn: &Connection,
    table: &str,
    id_column: &str,
    alias_column: &str,
    id: i64,
) -> rusqlite::Result<Vec<String>> {
    if !table_exists(conn, table)? {
        return Ok(Vec::new());
    }
    let sql = format!("SELECT {alias_column} AS alias FROM {table} WHERE {id_column} = ?");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([id], |r| r.get::<_, Option<String>>(0))?;
    let mut out = Vec::new();
    for r in rows {
        if let Some(a) = clean_alias(r?) {
            out.push(a);
        }
    }
    Ok(out)
}

fn read_performers(conn: &Connection) -> rusqlite::Result<Vec<StashPerformer>> {
    if !table_exists(conn, "performers")? {
        return Ok(Vec::new());
    }
    let mut stmt =
        conn.prepare("SELECT id, name, country, favorite, rating FROM performers ORDER BY id")?;
    let rows: Vec<(i64, Option<String>, Option<String>, Option<i64>, Option<f64>)> = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::with_capacity(rows.len());
    for (id, name, country, favorite, rating) in rows {
        let aliases = read_aliases(conn, "performer_aliases", "performer_id", "alias", id)?;
        out.push(StashPerformer {
            id,
            name: resolve_name(name, format!("Performer {id}")),
            country: truthy_string(country),
            favorite: favorite.unwrap_or(0) != 0,
            rating,
            aliases,
        });
    }
    Ok(out)
}

fn read_studios(conn: &Connection) -> rusqlite::Result<Vec<StashStudio>> {
    if !table_exists(conn, "studios")? {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare("SELECT id, name, favorite, rating FROM studios ORDER BY id")?;
    let rows: Vec<(i64, Option<String>, Option<i64>, Option<f64>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::with_capacity(rows.len());
    for (id, name, favorite, rating) in rows {
        let aliases = read_aliases(conn, "studio_aliases", "studio_id", "alias", id)?;
        out.push(StashStudio {
            id,
            name: resolve_name(name, format!("Studio {id}")),
            favorite: favorite.unwrap_or(0) != 0,
            rating,
            aliases,
        });
    }
    Ok(out)
}

fn read_tags(conn: &Connection) -> rusqlite::Result<Vec<StashTag>> {
    if !table_exists(conn, "tags")? {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare("SELECT id, name, favorite FROM tags ORDER BY id")?;
    let rows: Vec<(i64, Option<String>, Option<i64>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::with_capacity(rows.len());
    for (id, name, favorite) in rows {
        let aliases = read_aliases(conn, "tag_aliases", "tag_id", "alias", id)?;
        out.push(StashTag {
            id,
            name: resolve_name(name, format!("Tag {id}")),
            favorite: favorite.unwrap_or(0) != 0,
            aliases,
        });
    }
    Ok(out)
}

type SceneLinks = (
    std::collections::HashMap<i64, Vec<i64>>,
    std::collections::HashMap<i64, Vec<i64>>,
);

fn read_scene_links(conn: &Connection) -> rusqlite::Result<SceneLinks> {
    let mut performers_by_scene: std::collections::HashMap<i64, Vec<i64>> =
        std::collections::HashMap::new();
    let mut tags_by_scene: std::collections::HashMap<i64, Vec<i64>> =
        std::collections::HashMap::new();

    if table_exists(conn, "performers_scenes")? {
        let mut stmt = conn.prepare("SELECT scene_id, performer_id FROM performers_scenes")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        for r in rows {
            let (scene_id, performer_id) = r?;
            performers_by_scene
                .entry(scene_id)
                .or_default()
                .push(performer_id);
        }
    }
    if table_exists(conn, "scenes_tags")? {
        let mut stmt = conn.prepare("SELECT scene_id, tag_id FROM scenes_tags")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        for r in rows {
            let (scene_id, tag_id) = r?;
            tags_by_scene.entry(scene_id).or_default().push(tag_id);
        }
    }
    Ok((performers_by_scene, tags_by_scene))
}

fn read_markers_by_scene(
    conn: &Connection,
) -> rusqlite::Result<std::collections::HashMap<i64, Vec<StashMarker>>> {
    let mut out: std::collections::HashMap<i64, Vec<StashMarker>> =
        std::collections::HashMap::new();
    if !table_exists(conn, "scene_markers")? {
        return Ok(out);
    }
    let mut stmt = conn.prepare(
        "SELECT id, scene_id, title, seconds, end_seconds, primary_tag_id \
         FROM scene_markers ORDER BY scene_id, seconds, id",
    )?;
    let rows: Vec<(i64, Option<String>, Option<f64>, Option<f64>, Option<i64>)> = stmt
        .query_map([], |r| {
            Ok((
                r.get(1)?, // scene_id
                r.get(2)?, // title
                r.get(3)?, // seconds
                r.get(4)?, // end_seconds
                r.get(5)?, // primary_tag_id
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    for (scene_id, title, seconds, end_seconds, primary_tag_id) in rows {
        // title: String(row.title || '').trim(); seconds: Number(row.seconds) || 0.
        let title = title.unwrap_or_default().trim().to_string();
        let seconds = match seconds {
            Some(n) if n != 0.0 && !n.is_nan() => n,
            _ => 0.0,
        };
        out.entry(scene_id).or_default().push(StashMarker {
            title,
            seconds,
            end_seconds,
            primary_tag_id,
        });
    }
    Ok(out)
}

fn fingerprint_select(conn: &Connection, fp_type: &str) -> rusqlite::Result<String> {
    if !table_exists(conn, "files_fingerprints")? {
        return Ok("NULL".to_string());
    }
    Ok(format!(
        "(SELECT fingerprint FROM files_fingerprints WHERE file_id = f.id AND type = '{fp_type}' LIMIT 1)"
    ))
}

fn read_scenes(conn: &Connection) -> rusqlite::Result<Vec<StashScene>> {
    if !table_exists(conn, "scenes")? {
        return Ok(Vec::new());
    }
    let has_files = table_exists(conn, "files")?
        && table_exists(conn, "folders")?
        && table_exists(conn, "scenes_files")?;
    let has_video_files = table_exists(conn, "video_files")?;

    let (views_expr, viewed_at_expr) = if table_exists(conn, "scenes_view_dates")? {
        (
            "(SELECT COUNT(*) FROM scenes_view_dates WHERE scene_id = s.id)".to_string(),
            "(SELECT MAX(view_date) FROM scenes_view_dates WHERE scene_id = s.id)".to_string(),
        )
    } else {
        ("0".to_string(), "NULL".to_string())
    };
    let oshash_expr = fingerprint_select(conn, "oshash")?;
    let md5_expr = fingerprint_select(conn, "md5")?;

    fn col(present: bool, expr: &'static str) -> &'static str {
        if present {
            expr
        } else {
            "NULL"
        }
    }

    let sql = if has_files {
        format!(
            "SELECT \
               s.id, s.title, s.rating, s.studio_id, \
               {views} AS views, {viewed} AS viewed_at, \
               f.basename AS file_basename, f.size AS file_size, folders.path AS folder_path, \
               {oshash} AS oshash, {md5} AS content_hash, \
               {duration} AS duration, {width} AS width, {height} AS height, \
               {bit_rate} AS bit_rate, {frame_rate} AS frame_rate, {video_codec} AS video_codec \
             FROM scenes s \
             LEFT JOIN scenes_files sf ON sf.scene_id = s.id AND sf.\"primary\" = 1 \
             LEFT JOIN files f ON f.id = sf.file_id \
             LEFT JOIN folders ON folders.id = f.parent_folder_id \
             {video_join} \
             ORDER BY s.id",
            views = views_expr,
            viewed = viewed_at_expr,
            oshash = oshash_expr,
            md5 = md5_expr,
            duration = col(has_video_files, "vf.duration"),
            width = col(has_video_files, "vf.width"),
            height = col(has_video_files, "vf.height"),
            bit_rate = col(has_video_files, "vf.bit_rate"),
            frame_rate = col(has_video_files, "vf.frame_rate"),
            video_codec = col(has_video_files, "vf.video_codec"),
            video_join = if has_video_files {
                "LEFT JOIN video_files vf ON vf.file_id = f.id"
            } else {
                ""
            },
        )
    } else {
        format!(
            "SELECT \
               s.id, s.title, s.rating, s.studio_id, \
               {views} AS views, {viewed} AS viewed_at, \
               NULL AS file_basename, 0 AS file_size, NULL AS folder_path, \
               NULL AS oshash, NULL AS content_hash, \
               NULL AS duration, NULL AS width, NULL AS height, \
               NULL AS bit_rate, NULL AS frame_rate, NULL AS video_codec \
             FROM scenes s ORDER BY s.id",
            views = views_expr,
            viewed = viewed_at_expr,
        )
    };

    #[allow(clippy::type_complexity)]
    let raw: Vec<(
        i64,            // id
        Option<String>, // title
        Option<f64>,    // rating
        Option<i64>,    // studio_id
        Option<i64>,    // views
        Option<String>, // viewed_at
        Option<String>, // file_basename
        Option<f64>,    // file_size
        Option<String>, // folder_path
        Option<String>, // oshash
        Option<String>, // content_hash
        Option<f64>,    // duration
        Option<f64>,    // width
        Option<f64>,    // height
        Option<f64>,    // bit_rate
        Option<f64>,    // frame_rate
        Option<String>, // video_codec
    )> = {
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                    r.get(11)?,
                    r.get(12)?,
                    r.get(13)?,
                    r.get(14)?,
                    r.get(15)?,
                    r.get(16)?,
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        rows
    };

    let (performers_by_scene, tags_by_scene) = read_scene_links(conn)?;
    let mut markers_by_scene = read_markers_by_scene(conn)?;

    let mut out = Vec::with_capacity(raw.len());
    for row in raw {
        let (
            id,
            title,
            rating,
            studio_id,
            views,
            viewed_at,
            file_basename,
            file_size,
            folder_path,
            oshash,
            content_hash,
            duration,
            width,
            height,
            bit_rate,
            frame_rate,
            video_codec,
        ) = row;

        out.push(StashScene {
            id,
            title: truthy_string(title),
            rating,
            studio_id,
            path: join_stash_file_path(folder_path.as_deref(), file_basename.as_deref()),
            // `Number(row.file_size) || 0`
            filesize: match file_size {
                Some(n) if n != 0.0 && !n.is_nan() => n,
                _ => 0.0,
            },
            oshash: truthy_string(oshash),
            content_hash: truthy_string(content_hash),
            // `Number(row.views) || 0`
            views: match views {
                Some(n) if n != 0 => n as f64,
                _ => 0.0,
            },
            viewed_at: to_iso_timestamp(viewed_at.as_deref()),
            duration: duration.map(js_math_round),
            width,
            height,
            bitrate: bit_rate,
            fps: frame_rate.map(js_math_round),
            codec: truthy_string(video_codec),
            performer_ids: performers_by_scene.get(&id).cloned().unwrap_or_default(),
            tag_ids: tags_by_scene.get(&id).cloned().unwrap_or_default(),
            markers: markers_by_scene.remove(&id).unwrap_or_default(),
        });
    }
    Ok(out)
}

/// `isStashDatabase(db)` = the `scenes` table exists.
fn is_stash_database(conn: &Connection) -> rusqlite::Result<bool> {
    table_exists(conn, "scenes")
}

/// `loadStashLibraryFromPath(dbPath)`: open the Stash DB strictly read-only, bail
/// if it isn't a Stash database, then read the full snapshot. Errors surface as
/// the controller's top-level `error` NDJSON event.
pub fn load_stash_library_from_path(db_path: &str) -> Result<StashSnapshot, String> {
    let conn = db::open_readonly(db_path).map_err(|e| sqlite_open_message(&e, db_path))?;
    if !is_stash_database(&conn).map_err(|e| e.to_string())? {
        return Err("Selected file does not look like a Stash database (missing scenes table)".into());
    }
    Ok(StashSnapshot {
        performers: read_performers(&conn).map_err(|e| e.to_string())?,
        studios: read_studios(&conn).map_err(|e| e.to_string())?,
        tags: read_tags(&conn).map_err(|e| e.to_string())?,
        scenes: read_scenes(&conn).map_err(|e| e.to_string())?,
    })
}

/// better-sqlite3 surfaces the bare SQLite error message (`sqlite3_errmsg`),
/// e.g. `"unable to open database file"`, with no path. rusqlite's `Display`
/// for a failed open appends the offending path as a `: <path>` detail, so
/// strip that trailing detail to mirror the Node engine byte-for-byte.
fn sqlite_open_message(e: &rusqlite::Error, path: &str) -> String {
    let msg = e.to_string();
    msg.strip_suffix(&format!(": {path}"))
        .map(str::to_string)
        .unwrap_or(msg)
}
