//! Faithful port of the ThePornDB scene-marker import pipeline
//! (`api/services/sceneScraperMarkers.ts` → `applyTpdbSceneMarkersToMedia`),
//! together with the tag-resolution helpers it relies on
//! (`shared/sceneMarkerTags.ts` + `api/services/sceneMarkerTags.ts` and the name
//! lookup in `shared/tagLookupName.ts`).
//!
//! The Node service is one async function: it reads the media + optional marker
//! meta, fetches the markers over the network, then does all its database work
//! (read existing marks, optionally wipe them, resolve/create tags, insert).
//! Because a `rusqlite::Connection` may not be held across an `.await`, the
//! controller splits the work: `precheck` (sync) validates the media/meta and
//! yields the resolved API key, the controller awaits the marker fetch with no
//! connection alive, then `apply_markers_sync` (this module) does every database
//! mutation. The observable result — `{ imported, skipped, total }` and the rows
//! written — is identical to the single Node function.

use std::collections::HashSet;
use std::path::Path;

use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::repositories::{marks, tags};
use crate::services::local_asset_cleanup;
use crate::validation::{js_number_to_string, js_string_to_number};

/// An `allTags` lookup entry — the slim `{ id, name, synonyms }` projection from
/// `tagsRepo.findAllLookup()`, plus any tag created mid-import and pushed onto the
/// list so later markers with the same title resolve to it.
pub struct LookupTag {
    pub id: i64,
    pub name: Option<String>,
    pub synonyms: Option<String>,
}

impl LookupTag {
    fn from_value(v: &Value) -> Option<LookupTag> {
        let id = v.get("id").and_then(Value::as_i64)?;
        Some(LookupTag {
            id,
            name: opt_string(v.get("name")),
            synonyms: opt_string(v.get("synonyms")),
        })
    }
}

fn opt_string(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) => Some(s.clone()),
        _ => None,
    }
}

/// A JSON number from a JS `Number`: integral values become integers (so an id
/// like `5` serializes/binds as `5`, matching better-sqlite3), fractional ones
/// stay reals.
fn number_value(n: f64) -> Value {
    if n.fract() == 0.0 && n.is_finite() && n.abs() < 9.007_199_254_740_992e15 {
        Value::Number((n as i64).into())
    } else {
        serde_json::Number::from_f64(n).map(Value::Number).unwrap_or(Value::Null)
    }
}

// ---------------------------------------------------------------------------
// tagLookupName.ts
// ---------------------------------------------------------------------------

/// `normalizeTagLookupName(value)` = `String(value ?? '').trim().toLowerCase()`.
fn normalize_lookup(value: &str) -> String {
    value.trim().to_lowercase()
}

/// `compactTagLookupName(value)` = `normalize(value).replace(/\s+/g, '')`.
fn compact_lookup(value: &str) -> String {
    normalize_lookup(value)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

/// `getTagLookupNames(tag)`: unique normalized primary name + comma-split
/// synonyms, in insertion order.
fn tag_lookup_names(tag: &LookupTag) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let primary = normalize_lookup(tag.name.as_deref().unwrap_or(""));
    if !primary.is_empty() && !names.contains(&primary) {
        names.push(primary);
    }
    if let Some(syn) = tag.synonyms.as_deref() {
        for part in syn.split(',') {
            let n = normalize_lookup(part);
            if !n.is_empty() && !names.contains(&n) {
                names.push(n);
            }
        }
    }
    names
}

/// `tagMatchesLookupName(tag, lookupName)` with the default `compact` behaviour
/// (the only call site, `findTagForMarkerTitle`, passes no options).
fn tag_matches_lookup_name(tag: &LookupTag, lookup_name: &str) -> bool {
    let normalized = normalize_lookup(lookup_name);
    if normalized.is_empty() {
        return false;
    }
    let lookup_names = tag_lookup_names(tag);
    if lookup_names.iter().any(|n| n == &normalized) {
        return true;
    }
    let compact = compact_lookup(lookup_name);
    if compact.is_empty() {
        return false;
    }
    lookup_names.iter().any(|name| compact_lookup(name) == compact)
}

// ---------------------------------------------------------------------------
// sceneMarkerTags.ts
// ---------------------------------------------------------------------------

/// `String(value || '')` — the empty string for a falsy JS value, else the JS
/// string form of the scalar.
fn js_string_or_empty(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        Some(Value::Number(n)) => {
            let f = n.as_f64().unwrap_or(f64::NAN);
            if f == 0.0 {
                String::new()
            } else {
                js_number_to_string(f)
            }
        }
        Some(Value::Bool(true)) => "true".to_string(),
        // false, null, 0, "", absent -> ''
        _ => String::new(),
    }
}

/// `Number(value)` for the JSON scalars a marker/mark field can hold.
fn js_number(v: Option<&Value>) -> f64 {
    match v {
        None | Some(Value::Null) => 0.0, // Number(null) === 0; Number(undefined) handled by `|| 0`
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => js_string_to_number(s).unwrap_or(f64::NAN),
        Some(Value::Bool(b)) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Some(Value::Array(a)) => match a.len() {
            0 => 0.0,
            1 => js_number(Some(&a[0])),
            _ => f64::NAN,
        },
        Some(Value::Object(_)) => f64::NAN,
    }
}

/// `findTagForMarkerTitle(title, allTags)`: the first tag whose lookup names
/// match the trimmed title, or `None` when the title is blank / unmatched.
fn find_tag_for_marker_title<'a>(title: Option<&Value>, all_tags: &'a [LookupTag]) -> Option<&'a LookupTag> {
    let trimmed = js_string_or_empty(title);
    let trimmed = trimmed.trim();
    if trimmed.is_empty() {
        return None;
    }
    all_tags.iter().find(|tag| tag_matches_lookup_name(tag, trimmed))
}

/// Result of `resolveMarkerTagId` — only the two fields the pipeline reads.
struct Resolution {
    tag_id: Option<i64>,
    unresolved: bool,
}

/// `resolveMarkerTagId({ title, allTags, markerMetaId })`.
fn resolve_marker_tag_id(
    title: Option<&Value>,
    all_tags: &[LookupTag],
    marker_meta_id: Option<f64>,
) -> Resolution {
    if let Some(existing) = find_tag_for_marker_title(title, all_tags) {
        // `existing?.id != null`: ids from the DB are always present.
        return Resolution {
            tag_id: Some(existing.id),
            unresolved: false,
        };
    }
    if marker_meta_id.is_some() {
        // willCreate
        Resolution {
            tag_id: None,
            unresolved: false,
        }
    } else {
        Resolution {
            tag_id: None,
            unresolved: true,
        }
    }
}

/// `resolveOrCreateMarkerTagId({ title, allTags, markerMetaId, tagsRepo })`:
/// resolve an existing tag, otherwise create one under `markerMetaId` (blank
/// titles create nothing). A created tag is appended to `all_tags`.
fn resolve_or_create_marker_tag_id(
    conn: &Connection,
    title: Option<&Value>,
    all_tags: &mut Vec<LookupTag>,
    marker_meta_id: f64,
) -> rusqlite::Result<Option<i64>> {
    if let Some(existing) = find_tag_for_marker_title(title, all_tags) {
        return Ok(Some(existing.id));
    }
    let trimmed = js_string_or_empty(title);
    let trimmed = trimmed.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let mut payload = Map::new();
    payload.insert("name".into(), Value::String(trimmed.to_string()));
    payload.insert("metaId".into(), number_value(marker_meta_id));
    let created = tags::bulk_create(conn, &[payload])?;
    let tag = created.as_array().and_then(|a| a.first());
    let tag = match tag {
        Some(t) => t,
        None => return Ok(None),
    };
    // `if (!tag?.id) return null`: a null/zero id creates nothing.
    let id = match tag.get("id").and_then(Value::as_i64) {
        Some(id) if id != 0 => id,
        _ => return Ok(None),
    };
    all_tags.push(LookupTag {
        id,
        name: opt_string(tag.get("name")),
        synonyms: opt_string(tag.get("synonyms")),
    });
    Ok(Some(id))
}

/// `buildSceneMarkerSignature(time, options)`.
fn build_scene_marker_signature(time: Option<&Value>, tag_id: Option<i64>, title: Option<&Value>) -> String {
    // `const normalizedTime = Number(time) || 0`
    let n = js_number(time);
    let normalized = if n == 0.0 || n.is_nan() { 0.0 } else { n };
    let time_str = js_number_to_string(normalized);
    match tag_id {
        // `if (options?.tagId)` — truthy tag id.
        Some(id) if id != 0 => format!("{time_str}:tag:{id}"),
        _ => {
            let name = js_string_or_empty(title);
            format!("{time_str}:name:{}", name.trim().to_lowercase())
        }
    }
}

/// `buildExistingMarkSignature(mark)`.
fn build_existing_mark_signature(mark: &Value) -> String {
    let is_meta = mark.get("type").and_then(Value::as_str) == Some("meta");
    let tag_id = mark.get("tagId").and_then(Value::as_i64);
    if is_meta {
        if let Some(id) = tag_id {
            if id != 0 {
                return build_scene_marker_signature(mark.get("time"), Some(id), None);
            }
        }
    }
    build_scene_marker_signature(mark.get("time"), None, mark.get("text"))
}

// ---------------------------------------------------------------------------
// applyTpdbSceneMarkersToMedia — database phase
// ---------------------------------------------------------------------------

/// The database mutation phase of `applyTpdbSceneMarkersToMedia`, run after the
/// markers have been fetched. `lib_dir` is the library directory (`db.path`),
/// used only for best-effort generated-asset cleanup on a `replace`.
pub fn apply_markers_sync(
    conn: &Connection,
    lib_dir: &Path,
    media_id: i64,
    merge: &str,
    marker_meta_id: Option<f64>,
    markers: &[Value],
) -> rusqlite::Result<Value> {
    let existing = marks::find_all_for_video(conn, media_id)?;
    let existing_list: Vec<Value> = existing.as_array().cloned().unwrap_or_default();
    let mut signatures: HashSet<String> =
        existing_list.iter().map(build_existing_mark_signature).collect();

    if merge == "replace" && !existing_list.is_empty() {
        for mark in &existing_list {
            if let Some(id) = mark.get("id").and_then(Value::as_i64) {
                local_asset_cleanup::delete_mark_generated_asset(lib_dir, id);
                marks::delete_by_id(conn, id)?;
            }
        }
        signatures.clear();
    }

    let mut all_tags: Vec<LookupTag> = tags::find_all_lookup(conn)?
        .iter()
        .filter_map(LookupTag::from_value)
        .collect();

    let mut inserts: Vec<Map<String, Value>> = Vec::new();
    let mut skipped: i64 = 0;

    for marker in markers {
        let title = marker.get("title");
        let resolution = resolve_marker_tag_id(title, &all_tags, marker_meta_id);
        if resolution.unresolved {
            skipped += 1;
            continue;
        }
        let mut tag_id = resolution.tag_id;
        if tag_id.map_or(true, |t| t == 0) && marker_meta_id.is_some() {
            tag_id = resolve_or_create_marker_tag_id(conn, title, &mut all_tags, marker_meta_id.unwrap())?;
        }
        let tag_id = match tag_id {
            Some(t) if t != 0 => t,
            _ => {
                skipped += 1;
                continue;
            }
        };
        let signature = build_scene_marker_signature(marker.get("time"), Some(tag_id), title);
        if signatures.contains(&signature) {
            skipped += 1;
            continue;
        }
        let mut row = Map::new();
        row.insert("type".into(), Value::String("meta".into()));
        row.insert("tagId".into(), Value::Number(tag_id.into()));
        row.insert("time".into(), marker.get("time").cloned().unwrap_or(Value::Null));
        row.insert("end".into(), marker.get("end").cloned().unwrap_or(Value::Null));
        row.insert("mediaId".into(), Value::Number(media_id.into()));
        inserts.push(row);
        signatures.insert(signature);
    }

    if !inserts.is_empty() {
        marks::bulk_create(conn, &inserts)?;
    }

    let mut result = Map::new();
    result.insert("imported".into(), Value::Number((inserts.len() as i64).into()));
    result.insert("skipped".into(), Value::Number(skipped.into()));
    result.insert("total".into(), Value::Number((markers.len() as i64).into()));
    Ok(Value::Object(result))
}
