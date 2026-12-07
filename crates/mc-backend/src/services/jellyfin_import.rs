//! Port of the Jellyfin import engine
//! (`packages/plugin-jellyfin/src/server/jellyfinImport/importJellyfinLibrary.js`).
//!
//! Loads a library snapshot from a Jellyfin server (via
//! [`crate::services::jellyfin::load_library_snapshot`]), then performs all the
//! DB side effects — ensuring the four meta categories, upserting the named
//! tags (performers / tags / studios / series), matching or creating media,
//! writing video metadata, linking tags, and importing chapter markers — while
//! pushing NDJSON `progress` events into an `events` buffer in the exact order
//! and shape the Node engine streams them.
//!
//! The Rust port is *buffered*: progress events accumulate in `events` and the
//! caller serializes them line-by-line, which is byte-identical to the Node
//! streaming controller. `isAborted` has no Rust equivalent here (always
//! `false`), so the `Import cancelled` path never fires.

use std::collections::{HashMap, HashSet};

use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::paths::{build_path_lookup_variants, normalize_media_path};
use crate::repositories::{
    marks, media, media_types, meta, meta_in_media_types, tags, tags_in_media, video_metadata,
};
use crate::services::jellyfin::{
    jellyfin_old_id, map_mediachips_rating_to_jellyfin, marker_time_seconds,
    normalize_jellyfin_base_url, parse_jellyfin_item_old_id, update_item_metadata, Chapter,
    ParsedItem, Snapshot,
};
use crate::validation::{js_number_to_string, js_to_number};

/// Options parsed from the controller request body.
pub struct ImportOptions {
    pub base_url: String,
    pub api_key: String,
    pub library_ids: Option<Vec<String>>,
    pub create_missing_media: bool,
    pub old_id_prefix: String,
}

/// Running totals, emitted (plus `ok: true`) as the `complete` event payload.
/// Key order in [`Counts::into_result_value`] mirrors `emptyCounts()`.
#[derive(Default)]
struct Counts {
    people: i64,
    genres: i64,
    studios: i64,
    series: i64,
    media_created: i64,
    media_matched: i64,
    media_updated: i64,
    media_skipped: i64,
    links: i64,
    markers: i64,
    errors: Vec<String>,
}

impl Counts {
    fn into_result_value(self) -> Value {
        let mut m = Map::new();
        m.insert("people".into(), Value::from(self.people));
        m.insert("genres".into(), Value::from(self.genres));
        m.insert("studios".into(), Value::from(self.studios));
        m.insert("series".into(), Value::from(self.series));
        m.insert("mediaCreated".into(), Value::from(self.media_created));
        m.insert("mediaMatched".into(), Value::from(self.media_matched));
        m.insert("mediaUpdated".into(), Value::from(self.media_updated));
        m.insert("mediaSkipped".into(), Value::from(self.media_skipped));
        m.insert("links".into(), Value::from(self.links));
        m.insert("markers".into(), Value::from(self.markers));
        m.insert(
            "errors".into(),
            Value::Array(self.errors.into_iter().map(Value::String).collect()),
        );
        m.insert("ok".into(), Value::Bool(true));
        Value::Object(m)
    }
}

struct MetaIds {
    performers: i64,
    studios: i64,
    tags: i64,
    series: i64,
}

struct MetaDef {
    key: &'static str,
    name: &'static str,
    icon: &'static str,
    country: bool,
    marks: bool,
    image_aspect_ratio: Option<f64>,
}

const META_DEFS: [MetaDef; 4] = [
    MetaDef {
        key: "performers",
        name: "Performers",
        icon: "account",
        country: true,
        marks: false,
        image_aspect_ratio: Some(5.0 / 8.0),
    },
    MetaDef {
        key: "studios",
        name: "Studios",
        icon: "domain",
        country: false,
        marks: false,
        image_aspect_ratio: None,
    },
    MetaDef {
        key: "tags",
        name: "Tags",
        icon: "tag",
        country: false,
        marks: true,
        image_aspect_ratio: None,
    },
    MetaDef {
        key: "series",
        name: "Series",
        icon: "television-classic",
        country: false,
        marks: false,
        image_aspect_ratio: None,
    },
];

/// JS truthiness for a DB value (`!value`, `if (value)`): `null`, `false`, `0`,
/// `NaN` and `""` are falsy; everything else is truthy.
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

/// `String(x)` for a non-null scalar (used for `String(tag.oldId)`).
fn js_string(v: &Value) -> String {
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::String(s) => s.clone(),
        Value::Number(_) => js_number_to_string(js_to_number(v)),
        _ => String::new(),
    }
}

fn num_val(f: f64) -> Value {
    serde_json::Number::from_f64(f)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

/// `report(phase, processed, total[, current])` → a `progress` NDJSON event.
/// `current` is omitted when absent, exactly as `JSON.stringify` drops an
/// `undefined`-valued key.
fn push_progress(
    events: &mut Vec<Value>,
    phase: &str,
    processed: i64,
    total: i64,
    current: Option<&str>,
) {
    let mut m = Map::new();
    m.insert("type".into(), Value::String("progress".into()));
    m.insert("phase".into(), Value::String(phase.into()));
    m.insert("processed".into(), Value::from(processed));
    m.insert("total".into(), Value::from(total));
    if let Some(c) = current {
        m.insert("current".into(), Value::String(c.into()));
    }
    events.push(Value::Object(m));
}

/// `parseMediaFilePath` (shared/mediaPath.js) — only `basename` and `ext` (with
/// the leading dot) are needed by the engine.
fn parse_basename_ext(stored: &str) -> (String, String) {
    let sep = stored.rfind(['/', '\\']);
    let basename = match sep {
        Some(i) => &stored[i + 1..],
        None => stored,
    };
    let last_dot = basename.rfind('.');
    let ext = match last_dot {
        Some(d) if d > 0 => basename[d..].to_string(),
        _ => String::new(),
    };
    (basename.to_string(), ext)
}

/// `ensureMetaCategories`: create or patch the four array metas and link each to
/// the video media type. Returns the resolved meta ids.
fn ensure_meta_categories(
    conn: &Connection,
    video_media_type_id: i64,
    prefix: &str,
) -> Result<MetaIds, String> {
    let mut all_meta: Vec<Value> = match meta::find_all(conn).map_err(|e| e.to_string())? {
        Value::Array(a) => a,
        _ => Vec::new(),
    };
    let existing_links: Vec<Value> =
        match meta_in_media_types::find_all(conn).map_err(|e| e.to_string())? {
            Value::Array(a) => a,
            _ => Vec::new(),
        };
    let existing_links_len = existing_links.len() as i64;

    let mut ids = MetaIds {
        performers: 0,
        studios: 0,
        tags: 0,
        series: 0,
    };

    for (idx, def) in META_DEFS.iter().enumerate() {
        let def_name_lower = def.name.to_lowercase();
        let existing = all_meta
            .iter()
            .find(|row| {
                row.get("type").and_then(Value::as_str) == Some("array")
                    && row
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_lowercase()
                        == def_name_lower
            })
            .cloned();

        let meta_id: i64 = if let Some(ex) = existing {
            let mid = ex.get("id").and_then(Value::as_i64).unwrap_or(0);
            let mut patch = Map::new();
            if def.marks {
                let marks_truthy = ex.get("marks").map(value_truthy).unwrap_or(false);
                if !marks_truthy {
                    patch.insert("marks".into(), Value::Bool(true));
                }
            }
            if let Some(aspect) = def.image_aspect_ratio {
                let existing_aspect = ex.get("imageAspectRatio").map(js_to_number).unwrap_or(f64::NAN);
                if existing_aspect != aspect {
                    patch.insert("imageAspectRatio".into(), num_val(aspect));
                }
            }
            if !patch.is_empty() {
                meta::update_by_id(conn, mid, &patch).map_err(|e| e.to_string())?;
            }
            mid
        } else {
            let mut body = Map::new();
            body.insert("type".into(), Value::String("array".into()));
            body.insert("name".into(), Value::String(def.name.into()));
            body.insert("icon".into(), Value::String(def.icon.into()));
            body.insert("country".into(), Value::Bool(def.country));
            body.insert("marks".into(), Value::Bool(def.marks));
            if let Some(aspect) = def.image_aspect_ratio {
                body.insert("imageAspectRatio".into(), num_val(aspect));
            }
            body.insert("favorite".into(), Value::Bool(true));
            body.insert("rating".into(), Value::Bool(true));
            body.insert("synonyms".into(), Value::Bool(true));
            body.insert(
                "oldId".into(),
                Value::String(jellyfin_old_id(prefix, "meta", def.key)),
            );
            let created = meta::create(conn, &body).map_err(|e| e.to_string())?;
            let mid = created.get("id").and_then(Value::as_i64).unwrap_or(0);
            meta::ensure_array_meta_resources(conn, mid).map_err(|e| e.to_string())?;
            all_meta.push(created);
            mid
        };

        let linked = existing_links.iter().any(|link| {
            link.get("metaId").and_then(Value::as_i64) == Some(meta_id)
                && link.get("mediaTypeId").and_then(Value::as_i64) == Some(video_media_type_id)
        });
        if !linked {
            let order = Value::from(existing_links_len + idx as i64);
            meta_in_media_types::create(conn, meta_id, video_media_type_id, Some(&order))
                .map_err(|e| e.to_string())?;
        }

        match def.key {
            "performers" => ids.performers = meta_id,
            "studios" => ids.studios = meta_id,
            "tags" => ids.tags = meta_id,
            "series" => ids.series = meta_id,
            _ => {}
        }
    }

    Ok(ids)
}

/// `upsertNamedTag`: update the tag matched by oldId/nameKey, or bulk-create it.
/// Mutates the lookup maps so later calls within the import see the new tag.
fn upsert_named_tag(
    conn: &Connection,
    existing_by_old_id: &mut HashMap<String, i64>,
    existing_by_name_meta: &mut HashMap<String, i64>,
    meta_id: i64,
    old_id: &str,
    name: &str,
) -> rusqlite::Result<i64> {
    let name_key = format!("{}::{}", meta_id, name.trim().to_lowercase());
    let existing_id = existing_by_old_id
        .get(old_id)
        .copied()
        .or_else(|| existing_by_name_meta.get(&name_key).copied());

    let mut payload = Map::new();
    payload.insert("name".into(), Value::String(name.to_string()));
    payload.insert("metaId".into(), Value::from(meta_id));
    payload.insert("oldId".into(), Value::String(old_id.to_string()));

    if let Some(eid) = existing_id {
        tags::update_by_id(conn, eid, &payload, false)?;
        return Ok(eid);
    }

    let created = tags::bulk_create(conn, std::slice::from_ref(&payload))?;
    let new_id = created
        .as_array()
        .and_then(|a| a.first())
        .and_then(|r| r.get("id"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    existing_by_old_id.insert(old_id.to_string(), new_id);
    existing_by_name_meta.insert(name_key, new_id);
    Ok(new_id)
}

/// `findMediaForItem`: by stored oldId, then by path variants.
fn find_media_for_item(
    conn: &Connection,
    media_by_old_id: &HashMap<String, i64>,
    item_old_id: &str,
    item_path: Option<&str>,
) -> rusqlite::Result<Option<Value>> {
    if let Some(&by_old) = media_by_old_id.get(item_old_id) {
        if let Some(row) = media::find_by_id(conn, by_old)? {
            return Ok(Some(row));
        }
    }
    if let Some(p) = item_path {
        if !p.is_empty() {
            let variants = build_path_lookup_variants(p);
            if let Some(row) = media::find_by_path_variants(conn, &variants)? {
                return Ok(Some(row));
            }
        }
    }
    Ok(None)
}

/// 64-bit key for a chapter time, normalizing `-0.0` to `+0.0`.
fn time_key(f: f64) -> u64 {
    let n = if f == 0.0 { 0.0 } else { f };
    n.to_bits()
}

/// `importChapters`: insert `bookmark` marks for chapters whose (rounded) time
/// is not already present. Returns the number inserted.
fn import_chapters(
    conn: &Connection,
    media_id: i64,
    chapters: &[Chapter],
) -> rusqlite::Result<i64> {
    let existing = marks::find_existing_times_for_video(conn, media_id)?;
    let mut existing_times: HashSet<u64> = HashSet::new();
    for t in &existing {
        let n = js_to_number(t);
        let v = if n == 0.0 || n.is_nan() { 0.0 } else { n };
        existing_times.insert(time_key(v));
    }

    let mut inserts: Vec<Map<String, Value>> = Vec::new();
    for ch in chapters {
        let time = marker_time_seconds(ch.start_seconds);
        let key = time_key(time);
        if existing_times.contains(&key) {
            continue;
        }
        existing_times.insert(key);
        let mut m = Map::new();
        m.insert("type".into(), Value::String("bookmark".into()));
        m.insert(
            "text".into(),
            ch.name.clone().map(Value::String).unwrap_or(Value::Null),
        );
        m.insert("time".into(), num_val(time));
        m.insert("end".into(), Value::Null);
        m.insert("tagId".into(), Value::Null);
        m.insert("mediaId".into(), Value::from(media_id));
        inserts.push(m);
    }

    if !inserts.is_empty() {
        marks::bulk_create(conn, &inserts)?;
    }
    Ok(inserts.len() as i64)
}

enum ItemOutcome {
    Skipped,
    Processed,
}

#[allow(clippy::too_many_arguments)]
fn process_one_item(
    conn: &Connection,
    item: &ParsedItem,
    item_old_id: &str,
    create_missing_media: bool,
    video_media_type_id: i64,
    meta_ids: &MetaIds,
    person_map: &HashMap<String, i64>,
    genre_map: &HashMap<String, i64>,
    studio_map: &HashMap<String, i64>,
    series_map: &HashMap<String, i64>,
    media_by_old_id: &mut HashMap<String, i64>,
    rating_map: fn(Option<f64>) -> Option<f64>,
    counts: &mut Counts,
) -> Result<ItemOutcome, String> {
    // `item.path` is `Some` only when non-empty (asString trims to None).
    let has_path = item.path.is_some();

    // skip 1: `!item.path && !mediaByOldId.has(itemOldId)` → the inner guard
    // `!createMissingMedia || !item.path` is always true here (no path).
    if !has_path && !media_by_old_id.contains_key(item_old_id) {
        counts.media_skipped += 1;
        return Ok(ItemOutcome::Skipped);
    }

    let mut media_row =
        find_media_for_item(conn, media_by_old_id, item_old_id, item.path.as_deref())
            .map_err(|e| e.to_string())?;

    if media_row.is_none() {
        // skip 2: no existing media and we won't / can't create it.
        if !create_missing_media || !has_path {
            counts.media_skipped += 1;
            return Ok(ItemOutcome::Skipped);
        }
        let item_path = item.path.as_deref().unwrap_or("");
        let normalized = normalize_media_path(item_path);
        let stored_path = if normalized.is_empty() {
            item_path.to_string()
        } else {
            normalized
        };
        let (basename, ext) = parse_basename_ext(&stored_path);
        let (row, created) = media::find_or_create_by_path(
            conn,
            &stored_path,
            Some(basename.as_str()),
            Some(item.name.as_str()),
            Some(ext.as_str()),
            item.filesize,
            None,
            Some(video_media_type_id),
        )
        .map_err(|e| e.to_string())?;
        if created {
            counts.media_created += 1;
        } else {
            counts.media_matched += 1;
        }
        media_row = Some(row);
    } else {
        counts.media_matched += 1;
    }

    let media_row = media_row.unwrap();
    let media_id = media_row
        .get("id")
        .and_then(Value::as_i64)
        .ok_or_else(|| "media row has no id".to_string())?;

    // Update payload (same field order / fallbacks as the Node engine).
    let mut payload = Map::new();

    // name: `item.name || mediaRow.name`
    let name_val = if !item.name.is_empty() {
        Value::String(item.name.clone())
    } else {
        media_row.get("name").cloned().unwrap_or(Value::Null)
    };
    payload.insert("name".into(), name_val);

    // filesize: `item.filesize || mediaRow.filesize`
    let filesize_val = match item.filesize {
        Some(f) if f != 0.0 && !f.is_nan() => num_val(f),
        _ => media_row.get("filesize").cloned().unwrap_or(Value::Null),
    };
    payload.insert("filesize".into(), filesize_val);

    // rating: `mapJellyfinRatingToMediaChips(item.communityRating)` (Jellyfin) or
    // `mapPlexRating(item.rating)` (Plex) — the engines differ only in this mapper,
    // injected by the caller. `item.community_rating` holds the raw source rating.
    payload.insert(
        "rating".into(),
        rating_map(item.community_rating)
            .map(num_val)
            .unwrap_or(Value::Null),
    );

    // views: `Math.max(Number(mediaRow.views) || 0, item.playCount)`
    let existing_views = {
        let n = media_row.get("views").map(js_to_number).unwrap_or(f64::NAN);
        if n == 0.0 || n.is_nan() {
            0.0
        } else {
            n
        }
    };
    let views = existing_views.max(item.play_count);
    payload.insert("views".into(), num_val(views));

    // viewedAt: `item.lastPlayedDate || mediaRow.viewedAt`
    let viewed_at = match &item.last_played_date {
        Some(s) => Value::String(s.clone()),
        None => media_row.get("viewedAt").cloned().unwrap_or(Value::Null),
    };
    payload.insert("viewedAt".into(), viewed_at);

    payload.insert("oldId".into(), Value::String(item_old_id.to_string()));
    payload.insert("mediaTypeId".into(), Value::from(video_media_type_id));

    media::update_by_id(conn, media_id, &payload, false)?;
    media_by_old_id.insert(item_old_id.to_string(), media_id);
    counts.media_updated += 1;

    // Video metadata: only when there is at least one field to write.
    if item.duration.is_some() || item.width.is_some() || item.codec.is_some() {
        let mut vm = Map::new();
        vm.insert("mediaId".into(), Value::from(media_id));
        vm.insert("duration".into(), num_val(item.duration.unwrap_or(0.0)));
        vm.insert("width".into(), num_val(item.width.unwrap_or(0.0)));
        vm.insert("height".into(), num_val(item.height.unwrap_or(0.0)));
        vm.insert("bitrate".into(), num_val(item.bitrate.unwrap_or(0.0)));
        vm.insert("fps".into(), Value::from(0));
        vm.insert(
            "codec".into(),
            item.codec.clone().map(Value::String).unwrap_or(Value::Null),
        );
        video_metadata::upsert(conn, &vm).map_err(|e| e.to_string())?;
    }

    // Tag links (push only when the mapped tag id exists).
    let mut links: Vec<(i64, i64, i64)> = Vec::new();
    for pid in &item.person_ids {
        if let Some(&tag_id) = person_map.get(pid) {
            links.push((media_id, tag_id, meta_ids.performers));
        }
    }
    for gid in &item.genre_ids {
        if let Some(&tag_id) = genre_map.get(gid) {
            links.push((media_id, tag_id, meta_ids.tags));
        }
    }
    for sid in &item.studio_ids {
        if let Some(&tag_id) = studio_map.get(sid) {
            links.push((media_id, tag_id, meta_ids.studios));
        }
    }
    if let Some(series_id) = &item.series_id {
        if let Some(&tag_id) = series_map.get(series_id) {
            links.push((media_id, tag_id, meta_ids.series));
        }
    }
    if !links.is_empty() {
        tags_in_media::bulk_create(conn, &links).map_err(|e| e.to_string())?;
        counts.links += links.len() as i64;
    }

    // Chapter markers.
    counts.markers += import_chapters(conn, media_id, &item.chapters).map_err(|e| e.to_string())?;

    Ok(ItemOutcome::Processed)
}

/// Synchronous half of `importJellyfinLibrary`: given the already-loaded
/// `snapshot` (the engine's only async step is lifted into the controller so no
/// `rusqlite::Connection` is held across an `await`), performs all DB work and
/// returns the `{...counts, ok: true}` result value; progress events are
/// appended to `events`.
///
/// `prefix` is the resolved `oldIdPrefix` (`'jellyfin'` / `'emby'`), already
/// defaulted by the caller.
pub fn run_import(
    conn: &Connection,
    snapshot: &Snapshot,
    create_missing_media: bool,
    prefix: &str,
    rating_map: fn(Option<f64>) -> Option<f64>,
    events: &mut Vec<Value>,
) -> Result<Value, String> {
    let mut counts = Counts::default();

    // Video media type (`!videoType?.id` throws → propagates to the controller).
    let video_type = media_types::find_by_type(conn, "video").map_err(|e| e.to_string())?;
    let video_media_type_id = match video_type.get("id").and_then(Value::as_i64) {
        Some(id) if id != 0 => id,
        _ => return Err("Video media type is not configured in this library".into()),
    };

    let meta_ids = ensure_meta_categories(conn, video_media_type_id, prefix)?;

    // Existing tag lookups from raw rows.
    let mut existing_by_old_id: HashMap<String, i64> = HashMap::new();
    let mut existing_by_name_meta: HashMap<String, i64> = HashMap::new();
    for tag in tags::find_all_raw(conn).map_err(|e| e.to_string())? {
        let Some(id) = tag.get("id").and_then(Value::as_i64) else {
            continue;
        };
        if let Some(old) = tag.get("oldId") {
            if value_truthy(old) {
                existing_by_old_id.insert(js_string(old), id);
            }
        }
        let meta_id_opt = tag.get("metaId").filter(|v| !v.is_null());
        let name_opt = tag.get("name").filter(|v| value_truthy(v));
        if let (Some(mid), Some(nm)) = (meta_id_opt, name_opt) {
            let key = format!(
                "{}::{}",
                js_number_to_string(js_to_number(mid)),
                nm.as_str().unwrap_or("").trim().to_lowercase()
            );
            existing_by_name_meta.insert(key, id);
        }
    }

    // Existing media oldId → id map.
    let mut media_by_old_id: HashMap<String, i64> = HashMap::new();
    for (id, old) in media::find_old_id_mappings(conn).map_err(|e| e.to_string())? {
        if let Some(s) = old {
            if !s.is_empty() {
                media_by_old_id.insert(s, id);
            }
        }
    }

    // --- Entity phases (people → genres → studios → series) ---
    let mut person_map: HashMap<String, i64> = HashMap::new();
    let mut genre_map: HashMap<String, i64> = HashMap::new();
    let mut studio_map: HashMap<String, i64> = HashMap::new();
    let mut series_map: HashMap<String, i64> = HashMap::new();

    // people → performers meta, every 25th + last reported.
    let n = snapshot.people.len();
    push_progress(events, "people", 0, n as i64, None);
    for (i, entity) in snapshot.people.iter().enumerate() {
        let old = jellyfin_old_id(prefix, "person", &entity.id);
        let id = upsert_named_tag(
            conn,
            &mut existing_by_old_id,
            &mut existing_by_name_meta,
            meta_ids.performers,
            &old,
            &entity.name,
        )
        .map_err(|e| e.to_string())?;
        person_map.insert(entity.id.clone(), id);
        counts.people += 1;
        if i % 25 == 0 || i == n - 1 {
            push_progress(events, "people", (i + 1) as i64, n as i64, Some(&entity.name));
        }
    }

    let n = snapshot.genres.len();
    push_progress(events, "genres", 0, n as i64, None);
    for (i, entity) in snapshot.genres.iter().enumerate() {
        let old = jellyfin_old_id(prefix, "genre", &entity.id);
        let id = upsert_named_tag(
            conn,
            &mut existing_by_old_id,
            &mut existing_by_name_meta,
            meta_ids.tags,
            &old,
            &entity.name,
        )
        .map_err(|e| e.to_string())?;
        genre_map.insert(entity.id.clone(), id);
        counts.genres += 1;
        if i % 25 == 0 || i == n - 1 {
            push_progress(events, "genres", (i + 1) as i64, n as i64, Some(&entity.name));
        }
    }

    let n = snapshot.studios.len();
    push_progress(events, "studios", 0, n as i64, None);
    for (i, entity) in snapshot.studios.iter().enumerate() {
        let old = jellyfin_old_id(prefix, "studio", &entity.id);
        let id = upsert_named_tag(
            conn,
            &mut existing_by_old_id,
            &mut existing_by_name_meta,
            meta_ids.studios,
            &old,
            &entity.name,
        )
        .map_err(|e| e.to_string())?;
        studio_map.insert(entity.id.clone(), id);
        counts.studios += 1;
        if i % 25 == 0 || i == n - 1 {
            push_progress(events, "studios", (i + 1) as i64, n as i64, Some(&entity.name));
        }
    }

    let n = snapshot.series.len();
    push_progress(events, "series", 0, n as i64, None);
    for (i, entity) in snapshot.series.iter().enumerate() {
        let old = jellyfin_old_id(prefix, "series", &entity.id);
        let id = upsert_named_tag(
            conn,
            &mut existing_by_old_id,
            &mut existing_by_name_meta,
            meta_ids.series,
            &old,
            &entity.name,
        )
        .map_err(|e| e.to_string())?;
        series_map.insert(entity.id.clone(), id);
        counts.series += 1;
        if i % 25 == 0 || i == n - 1 {
            push_progress(events, "series", (i + 1) as i64, n as i64, Some(&entity.name));
        }
    }

    // --- Items phase ---
    let n = snapshot.items.len();
    push_progress(events, "items", 0, n as i64, None);
    for (i, item) in snapshot.items.iter().enumerate() {
        let label = if let Some(p) = &item.path {
            p.clone()
        } else if !item.name.is_empty() {
            item.name.clone()
        } else {
            format!("item {}", item.id)
        };
        let item_old_id = jellyfin_old_id(prefix, "item", &item.id);

        match process_one_item(
            conn,
            item,
            &item_old_id,
            create_missing_media,
            video_media_type_id,
            &meta_ids,
            &person_map,
            &genre_map,
            &studio_map,
            &series_map,
            &mut media_by_old_id,
            rating_map,
            &mut counts,
        ) {
            Ok(ItemOutcome::Skipped) => {
                // Node reports the skip immediately, before `continue`.
                push_progress(events, "items", (i + 1) as i64, n as i64, Some(&label));
                continue;
            }
            Ok(ItemOutcome::Processed) => {}
            Err(msg) => {
                counts.errors.push(format!("{label}: {msg}"));
            }
        }

        if i % 10 == 0 || i == n - 1 {
            push_progress(events, "items", (i + 1) as i64, n as i64, Some(&label));
        }
    }

    Ok(counts.into_result_value())
}

// ---------------------------------------------------------------------------
// Push engine (`pushJellyfinLibrary`) — mirrors
// `packages/plugin-jellyfin/src/server/jellyfinImport/pushJellyfinLibrary.js`.
//
// Push only *reads* the local DB, so the `!Send` rusqlite `Connection` never has
// to survive an `.await`: the controller runs [`build_push_plan`] synchronously
// to materialize every candidate (its remote id and, when the media row still
// exists, its outbound payload + progress label), drops the connection, then
// runs the async HTTP loop [`run_push`].
// ---------------------------------------------------------------------------

/// The already-resolved push payload for a candidate whose media row was found.
pub struct PushMedia {
    /// `media.path || media.name || candidate.remoteId` — the progress `current`.
    pub label: String,
    /// `mapMediaChipsRatingToJellyfin(media.rating)` (`None` → JSON `null`).
    pub community_rating: Option<f64>,
    /// `[...genreNames]` — trimmed, insertion-ordered, de-duplicated.
    pub genres: Vec<String>,
}

/// One entry of the push plan: `remote_id` is always set (candidates are
/// pre-filtered to a parseable remote id); `found` is `None` when
/// `mediaRepo.findById` returned nothing (→ counted as `skipped`).
pub struct PushCandidate {
    pub remote_id: String,
    pub found: Option<PushMedia>,
}

/// `parseGenreNameFromOldId(oldId, prefix)` — pull an inline genre name out of a
/// `${prefix}:genre:name:<value>` old id; any other shape yields `None`.
fn parse_genre_name_from_old_id(old_id: &str, prefix: &str) -> Option<String> {
    let needle = format!("{prefix}:genre:");
    let rest = old_id.strip_prefix(&needle)?;
    let name = rest.strip_prefix("name:")?;
    let trimmed = name.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Build the push plan with every DB read done up front (synchronous). Mirrors
/// the candidate selection and per-item genre/rating resolution of
/// `pushJellyfinLibrary` exactly; `media_ids`, when `Some` and non-empty,
/// restricts candidates to those ids (`allow.has(row.id)`).
pub fn build_push_plan(
    conn: &Connection,
    prefix: &str,
    media_ids: Option<&[f64]>,
) -> Result<Vec<PushCandidate>, String> {
    // `tagById = new Map(findAllRaw().map(tag => [tag.id, tag]))`.
    let mut tag_by_id: HashMap<i64, Value> = HashMap::new();
    for tag in tags::find_all_raw(conn).map_err(|e| e.to_string())? {
        if let Some(id) = tag.get("id").and_then(Value::as_i64) {
            tag_by_id.insert(id, tag);
        }
    }

    let item_prefix = format!("{prefix}:item:");

    // candidates = findOldIdMappings().filter(oldId truthy && startsWith item:)
    //   .map(remoteId = parseJellyfinItemOldId).filter(remoteId truthy)
    let mut candidate_rows: Vec<(i64, String)> = Vec::new();
    for (id, old) in media::find_old_id_mappings(conn).map_err(|e| e.to_string())? {
        let Some(old) = old else { continue };
        if old.is_empty() || !old.starts_with(&item_prefix) {
            continue;
        }
        if let Some(remote_id) = parse_jellyfin_item_old_id(&old, prefix) {
            candidate_rows.push((id, remote_id));
        }
    }

    // `if (options.mediaIds?.length)` → keep only ids in the allow-set.
    if let Some(ids) = media_ids {
        if !ids.is_empty() {
            candidate_rows.retain(|(id, _)| ids.iter().any(|m| *m == *id as f64));
        }
    }

    let mut plan = Vec::with_capacity(candidate_rows.len());
    for (id, remote_id) in candidate_rows {
        let media = media::find_by_id(conn, id).map_err(|e| e.to_string())?;
        let Some(media) = media else {
            plan.push(PushCandidate {
                remote_id,
                found: None,
            });
            continue;
        };

        // genreNames: Set of trimmed names, insertion order preserved.
        let mut genres: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let media_id = media.get("id").and_then(Value::as_i64).unwrap_or(id);
        let links = tags_in_media::find_by_media_id(conn, media_id).map_err(|e| e.to_string())?;
        if let Value::Array(links) = links {
            for link in &links {
                let Some(tag_id) = link.get("tagId").and_then(Value::as_i64) else {
                    continue;
                };
                let Some(tag) = tag_by_id.get(&tag_id) else {
                    continue;
                };
                // `if (!tag?.oldId) continue;`
                let Some(old_val) = tag.get("oldId").filter(|v| value_truthy(v)) else {
                    continue;
                };
                let old_id = js_string(old_val);
                if let Some(name) = parse_genre_name_from_old_id(&old_id, prefix) {
                    if seen.insert(name.clone()) {
                        genres.push(name);
                    }
                    continue;
                }
                let genre_prefix = format!("{prefix}:genre:");
                if old_id.starts_with(&genre_prefix) {
                    if let Some(name_val) = tag.get("name").filter(|v| value_truthy(v)) {
                        let name = js_string(name_val).trim().to_string();
                        if seen.insert(name.clone()) {
                            genres.push(name);
                        }
                    }
                }
            }
        }

        let community_rating = map_mediachips_rating_to_jellyfin(media.get("rating"));

        // label = media.path || media.name || remoteId
        let label = {
            let path = media.get("path").filter(|v| value_truthy(v));
            let name = media.get("name").filter(|v| value_truthy(v));
            if let Some(p) = path {
                js_string(p)
            } else if let Some(nm) = name {
                js_string(nm)
            } else {
                remote_id.clone()
            }
        };

        plan.push(PushCandidate {
            remote_id,
            found: Some(PushMedia {
                label,
                community_rating,
                genres,
            }),
        });
    }

    Ok(plan)
}

/// Run the async push over a pre-built plan, pushing the same `items` progress
/// events `pushJellyfinLibrary` streams and returning `{ ok, pushed, skipped,
/// failed, errors }` (the `ok: true` + spread `counts`, in that key order).
pub async fn run_push(
    base_url: &str,
    api_key: &str,
    plan: &[PushCandidate],
    events: &mut Vec<Value>,
) -> Value {
    let base = normalize_jellyfin_base_url(base_url);
    let key = api_key.trim();
    let client = reqwest::Client::new();

    let mut pushed: i64 = 0;
    let mut skipped: i64 = 0;
    let mut failed: i64 = 0;
    let mut errors: Vec<Value> = Vec::new();

    let total = plan.len() as i64;
    push_progress(events, "items", 0, total, None);

    for (i, candidate) in plan.iter().enumerate() {
        let processed = (i + 1) as i64;
        let Some(media) = &candidate.found else {
            skipped += 1;
            push_progress(events, "items", processed, total, Some(&candidate.remote_id));
            continue;
        };
        match update_item_metadata(
            &client,
            &base,
            key,
            &candidate.remote_id,
            media.community_rating,
            &media.genres,
        )
        .await
        {
            Ok(()) => {
                pushed += 1;
                push_progress(events, "items", processed, total, Some(&media.label));
            }
            Err(message) => {
                failed += 1;
                errors.push(Value::String(format!("{}: {message}", candidate.remote_id)));
                push_progress(events, "items", processed, total, Some(&media.label));
            }
        }
    }

    let mut out = Map::new();
    out.insert("ok".into(), Value::Bool(true));
    out.insert("pushed".into(), Value::from(pushed));
    out.insert("skipped".into(), Value::from(skipped));
    out.insert("failed".into(), Value::from(failed));
    out.insert("errors".into(), Value::Array(errors));
    Value::Object(out)
}
