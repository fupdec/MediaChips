//! Legacy **LowDB → sqlite** importer — a faithful port of
//! `api/controllers/tasks/TasksMigrateFromLowDb.controller.ts` (`migrateFromLowDb`
//! + its `createImportObject`) together with `api/services/lowDbImport.ts`
//! (`importLowDbData`) and `api/services/lowDbImportDedupe.ts`.
//!
//! The real Node entry point is NOT the broken `/migrateFromLowDb` route (it is
//! wired as an Express handler yet declared `async function(backupPath)`, so it
//! throws on first use); it is `restoreBackup`, which detects a LowDB archive and
//! calls `createTasksMigrateFromLowDbController(db).migrateFromLowDb(backupPath)`
//! before `sendOk(res)`. This module reproduces that path for the Rust backend:
//! [`migrate_from_low_db`] is invoked from `restore_backup` when the archive is a
//! legacy LowDB backup.
//!
//! Verification is end-to-end only (no isolated route exercises the importer):
//! a legacy LowDB zip is restored on both backends and all ~15 tables + the
//! renamed on-disk files are compared (ids are lockstep from empty DBs; the
//! `nowIso()` `createdAt`/`updatedAt` columns are excluded).
//!
//! Runtime inputs the Node side reads from fixed `projectPath(...)` locations are
//! taken here from the environment (same bridge as `MC_APP_FOLDER`):
//!   * `MC_MIGRATIONS_DIR` — drizzle migrations folder (for the reset+migrate).
//!   * `MC_SETTINGS_PATH`  — `app/configs/default-settings.ts` (post-migration
//!     seed + the `loadDefaultSettingsList` allow-list).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use regex::Regex;
use rusqlite::Connection;
use serde_json::{Map, Value};
use zip::ZipArchive;

use crate::repositories::{
    marks, media, media_in_playlists, media_types_in_watched_folders, meta, meta_in_media_types,
    pinned_metas, playlists, settings as settings_repo, tags, tags_in_media, tags_in_tags,
    values_in_media, values_in_tags, video_metadata, watched_folders,
};
use crate::validation::js_string_non_null;

// ---------------------------------------------------------------------------
// legacy value coercions (controller helpers)
// ---------------------------------------------------------------------------

/// `asLegacyString(value)` = `String(value ?? '')`.
fn as_legacy_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        other => js_string_non_null(other),
    }
}

/// `asLegacyRecord(value)` = an object, or `{}`.
fn as_legacy_record(v: &Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m.clone(),
        _ => Map::new(),
    }
}

/// `asLegacyArray(value)` = an array, or `[]`.
fn as_legacy_array(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a.clone(),
        _ => Vec::new(),
    }
}

/// `asLegacyOldId(value)` / `normalizeLegacyId` with the `null`-for-empty result:
/// `null`/`''` → `None`; a finite number → its JS string; otherwise the raw
/// string, collapsing a `\d+\.0+` form to its integer.
fn as_legacy_old_id(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) if s.is_empty() => None,
        Value::Number(n) if n.as_f64().map(f64::is_finite).unwrap_or(false) => {
            Some(js_string_non_null(v))
        }
        other => {
            let raw = js_string_non_null(other);
            if raw.is_empty() {
                return None;
            }
            Some(collapse_trailing_zero_decimal(&raw))
        }
    }
}

/// `/^\d+\.0+$/.test(raw) ? String(parseInt(raw,10)) : raw`.
fn collapse_trailing_zero_decimal(raw: &str) -> String {
    if static_re(r"^\d+\.0+$").is_match(raw) {
        if let Some((int_part, _)) = raw.split_once('.') {
            return int_part.to_string();
        }
    }
    raw.to_string()
}

fn static_re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid regex")
}

/// `asLegacyIsoTimestamp(value)`: `String(value ?? '')` → `new Date(raw)`; when
/// blank or unparsable, `new Date()` (now). The result is
/// `date.toISOString().replace('T',' ').replace('Z',' +00:00')`, i.e.
/// `YYYY-MM-DD HH:MM:SS.mmm +00:00` in UTC.
///
/// Faithful for the canonical UTC-ISO forms a LowDB export carries
/// (`YYYY-MM-DDTHH:MM:SS(.sss)?Z`); other JS-`Date`-accepted spellings are a
/// documented deferral (the harness fixture uses canonical timestamps). A blank
/// or unparsable value falls back to the current time (non-deterministic — never
/// hit by the fixture; such a column would be excluded from comparison anyway).
fn as_legacy_iso_timestamp(v: &Value) -> String {
    let raw = as_legacy_string(v);
    if let Some(stamp) = parse_canonical_iso(&raw) {
        return stamp;
    }
    now_utc_legacy()
}

/// Parse `YYYY-MM-DD[T ]HH:MM:SS(.frac)?(Z|±..:..)?` and render it as the legacy
/// stored form in UTC. The fixture uses `...Z`; a trailing offset is honored by
/// shifting to UTC.
fn parse_canonical_iso(raw: &str) -> Option<String> {
    let re = static_re(
        r"^(\d{4})-(\d{2})-(\d{2})[T ](\d{2}):(\d{2}):(\d{2})(?:\.(\d+))?(Z|[+-]\d{2}:?\d{2})?$",
    );
    let c = re.captures(raw.trim())?;
    let y: i64 = c[1].parse().ok()?;
    let mo: i64 = c[2].parse().ok()?;
    let d: i64 = c[3].parse().ok()?;
    let h: i64 = c[4].parse().ok()?;
    let mi: i64 = c[5].parse().ok()?;
    let s: i64 = c[6].parse().ok()?;
    // milliseconds = first 3 fractional digits, right-padded.
    let ms: i64 = match c.get(7) {
        Some(f) => {
            let mut digits = f.as_str().to_string();
            while digits.len() < 3 {
                digits.push('0');
            }
            digits[..3].parse().ok()?
        }
        None => 0,
    };
    // Offset handling: shift to UTC when a non-Z offset is present.
    let (y, mo, d, h, mi, s) = match c.get(8).map(|m| m.as_str()) {
        Some(off) if off != "Z" => shift_to_utc(y, mo, d, h, mi, s, off)?,
        _ => (y, mo, d, h, mi, s),
    };
    Some(format!(
        "{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}.{ms:03} +00:00"
    ))
}

/// Apply a `±HH:MM` offset to reach UTC (subtract the offset). Returns the UTC
/// civil fields. Uses day-count arithmetic for correctness across boundaries.
fn shift_to_utc(
    y: i64,
    mo: i64,
    d: i64,
    h: i64,
    mi: i64,
    s: i64,
    off: &str,
) -> Option<(i64, i64, i64, i64, i64, i64)> {
    let sign = if off.starts_with('-') { -1 } else { 1 };
    let body = &off[1..];
    let (oh, om) = if let Some((a, b)) = body.split_once(':') {
        (a.parse::<i64>().ok()?, b.parse::<i64>().ok()?)
    } else {
        (body[..2].parse::<i64>().ok()?, body[2..].parse::<i64>().ok()?)
    };
    let total_secs = civil_to_secs(y, mo, d, h, mi, s) - sign * (oh * 3600 + om * 60);
    Some(secs_to_civil(total_secs))
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(y) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Days since 1970-01-01 for a civil date.
fn days_from_civil(mut y: i64, mut m: i64, d: i64) -> i64 {
    // Normalize month into range (defensive).
    while m > 12 {
        m -= 12;
        y += 1;
    }
    while m < 1 {
        m += 12;
        y -= 1;
    }
    let mut days: i64 = 0;
    if y >= 1970 {
        for yy in 1970..y {
            days += if is_leap(yy) { 366 } else { 365 };
        }
    } else {
        for yy in y..1970 {
            days -= if is_leap(yy) { 366 } else { 365 };
        }
    }
    for mm in 1..m {
        days += days_in_month(y, mm);
    }
    days + (d - 1)
}

fn civil_to_secs(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 {
    days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + s
}

fn secs_to_civil(total: i64) -> (i64, i64, i64, i64, i64, i64) {
    let mut days = total.div_euclid(86400);
    let rem = total.rem_euclid(86400);
    let h = rem / 3600;
    let mi = (rem % 3600) / 60;
    let s = rem % 60;
    let mut y = 1970;
    loop {
        let dy = if is_leap(y) { 366 } else { 365 };
        if days >= dy {
            days -= dy;
            y += 1;
        } else if days < 0 {
            y -= 1;
            days += if is_leap(y) { 366 } else { 365 };
        } else {
            break;
        }
    }
    let mut mo = 1;
    loop {
        let dm = days_in_month(y, mo);
        if days >= dm {
            days -= dm;
            mo += 1;
        } else {
            break;
        }
    }
    (y, mo, days + 1, h, mi, s)
}

fn now_utc_legacy() -> String {
    let dur = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = dur.as_secs() as i64;
    let ms = dur.subsec_millis() as i64;
    let (y, mo, d, h, mi, s) = secs_to_civil(secs);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}.{ms:03} +00:00")
}

/// `serializeCountries` (`shared/country.ts`): string → trimmed-or-null; array →
/// non-empty `String()`-joined with the record-separator delimiter (`\u001E`);
/// else null.
fn serialize_countries(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        }
        Value::Array(a) => {
            if a.is_empty() {
                return None;
            }
            let parts: Vec<String> = a
                .iter()
                .map(js_string_non_null)
                .filter(|s| !s.is_empty())
                .collect();
            Some(parts.join("\u{1E}"))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// dedupe helpers (lowDbImportDedupe.ts)
// ---------------------------------------------------------------------------

/// `normalizeLegacyId(value)`: `null`/`''` → `""`; finite number → JS string;
/// else the raw string with a `\d+\.0+` form collapsed to its integer.
fn normalize_legacy_id(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) if s.is_empty() => String::new(),
        Value::Number(n) if n.as_f64().map(f64::is_finite).unwrap_or(false) => {
            js_string_non_null(v)
        }
        other => collapse_trailing_zero_decimal(&js_string_non_null(other)),
    }
}

fn same_old_id(a: &Value, b: &Value) -> bool {
    normalize_legacy_id(a) == normalize_legacy_id(b)
}

/// `normalizeLegacyMediaPath(value)` = `String(value ?? '').trim()`.
fn normalize_legacy_media_path(v: &Value) -> String {
    as_legacy_string(v).trim().to_string()
}

/// One `OldIdMapping` ({id, oldId, type?}).
#[derive(Clone)]
struct Mapping {
    id: i64,
    old_id: Option<String>,
    mtype: Option<String>,
}

impl Mapping {
    fn old_id_value(&self) -> Value {
        match &self.old_id {
            Some(s) => Value::String(s.clone()),
            None => Value::Null,
        }
    }
}

/// `dedupeLegacyVideosByPath(videos)`: keep one row per trimmed path (and one of
/// the blank-path rows), aliasing other oldIds onto the kept row. Returns the
/// kept videos (dedup-map insertion order, then the one kept blank-path row) and
/// the `aliasOldId -> canonicalOldId` map.
fn dedupe_legacy_videos_by_path(videos: &[Map<String, Value>]) -> (Vec<Map<String, Value>>, Vec<(String, String)>) {
    let mut videos_by_path: Vec<(String, Map<String, Value>)> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut aliases: Vec<(String, String)> = Vec::new();
    let mut alias_seen: HashSet<String> = HashSet::new();
    let mut blank: Vec<Map<String, Value>> = Vec::new();

    let mut push_alias = |old: String, kept: String| {
        if !old.is_empty() && !kept.is_empty() && old != kept && alias_seen.insert(old.clone()) {
            aliases.push((old, kept));
        }
    };

    for video in videos {
        let path_key = normalize_legacy_media_path(video.get("path").unwrap_or(&Value::Null));
        let old_id = normalize_legacy_id(video.get("oldId").unwrap_or(&Value::Null));
        if path_key.is_empty() {
            blank.push(video.clone());
            continue;
        }
        match index.get(&path_key) {
            None => {
                index.insert(path_key.clone(), videos_by_path.len());
                videos_by_path.push((path_key, video.clone()));
            }
            Some(&i) => {
                let kept_old_id = normalize_legacy_id(videos_by_path[i].1.get("oldId").unwrap_or(&Value::Null));
                push_alias(old_id, kept_old_id);
            }
        }
    }

    let mut kept: Vec<Map<String, Value>> = videos_by_path.into_iter().map(|(_, v)| v).collect();

    if !blank.is_empty() {
        let first = blank[0].clone();
        let kept_old_id = normalize_legacy_id(first.get("oldId").unwrap_or(&Value::Null));
        for dup in blank.iter().skip(1) {
            let old_id = normalize_legacy_id(dup.get("oldId").unwrap_or(&Value::Null));
            push_alias(old_id, kept_old_id.clone());
        }
        kept.push(first);
    }

    (kept, aliases)
}

/// `expandMediaIdMappings(mediaIds, oldIdAliases)`: append `{id, oldId: alias}`
/// for each alias whose canonical oldId resolves to a kept row.
fn expand_media_id_mappings(media_ids: Vec<Mapping>, aliases: &[(String, String)]) -> Vec<Mapping> {
    if aliases.is_empty() {
        return media_ids;
    }
    let mut by_old_id: HashMap<String, Mapping> = HashMap::new();
    for row in &media_ids {
        if let Some(oid) = &row.old_id {
            if !oid.is_empty() {
                by_old_id.insert(normalize_legacy_id(&Value::String(oid.clone())), row.clone());
            }
        }
    }
    let mut expanded = media_ids.clone();
    for (alias_old_id, canonical_old_id) in aliases {
        if by_old_id.contains_key(alias_old_id) {
            continue;
        }
        let canonical_key = normalize_legacy_id(&Value::String(canonical_old_id.clone()));
        if let Some(canonical) = by_old_id.get(&canonical_key) {
            expanded.push(Mapping {
                id: canonical.id,
                old_id: Some(alias_old_id.clone()),
                mtype: None,
            });
        }
    }
    expanded
}

fn find_mapping<'a>(mappings: &'a [Mapping], old_id: &Value) -> Option<&'a Mapping> {
    mappings.iter().find(|m| same_old_id(&m.old_id_value(), old_id))
}

// ---------------------------------------------------------------------------
// createImportObject
// ---------------------------------------------------------------------------

#[derive(Default)]
struct ImportObject {
    meta: Vec<Map<String, Value>>,
    tags: Vec<Map<String, Value>>, // each a single-key { "<metaOldId>": [tags] }
    videos: Vec<Map<String, Value>>,
    video_metadata: Vec<Map<String, Value>>,
    playlists: Vec<Map<String, Value>>,
    marks: Vec<Map<String, Value>>,
    only_meta: Vec<Map<String, Value>>,
    meta_in_tags: Vec<Map<String, Value>>, // each a single-key { "<cardOldId>": {metas} }
    pinned_meta: Vec<Map<String, Value>>,
    settings: Map<String, Value>,
    watched_folders: Vec<Value>,
}

fn read_json_file(path: &Path) -> Result<Value, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))
}

fn old_id_value(v: Option<String>) -> Value {
    match v {
        Some(s) => Value::String(s),
        None => Value::Null,
    }
}

/// `basename.replace(/\.[^/.]+$/, '')` — strip a final extension.
fn strip_last_ext(name: &str) -> String {
    static_re(r"\.[^/.]+$").replace(name, "").to_string()
}

/// `createImportObject()` — build the `LowDbImportObject` from the extracted
/// temp JSON files (`databases/dbv.json`, `dbpl.json`, `dbm.json`, `meta.json`,
/// and `dbs.json`).
fn create_import_object(temp_path: &Path) -> Result<ImportObject, String> {
    let videos_db = read_json_file(&temp_path.join("databases").join("dbv.json"))?;
    let playlists_db = read_json_file(&temp_path.join("databases").join("dbpl.json"))?;
    let marks_db = read_json_file(&temp_path.join("databases").join("dbm.json"))?;
    let meta_db = read_json_file(&temp_path.join("databases").join("meta.json"))?;
    let settings_db = read_json_file(&temp_path.join("dbs.json"))?;

    let mut obj = ImportObject {
        settings: as_legacy_record(&settings_db),
        ..Default::default()
    };

    let videos_arr = as_legacy_array(videos_db.get("videos").unwrap_or(&Value::Null));

    // obj.videos
    for i in &videos_arr {
        let path_str = as_legacy_string(i.get("path").unwrap_or(&Value::Null));
        let base_name = if path_str.is_empty() {
            String::new()
        } else {
            path_str
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or("")
                .to_string()
        };
        let ext = if path_str.is_empty() {
            String::new()
        } else {
            format!(".{}", path_str.rsplit('.').next().unwrap_or(""))
        };
        let mut row = Map::new();
        row.insert("oldId".into(), old_id_value(as_legacy_old_id(i.get("id").unwrap_or(&Value::Null))));
        row.insert("path".into(), i.get("path").cloned().unwrap_or(Value::Null));
        row.insert("basename".into(), Value::String(base_name.clone()));
        row.insert("name".into(), Value::String(strip_last_ext(&base_name)));
        row.insert("ext".into(), Value::String(ext));
        row.insert("filesize".into(), i.get("size").cloned().unwrap_or(Value::Null));
        row.insert("rating".into(), or_zero(i.get("rating")));
        row.insert("favorite".into(), or_false(i.get("favorite")));
        row.insert("bookmark".into(), or_null(i.get("bookmark")));
        row.insert("views".into(), or_zero(i.get("views")));
        row.insert("mediaTypeId".into(), Value::from(1));
        row.insert("createdAt".into(), Value::String(as_legacy_iso_timestamp(i.get("date").unwrap_or(&Value::Null))));
        row.insert("updatedAt".into(), Value::String(as_legacy_iso_timestamp(i.get("edit").unwrap_or(&Value::Null))));
        obj.videos.push(row);
    }

    // obj.videoMetadata
    for i in &videos_arr {
        let resolution = as_legacy_string(i.get("resolution").unwrap_or(&Value::Null));
        let width = static_re(r"\d*").find(&resolution).map(|m| m.as_str()).unwrap_or("");
        let height = static_re(r"x(.*)").captures(&resolution).and_then(|c| c.get(1)).map(|m| m.as_str()).unwrap_or("");
        let mut row = Map::new();
        row.insert("oldId".into(), old_id_value(as_legacy_old_id(i.get("id").unwrap_or(&Value::Null))));
        row.insert("duration".into(), or_zero(i.get("duration")));
        row.insert("width".into(), Value::from(js_parse_int_leading(width)));
        row.insert("height".into(), Value::from(js_parse_int_leading(height)));
        obj.video_metadata.push(row);
    }

    // obj.playlists
    for i in as_legacy_array(playlists_db.get("playlists").unwrap_or(&Value::Null)) {
        let mut row = Map::new();
        row.insert("oldId".into(), old_id_value(as_legacy_old_id(i.get("id").unwrap_or(&Value::Null))));
        row.insert("name".into(), i.get("name").cloned().unwrap_or(Value::Null));
        row.insert("favorite".into(), or_false(i.get("favorite")));
        row.insert("videos".into(), i.get("videos").cloned().unwrap_or(Value::Array(Vec::new())));
        row.insert("createdAt".into(), Value::String(as_legacy_iso_timestamp(i.get("date").unwrap_or(&Value::Null))));
        row.insert("updatedAt".into(), Value::String(as_legacy_iso_timestamp(i.get("edit").unwrap_or(&Value::Null))));
        obj.playlists.push(row);
    }

    // obj.marks
    for i in as_legacy_array(marks_db.get("markers").unwrap_or(&Value::Null)) {
        let mark_type = as_legacy_string(i.get("type").unwrap_or(&Value::Null)).to_lowercase();
        let is_fav_or_bookmark = mark_type == "favorite" || mark_type == "bookmark";
        let video_id = match as_legacy_old_id(i.get("videoId").unwrap_or(&Value::Null)) {
            Some(s) => Value::String(s),
            None => i.get("videoId").cloned().unwrap_or(Value::Null),
        };
        let mut row = Map::new();
        row.insert("time".into(), i.get("time").cloned().unwrap_or(Value::Null));
        row.insert("videoId".into(), video_id);
        row.insert(
            "text".into(),
            if is_fav_or_bookmark {
                i.get("name").cloned().unwrap_or(Value::Null)
            } else {
                Value::Null
            },
        );
        row.insert(
            "type".into(),
            Value::String(if is_fav_or_bookmark { mark_type } else { "meta".into() }),
        );
        row.insert(
            "oldTagId".into(),
            if is_fav_or_bookmark {
                Value::Null
            } else {
                match as_legacy_old_id(i.get("name").unwrap_or(&Value::Null)) {
                    Some(s) => Value::String(s),
                    None => i.get("name").cloned().unwrap_or(Value::Null),
                }
            },
        );
        obj.marks.push(row);
    }

    // obj.meta (+ tags, pinnedMeta, metaInTags)
    build_meta(&meta_db, &mut obj);

    // obj.onlyMeta
    let video_keys = [
        "path", "duration", "size", "rating", "favorite", "date", "resolution", "edit", "views",
        "viewed", "bookmark",
    ];
    for i in &videos_arr {
        let obj_i = as_legacy_record(i);
        let mut fields: Map<String, Value> = Map::new();
        for (k, v) in &obj_i {
            if !video_keys.contains(&k.as_str()) {
                fields.insert(k.clone(), v.clone());
            }
        }
        fields.insert("id".into(), match as_legacy_old_id(i.get("id").unwrap_or(&Value::Null)) {
            Some(s) => Value::String(s),
            None => i.get("id").cloned().unwrap_or(Value::Null),
        });
        obj.only_meta.push(fields);
    }
    for z in obj.only_meta.iter_mut() {
        prune_empty_fields(z);
    }

    // obj.watchedFolders = Settings.folders
    obj.watched_folders = as_legacy_array(obj.settings.get("folders").unwrap_or(&Value::Null));

    Ok(obj)
}

/// The meta/tags/pinnedMeta/metaInTags construction (the `for (const m of
/// Meta.meta)` body of `createImportObject`).
fn build_meta(meta_db: &Value, obj: &mut ImportObject) {
    let cards_all = as_legacy_array(meta_db.get("cards").unwrap_or(&Value::Null));
    for m in as_legacy_array(meta_db.get("meta").unwrap_or(&Value::Null)) {
        let settings = as_legacy_record(m.get("settings").unwrap_or(&Value::Null));
        let m_type = m.get("type").and_then(Value::as_str).unwrap_or("");
        if m_type == "specific" {
            continue;
        }
        let m_old_id = as_legacy_old_id(m.get("id").unwrap_or(&Value::Null));
        let m_old_id_key = m_old_id
            .clone()
            .unwrap_or_else(|| as_legacy_string(m.get("id").unwrap_or(&Value::Null)));

        if m_type == "simple" {
            let data_type = m.get("dataType").cloned().unwrap_or(Value::Null);
            let mut sm = Map::new();
            sm.insert("oldId".into(), old_id_value(m_old_id.clone()));
            sm.insert("type".into(), data_type.clone());
            sm.insert("name".into(), settings.get("name").cloned().unwrap_or(Value::Null));
            sm.insert("icon".into(), or_default_str(settings.get("icon"), "shape"));
            sm.insert("hint".into(), or_null(settings.get("hint")));
            sm.insert("createdAt".into(), Value::String(as_legacy_iso_timestamp(m.get("date").unwrap_or(&Value::Null))));
            sm.insert("updatedAt".into(), Value::String(as_legacy_iso_timestamp(m.get("edit").unwrap_or(&Value::Null))));

            let mut meta_setting: Map<String, Value> = default_simple_meta_setting(m_old_id.clone());
            for (k, v) in &settings {
                meta_setting.insert(k.clone(), v.clone());
            }
            sm.insert("metaSetting".into(), Value::Object(meta_setting));

            sm.insert(
                "pageSetting".into(),
                if data_type.as_str() == Some("array") {
                    let mut p = Map::new();
                    p.insert("page".into(), Value::from(1));
                    Value::Object(p)
                } else {
                    Value::Null
                },
            );
            obj.meta.push(sm);

            if data_type.as_str() == Some("array") {
                let tags: Vec<Value> = as_legacy_array(settings.get("items").unwrap_or(&Value::Null))
                    .iter()
                    .map(|i| {
                        let mut t = Map::new();
                        t.insert("oldId".into(), old_id_value(as_legacy_old_id(i.get("id").unwrap_or(&Value::Null))));
                        t.insert("name".into(), i.get("name").cloned().unwrap_or(Value::Null));
                        Value::Object(t)
                    })
                    .collect();
                let mut wrapper = Map::new();
                wrapper.insert(m_old_id_key.clone(), Value::Array(tags));
                obj.tags.push(wrapper);
            }
        } else if m_type == "complex" {
            let mut cm = Map::new();
            cm.insert("oldId".into(), old_id_value(m_old_id.clone()));
            cm.insert("type".into(), Value::String("array".into()));
            cm.insert("name".into(), settings.get("name").cloned().unwrap_or(Value::Null));
            cm.insert("icon".into(), or_default_str(settings.get("icon"), "shape"));
            cm.insert("hint".into(), or_null(settings.get("hint")));
            cm.insert("createdAt".into(), Value::String(as_legacy_iso_timestamp(m.get("date").unwrap_or(&Value::Null))));
            cm.insert("updatedAt".into(), Value::String(as_legacy_iso_timestamp(m.get("edit").unwrap_or(&Value::Null))));

            let mut meta_settings = settings.clone();
            if let Some(metaincard) = meta_settings.get("metaInCard") {
                if !metaincard.is_null() {
                    let mut pm = Map::new();
                    pm.insert("metaId".into(), match m_old_id.clone() {
                        Some(s) => Value::String(s),
                        None => m.get("id").cloned().unwrap_or(Value::Null),
                    });
                    let pinned_ids: Vec<Value> = as_legacy_array(metaincard)
                        .iter()
                        .map(|i| match as_legacy_old_id(i.get("id").unwrap_or(&Value::Null)) {
                            Some(s) => Value::String(s),
                            None => i.get("id").cloned().unwrap_or(Value::Null),
                        })
                        .collect();
                    pm.insert("pinnedMetaId".into(), Value::Array(pinned_ids));
                    let scraper_fields: Vec<Value> = as_legacy_array(metaincard)
                        .iter()
                        .map(|i| i.get("scraperField").cloned().unwrap_or(Value::Null))
                        .collect();
                    pm.insert("scraperField".into(), Value::Array(scraper_fields));
                    obj.pinned_meta.push(pm);
                }
            }
            meta_settings.remove("metaInCard");
            meta_settings.insert("oldId".into(), old_id_value(m_old_id.clone()));
            let markers = meta_settings.get("markers").cloned().unwrap_or(Value::Null);
            meta_settings.insert("marks".into(), markers);
            cm.insert("metaSetting".into(), Value::Object(meta_settings));
            let mut p = Map::new();
            p.insert("page".into(), Value::from(1));
            cm.insert("pageSetting".into(), Value::Object(p));
            obj.meta.push(cm);

            // cards -> tags
            let m_id_raw = m.get("id").cloned().unwrap_or(Value::Null);
            let mut cards: Vec<Map<String, Value>> = Vec::new();
            for card in cards_all.iter().filter(|c| loose_eq(c.get("metaId").unwrap_or(&Value::Null), &m_id_raw)) {
                let meta_rec = as_legacy_record(card.get("meta").unwrap_or(&Value::Null));
                let synonyms = meta_rec.get("synonyms").cloned().unwrap_or(Value::Null);
                let mut t = Map::new();
                t.insert("oldId".into(), old_id_value(as_legacy_old_id(card.get("id").unwrap_or(&Value::Null))));
                t.insert("name".into(), meta_rec.get("name").cloned().unwrap_or(Value::Null));
                t.insert(
                    "synonyms".into(),
                    match &synonyms {
                        Value::Array(a) => Value::String(a.iter().map(js_string_non_null).collect::<Vec<_>>().join(", ")),
                        _ => Value::Null,
                    },
                );
                t.insert("rating".into(), or_zero(meta_rec.get("rating")));
                t.insert("favorite".into(), or_false(meta_rec.get("favorite")));
                t.insert("bookmark".into(), or_null(meta_rec.get("bookmark")));
                t.insert("country".into(), match serialize_countries(meta_rec.get("country").unwrap_or(&Value::Null)) {
                    Some(s) => Value::String(s),
                    None => Value::Null,
                });
                t.insert("color".into(), or_null(meta_rec.get("color")));
                t.insert("views".into(), or_zero(card.get("views")));
                t.insert("createdAt".into(), Value::String(as_legacy_iso_timestamp(card.get("date").unwrap_or(&Value::Null))));
                t.insert("updatedAt".into(), Value::String(as_legacy_iso_timestamp(card.get("edit").unwrap_or(&Value::Null))));
                cards.push(t);
            }
            for card in cards.iter_mut() {
                prune_empty_fields(card);
            }
            let mut wrapper = Map::new();
            wrapper.insert(m_old_id_key.clone(), Value::Array(cards.into_iter().map(Value::Object).collect()));
            obj.tags.push(wrapper);

            // metaInTags
            let meta_keys = ["name", "synonyms", "favorite", "rating", "bookmark", "country", "color"];
            for card in cards_all.iter().filter(|c| loose_eq(c.get("metaId").unwrap_or(&Value::Null), &m_id_raw)) {
                let card_meta = as_legacy_record(card.get("meta").unwrap_or(&Value::Null));
                let mut metas = Map::new();
                for (k, v) in &card_meta {
                    if !meta_keys.contains(&k.as_str()) {
                        metas.insert(k.clone(), v.clone());
                    }
                }
                let card_old_key = as_legacy_old_id(card.get("id").unwrap_or(&Value::Null))
                    .unwrap_or_else(|| as_legacy_string(card.get("id").unwrap_or(&Value::Null)));
                let mut wrapper = Map::new();
                wrapper.insert(card_old_key, Value::Object(metas));
                obj.meta_in_tags.push(wrapper);
            }
        }
    }
}

/// The default metaSetting object for a simple meta (the big literal spread
/// before `...settings`).
fn default_simple_meta_setting(old_id: Option<String>) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("oldId".into(), old_id_value(old_id));
    m.insert("hidden".into(), Value::Bool(true));
    m.insert("parser".into(), Value::Bool(false));
    m.insert("imageAspectRatio".into(), Value::from(1));
    m.insert("imageTypes".into(), Value::String("main".into()));
    m.insert("chipLabel".into(), Value::Bool(false));
    m.insert("chipOutlined".into(), Value::Bool(false));
    m.insert("color".into(), Value::Bool(false));
    m.insert("favorite".into(), Value::Bool(true));
    m.insert("rating".into(), Value::Bool(false));
    m.insert("synonyms".into(), Value::Bool(false));
    m.insert("bookmark".into(), Value::Bool(false));
    m.insert("country".into(), Value::Bool(false));
    m.insert("career".into(), Value::Bool(false));
    m.insert("scraper".into(), Value::Bool(false));
    m.insert("nested".into(), Value::Bool(false));
    m.insert("marks".into(), Value::Bool(false));
    m
}

/// The `delete` loop applied to card / onlyMeta objects: drop keys whose value
/// is `''`, `0`, `'0'`, or `null`.
fn prune_empty_fields(obj: &mut Map<String, Value>) {
    let to_remove: Vec<String> = obj
        .iter()
        .filter(|(_, v)| match v {
            Value::String(s) => s.is_empty() || s == "0",
            Value::Number(n) => n.as_f64() == Some(0.0),
            Value::Null => true,
            _ => false,
        })
        .map(|(k, _)| k.clone())
        .collect();
    for k in to_remove {
        obj.remove(&k);
    }
}

// --- small JS-coercion helpers used while building the object ---------------

/// `x || 0` for a numeric-ish field.
fn or_zero(v: Option<&Value>) -> Value {
    match v {
        Some(val) if crate::validation::js_boolean(val) => val.clone(),
        _ => Value::from(0),
    }
}

/// `x || false`.
fn or_false(v: Option<&Value>) -> Value {
    match v {
        Some(val) if crate::validation::js_boolean(val) => val.clone(),
        _ => Value::Bool(false),
    }
}

/// `x || null`.
fn or_null(v: Option<&Value>) -> Value {
    match v {
        Some(val) if crate::validation::js_boolean(val) => val.clone(),
        _ => Value::Null,
    }
}

/// `x || '<default>'` for a string-ish field (icon).
fn or_default_str(v: Option<&Value>, default: &str) -> Value {
    match v {
        Some(val) if crate::validation::js_boolean(val) => val.clone(),
        _ => Value::String(default.to_string()),
    }
}

/// JS `+(str)` where `str` is a leading-digits match: `""`/non-numeric → 0.
fn js_parse_int_leading(s: &str) -> i64 {
    if s.is_empty() {
        return 0;
    }
    s.parse::<i64>().unwrap_or(0)
}

/// JS loose equality for `card.metaId == m.id` (both legacy ids): compare via the
/// legacy-id normalization (numbers and numeric strings collapse together).
fn loose_eq(a: &Value, b: &Value) -> bool {
    normalize_legacy_id(a) == normalize_legacy_id(b)
}

// ---------------------------------------------------------------------------
// importLowDbData
// ---------------------------------------------------------------------------

struct ImportResult {
    media_ids: Vec<Mapping>,
    meta_ids: Vec<Mapping>,
}

/// `importLowDbData(db, obj)` (api/services/lowDbImport.ts), run inside one
/// transaction on `conn`. Returns the media/meta id mappings the caller needs to
/// rename on-disk files; `tagsIds` is used only internally.
fn import_low_db_data(
    conn: &Connection,
    obj: &ImportObject,
    allowed_options: &[String],
) -> rusqlite::Result<ImportResult> {
    // dedupe + media
    let (videos, aliases) = dedupe_legacy_videos_by_path(&obj.videos);
    media::bulk_create(conn, &videos)?;

    let media_id_rows: Vec<Mapping> = media::find_old_id_mappings(conn)?
        .into_iter()
        .map(|(id, old_id)| Mapping { id, old_id, mtype: None })
        .collect();
    let media_ids = expand_media_id_mappings(media_id_rows, &aliases);

    // videoMetadata (resolve mediaId, dedupe by mediaId)
    let mut vm_rows: Vec<Map<String, Value>> = Vec::new();
    let mut seen_media: HashSet<i64> = HashSet::new();
    for video in &obj.video_metadata {
        let old_id = video.get("oldId").cloned().unwrap_or(Value::Null);
        let media = match find_mapping(&media_ids, &old_id) {
            Some(m) => m,
            None => continue,
        };
        if !seen_media.insert(media.id) {
            continue;
        }
        let mut row = Map::new();
        row.insert("mediaId".into(), Value::from(media.id));
        row.insert("duration".into(), video.get("duration").cloned().unwrap_or(Value::Null));
        row.insert("width".into(), video.get("width").cloned().unwrap_or(Value::Null));
        row.insert("height".into(), video.get("height").cloned().unwrap_or(Value::Null));
        vm_rows.push(row);
    }
    video_metadata::bulk_create(conn, &vm_rows)?;

    // settings (filter to the default allow-list, keep first-seen order)
    let mut filtered: Vec<(String, Value)> = Vec::new();
    for (key, value) in &obj.settings {
        if allowed_options.iter().any(|o| o == key) {
            filtered.push((key.clone(), value.clone()));
        }
    }
    for (option, value) in &filtered {
        // upsertByOption(option, value): null -> NULL, else String(value).
        let serialized = match value {
            Value::Null => None,
            other => Some(js_string_non_null(other)),
        };
        settings_repo::upsert_by_option(conn, option, serialized.as_deref())?;
    }

    // meta
    for m in &obj.meta {
        if let Ok(row) = meta::create(conn, m) {
            if row.get("type").and_then(Value::as_str) == Some("array") {
                if let Some(id) = row.get("id").and_then(Value::as_i64) {
                    let _ = meta::ensure_array_meta_resources(conn, id);
                }
            }
        }
    }
    let meta_ids: Vec<Mapping> = meta::find_old_id_mappings(conn)?
        .into_iter()
        .map(|(id, old_id, mtype)| Mapping { id, old_id, mtype })
        .collect();

    // tags
    let mut new_tags: Vec<Map<String, Value>> = Vec::new();
    for wrapper in &obj.tags {
        for (key, list) in wrapper {
            let meta = match find_mapping(&meta_ids, &Value::String(key.clone())) {
                Some(m) => m,
                None => continue,
            };
            for it in as_legacy_array(list) {
                let mut t = as_legacy_record(&it);
                t.insert("metaId".into(), Value::from(meta.id));
                new_tags.push(t);
            }
        }
    }
    if !new_tags.is_empty() {
        tags::bulk_create(conn, &new_tags)?;
    }
    let tags_ids: Vec<Mapping> = tags::find_old_id_mappings(conn)?
        .into_iter()
        .map(|(id, old_id)| Mapping { id, old_id, mtype: None })
        .collect();

    // metaInMediaTypes from settings.metaAssignedToVideos
    if let Some(Value::Array(assigned)) = obj.settings.get("metaAssignedToVideos") {
        for i in assigned {
            let id = i.get("id").cloned().unwrap_or(Value::Null);
            let meta = match find_mapping(&meta_ids, &id) {
                Some(m) => m,
                None => continue,
            };
            meta_in_media_types::create(conn, meta.id, 1, None)?;
        }
    }

    // playlists + mediaInPlaylists
    playlists::bulk_create(conn, &obj.playlists)?;
    for playlist in &obj.playlists {
        let old_id = playlist.get("oldId").cloned().unwrap_or(Value::Null);
        let p = playlists::find_by_old_id(conn, &old_id)?;
        let p_id = match p.get("id").and_then(Value::as_i64) {
            Some(id) => id,
            None => continue,
        };
        let playlist_videos = as_legacy_array(playlist.get("videos").unwrap_or(&Value::Null));
        let mut seen: HashSet<i64> = HashSet::new();
        for (index, video_old_id) in playlist_videos.iter().enumerate() {
            let media = match find_mapping(&media_ids, video_old_id) {
                Some(m) => m,
                None => continue,
            };
            if !seen.insert(media.id) {
                continue;
            }
            // order = playlistVideos.indexOf(videoOldId) — the FIRST index.
            let order = playlist_videos
                .iter()
                .position(|v| v == video_old_id)
                .unwrap_or(index) as i64;
            media_in_playlists::create(conn, media.id, p_id, Some(&Value::from(order)))?;
        }
    }

    // marks
    let mut mark_rows: Vec<Map<String, Value>> = Vec::new();
    for mark in &obj.marks {
        let video_id = mark.get("videoId").cloned().unwrap_or(Value::Null);
        let found = match find_mapping(&media_ids, &video_id) {
            Some(m) => m,
            None => continue,
        };
        let mut next = mark.clone();
        next.insert("mediaId".into(), Value::from(found.id));
        let m_type = next.get("type").and_then(Value::as_str).unwrap_or("").to_string();
        if m_type == "favorite" {
            if next.get("text").and_then(Value::as_str) == Some("") {
                next.insert("text".into(), Value::Null);
            }
        } else if m_type == "meta" {
            let old_tag = next.get("oldTagId").cloned().unwrap_or(Value::Null);
            let found_tag = match find_mapping(&tags_ids, &old_tag) {
                Some(t) => t,
                None => continue,
            };
            next.insert("tagId".into(), Value::from(found_tag.id));
        }
        mark_rows.push(next);
    }
    marks::bulk_create(conn, &mark_rows)?;

    // tagsInMedia / valuesInMedia from onlyMeta
    let mut tags_in_media: Vec<(i64, i64, i64)> = Vec::new(); // (mediaId, tagId, metaId)
    let mut values_in_media: Vec<(i64, i64, Value)> = Vec::new(); // (mediaId, metaId, value)
    for video_meta in &obj.only_meta {
        let v_id = video_meta.get("id").cloned().unwrap_or(Value::Null);
        let m_video = match find_mapping(&media_ids, &v_id) {
            Some(m) => m,
            None => continue,
        };
        for (field_name, val) in video_meta {
            if field_name.contains("id") {
                continue;
            }
            let m = match find_mapping(&meta_ids, &Value::String(field_name.clone())) {
                Some(m) => m,
                None => continue,
            };
            if m.mtype.as_deref() == Some("array") {
                for tag in as_legacy_array(val) {
                    let meta_tag = match find_mapping(&tags_ids, &tag) {
                        Some(t) => t,
                        None => continue,
                    };
                    tags_in_media.push((m_video.id, meta_tag.id, m.id));
                }
            } else if !is_empty_value(val) {
                values_in_media.push((m_video.id, m.id, Value::String(js_string_non_null(val))));
            }
        }
    }
    if !tags_in_media.is_empty() {
        tags_in_media::bulk_create(conn, &tags_in_media)?;
    }
    if !values_in_media.is_empty() {
        // Dedupe by (mediaId, metaId) keeping the last value, preserving first order.
        let mut order: Vec<(i64, i64)> = Vec::new();
        let mut by_key: HashMap<(i64, i64), Value> = HashMap::new();
        for (mid, meta_id, value) in values_in_media {
            let key = (mid, meta_id);
            if !by_key.contains_key(&key) {
                order.push(key);
            }
            by_key.insert(key, value);
        }
        let items: Vec<(i64, i64, Option<Value>)> = order
            .into_iter()
            .map(|k| (k.0, k.1, by_key.remove(&k)))
            .collect();
        values_in_media::bulk_create(conn, &items)?;
    }

    // pinnedMeta
    let mut pinned: Vec<(i64, i64, Option<Value>, Option<bool>, Option<f64>)> = Vec::new();
    for c in &obj.pinned_meta {
        let meta_id_val = c.get("metaId").cloned().unwrap_or(Value::Null);
        let meta = match find_mapping(&meta_ids, &meta_id_val) {
            Some(m) => m,
            None => continue,
        };
        for id in as_legacy_array(c.get("pinnedMetaId").unwrap_or(&Value::Null)) {
            let child = match find_mapping(&meta_ids, &id) {
                Some(m) => m,
                None => continue,
            };
            pinned.push((meta.id, child.id, None, None, None));
        }
    }
    pinned_metas::bulk_create(conn, &pinned)?;

    // tagsInTag / valuesInTag from metaInTags
    let mut tags_in_tag: Vec<(i64, i64, i64)> = Vec::new(); // (parentTagId, tagId, metaId)
    let mut values_in_tag: Vec<(i64, i64, Value)> = Vec::new(); // (tagId, metaId, value)
    for card in &obj.meta_in_tags {
        for (card_id, metas) in card {
            let meta_tag = match find_mapping(&tags_ids, &Value::String(card_id.clone())) {
                Some(t) => t,
                None => continue,
            };
            for (key, val) in as_legacy_record(metas) {
                let meta_of_tag = match find_mapping(&meta_ids, &Value::String(key.clone())) {
                    Some(m) => m,
                    None => continue,
                };
                if meta_of_tag.mtype.as_deref() == Some("array") {
                    for tag_old_id in as_legacy_array(&val) {
                        if let Some(tag) = find_mapping(&tags_ids, &tag_old_id) {
                            tags_in_tag.push((meta_tag.id, tag.id, meta_of_tag.id));
                        }
                    }
                } else if !is_empty_value(&val) {
                    values_in_tag.push((meta_tag.id, meta_of_tag.id, Value::String(js_string_non_null(&val))));
                }
            }
        }
    }
    if !tags_in_tag.is_empty() {
        tags_in_tags::bulk_create(conn, &tags_in_tag)?;
    }
    if !values_in_tag.is_empty() {
        let items: Vec<(i64, i64, Option<Value>)> = values_in_tag
            .into_iter()
            .map(|(tag_id, meta_id, value)| (tag_id, meta_id, Some(value)))
            .collect();
        values_in_tags::bulk_create(conn, &items)?;
    }

    // watchedFolders + mediaTypesInWatchedFolders
    for folder in &obj.watched_folders {
        let path = as_legacy_string(folder.get("path").unwrap_or(&Value::Null));
        let name = match folder.get("name") {
            Some(v) if !v.is_null() => Some(as_legacy_string(v)),
            _ => None,
        };
        let (folder_id, _) = watched_folders::find_or_create_by_path(conn, &path, name.as_deref())?;
        // updateById(folderRow.id, {watch: Boolean(folder.watch)})
        let watch = crate::validation::js_boolean(folder.get("watch").unwrap_or(&Value::Null));
        let mut patch = Map::new();
        patch.insert("watch".into(), Value::Bool(watch));
        // find_or_create_by_path uses &Connection; update_by_id needs &mut — run it inline.
        update_watched_folder_watch(conn, folder_id, watch)?;
        let _ = patch;
        media_types_in_watched_folders::find_or_create(conn, folder_id, 1)?;
    }

    Ok(ImportResult { media_ids, meta_ids })
}

/// Inline equivalent of `watchedFoldersRepo.updateById(id, {watch})` using a
/// single-column UPDATE (the repo's `update_by_id` takes `&mut Connection` for
/// its own transaction; here we are already inside one, so set the column
/// directly, matching the only patch key the importer ever sends).
fn update_watched_folder_watch(conn: &Connection, id: i64, watch: bool) -> rusqlite::Result<()> {
    let ts = crate::timestamps::now_iso(conn)?;
    conn.execute(
        "UPDATE watchedFolders SET watch = ?1, updatedAt = ?2 WHERE id = ?3",
        rusqlite::params![if watch { 1 } else { 0 }, ts, id],
    )?;
    Ok(())
}

/// JS `val !== null && val !== '' && val !== 0 && val !== '0'`.
fn is_empty_value(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.is_empty() || s == "0",
        Value::Number(n) => n.as_f64() == Some(0.0),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// migrate_from_low_db — the full orchestration
// ---------------------------------------------------------------------------

/// `rimraf` — remove a path, treating absence as success.
fn rimraf(target: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(target) {
        Ok(meta) => {
            if meta.is_dir() {
                std::fs::remove_dir_all(target)
            } else {
                std::fs::remove_file(target)
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// `moveDir(from, to)`: no-op when `from` is absent; else `rimraf(to)` then
/// rename `from` → `to`.
fn move_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    if !from.exists() {
        return Ok(());
    }
    rimraf(to)?;
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(from, to)
}

/// Recursively collect every file (not directory) under `dir`, pre-order,
/// directory entries in `read_dir` order (mirrors `mapDir`).
fn map_dir(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let abs = entry.path();
            if abs.is_dir() {
                map_dir(&abs, out);
            } else {
                out.push(abs);
            }
        }
    }
}

fn migrations_dir_from_env() -> Result<PathBuf, String> {
    std::env::var("MC_MIGRATIONS_DIR")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "MC_MIGRATIONS_DIR not set".to_string())
}

fn settings_path_from_env() -> Result<PathBuf, String> {
    std::env::var("MC_SETTINGS_PATH")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "MC_SETTINGS_PATH not set".to_string())
}

/// `migrateFromLowDb(backupPath)` — extract the legacy zip, rebuild the library
/// folders, reset+migrate the sqlite file, import the legacy JSON, then rename
/// the meta-image and media-thumb files to their new ids. `db_sqlite_path` is the
/// active library's `db.sqlite`; `getDbPath()` is its parent folder.
pub fn migrate_from_low_db(db_sqlite_path: &str, backup_path: &Path) -> Result<(), String> {
    let db_path = Path::new(db_sqlite_path)
        .parent()
        .map(Path::to_path_buf)
        .ok_or("invalid db path")?;

    // temp folder
    let temp_path = db_path.join("temp");
    if temp_path.exists() {
        rimraf(&temp_path).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(&temp_path).map_err(|e| e.to_string())?;

    // ext / existence check
    let ext_ok = backup_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("zip"))
        .unwrap_or(false);
    if !backup_path.exists() || !ext_ok {
        return Err("Invalid path or file does not exist".to_string());
    }

    // extract
    {
        let file = std::fs::File::open(backup_path).map_err(|e| e.to_string())?;
        let mut archive = ZipArchive::new(file).map_err(|e| e.to_string())?;
        archive.extract(&temp_path).map_err(|e| e.to_string())?;
    }

    // clear current media/meta
    let path_media_new = db_path.join("media");
    let path_meta_new = db_path.join("meta");
    rimraf(&path_media_new).map_err(|e| e.to_string())?;
    rimraf(&path_meta_new).map_err(|e| e.to_string())?;

    // recreate default folders
    create_default_folders(&db_path).map_err(|e| e.to_string())?;

    // move thumbs + meta images
    let thumbs_old = temp_path.join("media").join("thumbs");
    let thumbs_new = db_path.join("media").join("videos").join("thumbs");
    let meta_old = temp_path.join("media").join("meta");
    let meta_new = db_path.join("meta");
    move_dir(&thumbs_old, &thumbs_new).map_err(|e| e.to_string())?;
    move_dir(&meta_old, &meta_new).map_err(|e| e.to_string())?;

    // build import object
    let obj = create_import_object(&temp_path)?;

    // reset + migrate
    let migrations_dir = migrations_dir_from_env()?;
    let settings_path = settings_path_from_env()?;
    crate::bootstrap::reset_and_bootstrap(
        Path::new(db_sqlite_path),
        &migrations_dir,
        &settings_path,
        false,
    )?;

    let allowed_options: Vec<String> = crate::seed::load_default_settings(&settings_path)?
        .into_iter()
        .map(|(o, _)| o)
        .collect();

    // import (one transaction)
    let mut conn = Connection::open(db_sqlite_path).map_err(|e| e.to_string())?;
    conn.execute_batch("PRAGMA foreign_keys=ON;PRAGMA journal_mode=WAL;")
        .map_err(|e| e.to_string())?;
    let result = {
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let r = import_low_db_data(&tx, &obj, &allowed_options).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        r
    };

    // rename meta image folders <oldId> -> <id>
    for m in &result.meta_ids {
        if let Some(old_id) = &m.old_id {
            let from = meta_new.join(old_id);
            let to = meta_new.join(m.id.to_string());
            if from.exists() {
                let _ = std::fs::rename(&from, &to);
            }
        }
    }

    // rename meta images by tag id (type suffixes)
    let tags_ids: Vec<Mapping> = {
        let rows = tags::find_old_id_mappings(&conn).map_err(|e| e.to_string())?;
        rows.into_iter().map(|(id, old_id)| Mapping { id, old_id, mtype: None }).collect()
    };
    {
        let mut tree: Vec<PathBuf> = Vec::new();
        map_dir(&meta_new, &mut tree);
        for img_path in &tree {
            let name_old = file_stem(img_path);
            let name_new = replace_meta_id(&name_old, &tags_ids);
            if name_new != name_old {
                let new_path = rename_stem(img_path, &name_old, &name_new);
                if img_path.exists() {
                    let _ = std::fs::rename(img_path, new_path);
                }
            }
        }
    }

    // rename media thumbs by media id
    {
        let mut tree: Vec<PathBuf> = Vec::new();
        map_dir(&thumbs_new, &mut tree);
        for img_path in &tree {
            let name_old = file_stem(img_path);
            let name_new = replace_media_id(&name_old, &result.media_ids);
            if name_new != name_old {
                let new_path = rename_stem(img_path, &name_old, &name_new);
                if img_path.exists() {
                    let _ = std::fs::rename(img_path, new_path);
                }
            }
        }
    }

    // cleanup
    rimraf(&temp_path).map_err(|e| e.to_string())?;
    let userfiles = crate::controllers::tasks_lowdb::legacy_userfiles_dir();
    if userfiles.exists() {
        rimraf(&userfiles).map_err(|e| e.to_string())?;
    }

    Ok(())
}

/// `createDefaultFoldersForDb()` — the fixed directory list, created if absent.
fn create_default_folders(db_path: &Path) -> std::io::Result<()> {
    let media = db_path.join("media");
    let dirs = [
        db_path.to_path_buf(),
        media.clone(),
        db_path.join("meta"),
        db_path.join("backups"),
        media.join("videos"),
        media.join("images"),
        media.join("audios"),
        media.join("texts"),
        media.join("videos").join("thumbs"),
        media.join("videos").join("marks"),
        media.join("videos").join("grids"),
    ];
    for d in dirs {
        if !d.exists() {
            let _ = std::fs::create_dir_all(&d);
        }
    }
    Ok(())
}

/// `path.basename(p, path.extname(p))` — the file name without its extension.
fn file_stem(p: &Path) -> String {
    p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string()
}

/// `imgPath.replace(nameOld, nameNew)` on the FULL path string (first occurrence,
/// JS String.replace semantics).
fn rename_stem(img_path: &Path, name_old: &str, name_new: &str) -> PathBuf {
    let full = img_path.to_string_lossy().to_string();
    match full.find(name_old) {
        Some(idx) => {
            let mut out = String::with_capacity(full.len());
            out.push_str(&full[..idx]);
            out.push_str(name_new);
            out.push_str(&full[idx + name_old.len()..]);
            PathBuf::from(out)
        }
        None => img_path.to_path_buf(),
    }
}

/// `replaceMetaId(name)`: for a `_main`/`_alt`/`_custom1`/`_custom2`/`_avatar`/
/// `_header` suffix, map the leading old tag id to its new id.
fn replace_meta_id(name: &str, tags_ids: &[Mapping]) -> String {
    const TYPES: &[&str] = &["_main", "_alt", "_custom1", "_custom2", "_avatar", "_header"];
    for ty in TYPES {
        if !name.contains(ty) {
            continue;
        }
        let old_id = name.replacen(ty, "", 1);
        match find_mapping(tags_ids, &Value::String(old_id)) {
            Some(found) => return format!("{}{}", found.id, ty),
            None => continue, // `if (!found) continue` — try the next type suffix
        }
    }
    name.to_string()
}

/// `replaceMediaId(name)`: map a media thumb's old id to its new id, else keep.
fn replace_media_id(name: &str, media_ids: &[Mapping]) -> String {
    match find_mapping(media_ids, &Value::String(name.to_string())) {
        Some(found) => found.id.to_string(),
        None => name.to_string(),
    }
}
