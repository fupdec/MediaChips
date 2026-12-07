//! Port of the Jellyfin/Emby import client — `packages/plugin-jellyfin/src/
//! server/jellyfinImport/jellyfinClient.ts` (the `listLibraries` path) plus
//! `normalizeJellyfinBaseUrl` from `mapEntities.ts`. Emby reuses this exact
//! MediaBrowser-compatible client (`packages/plugin-emby/...` just sets an
//! `oldId` prefix), so the `/api/emby/listLibraries` and (future)
//! `/api/jellyfin/listLibraries` endpoints share this code.
//!
//! Parity notes / known limits:
//!   * Only `list_libraries` is ported here — the deterministic, byte-verifiable
//!     surface. It is byte-verified against the Node oracle by pointing both
//!     runtimes at a local mock HTTP server (the base URL comes from the request
//!     body, so no env seam is needed — the harness simply passes the mock URL as
//!     `baseUrl` to both sides).
//!   * `loadLibrarySnapshot` / `updateItemMetadata` and the full import engine
//!     (`importJellyfinLibrary`, driving `/api/emby/streamImport`) are a large,
//!     DB-mutating pipeline left deferred, in the same category as the
//!     non-portable TasksBackups restore/create endpoints.

use std::collections::HashSet;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::validation::{js_number_to_string, js_to_number};

/// One `/Library/VirtualFolders` entry, shaped as `listLibraries` returns it.
/// Field order (and the `collectionType` null) matches the Node object exactly.
#[derive(Serialize)]
pub struct Library {
    pub id: String,
    pub name: String,
    #[serde(rename = "collectionType")]
    pub collection_type: Option<String>,
}

/// `normalizeJellyfinBaseUrl(baseUrl)` — `String(x||'').trim()` then strip any
/// trailing `/`.
fn normalize_base_url(base_url: &str) -> String {
    base_url.trim().trim_end_matches('/').to_string()
}

/// Public alias the import engine calls (same `normalizeJellyfinBaseUrl`).
pub fn normalize_jellyfin_base_url(base_url: &str) -> String {
    normalize_base_url(base_url)
}

/// `jellyfinOldId(prefix, kind, id)` = `` `${prefix}:${kind}:${id}` ``.
pub fn jellyfin_old_id(prefix: &str, kind: &str, id: &str) -> String {
    format!("{prefix}:{kind}:{id}")
}

/// JS `Math.round` — half rounds toward +Infinity (`floor(x + 0.5)`), unlike
/// Rust's `f64::round` which rounds half away from zero. Matches V8 for the
/// negative-half cases the Jellyfin tick/rating math can hit.
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// `mapJellyfinRatingToMediaChips(rating)`: Jellyfin's 0–10 community rating to
/// MediaChips' 0–5 scale. `None`/`NaN` -> `null`.
pub fn map_jellyfin_rating_to_mediachips(rating: Option<f64>) -> Option<f64> {
    let value = rating?;
    if value.is_nan() {
        return None;
    }
    if value <= 0.0 {
        return Some(0.0);
    }
    if value <= 5.0 {
        return Some(5.0_f64.min(js_round(value * 10.0) / 10.0));
    }
    Some(5.0_f64.min(js_round((value / 2.0) * 10.0) / 10.0))
}

/// `mapMediaChipsRatingToJellyfin(rating)`: MediaChips' 0–5 scale back to
/// Jellyfin's 0–10 community rating. Takes the raw `media.rating` value
/// (`null`/absent → `null`; `Number(rating)` NaN → `null`), exactly as the Node
/// engine passes `media.rating` straight in.
pub fn map_mediachips_rating_to_jellyfin(rating: Option<&Value>) -> Option<f64> {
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
            Some(10.0_f64.min(js_round(value * 2.0 * 10.0) / 10.0))
        }
    }
}

/// `parseJellyfinItemOldId(oldId, prefix)` — `jellyfin:item:{id}` /
/// `emby:item:{id}` → the remote item id (trimmed), or `None`. `String(oldId||'')`
/// is already a non-null string here, so only the trim + prefix logic remains.
pub fn parse_jellyfin_item_old_id(old_id: &str, prefix: &str) -> Option<String> {
    let raw = old_id.trim();
    let needle = format!("{prefix}:item:");
    let rest = raw.strip_prefix(&needle)?;
    let id = rest.trim();
    if id.is_empty() {
        None
    } else {
        Some(id.to_string())
    }
}

/// `ticksToSeconds(ticks)`: `10_000_000` ticks = 1 second. The argument is the
/// already-`Number()`-coerced tick value (`NaN` for a nullish/absent source),
/// and a `NaN` input yields `null` exactly as `Number.isNaN(Number(ticks))` does.
fn ticks_to_seconds(ticks: f64) -> Option<f64> {
    if ticks.is_nan() {
        return None;
    }
    Some(js_round(ticks / 10_000_000.0))
}

/// `markerTimeSeconds(seconds)` = `Math.max(0, Math.round(Number(seconds) || 0))`.
pub fn marker_time_seconds(seconds: f64) -> f64 {
    let base = if seconds == 0.0 || seconds.is_nan() {
        0.0
    } else {
        seconds
    };
    js_round(base).max(0.0)
}

/// `asRecord(value)` for a borrowed optional field.
fn as_record(v: Option<&Value>) -> Option<&Map<String, Value>> {
    match v {
        Some(Value::Object(m)) => Some(m),
        _ => None,
    }
}

/// `asArray(value)` — the array's elements, or an empty slice for anything else.
fn as_array_vals(v: Option<&Value>) -> &[Value] {
    match v {
        Some(Value::Array(a)) => a.as_slice(),
        _ => &[],
    }
}

/// One harvested entity (`{ id, name }`), in first-seen order.
pub struct NamedEntity {
    pub id: String,
    pub name: String,
}

/// A parsed chapter marker (`parseChapter`).
pub struct Chapter {
    pub name: Option<String>,
    pub start_seconds: f64,
}

/// A parsed media item (`parseMediaItem`). `type` is dropped — the engine never
/// reads it.
pub struct ParsedItem {
    pub id: String,
    pub name: String,
    pub path: Option<String>,
    pub series_id: Option<String>,
    pub filesize: Option<f64>,
    pub duration: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub bitrate: Option<f64>,
    pub codec: Option<String>,
    pub community_rating: Option<f64>,
    pub play_count: f64,
    pub last_played_date: Option<String>,
    pub person_ids: Vec<String>,
    pub genre_ids: Vec<String>,
    pub studio_ids: Vec<String>,
    pub chapters: Vec<Chapter>,
}

/// `loadLibrarySnapshot` result — each entity list in first-seen (Map insertion)
/// order, which is observable in the NDJSON entity progress stream.
pub struct Snapshot {
    pub people: Vec<NamedEntity>,
    pub genres: Vec<NamedEntity>,
    pub studios: Vec<NamedEntity>,
    pub series: Vec<NamedEntity>,
    pub items: Vec<ParsedItem>,
}

/// The joined `Fields` query for the Movie/Episode fetch, verbatim from the
/// Node `itemFields` list.
const ITEM_FIELDS: &str = "Path,MediaSources,MediaStreams,Genres,GenreItems,People,Studios,\
ProviderIds,CommunityRating,RunTimeTicks,Width,Height,Bitrate,Chapters,SeriesId,SeriesName,UserData";

/// `String(value)` for the scalar kinds a VirtualFolder field holds.
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        other => other.to_string(),
    }
}

/// `asString(value)`: `null` for nullish; otherwise `String(value).trim()`
/// collapsed to `null` when empty.
fn as_string(v: Option<&Value>) -> Option<String> {
    match v {
        None | Some(Value::Null) => None,
        Some(val) => {
            let text = js_string(val);
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
    }
}

/// `createJellyfinClient(...).listLibraries()` collapsed into one call.
///
/// Mirrors the controller path: the client constructor throws
/// `'Jellyfin server URL is required'` / `'Jellyfin API key is required'` for a
/// blank (post-normalize / post-trim) base URL or key, and `request()` throws
/// `Jellyfin request failed (<status> <statusText>)[: <body 200>]` on a non-2xx
/// response. Every error is surfaced as its JS `err.message` string, which the
/// controller renders into `{ ok: false, error }`.
pub async fn list_libraries(base_url: &str, api_key: &str) -> Result<Vec<Library>, String> {
    let base = normalize_base_url(base_url);
    let key = api_key.trim();
    if base.is_empty() {
        return Err("Jellyfin server URL is required".into());
    }
    if key.is_empty() {
        return Err("Jellyfin API key is required".into());
    }

    // `new URL(pathname.replace(/^\//, ''), `${baseUrl}/`)`.
    let root = reqwest::Url::parse(&format!("{base}/")).map_err(|e| e.to_string())?;
    let url = root
        .join("Library/VirtualFolders")
        .map_err(|e| e.to_string())?;

    let client = reqwest::Client::new();
    let resp = client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/json")
        .header("X-Emby-Token", key)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("MediaBrowser Token=\"{key}\""),
        )
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let status = resp.status();
    if !status.is_success() {
        // `Jellyfin request failed (${status} ${statusText})${text ? `: ${…}` : ''}`.
        let reason = status.canonical_reason().unwrap_or("");
        let body = resp.text().await.unwrap_or_default();
        let slice: String = body.chars().take(200).collect();
        let suffix = if slice.is_empty() {
            String::new()
        } else {
            format!(": {slice}")
        };
        return Err(format!(
            "Jellyfin request failed ({} {}){}",
            status.as_u16(),
            reason,
            suffix
        ));
    }

    // 204 -> null; non-JSON -> text|null; both become `asArray(payload) = []`.
    if status.as_u16() == 204 {
        return Ok(Vec::new());
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if !content_type.contains("application/json") {
        return Ok(Vec::new());
    }
    let text = resp.text().await.map_err(|e| e.to_string())?;
    let payload: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;

    let folders = match payload {
        Value::Array(a) => a,
        _ => return Ok(Vec::new()),
    };

    let mut out: Vec<Library> = Vec::new();
    for entry in &folders {
        // `asRecord(entry) || {}`: a non-object row contributes only defaults.
        let row = entry.as_object();
        let get = |k: &str| row.and_then(|m| m.get(k));
        // id = ItemId || Guid || Name || ''.
        let id = as_string(get("ItemId"))
            .or_else(|| as_string(get("Guid")))
            .or_else(|| as_string(get("Name")))
            .unwrap_or_default();
        // `.filter(lib => lib.id)` — drop blank ids.
        if id.is_empty() {
            continue;
        }
        let name = as_string(get("Name")).unwrap_or_else(|| "Library".into());
        let collection_type = as_string(get("CollectionType"));
        out.push(Library {
            id,
            name,
            collection_type,
        });
    }
    Ok(out)
}

/// `createJellyfinClient(...)` page size.
const PAGE_SIZE: usize = 200;

/// JS truthiness for a JSON value (used for the `a || b` picks in parsing):
/// `null`, `false`, `0`/`NaN`, and `""` are falsy; everything else — arrays and
/// objects included — is truthy.
fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `x != null ? Number(x) : null` for a borrowed optional field.
fn num_from(v: Option<&Value>) -> Option<f64> {
    v.filter(|v| !v.is_null()).map(js_to_number)
}

/// `[...new Set(values)]` — drop later duplicates, keep first-seen order.
fn dedup_preserve(values: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(values.len());
    for v in values {
        if seen.insert(v.clone()) {
            out.push(v);
        }
    }
    out
}

/// `client.request(pathname, query)` — the GET path, returning the parsed JSON
/// value. A 204 and a non-JSON empty body both yield `Value::Null`; a non-JSON
/// non-empty body yields its text as a `Value::String`; a non-2xx status throws
/// the same `Jellyfin request failed (...)` message `list_libraries` builds.
async fn request_json(
    client: &reqwest::Client,
    base: &str,
    key: &str,
    pathname: &str,
    query: &[(&str, String)],
) -> Result<Value, String> {
    let root = reqwest::Url::parse(&format!("{base}/")).map_err(|e| e.to_string())?;
    let mut url = root
        .join(pathname.trim_start_matches('/'))
        .map_err(|e| e.to_string())?;
    {
        let mut qp = url.query_pairs_mut();
        for (k, v) in query {
            // `if (value == null || value === '') continue;`
            if v.is_empty() {
                continue;
            }
            qp.append_pair(k, v);
        }
    }

    let resp = client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/json")
        .header("X-Emby-Token", key)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("MediaBrowser Token=\"{key}\""),
        )
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let status = resp.status();
    if !status.is_success() {
        let reason = status.canonical_reason().unwrap_or("");
        let body = resp.text().await.unwrap_or_default();
        let slice: String = body.chars().take(200).collect();
        let suffix = if slice.is_empty() {
            String::new()
        } else {
            format!(": {slice}")
        };
        return Err(format!(
            "Jellyfin request failed ({} {}){}",
            status.as_u16(),
            reason,
            suffix
        ));
    }
    if status.as_u16() == 204 {
        return Ok(Value::Null);
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if !content_type.contains("application/json") {
        let text = resp.text().await.unwrap_or_default();
        return Ok(if text.is_empty() {
            Value::Null
        } else {
            Value::String(text)
        });
    }
    let text = resp.text().await.map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// `fetchAllItems(query)` — page through `/Items` (200 per page), collecting
/// every record-shaped entry.
async fn fetch_all_items(
    client: &reqwest::Client,
    base: &str,
    key: &str,
    base_query: &[(&str, String)],
) -> Result<Vec<Map<String, Value>>, String> {
    let mut items: Vec<Map<String, Value>> = Vec::new();
    let mut start_index: i64 = 0;
    loop {
        let mut query: Vec<(&str, String)> = base_query.to_vec();
        query.push(("Recursive", "true".to_string()));
        query.push(("StartIndex", start_index.to_string()));
        query.push(("Limit", PAGE_SIZE.to_string()));
        query.push(("EnableTotalRecordCount", "true".to_string()));
        let payload = request_json(client, base, key, "/Items", &query).await?;
        let payload_obj = payload.as_object();

        let items_val = payload_obj.and_then(|m| m.get("Items"));
        let page: Vec<Map<String, Value>> = as_array_vals(items_val)
            .iter()
            .filter_map(|v| v.as_object().cloned())
            .collect();
        let page_len = page.len();
        items.extend(page);

        let total = payload_obj
            .and_then(|m| m.get("TotalRecordCount"))
            .map(js_to_number)
            .unwrap_or(f64::NAN);
        start_index += page_len as i64;

        if page_len == 0
            || (total.is_finite() && (start_index as f64) >= total)
            || page_len < PAGE_SIZE
        {
            break;
        }
    }
    Ok(items)
}

/// `parseChapter(raw)` — a chapter row with a valid `StartPositionTicks`, or
/// `None`.
fn parse_chapter(raw: &Value) -> Option<Chapter> {
    let row = raw.as_object()?;
    let ticks = match row.get("StartPositionTicks") {
        Some(v) => js_to_number(v),
        None => f64::NAN,
    };
    let start_seconds = ticks_to_seconds(ticks)?;
    Some(Chapter {
        name: as_string(row.get("Name")),
        start_seconds,
    })
}

/// `parseMediaItem(raw)` — the item object, or `None` when it has no id. `raw`
/// is already a record (the fetch filters non-records out).
fn parse_media_item(raw: &Map<String, Value>) -> Option<ParsedItem> {
    let id = as_string(raw.get("Id"))?;

    let media_sources: Vec<&Map<String, Value>> = as_array_vals(raw.get("MediaSources"))
        .iter()
        .filter_map(|v| v.as_object())
        .collect();
    let primary = media_sources.first().copied();

    let path = as_string(raw.get("Path")).or_else(|| as_string(primary.and_then(|p| p.get("Path"))));

    // `primary?.MediaStreams || raw.MediaStreams`.
    let streams_src = {
        let p = primary.and_then(|p| p.get("MediaStreams"));
        match p {
            Some(v) if js_truthy(v) => Some(v),
            _ => raw.get("MediaStreams"),
        }
    };
    let streams: Vec<&Map<String, Value>> = as_array_vals(streams_src)
        .iter()
        .filter_map(|v| v.as_object())
        .collect();
    let video_stream = streams
        .iter()
        .copied()
        .find(|s| as_string(s.get("Type")).as_deref() == Some("Video"));

    let people: Vec<&Map<String, Value>> = as_array_vals(raw.get("People"))
        .iter()
        .filter_map(|v| v.as_object())
        .collect();
    let mut person_ids_raw: Vec<String> = Vec::new();
    for person in &people {
        let ptype = as_string(person.get("Type")).unwrap_or_default().to_lowercase();
        if !(ptype.is_empty() || ptype == "actor" || ptype == "gueststar") {
            continue;
        }
        if let Some(pid) = as_string(person.get("Id")) {
            person_ids_raw.push(pid);
        }
    }
    let person_ids = dedup_preserve(person_ids_raw);

    let genre_items: Vec<&Map<String, Value>> = as_array_vals(raw.get("GenreItems"))
        .iter()
        .filter_map(|v| v.as_object())
        .collect();
    let mut genre_ids_raw: Vec<String> =
        genre_items.iter().filter_map(|g| as_string(g.get("Id"))).collect();
    if genre_ids_raw.is_empty() {
        genre_ids_raw = as_array_vals(raw.get("Genres"))
            .iter()
            .filter_map(|n| as_string(Some(n)))
            .map(|name| format!("name:{name}"))
            .collect();
    }
    let genre_ids = dedup_preserve(genre_ids_raw);

    let studios: Vec<&Map<String, Value>> = as_array_vals(raw.get("Studios"))
        .iter()
        .filter_map(|v| v.as_object())
        .collect();
    let studio_ids_raw: Vec<String> =
        studios.iter().filter_map(|s| as_string(s.get("Id"))).collect();
    let studio_ids = dedup_preserve(studio_ids_raw);

    let user_data = as_record(raw.get("UserData"));

    let filesize = num_from(primary.and_then(|p| p.get("Size")));

    // `Number(raw.RunTimeTicks ?? primary?.RunTimeTicks)`.
    let rt = raw
        .get("RunTimeTicks")
        .filter(|v| !v.is_null())
        .or_else(|| primary.and_then(|p| p.get("RunTimeTicks")).filter(|v| !v.is_null()));
    let duration = ticks_to_seconds(rt.map(js_to_number).unwrap_or(f64::NAN));

    let width = num_from(video_stream.and_then(|s| s.get("Width"))).or_else(|| num_from(raw.get("Width")));
    let height =
        num_from(video_stream.and_then(|s| s.get("Height"))).or_else(|| num_from(raw.get("Height")));
    let bitrate =
        num_from(primary.and_then(|p| p.get("Bitrate"))).or_else(|| num_from(raw.get("Bitrate")));
    let codec = as_string(video_stream.and_then(|s| s.get("Codec")));
    let community_rating = num_from(raw.get("CommunityRating"));

    // `Number(userData?.PlayCount) || 0`.
    let play_count = {
        let n = user_data
            .and_then(|u| u.get("PlayCount"))
            .map(js_to_number)
            .unwrap_or(f64::NAN);
        if n == 0.0 || n.is_nan() {
            0.0
        } else {
            n
        }
    };
    let last_played_date = as_string(user_data.and_then(|u| u.get("LastPlayedDate")));
    let series_id = as_string(raw.get("SeriesId"));
    let name = as_string(raw.get("Name")).unwrap_or_else(|| id.clone());
    let chapters: Vec<Chapter> = as_array_vals(raw.get("Chapters"))
        .iter()
        .filter_map(parse_chapter)
        .collect();

    Some(ParsedItem {
        id,
        name,
        path,
        series_id,
        filesize,
        duration,
        width,
        height,
        bitrate,
        codec,
        community_rating,
        play_count,
        last_played_date,
        person_ids,
        genre_ids,
        studio_ids,
        chapters,
    })
}

/// Add `{id, name}` to `list` only when `id` is first-seen (first-seen wins,
/// mirroring `Map.set` guarded by `has`).
fn push_entity(list: &mut Vec<NamedEntity>, seen: &mut HashSet<String>, id: String, name: String) {
    if seen.insert(id.clone()) {
        list.push(NamedEntity { id, name });
    }
}

/// `loadLibrarySnapshot(libraryIds)` — harvest people/genres/studios/series (in
/// first-seen order) and parse every Movie/Episode item across the selected
/// libraries (or all libraries when none are selected).
pub async fn load_library_snapshot(
    base_url: &str,
    api_key: &str,
    library_ids: Option<Vec<String>>,
) -> Result<Snapshot, String> {
    let base = normalize_base_url(base_url);
    let key = api_key.trim();
    if base.is_empty() {
        return Err("Jellyfin server URL is required".into());
    }
    if key.is_empty() {
        return Err("Jellyfin API key is required".into());
    }
    let client = reqwest::Client::new();

    // `(libraryIds || []).map(id => String(id).trim()).filter(Boolean)`.
    let selected_ids: Vec<String> = library_ids
        .unwrap_or_default()
        .iter()
        .map(|id| id.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let library_ids_to_scan: Vec<String> = if !selected_ids.is_empty() {
        selected_ids
    } else {
        list_libraries(base_url, api_key)
            .await?
            .into_iter()
            .map(|l| l.id)
            .collect()
    };

    let mut people: Vec<NamedEntity> = Vec::new();
    let mut people_seen: HashSet<String> = HashSet::new();
    let mut genres: Vec<NamedEntity> = Vec::new();
    let mut genres_seen: HashSet<String> = HashSet::new();
    let mut studios: Vec<NamedEntity> = Vec::new();
    let mut studios_seen: HashSet<String> = HashSet::new();
    let mut series: Vec<NamedEntity> = Vec::new();
    let mut series_seen: HashSet<String> = HashSet::new();
    let mut items: Vec<ParsedItem> = Vec::new();

    for library_id in &library_ids_to_scan {
        let raw_items = fetch_all_items(
            &client,
            &base,
            key,
            &[
                ("ParentId", library_id.clone()),
                ("IncludeItemTypes", "Movie,Episode".to_string()),
                ("Fields", ITEM_FIELDS.to_string()),
            ],
        )
        .await?;

        for raw in &raw_items {
            // People harvest (actor/gueststar/untyped, id and name required).
            for person in as_array_vals(raw.get("People")).iter().filter_map(|v| v.as_object()) {
                let ptype = as_string(person.get("Type")).unwrap_or_default().to_lowercase();
                if !ptype.is_empty() && ptype != "actor" && ptype != "gueststar" {
                    continue;
                }
                if let (Some(id), Some(name)) =
                    (as_string(person.get("Id")), as_string(person.get("Name")))
                {
                    push_entity(&mut people, &mut people_seen, id, name);
                }
            }

            // Genres: prefer GenreItems, else fall back to the Genres name list.
            let genre_items: Vec<&Map<String, Value>> = as_array_vals(raw.get("GenreItems"))
                .iter()
                .filter_map(|v| v.as_object())
                .collect();
            if !genre_items.is_empty() {
                for genre in &genre_items {
                    if let (Some(id), Some(name)) =
                        (as_string(genre.get("Id")), as_string(genre.get("Name")))
                    {
                        push_entity(&mut genres, &mut genres_seen, id, name);
                    }
                }
            } else {
                for genre_name in as_array_vals(raw.get("Genres")) {
                    if let Some(name) = as_string(Some(genre_name)) {
                        let id = format!("name:{name}");
                        push_entity(&mut genres, &mut genres_seen, id, name);
                    }
                }
            }

            // Studios.
            for studio in as_array_vals(raw.get("Studios")).iter().filter_map(|v| v.as_object()) {
                if let (Some(id), Some(name)) =
                    (as_string(studio.get("Id")), as_string(studio.get("Name")))
                {
                    push_entity(&mut studios, &mut studios_seen, id, name);
                }
            }

            // Series from the episode's SeriesId/SeriesName.
            if let (Some(id), Some(name)) =
                (as_string(raw.get("SeriesId")), as_string(raw.get("SeriesName")))
            {
                push_entity(&mut series, &mut series_seen, id, name);
            }

            if let Some(item) = parse_media_item(raw) {
                items.push(item);
            }
        }

        let series_items = fetch_all_items(
            &client,
            &base,
            key,
            &[
                ("ParentId", library_id.clone()),
                ("IncludeItemTypes", "Series".to_string()),
                ("Fields", "ProviderIds".to_string()),
            ],
        )
        .await?;
        for raw in &series_items {
            if let (Some(id), Some(name)) =
                (as_string(raw.get("Id")), as_string(raw.get("Name")))
            {
                push_entity(&mut series, &mut series_seen, id, name);
            }
        }
    }

    Ok(Snapshot {
        people,
        genres,
        studios,
        series,
        items,
    })
}

/// `encodeURIComponent(str)` — percent-encode every byte except the unreserved
/// set `A-Za-z0-9 - _ . ! ~ * ' ( )`. Used to build the `/Items/{id}` path the
/// Node client assembles with `encodeURIComponent(id)` before `new URL(...)`.
fn encode_uri_component(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        let unreserved = b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')');
        if unreserved {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

/// `client.request(pathname, {}, init)` for the push path — a GET or POST that
/// mirrors `request()` exactly: builds `new URL(pathname.replace(/^\//,''),
/// base+'/')`, sends the MediaBrowser headers (plus `Content-Type` + a JSON body
/// for POST), throws `Jellyfin request failed (...)` on a non-2xx status, and
/// otherwise returns the parsed value (204 / non-JSON handled as `null` / text).
/// The POST caller discards the value, matching Node.
async fn push_request(
    client: &reqwest::Client,
    base: &str,
    key: &str,
    pathname: &str,
    method: reqwest::Method,
    body: Option<&Value>,
) -> Result<Value, String> {
    let root = reqwest::Url::parse(&format!("{base}/")).map_err(|e| e.to_string())?;
    let url = root
        .join(pathname.trim_start_matches('/'))
        .map_err(|e| e.to_string())?;

    let mut req = client
        .request(method, url)
        .header(reqwest::header::ACCEPT, "application/json")
        .header("X-Emby-Token", key)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("MediaBrowser Token=\"{key}\""),
        );
    if let Some(b) = body {
        req = req
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(serde_json::to_string(b).map_err(|e| e.to_string())?);
    }

    let resp = req.send().await.map_err(|e| e.to_string())?;
    let status = resp.status();
    if !status.is_success() {
        let reason = status.canonical_reason().unwrap_or("");
        let text = resp.text().await.unwrap_or_default();
        let slice: String = text.chars().take(200).collect();
        let suffix = if slice.is_empty() {
            String::new()
        } else {
            format!(": {slice}")
        };
        return Err(format!(
            "Jellyfin request failed ({} {}){}",
            status.as_u16(),
            reason,
            suffix
        ));
    }
    if status.as_u16() == 204 {
        return Ok(Value::Null);
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if !content_type.contains("application/json") {
        let text = resp.text().await.unwrap_or_default();
        return Ok(if text.is_empty() {
            Value::Null
        } else {
            Value::String(text)
        });
    }
    let text = resp.text().await.map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// `JSON.stringify(Number(x))` fidelity for the `CommunityRating` we inject:
/// an integral value serializes without a decimal (`10` not `10.0`), everything
/// else uses the normal shortest float form.
fn js_number_value(n: f64) -> Value {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 9.007_199_254_740_992e15 {
        Value::from(n as i64)
    } else {
        serde_json::Number::from_f64(n)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

/// `client.updateItemMetadata(itemId, { communityRating, genres })`: GET the
/// remote item, merge `CommunityRating` + `Genres` over it (spread order: keep an
/// existing key's position, append a new one — `CommunityRating` then `Genres`),
/// and POST the full body back. `community_rating` is the already-mapped value
/// (`None` → JSON `null`); `genres` are re-`trim`med and the empties dropped,
/// exactly as `genres.map(...).filter(Boolean)`.
pub async fn update_item_metadata(
    client: &reqwest::Client,
    base: &str,
    key: &str,
    item_id: &str,
    community_rating: Option<f64>,
    genres: &[String],
) -> Result<(), String> {
    let id = item_id.trim();
    if id.is_empty() {
        return Err("Jellyfin item id is required".into());
    }
    let pathname = format!("/Items/{}", encode_uri_component(id));
    let existing = push_request(client, base, key, &pathname, reqwest::Method::GET, None).await?;
    let mut next = match existing {
        Value::Object(m) => m,
        _ => return Err(format!("Jellyfin item not found: {id}")),
    };
    // `updates` always carries `communityRating` → always assigned.
    next.insert(
        "CommunityRating".into(),
        match community_rating {
            None => Value::Null,
            Some(n) => js_number_value(n),
        },
    );
    // `updates.genres` is always a (truthy) array → always assigned.
    let genres_arr: Vec<Value> = genres
        .iter()
        .map(|g| g.trim().to_string())
        .filter(|g| !g.is_empty())
        .map(Value::String)
        .collect();
    next.insert("Genres".into(), Value::Array(genres_arr));

    push_request(
        client,
        base,
        key,
        &pathname,
        reqwest::Method::POST,
        Some(&Value::Object(next)),
    )
    .await?;
    Ok(())
}
