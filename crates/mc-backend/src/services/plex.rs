//! Port of the Plex import client — `packages/plugin-plex/src/server/plexImport/
//! plexClient.ts` plus `normalizePlexBaseUrl` / `mapPlexRating` / `msToSeconds`
//! from `mapEntities.ts`. Unlike Emby/Jellyfin, Plex speaks its own API: a
//! different header set (`X-Plex-Token` + client identity headers), the
//! `/library/sections` endpoints, a `{ MediaContainer: { Directory | Metadata } }`
//! envelope, and a library shape of `{ id, name, type }` (not `collectionType`).
//!
//! Two surfaces are ported:
//!   * [`list_libraries`] (`/api/plex/listLibraries`) — the simple proxy.
//!   * [`load_library_snapshot`] — the read-only half of the import engine's
//!     client. The DB-mutating engine itself is shared with Jellyfin
//!     ([`crate::services::jellyfin_import::run_import`]); the two differ only in
//!     the oldId prefix (`plex`) and the rating mapper ([`map_plex_rating`]), so
//!     the Plex item's raw rating is carried in `ParsedItem::community_rating`
//!     and the Plex mapper is injected at the call site.
//!
//! Parity notes / known limits:
//!   * `request()` calls `response.json()` UNCONDITIONALLY on a 2xx response —
//!     there is NO 204 / non-JSON handling (that is Jellyfin-only). An empty or
//!     non-JSON 2xx body makes `response.json()` throw, surfaced as a JS
//!     engine-specific JSON-parse message that does not match serde, so those
//!     degenerate responses are not byte-verified; a real Plex server always
//!     returns a JSON object here.
//!   * `new Date(ms).toISOString()` throws `RangeError: Invalid time value` for a
//!     non-finite / out-of-range millisecond value; [`js_date_to_iso`] returns
//!     `None` there and the caller surfaces that engine-specific message, which
//!     is likewise not byte-verified (a real Plex `lastViewedAt` is a finite
//!     epoch-seconds integer).

use std::collections::HashSet;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::services::jellyfin::{Chapter, NamedEntity, ParsedItem, Snapshot};
use crate::validation::{js_number_to_string, js_to_number};

/// One `/library/sections` entry, shaped as `listLibraries` returns it.
/// Field order (and the `type` null) matches the Node object exactly.
#[derive(Serialize)]
pub struct Library {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: Option<String>,
}

/// `normalizePlexBaseUrl(baseUrl)` — `String(x||'').trim()` then strip ALL
/// trailing `/` (`replace(/\/+$/, '')`).
fn normalize_base_url(base_url: &str) -> String {
    base_url.trim().trim_end_matches('/').to_string()
}

/// `String(value)` for the scalar kinds a Plex field holds.
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        other => other.to_string(),
    }
}

/// `text(value)`: `null` for nullish, otherwise `String(value).trim()`, collapsed
/// to `null` when empty.
fn text(v: Option<&Value>) -> Option<String> {
    match v {
        None | Some(Value::Null) => None,
        Some(val) => {
            let s = js_string(val);
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
    }
}

/// `record(value)`: the value iff it is a plain object, else `None`.
fn record(v: Option<&Value>) -> Option<&Map<String, Value>> {
    v.and_then(|val| val.as_object())
}

/// `array(value)`: the array's elements, or an empty slice for anything else.
fn array(v: Option<&Value>) -> &[Value] {
    match v {
        Some(Value::Array(a)) => a.as_slice(),
        _ => &[],
    }
}

/// JS `Math.round` — half rounds toward +Infinity (`floor(x + 0.5)`).
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// `mapPlexRating(rating)`: Plex's 0–10 rating to MediaChips' 0–5 scale —
/// `Math.max(0, Math.min(5, Math.round((rating/2)*10)/10))`. `None`/`NaN` → `null`.
/// The raw rating is carried in `ParsedItem::community_rating`.
pub fn map_plex_rating(rating: Option<f64>) -> Option<f64> {
    let value = rating?;
    if value.is_nan() {
        return None;
    }
    let scaled = js_round((value / 2.0) * 10.0) / 10.0;
    Some(0.0_f64.max(5.0_f64.min(scaled)))
}

/// `Number(x)` where a MISSING property is JS `undefined` → `NaN` (NOT `null`,
/// which coerces to `0`). JSON has no `undefined`, so an absent key (`None`)
/// stands in for it; a present `null` still goes through [`js_to_number`] (→ 0).
fn js_number_opt(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(val) => js_to_number(val),
    }
}

/// `msToSeconds(ms)` = `Math.max(0, Math.round(Number(ms)/1000))`; `null`/`NaN`
/// (`ms == null || Number.isNaN(Number(ms))`) → `None`. The caller passes the
/// already-`Number()`-coerced value (`NaN` for a nullish/absent source).
fn ms_to_seconds(milliseconds: f64) -> Option<f64> {
    if milliseconds.is_nan() {
        return None;
    }
    Some(0.0_f64.max(js_round(milliseconds / 1000.0)))
}

/// `encodeURIComponent(str)` — percent-encode every byte except the unreserved
/// set `A-Za-z0-9 - _ . ! ~ * ' ( )`.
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

/// `new Date(ms).toISOString()`. `ms` is the already-computed millisecond value
/// (`Number(lastViewedAt) * 1000`). Returns `None` for a non-finite or
/// out-of-range (`|ms| > 8.64e15`) value, where JS yields an Invalid Date and
/// `toISOString` throws `RangeError: Invalid time value`.
fn js_date_to_iso(ms: f64) -> Option<String> {
    if !ms.is_finite() || ms.abs() > 8.64e15 {
        return None;
    }
    // `TimeClip` → ToInteger (truncate toward zero).
    let ms_int = ms.trunc() as i64;
    let day_ms: i64 = 86_400_000;
    // Floor division so the time-of-day remainder is always in [0, day_ms).
    let days = ms_int.div_euclid(day_ms);
    let tod = ms_int.rem_euclid(day_ms);
    let millis = tod % 1000;
    let secs = (tod / 1000) % 60;
    let mins = (tod / 60_000) % 60;
    let hours = tod / 3_600_000;

    // civil_from_days (Howard Hinnant): days since 1970-01-01 → (y, m, d).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let y = if m <= 2 { year + 1 } else { year };

    // Year rendering: 4 digits for [0, 9999], else signed 6-digit extended form.
    let year_str = if (0..=9999).contains(&y) {
        format!("{:04}", y)
    } else if y < 0 {
        format!("-{:06}", -y)
    } else {
        format!("+{:06}", y)
    };

    Some(format!(
        "{}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        year_str, m, d, hours, mins, secs, millis
    ))
}

/// Shared `request(pathname)` — `new URL(pathname.replace(/^\//,''), base+'/')`,
/// the Plex header set, a `Plex request failed (...)` error on a non-2xx status,
/// otherwise the unconditionally-parsed JSON value.
async fn request(
    client: &reqwest::Client,
    base: &str,
    token: &str,
    pathname: &str,
) -> Result<Value, String> {
    let rel = pathname.strip_prefix('/').unwrap_or(pathname);
    let root = reqwest::Url::parse(&format!("{base}/")).map_err(|e| e.to_string())?;
    let url = root.join(rel).map_err(|e| e.to_string())?;

    let resp = client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/json")
        .header("X-Plex-Token", token)
        .header("X-Plex-Client-Identifier", "mediachips-import")
        .header("X-Plex-Product", "MediaChips")
        .header("X-Plex-Version", "1.0")
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let status = resp.status();
    if !status.is_success() {
        // `Plex request failed (${status} ${statusText})${text ? `: ${…}` : ''}`.
        let reason = status.canonical_reason().unwrap_or("");
        let body = resp.text().await.unwrap_or_default();
        let slice: String = body.chars().take(200).collect();
        let suffix = if slice.is_empty() {
            String::new()
        } else {
            format!(": {slice}")
        };
        return Err(format!(
            "Plex request failed ({} {}){}",
            status.as_u16(),
            reason,
            suffix
        ));
    }

    // `return (await response.json())` — unconditional parse (no 204 / non-JSON
    // special-casing). A parse failure propagates as an engine-specific message.
    let text_body = resp.text().await.map_err(|e| e.to_string())?;
    serde_json::from_str(&text_body).map_err(|e| e.to_string())
}

/// `createPlexClient(...).listLibraries()` over a shared request.
fn list_libraries_from_payload(payload: &Value) -> Vec<Library> {
    let directory = array(record(payload.get("MediaContainer")).and_then(|mc| mc.get("Directory")));
    let mut out: Vec<Library> = Vec::new();
    for entry in directory {
        let Some(row) = entry.as_object() else {
            continue; // `.map(record).filter(Boolean)` drops non-objects.
        };
        // id = text(row.key) || ''.
        let id = text(row.get("key")).unwrap_or_default();
        // `.filter(library => library.id)` — drop blank ids.
        if id.is_empty() {
            continue;
        }
        let name = text(row.get("title")).unwrap_or_else(|| "Library".into());
        let kind = text(row.get("type"));
        out.push(Library { id, name, kind });
    }
    out
}

/// `createPlexClient` constructor guards, shared by both public entry points.
fn client_guards(base_url: &str, token: &str) -> Result<(String, String), String> {
    let base = normalize_base_url(base_url);
    let token = token.trim().to_string();
    if base.is_empty() {
        return Err("Plex server URL is required".into());
    }
    if token.is_empty() {
        return Err("Plex token is required".into());
    }
    Ok((base, token))
}

/// POST /api/plex/listLibraries proxy. Mirrors the controller path: the
/// constructor throws `'Plex server URL is required'` / `'Plex token is required'`
/// for a blank (post-normalize / post-trim) base URL or token, and `request()`
/// throws `Plex request failed (<status> <statusText>)[: <body 200>]` on a
/// non-2xx response. Every error is surfaced as its JS `err.message` string.
pub async fn list_libraries(base_url: &str, token: &str) -> Result<Vec<Library>, String> {
    let (base, token) = client_guards(base_url, token)?;
    let client = reqwest::Client::new();
    let payload = request(&client, &base, &token, "/library/sections").await?;
    Ok(list_libraries_from_payload(&payload))
}

/// Insertion-ordered `{ id, name }` set — mirrors a JS `Map` keyed by id, whose
/// iteration order is observable in the import's NDJSON entity progress stream.
struct OrderedEntities {
    list: Vec<NamedEntity>,
    seen: HashSet<String>,
}

impl OrderedEntities {
    fn new() -> Self {
        Self {
            list: Vec::new(),
            seen: HashSet::new(),
        }
    }

    /// `if (id && name && !target.has(id)) target.set(id, { id, name })`.
    fn insert(&mut self, id: String, name: String) {
        if !self.seen.contains(&id) {
            self.seen.insert(id.clone());
            self.list.push(NamedEntity { id, name });
        }
    }
}

/// `collect(entities, target)` — harvest `{ id, name }` from a Role/Genre array.
/// `id = text(entity.id) || (name ? `name:${name}` : null)`, both required.
fn collect(entities: &[Value], target: &mut OrderedEntities) {
    for entity in entities {
        let Some(obj) = entity.as_object() else {
            continue; // `.map(record).filter(Boolean)`.
        };
        let name = text(obj.get("tag"));
        let id = match text(obj.get("id")) {
            Some(i) => Some(i),
            None => name.as_ref().map(|n| format!("name:{n}")),
        };
        if let (Some(id), Some(name)) = (id, name) {
            target.insert(id, name);
        }
    }
}

/// `parseItem(raw)` — build a `ParsedItem` from a Plex Metadata object, or `None`
/// when `ratingKey` is blank. Returns `Err` only if a `lastViewedAt` date is
/// invalid (the JS `toISOString` throw).
fn parse_item(raw: &Map<String, Value>) -> Result<Option<ParsedItem>, String> {
    let Some(id) = text(raw.get("ratingKey")) else {
        return Ok(None);
    };

    let media = record(array(raw.get("Media")).first());
    let part = record(array(media.and_then(|m| m.get("Part"))).first());

    // name = text(titleSort) || text(title) || id.
    let name = text(raw.get("titleSort"))
        .or_else(|| text(raw.get("title")))
        .unwrap_or_else(|| id.clone());

    let path = text(part.and_then(|p| p.get("file")));
    let series_id = text(raw.get("grandparentRatingKey"));

    // filesize/width/bitrate: `media?.X == null ? null : Number(media.X)`.
    let media_num = |key: &str| -> Option<f64> {
        match media.and_then(|m| m.get(key)) {
            None | Some(Value::Null) => None,
            Some(v) => Some(js_to_number(v)),
        }
    };
    let filesize = media_num("size");
    let width = media_num("videoResolution");
    let bitrate = media_num("bitrate");
    let codec = text(media.and_then(|m| m.get("videoCodec")));

    // duration = msToSeconds(Number(raw.duration)). An absent `duration` is
    // `undefined` → `NaN` → `null` (NOT `0`).
    let duration = ms_to_seconds(js_number_opt(raw.get("duration")));

    // rating = raw.rating == null ? null : Number(raw.rating).
    let community_rating = match raw.get("rating") {
        None | Some(Value::Null) => None,
        Some(v) => Some(js_to_number(v)),
    };

    // playCount = Number(raw.viewCount) || 0.
    let play_count = {
        let n = js_number_opt(raw.get("viewCount"));
        if n == 0.0 || n.is_nan() {
            0.0
        } else {
            n
        }
    };

    // lastPlayedDate = raw.lastViewedAt == null ? null
    //   : new Date(Number(raw.lastViewedAt) * 1000).toISOString().
    let last_played_date = match raw.get("lastViewedAt") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let ms = js_to_number(v) * 1000.0;
            match js_date_to_iso(ms) {
                Some(s) => Some(s),
                None => return Err("Invalid time value".into()),
            }
        }
    };

    // personIds / genreIds: map(text(x.id) || `name:${text(x.tag)||''}`)
    //   .filter(id => id !== 'name:').
    let named_ids = |key: &str| -> Vec<String> {
        array(raw.get(key))
            .iter()
            .filter_map(|e| e.as_object())
            .map(|o| {
                text(o.get("id"))
                    .unwrap_or_else(|| format!("name:{}", text(o.get("tag")).unwrap_or_default()))
            })
            .filter(|id| id != "name:")
            .collect()
    };
    let person_ids = named_ids("Role");
    let genre_ids = named_ids("Genre");

    // studioIds = studio ? [`name:${studio}`] : [].
    let studio = text(raw.get("studio"));
    let studio_ids = match &studio {
        Some(s) => vec![format!("name:{s}")],
        None => Vec::new(),
    };

    // chapters: msToSeconds(Number(ch.startTimeOffset)); drop null startSeconds.
    let mut chapters: Vec<Chapter> = Vec::new();
    for ch in array(raw.get("Chapter")).iter().filter_map(|c| c.as_object()) {
        let start = ms_to_seconds(js_number_opt(ch.get("startTimeOffset")));
        if let Some(start_seconds) = start {
            chapters.push(Chapter {
                name: text(ch.get("tag")),
                start_seconds,
            });
        }
    }

    Ok(Some(ParsedItem {
        id,
        name,
        path,
        series_id,
        filesize,
        duration,
        width,
        height: None, // `height: null` always.
        bitrate,
        codec,
        community_rating,
        play_count,
        last_played_date,
        person_ids,
        genre_ids,
        studio_ids,
        chapters,
    }))
}

/// `loadLibrarySnapshot(libraryIds)` — list sections, then walk each selected
/// library's `/all?type=` payloads, harvesting entities in first-seen order and
/// building the `items` list. Shared with the Jellyfin engine via [`Snapshot`].
pub async fn load_library_snapshot(
    base_url: &str,
    token: &str,
    library_ids: Option<Vec<String>>,
) -> Result<Snapshot, String> {
    let (base, token) = client_guards(base_url, token)?;
    let client = reqwest::Client::new();

    let libraries = {
        let payload = request(&client, &base, &token, "/library/sections").await?;
        list_libraries_from_payload(&payload)
    };

    // selected = libraryIds?.length ? libraries.filter(includes) : libraries.
    let selected: Vec<&Library> = match &library_ids {
        Some(ids) if !ids.is_empty() => libraries
            .iter()
            .filter(|lib| ids.iter().any(|id| id == &lib.id))
            .collect(),
        _ => libraries.iter().collect(),
    };

    let mut people = OrderedEntities::new();
    let mut genres = OrderedEntities::new();
    let mut studios = OrderedEntities::new();
    let mut series = OrderedEntities::new();
    let mut items: Vec<ParsedItem> = Vec::new();

    for library in selected {
        // types = movie → [1]; show → [4, 2]; else → [1, 4, 2].
        let types: &[i64] = match library.kind.as_deref() {
            Some("movie") => &[1],
            Some("show") => &[4, 2],
            _ => &[1, 4, 2],
        };
        for &ty in types {
            let pathname = format!(
                "/library/sections/{}/all?type={}",
                encode_uri_component(&library.id),
                ty
            );
            let payload = request(&client, &base, &token, &pathname).await?;
            let metadata = array(record(payload.get("MediaContainer")).and_then(|mc| mc.get("Metadata")));
            for raw_val in metadata {
                let Some(raw) = raw_val.as_object() else {
                    continue; // `.map(record).filter(Boolean)`.
                };
                if ty == 2 {
                    // Series (show) entries: harvest {id, name} and skip items.
                    let id = text(raw.get("ratingKey"));
                    let name = text(raw.get("title"));
                    if let (Some(id), Some(name)) = (id, name) {
                        series.insert(id, name);
                    }
                    continue;
                }
                collect(array(raw.get("Role")), &mut people);
                collect(array(raw.get("Genre")), &mut genres);
                if let Some(studio) = text(raw.get("studio")) {
                    studios.insert(format!("name:{studio}"), studio);
                }
                let series_id = text(raw.get("grandparentRatingKey"));
                let series_name = text(raw.get("grandparentTitle"));
                if let (Some(sid), Some(sname)) = (series_id, series_name) {
                    series.insert(sid, sname);
                }
                if let Some(item) = parse_item(raw)? {
                    items.push(item);
                }
            }
        }
    }

    Ok(Snapshot {
        people: people.list,
        genres: genres.list,
        studios: studios.list,
        series: series.list,
        items,
    })
}
