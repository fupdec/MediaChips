//! Port of the Stash import engine
//! (`packages/plugin-stash/src/server/stashImport/importStashLibrary.js`).
//!
//! Consumes the read-only snapshot produced by
//! [`crate::services::stash::load_stash_library_from_path`] and performs every DB
//! side effect — ensuring the three meta categories (Performers / Studios /
//! Tags), upserting the rich named tags (name / synonyms / favorite / rating /
//! country), matching or creating media, writing video metadata, linking tags,
//! and importing scene markers — while appending NDJSON `progress` events to an
//! `events` buffer in the exact order and shape the Node engine streams them.
//!
//! The whole import is synchronous (the snapshot is already in memory, no network
//! is involved), so the controller opens the MediaChips RW connection, runs this
//! engine, and drops the connection in one sync span — the `!Send`
//! `rusqlite::Connection` never crosses an `.await`. `isAborted` has no Rust
//! equivalent (always `false`), so the `Import cancelled` path never fires.

use std::collections::{HashMap, HashSet};

use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::paths::{build_path_lookup_variants, normalize_media_path};
use crate::repositories::{
    marks, media, media_types, meta, meta_in_media_types, tags, tags_in_media, video_metadata,
};
use crate::services::stash::{
    build_scene_update_input, format_synonyms, map_mediachips_rating_to_stash,
    map_stash_rating_to_mediachips, marker_time_seconds, parse_stash_old_id, stash_old_id,
    stash_scene_update, StashScene, StashSnapshot,
};
use crate::validation::{js_number_to_string, js_to_number};

/// Running totals, emitted (plus `ok: true`) as the `complete` event payload.
/// Key order in [`Counts::into_result_value`] mirrors `emptyCounts()`.
#[derive(Default)]
struct Counts {
    performers: i64,
    studios: i64,
    tags: i64,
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
        m.insert("performers".into(), Value::from(self.performers));
        m.insert("studios".into(), Value::from(self.studios));
        m.insert("tags".into(), Value::from(self.tags));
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
}

struct MetaDef {
    key: &'static str,
    name: &'static str,
    icon: &'static str,
    country: bool,
    marks: bool,
    image_aspect_ratio: Option<f64>,
}

const META_DEFS: [MetaDef; 3] = [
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
];

/// JS truthiness for a DB value.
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

/// `String(x)` for a non-null scalar.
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

/// 64-bit key for a marker time, normalizing `-0.0` to `+0.0`.
fn time_key(f: f64) -> u64 {
    let n = if f == 0.0 { 0.0 } else { f };
    n.to_bits()
}

/// `parseMediaFilePath(stored)` basename / stem (name) / ext-with-dot, as the
/// engine consumes them. `normalize_media_path` has already NFC-normalized the
/// path, so the plain separator/dot split matches the shared helper here.
fn parse_media_file_path(stored: &str) -> (String, String, String) {
    let sep = stored.rfind(['/', '\\']);
    let basename = match sep {
        Some(i) => &stored[i + 1..],
        None => stored,
    };
    let last_dot = basename.rfind('.');
    let (name, ext) = match last_dot {
        Some(d) if d > 0 => (&basename[..d], &basename[d..]),
        _ => (basename, ""),
    };
    (basename.to_string(), name.to_string(), ext.to_string())
}

/// `ensureMetaCategories`: create or patch the three array metas and link each to
/// the video media type. Returns the resolved meta ids.
fn ensure_meta_categories(
    conn: &Connection,
    video_media_type_id: i64,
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
                let existing_aspect =
                    ex.get("imageAspectRatio").map(js_to_number).unwrap_or(f64::NAN);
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
                Value::String(format!("stash:meta:{}", def.key)),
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
            _ => {}
        }
    }

    Ok(ids)
}

/// `upsertStashTag`: update the tag matched by oldId/nameKey, or bulk-create it.
/// Mutates the lookup maps so later calls within the import see the new tag.
#[allow(clippy::too_many_arguments)]
fn upsert_stash_tag(
    conn: &Connection,
    existing_by_old_id: &mut HashMap<String, i64>,
    existing_by_name_meta: &mut HashMap<String, i64>,
    meta_id: i64,
    kind: &str,
    id: i64,
    name: &str,
    aliases: &[String],
    favorite: bool,
    rating: Option<f64>,
    country: Option<&str>,
) -> rusqlite::Result<i64> {
    let old_id = stash_old_id(kind, id);
    let name_key = format!("{}::{}", meta_id, name.trim().to_lowercase());
    let existing_id = existing_by_old_id
        .get(&old_id)
        .copied()
        .or_else(|| existing_by_name_meta.get(&name_key).copied());

    // Payload key order mirrors the Node object literal.
    let mut payload = Map::new();
    payload.insert("name".into(), Value::String(name.to_string()));
    payload.insert("metaId".into(), Value::from(meta_id));
    payload.insert("oldId".into(), Value::String(old_id.clone()));
    payload.insert(
        "synonyms".into(),
        format_synonyms(aliases).map(Value::String).unwrap_or(Value::Null),
    );
    payload.insert("favorite".into(), Value::Bool(favorite));
    payload.insert(
        "rating".into(),
        Value::from(map_stash_rating_to_mediachips(rating)),
    );
    payload.insert(
        "country".into(),
        country.map(|c| Value::String(c.to_string())).unwrap_or(Value::Null),
    );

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
    existing_by_old_id.insert(old_id, new_id);
    existing_by_name_meta.insert(name_key, new_id);
    Ok(new_id)
}

/// `findMediaForScene`: by stored oldId, then by path variants, then by oshash.
fn find_media_for_scene(
    conn: &Connection,
    media_by_old_id: &HashMap<String, i64>,
    scene: &StashScene,
    scene_old_id: &str,
    video_media_type_id: i64,
) -> rusqlite::Result<Option<Value>> {
    if let Some(&mapped) = media_by_old_id.get(scene_old_id) {
        if let Some(row) = media::find_by_id(conn, mapped)? {
            return Ok(Some(row));
        }
    }
    if let Some(p) = &scene.path {
        if !p.is_empty() {
            let variants = build_path_lookup_variants(p);
            if let Some(row) = media::find_by_path_variants(conn, &variants)? {
                return Ok(Some(row));
            }
        }
    }
    if let Some(oshash) = &scene.oshash {
        if !oshash.is_empty() {
            if let Some(row) = media::find_by_oshash(conn, oshash, Some(video_media_type_id))? {
                return Ok(Some(row));
            }
        }
    }
    Ok(None)
}

/// `importSceneMarkers`: insert `bookmark` marks for scene markers whose rounded
/// time is not already present. Returns the number inserted.
fn import_scene_markers(
    conn: &Connection,
    media_id: i64,
    scene: &StashScene,
    tag_id_by_stash: &HashMap<i64, i64>,
) -> rusqlite::Result<i64> {
    let existing = marks::find_all_for_video(conn, media_id)?;
    let mut existing_times: HashSet<u64> = HashSet::new();
    if let Value::Array(arr) = &existing {
        for mark in arr {
            let n = mark.get("time").map(js_to_number).unwrap_or(f64::NAN);
            let v = if n == 0.0 || n.is_nan() { 0.0 } else { n };
            existing_times.insert(time_key(v));
        }
    }

    let mut inserts: Vec<Map<String, Value>> = Vec::new();
    for marker in &scene.markers {
        let time = marker_time_seconds(Some(marker.seconds));
        let key = time_key(time);
        if existing_times.contains(&key) {
            continue;
        }
        existing_times.insert(key);

        let mut m = Map::new();
        m.insert("type".into(), Value::String("bookmark".into()));
        m.insert(
            "text".into(),
            if marker.title.is_empty() {
                Value::Null
            } else {
                Value::String(marker.title.clone())
            },
        );
        m.insert("time".into(), num_val(time));
        m.insert(
            "end".into(),
            match marker.end_seconds {
                None => Value::Null,
                Some(e) => num_val(marker_time_seconds(Some(e))),
            },
        );
        m.insert(
            "tagId".into(),
            match marker.primary_tag_id {
                Some(pid) => tag_id_by_stash
                    .get(&pid)
                    .map(|&t| Value::from(t))
                    .unwrap_or(Value::Null),
                None => Value::Null,
            },
        );
        m.insert("mediaId".into(), Value::from(media_id));
        inserts.push(m);
    }

    if !inserts.is_empty() {
        marks::bulk_create(conn, &inserts)?;
    }
    Ok(inserts.len() as i64)
}

enum SceneOutcome {
    Skipped,
    Processed,
}

#[allow(clippy::too_many_arguments)]
fn process_one_scene(
    conn: &Connection,
    scene: &StashScene,
    create_missing_media: bool,
    video_media_type_id: i64,
    meta_ids: &MetaIds,
    performer_id_map: &HashMap<i64, i64>,
    studio_id_map: &HashMap<i64, i64>,
    tag_id_map: &HashMap<i64, i64>,
    media_by_old_id: &mut HashMap<String, i64>,
    counts: &mut Counts,
) -> Result<SceneOutcome, String> {
    // skip 1: `!scene.path && !scene.oshash`
    let has_path = scene.path.as_deref().map(|p| !p.is_empty()).unwrap_or(false);
    let has_oshash = scene.oshash.as_deref().map(|o| !o.is_empty()).unwrap_or(false);
    if !has_path && !has_oshash {
        counts.media_skipped += 1;
        return Ok(SceneOutcome::Skipped);
    }

    let scene_old_id = stash_old_id("scene", scene.id);
    let mut media_row =
        find_media_for_scene(conn, media_by_old_id, scene, &scene_old_id, video_media_type_id)
            .map_err(|e| e.to_string())?;

    if media_row.is_none() {
        // skip 2: no existing media and we won't / can't create it.
        if !create_missing_media || !has_path {
            counts.media_skipped += 1;
            return Ok(SceneOutcome::Skipped);
        }
        let scene_path = scene.path.as_deref().unwrap_or("");
        let normalized = normalize_media_path(scene_path);
        let stored_path = if normalized.is_empty() {
            scene_path.to_string()
        } else {
            normalized
        };
        let (basename, stem, ext) = parse_media_file_path(&stored_path);
        // name: `scene.title || parsed.name || path.parse(storedPath).name`
        let name = match &scene.title {
            Some(t) if !t.is_empty() => t.clone(),
            _ => stem,
        };
        let (row, created) = media::find_or_create_by_path(
            conn,
            &stored_path,
            Some(basename.as_str()),
            Some(name.as_str()),
            Some(ext.as_str()),
            Some(scene.filesize),
            scene.content_hash.as_deref(),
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

    // name: `scene.title || mediaRow.name`
    let name_val = match &scene.title {
        Some(t) if !t.is_empty() => Value::String(t.clone()),
        _ => media_row.get("name").cloned().unwrap_or(Value::Null),
    };
    payload.insert("name".into(), name_val);

    // filesize: `scene.filesize || mediaRow.filesize`
    let filesize_val = if scene.filesize != 0.0 && !scene.filesize.is_nan() {
        num_val(scene.filesize)
    } else {
        media_row.get("filesize").cloned().unwrap_or(Value::Null)
    };
    payload.insert("filesize".into(), filesize_val);

    // oshash: `scene.oshash || mediaRow.oshash`
    let oshash_val = match &scene.oshash {
        Some(o) if !o.is_empty() => Value::String(o.clone()),
        _ => media_row.get("oshash").cloned().unwrap_or(Value::Null),
    };
    payload.insert("oshash".into(), oshash_val);

    // contentHash: `scene.contentHash || mediaRow.contentHash`
    let content_hash_val = match &scene.content_hash {
        Some(c) if !c.is_empty() => Value::String(c.clone()),
        _ => media_row.get("contentHash").cloned().unwrap_or(Value::Null),
    };
    payload.insert("contentHash".into(), content_hash_val);

    // rating: `mapStashRatingToMediaChips(scene.rating)`
    payload.insert(
        "rating".into(),
        Value::from(map_stash_rating_to_mediachips(scene.rating)),
    );

    // views: `Math.max(Number(mediaRow.views) || 0, scene.views)`
    let existing_views = {
        let n = media_row.get("views").map(js_to_number).unwrap_or(f64::NAN);
        if n == 0.0 || n.is_nan() {
            0.0
        } else {
            n
        }
    };
    payload.insert("views".into(), num_val(existing_views.max(scene.views)));

    // viewedAt: `scene.viewedAt || mediaRow.viewedAt`
    let viewed_at = match &scene.viewed_at {
        Some(s) if !s.is_empty() => Value::String(s.clone()),
        _ => media_row.get("viewedAt").cloned().unwrap_or(Value::Null),
    };
    payload.insert("viewedAt".into(), viewed_at);

    payload.insert("oldId".into(), Value::String(scene_old_id.clone()));
    payload.insert("mediaTypeId".into(), Value::from(video_media_type_id));

    media::update_by_id(conn, media_id, &payload, false).map_err(|e| e.to_string())?;
    media_by_old_id.insert(scene_old_id, media_id);
    counts.media_updated += 1;

    // Video metadata: only when there is at least one field to write.
    if scene.duration.is_some() || scene.width.is_some() || scene.codec.is_some() {
        let mut vm = Map::new();
        vm.insert("mediaId".into(), Value::from(media_id));
        vm.insert("duration".into(), num_val(scene.duration.unwrap_or(0.0)));
        vm.insert("width".into(), num_val(scene.width.unwrap_or(0.0)));
        vm.insert("height".into(), num_val(scene.height.unwrap_or(0.0)));
        vm.insert("bitrate".into(), num_val(scene.bitrate.unwrap_or(0.0)));
        vm.insert("fps".into(), num_val(scene.fps.unwrap_or(0.0)));
        vm.insert(
            "codec".into(),
            scene.codec.clone().map(Value::String).unwrap_or(Value::Null),
        );
        video_metadata::upsert(conn, &vm).map_err(|e| e.to_string())?;
    }

    // Tag links (push only when the mapped tag id exists).
    let mut links: Vec<(i64, i64, i64)> = Vec::new();
    for pid in &scene.performer_ids {
        if let Some(&tag_id) = performer_id_map.get(pid) {
            links.push((media_id, tag_id, meta_ids.performers));
        }
    }
    if let Some(studio_id) = scene.studio_id {
        if let Some(&tag_id) = studio_id_map.get(&studio_id) {
            links.push((media_id, tag_id, meta_ids.studios));
        }
    }
    for stash_tag_id in &scene.tag_ids {
        if let Some(&tag_id) = tag_id_map.get(stash_tag_id) {
            links.push((media_id, tag_id, meta_ids.tags));
        }
    }
    if !links.is_empty() {
        tags_in_media::bulk_create(conn, &links).map_err(|e| e.to_string())?;
        counts.links += links.len() as i64;
    }

    // Scene markers.
    counts.markers +=
        import_scene_markers(conn, media_id, scene, tag_id_map).map_err(|e| e.to_string())?;

    Ok(SceneOutcome::Processed)
}

/// Synchronous `importStashLibrary`: given the already-loaded `snapshot`, perform
/// all DB work and return the `{...counts, ok: true}` result value; progress
/// events are appended to `events`.
pub fn run_import(
    conn: &Connection,
    snapshot: &StashSnapshot,
    create_missing_media: bool,
    events: &mut Vec<Value>,
) -> Result<Value, String> {
    let mut counts = Counts::default();

    // Video media type (`!videoType?.id` throws → propagates to the controller).
    let video_type = media_types::find_by_type(conn, "video").map_err(|e| e.to_string())?;
    let video_media_type_id = match video_type.get("id").and_then(Value::as_i64) {
        Some(id) if id != 0 => id,
        _ => return Err("Video media type is not configured in this library".into()),
    };

    let meta_ids = ensure_meta_categories(conn, video_media_type_id)?;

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

    let mut performer_id_map: HashMap<i64, i64> = HashMap::new();
    let mut studio_id_map: HashMap<i64, i64> = HashMap::new();
    let mut tag_id_map: HashMap<i64, i64> = HashMap::new();

    // --- performers ---
    let n = snapshot.performers.len();
    push_progress(events, "performers", 0, n as i64, None);
    for (i, entity) in snapshot.performers.iter().enumerate() {
        let id = upsert_stash_tag(
            conn,
            &mut existing_by_old_id,
            &mut existing_by_name_meta,
            meta_ids.performers,
            "performer",
            entity.id,
            &entity.name,
            &entity.aliases,
            entity.favorite,
            entity.rating,
            entity.country.as_deref(),
        )
        .map_err(|e| e.to_string())?;
        performer_id_map.insert(entity.id, id);
        counts.performers += 1;
        if i % 25 == 0 || i == n - 1 {
            push_progress(events, "performers", (i + 1) as i64, n as i64, Some(&entity.name));
        }
    }

    // --- studios ---
    let n = snapshot.studios.len();
    push_progress(events, "studios", 0, n as i64, None);
    for (i, entity) in snapshot.studios.iter().enumerate() {
        let id = upsert_stash_tag(
            conn,
            &mut existing_by_old_id,
            &mut existing_by_name_meta,
            meta_ids.studios,
            "studio",
            entity.id,
            &entity.name,
            &entity.aliases,
            entity.favorite,
            entity.rating,
            None, // studios have no country key
        )
        .map_err(|e| e.to_string())?;
        studio_id_map.insert(entity.id, id);
        counts.studios += 1;
        if i % 25 == 0 || i == n - 1 {
            push_progress(events, "studios", (i + 1) as i64, n as i64, Some(&entity.name));
        }
    }

    // --- tags ---
    let n = snapshot.tags.len();
    push_progress(events, "tags", 0, n as i64, None);
    for (i, entity) in snapshot.tags.iter().enumerate() {
        let id = upsert_stash_tag(
            conn,
            &mut existing_by_old_id,
            &mut existing_by_name_meta,
            meta_ids.tags,
            "tag",
            entity.id,
            &entity.name,
            &entity.aliases,
            entity.favorite,
            None, // tags have no rating key → map(null) = 0
            None, // tags have no country key
        )
        .map_err(|e| e.to_string())?;
        tag_id_map.insert(entity.id, id);
        counts.tags += 1;
        if i % 25 == 0 || i == n - 1 {
            push_progress(events, "tags", (i + 1) as i64, n as i64, Some(&entity.name));
        }
    }

    // --- scenes ---
    let n = snapshot.scenes.len();
    push_progress(events, "scenes", 0, n as i64, None);
    for (i, scene) in snapshot.scenes.iter().enumerate() {
        let label = if let Some(p) = scene.path.as_deref().filter(|p| !p.is_empty()) {
            p.to_string()
        } else if let Some(t) = scene.title.as_deref().filter(|t| !t.is_empty()) {
            t.to_string()
        } else {
            format!("scene {}", scene.id)
        };

        match process_one_scene(
            conn,
            scene,
            create_missing_media,
            video_media_type_id,
            &meta_ids,
            &performer_id_map,
            &studio_id_map,
            &tag_id_map,
            &mut media_by_old_id,
            &mut counts,
        ) {
            Ok(SceneOutcome::Skipped) => {
                // Node reports the skip immediately, before `continue`.
                push_progress(events, "scenes", (i + 1) as i64, n as i64, Some(&label));
                continue;
            }
            Ok(SceneOutcome::Processed) => {}
            Err(msg) => {
                counts.errors.push(format!("{label}: {msg}"));
            }
        }

        if i % 10 == 0 || i == n - 1 {
            push_progress(events, "scenes", (i + 1) as i64, n as i64, Some(&label));
        }
    }

    Ok(counts.into_result_value())
}

// ---------------------------------------------------------------------------
// pushStashLibrary.ts — the write-back (streamPush) engine
// ---------------------------------------------------------------------------

/// The already-resolved push payload for a candidate whose media row was found.
pub struct StashPushMedia {
    /// `media.path || media.name || `scene ${sceneId}`` — the progress `current`.
    pub label: String,
    /// The `buildSceneUpdateInput(...)` variables object.
    pub input: Value,
}

/// One entry of the push plan. `scene_id` is always set (the parsed stash scene
/// id, used for the skip `current` and error prefix); `found` is `None` when
/// `mediaRepo.findById` returned nothing (→ counted as `skipped`).
pub struct StashPushCandidate {
    pub scene_id: f64,
    pub found: Option<StashPushMedia>,
}

/// `[...new Set(values)]` for the numeric ids — first occurrence wins, order kept.
fn dedup_f64(values: Vec<f64>) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::with_capacity(values.len());
    for n in values {
        if !out.iter().any(|x| *x == n) {
            out.push(n);
        }
    }
    out
}

/// Build the push plan with every DB read done up front (synchronous), mirroring
/// `pushStashLibrary`'s candidate selection and per-item tag/performer/studio +
/// rating resolution. `media_ids`, when `Some` and non-empty, restricts
/// candidates to those ids (`allow.has(row.id)`). The async GraphQL work happens
/// later in [`run_push`], so the `!Send` connection never crosses an `.await`.
pub fn build_push_plan(
    conn: &Connection,
    media_ids: Option<&[f64]>,
) -> Result<Vec<StashPushCandidate>, String> {
    // `tagById = new Map(findAllRaw().map(tag => [tag.id, tag]))`.
    let mut tag_by_id: HashMap<i64, Value> = HashMap::new();
    for tag in tags::find_all_raw(conn).map_err(|e| e.to_string())? {
        if let Some(id) = tag.get("id").and_then(Value::as_i64) {
            tag_by_id.insert(id, tag);
        }
    }

    // candidates = findOldIdMappings().map(parseStashOldId).filter(kind === 'scene').
    let mut candidate_rows: Vec<(i64, f64)> = Vec::new();
    for (id, old) in media::find_old_id_mappings(conn).map_err(|e| e.to_string())? {
        // `parseStashOldId(row.oldId)` → `String(oldId || '')` (a falsy value → "").
        let old = old.unwrap_or_default();
        if let Some((kind, scene_id)) = parse_stash_old_id(&old) {
            if kind == "scene" {
                candidate_rows.push((id, scene_id));
            }
        }
    }

    // `if (options.mediaIds?.length)` → keep only ids in the allow-set.
    if let Some(ids) = media_ids {
        if !ids.is_empty() {
            candidate_rows.retain(|(id, _)| ids.iter().any(|m| *m == *id as f64));
        }
    }

    let mut plan = Vec::with_capacity(candidate_rows.len());
    for (id, scene_id) in candidate_rows {
        let media = media::find_by_id(conn, id).map_err(|e| e.to_string())?;
        let Some(media) = media else {
            plan.push(StashPushCandidate {
                scene_id,
                found: None,
            });
            continue;
        };

        let media_id = media.get("id").and_then(Value::as_i64).unwrap_or(id);
        let mut tag_ids: Vec<f64> = Vec::new();
        let mut performer_ids: Vec<f64> = Vec::new();
        let mut studio_id: Option<f64> = None;
        let links = tags_in_media::find_by_media_id(conn, media_id).map_err(|e| e.to_string())?;
        if let Value::Array(links) = links {
            for link in &links {
                let Some(link_tag_id) = link.get("tagId").and_then(Value::as_i64) else {
                    continue;
                };
                // `parseStashOldId(tag?.oldId)` — a missing tag / falsy oldId → "".
                let old = tag_by_id
                    .get(&link_tag_id)
                    .and_then(|t| t.get("oldId"))
                    .filter(|v| value_truthy(v))
                    .map(js_string)
                    .unwrap_or_default();
                let Some((kind, parsed_id)) = parse_stash_old_id(&old) else {
                    continue;
                };
                match kind {
                    "tag" => tag_ids.push(parsed_id),
                    "performer" => performer_ids.push(parsed_id),
                    "studio" => studio_id = Some(parsed_id),
                    _ => {}
                }
            }
        }

        let input = build_scene_update_input(
            scene_id,
            map_mediachips_rating_to_stash(media.get("rating")),
            &dedup_f64(tag_ids),
            &dedup_f64(performer_ids),
            studio_id,
        );

        // label = media.path || media.name || `scene ${sceneId}`
        let label = {
            let path = media.get("path").filter(|v| value_truthy(v));
            let name = media.get("name").filter(|v| value_truthy(v));
            if let Some(p) = path {
                js_string(p)
            } else if let Some(nm) = name {
                js_string(nm)
            } else {
                format!("scene {}", js_number_to_string(scene_id))
            }
        };

        plan.push(StashPushCandidate {
            scene_id,
            found: Some(StashPushMedia { label, input }),
        });
    }

    Ok(plan)
}

/// Run the async push over a pre-built plan, streaming the same `scenes` progress
/// events `pushStashLibrary` emits and returning `{ ok, pushed, skipped, failed,
/// errors }` (the `ok: true` + spread `counts`, in that key order). `endpoint` is
/// already normalized (the controller mirrors the client-creation throw).
pub async fn run_push(
    endpoint: &str,
    api_key: &str,
    plan: &[StashPushCandidate],
    events: &mut Vec<Value>,
) -> Value {
    let key = api_key.trim();
    let client = reqwest::Client::new();

    let mut pushed: i64 = 0;
    let mut skipped: i64 = 0;
    let mut failed: i64 = 0;
    let mut errors: Vec<Value> = Vec::new();

    let total = plan.len() as i64;
    push_progress(events, "scenes", 0, total, None);

    for (i, candidate) in plan.iter().enumerate() {
        let processed = (i + 1) as i64;
        let Some(media) = &candidate.found else {
            skipped += 1;
            let current = format!("scene {}", js_number_to_string(candidate.scene_id));
            push_progress(events, "scenes", processed, total, Some(&current));
            continue;
        };
        match stash_scene_update(&client, endpoint, key, &media.input).await {
            Ok(()) => {
                pushed += 1;
                push_progress(events, "scenes", processed, total, Some(&media.label));
            }
            Err(message) => {
                failed += 1;
                errors.push(Value::String(format!(
                    "scene {}: {message}",
                    js_number_to_string(candidate.scene_id)
                )));
                push_progress(events, "scenes", processed, total, Some(&media.label));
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
