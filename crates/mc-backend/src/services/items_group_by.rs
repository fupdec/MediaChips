//! Port of `shared/itemsGroupBy.ts`, the server aggregation half: parse the
//! `groupBy` setting, bucket items, order the buckets and return the
//! library-wide group summaries plus the grouped id order used for paging.
//!
//! Labels use the English fallbacks (the client relabels every group from its
//! own i18n by `key`); keys, filters and order match the Node backend.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Map, Value};
use time::{OffsetDateTime, UtcOffset};
use unicode_normalization::UnicodeNormalization;

use crate::services::locale_collate::{base_compare, natural_compare};
use crate::services::media_items_loader as mil;

const GROUP_BY_VALUES: &[&str] = &[
    "none",
    "firstLetter",
    "dateMonth",
    "dateYear",
    "dateDay",
    "rating",
    "favorite",
    "path",
    "diskRoot",
    "ext",
    "filesize",
    "duration",
    "views",
    "codec",
    "fps",
    "bitrate",
    "resolution",
    "pinnedMeta",
];

pub const MEDIA_ONLY_GROUP_BY: &[&str] =
    &["path", "diskRoot", "ext", "filesize", "duration", "codec", "fps", "bitrate", "resolution"];

const DATE_FIELDS: &[&str] = &["createdAt", "updatedAt", "viewedAt", "mediaCreatedAt"];

const MB: f64 = 1024.0 * 1024.0;
const GB: f64 = 1024.0 * MB;
const MBPS: f64 = 1_000_000.0;

pub(crate) const FILESIZE_BUCKETS: &[(&str, Option<f64>, &str)] = &[
    ("lt1mb", Some(MB), "< 1 MB"),
    ("1_10mb", Some(10.0 * MB), "1–10 MB"),
    ("10_50mb", Some(50.0 * MB), "10–50 MB"),
    ("50_100mb", Some(100.0 * MB), "50–100 MB"),
    ("100_250mb", Some(250.0 * MB), "100–250 MB"),
    ("250_500mb", Some(500.0 * MB), "250–500 MB"),
    ("500mb_1gb", Some(GB), "500 MB–1 GB"),
    ("1_2gb", Some(2.0 * GB), "1–2 GB"),
    ("2_5gb", Some(5.0 * GB), "2–5 GB"),
    ("5_10gb", Some(10.0 * GB), "5–10 GB"),
    ("10_50gb", Some(50.0 * GB), "10–50 GB"),
    ("gte50gb", None, "≥ 50 GB"),
];

pub(crate) const VIEWS_BUCKETS: &[(&str, Option<f64>, &str)] = &[
    ("0", Some(1.0), "0"),
    ("1_10", Some(11.0), "1–10"),
    ("11_50", Some(51.0), "11–50"),
    ("51_100", Some(101.0), "51–100"),
    ("101_500", Some(501.0), "101–500"),
    ("501_1000", Some(1001.0), "501–1000"),
    ("gte1001", None, "≥ 1001"),
];

pub(crate) const BITRATE_BUCKETS: &[(&str, Option<f64>, &str)] = &[
    ("lt1m", Some(MBPS), "< 1 Mbps"),
    ("1_5m", Some(5.0 * MBPS), "1–5 Mbps"),
    ("5_10m", Some(10.0 * MBPS), "5–10 Mbps"),
    ("10_20m", Some(20.0 * MBPS), "10–20 Mbps"),
    ("20_50m", Some(50.0 * MBPS), "20–50 Mbps"),
    ("gte50m", None, "≥ 50 Mbps"),
];

const DURATION_LABELS: &[(&str, &str)] = &[
    ("lt1m", "< 1 min"),
    ("1_10m", "1–10 min"),
    ("10_30m", "10–30 min"),
    ("30_60m", "30–60 min"),
    ("1_2h", "1–2 hours"),
    ("2_3h", "2–3 hours"),
    ("3_5h", "3–5 hours"),
    ("5_10h", "5–10 hours"),
    ("gte10h", "≥ 10 hours"),
];

const RESOLUTION_LABELS: &[(&str, &str)] =
    &[("sd", "SD"), ("720p", "720p"), ("1080p", "1080p"), ("1440p", "1440p"), ("2160p", "4K+")];

const MONTHS: &[&str] = &[
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// A parsed `groupBy` setting.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupBySetting {
    pub group_by: String,
    pub meta_id: Option<f64>,
}

fn none_setting() -> GroupBySetting {
    GroupBySetting { group_by: "none".to_string(), meta_id: None }
}

/// JS `String.prototype.trim` (Unicode white space plus the BOM).
pub(crate) fn js_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

/// JS number → string (`String(n)`).
pub(crate) fn js_num_str(f: f64) -> String {
    ryu_js::Buffer::new().format(f).to_string()
}

/// `String(v ?? '')`.
pub(crate) fn js_string_nullish(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => js_num_str(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::Array(_)) => String::new(),
        Some(Value::Object(_)) => "[object Object]".to_string(),
    }
}

/// `Number(item[key])` (missing → NaN).
fn num(item: &Value, key: &str) -> f64 {
    match item.get(key) {
        None => f64::NAN,
        Some(v) => mil::js_number_of(v).unwrap_or(f64::NAN),
    }
}

fn js_truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `parseGroupBySetting(value)`.
pub fn parse_group_by_setting(value: &Value) -> GroupBySetting {
    match value {
        Value::String(s) if s == "letter" || s == "1" => {
            return GroupBySetting { group_by: "firstLetter".to_string(), meta_id: None }
        }
        Value::Number(n) if n.as_f64() == Some(1.0) => {
            return GroupBySetting { group_by: "firstLetter".to_string(), meta_id: None }
        }
        Value::Bool(true) => return GroupBySetting { group_by: "firstLetter".to_string(), meta_id: None },
        _ => {}
    }
    let raw_owned = js_string_nullish(Some(value));
    let raw = js_trim(&raw_owned);
    if raw == "pinnedMeta" {
        return GroupBySetting { group_by: "pinnedMeta".to_string(), meta_id: None };
    }
    if let Some(rest) = raw.strip_prefix("pinnedMeta:") {
        if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
            return GroupBySetting { group_by: "pinnedMeta".to_string(), meta_id: rest.parse::<f64>().ok() };
        }
    }
    if GROUP_BY_VALUES.contains(&raw) {
        return GroupBySetting { group_by: raw.to_string(), meta_id: None };
    }
    none_setting()
}

/// `resolveListGroupBy(raw, itemsType)`.
pub fn resolve_list_group_by(value: &Value, items_type: &str) -> GroupBySetting {
    let parsed = parse_group_by_setting(value);
    if parsed.group_by != "none" && MEDIA_ONLY_GROUP_BY.contains(&parsed.group_by.as_str()) && items_type != "media" {
        return none_setting();
    }
    parsed
}

/// `resolveDateGroupField(sortBy)`.
pub fn resolve_date_group_field(sort_by: &str) -> &'static str {
    DATE_FIELDS.iter().copied().find(|f| *f == sort_by).unwrap_or("createdAt")
}

// ---------------------------------------------------------------------------
// keys
// ---------------------------------------------------------------------------

fn letter_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\p{L}").unwrap())
}

/// `getItemFirstLetterKey(name)`.
pub fn first_letter_key(name: Option<&Value>) -> String {
    let raw = js_string_nullish(name);
    let trimmed = js_trim(&raw);
    let Some(first) = trimmed.chars().next() else { return "#".to_string() };
    if !letter_re().is_match(&first.to_string()) {
        return "#".to_string();
    }
    first.to_uppercase().collect()
}

fn date_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"^([+-]\d{6}|\d{4})(?:-(\d{2})(?:-(\d{2}))?)?(?:[T ](\d{2}):(\d{2})(?::(\d{2})(?:[.,](\d+))?)?)?\s*(Z|z|UTC|GMT|[+-]\d{2}(?::?\d{2})?)?$",
        )
        .unwrap()
    })
}

pub(crate) fn local_offset_at(ms: f64) -> UtcOffset {
    OffsetDateTime::from_unix_timestamp_nanos((ms as i128) * 1_000_000)
        .ok()
        .and_then(|t| UtcOffset::local_offset_at(t).ok())
        .unwrap_or(UtcOffset::UTC)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `new Date(string).getTime()` for the ISO / SQLite shapes stored in the
/// library (date-only → UTC, date-time without an offset → local time).
pub(crate) fn parse_date_string(s: &str) -> Option<f64> {
    let caps = date_re().captures(js_trim(s))?;
    let year: i64 = caps[1].parse().ok()?;
    let month: i64 = caps.get(2).map_or(Some(1), |m| m.as_str().parse().ok())?;
    let day: i64 = caps.get(3).map_or(Some(1), |m| m.as_str().parse().ok())?;
    let has_time = caps.get(4).is_some();
    let hour: i64 = caps.get(4).map_or(Some(0), |m| m.as_str().parse().ok())?;
    let minute: i64 = caps.get(5).map_or(Some(0), |m| m.as_str().parse().ok())?;
    let second: i64 = caps.get(6).map_or(Some(0), |m| m.as_str().parse().ok())?;
    let millis: i64 = caps
        .get(7)
        .map(|m| {
            let digits: String = m.as_str().chars().chain("000".chars()).take(3).collect();
            digits.parse().unwrap_or(0)
        })
        .unwrap_or(0);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 24 || minute > 59 || second > 59 {
        return None;
    }
    if hour == 24 && (minute != 0 || second != 0 || millis != 0) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let utc_ms = (((days * 24 + hour) * 60 + minute) * 60 + second) as f64 * 1000.0 + millis as f64;
    let tz = caps.get(8).map(|m| m.as_str());
    let ms = match tz {
        Some("Z") | Some("z") | Some("UTC") | Some("GMT") => utc_ms,
        Some(off) => {
            let sign = if off.starts_with('-') { -1.0 } else { 1.0 };
            let digits: String = off[1..].chars().filter(|c| c.is_ascii_digit()).collect();
            let h: f64 = digits.get(0..2)?.parse().ok()?;
            let m: f64 = digits.get(2..4).map_or(Some(0.0), |x| x.parse().ok())?;
            utc_ms - sign * (h * 3_600_000.0 + m * 60_000.0)
        }
        None if !has_time => utc_ms,
        None => utc_ms - local_offset_at(utc_ms).whole_seconds() as f64 * 1000.0,
    };
    (ms.abs() <= 8.64e15).then_some(ms)
}

/// `parseItemDate(item, sortBy)` → local `(year, month, day)`.
fn item_local_date(item: &Value, sort_by: &str) -> Option<(i32, u8, u8)> {
    let raw = item.get(resolve_date_group_field(sort_by))?;
    let ms = match raw {
        Value::Null => return None,
        Value::String(s) if s.is_empty() => return None,
        Value::String(s) => parse_date_string(s)?,
        Value::Number(n) => {
            let f = n.as_f64()?;
            if !f.is_finite() || f.abs() > 8.64e15 {
                return None;
            }
            f.trunc()
        }
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        _ => return None,
    };
    let t = OffsetDateTime::from_unix_timestamp_nanos((ms as i128) * 1_000_000).ok()?;
    let local = t.to_offset(local_offset_at(ms));
    Some((local.year(), local.month() as u8, local.day()))
}

fn bucket_key(value: f64, buckets: &[(&str, Option<f64>, &str)], last: &str) -> String {
    for (key, max, _) in buckets {
        match max {
            None => return key.to_string(),
            Some(m) if value < *m => return key.to_string(),
            _ => {}
        }
    }
    last.to_string()
}

fn bucket_label(key: &str, buckets: &[(&str, Option<f64>, &str)], unknown: &str) -> String {
    if key == "#" {
        return unknown.to_string();
    }
    buckets.iter().find(|(k, _, _)| *k == key).map(|(_, _, l)| l.to_string()).unwrap_or_else(|| unknown.to_string())
}

/// `getItemParentPath(path)`.
pub(crate) fn parent_path_key(path: Option<&Value>) -> String {
    let raw = js_string_nullish(path);
    let normalized = js_trim(&raw);
    if normalized.is_empty() {
        return "#".to_string();
    }
    let index = normalized.rfind(['/', '\\']);
    match index {
        Some(i) if i > 0 => normalized[..i].to_string(),
        _ => "#".to_string(),
    }
}

fn percent_decode(s: &str) -> String {
    url::form_urlencoded::parse(s.replace('+', "%2B").as_bytes())
        .map(|(k, v)| if v.is_empty() { k.into_owned() } else { format!("{k}={v}") })
        .collect::<Vec<_>>()
        .join("&")
}

/// `getItemDiskRoot(path)`.
pub(crate) fn disk_root_key(path: Option<&Value>) -> String {
    let raw = js_string_nullish(path);
    let mut normalized = js_trim(&raw).to_string();
    if normalized.is_empty() {
        return "#".to_string();
    }
    if normalized.len() >= 5 && normalized[..5].eq_ignore_ascii_case("file:") {
        let decoded = match url::Url::parse(&normalized) {
            Ok(u) => percent_decode(u.path()),
            Err(_) => {
                let rest = if normalized.len() >= 7 && normalized[..7].eq_ignore_ascii_case("file://") {
                    &normalized[7..]
                } else {
                    &normalized[..]
                };
                percent_decode(rest)
            }
        };
        let b = decoded.as_bytes();
        let decoded = if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
            decoded[1..].to_string()
        } else {
            decoded
        };
        normalized = js_trim(&decoded).to_string();
        if normalized.is_empty() {
            return "#".to_string();
        }
    }
    let b = normalized.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b.len() == 2 || b[2] == b'\\' || b[2] == b'/') {
        return format!("{}:\\", (b[0] as char).to_ascii_uppercase());
    }
    static UNC: OnceLock<Regex> = OnceLock::new();
    let unc = UNC.get_or_init(|| Regex::new(r"^\\\\([^\\/]+)[\\/]([^\\/]+)").unwrap());
    if let Some(c) = unc.captures(&normalized) {
        return format!("\\\\{}\\{}", &c[1], &c[2]);
    }
    if normalized.starts_with('/') {
        let parts: Vec<&str> = normalized.split('/').filter(|p| !p.is_empty()).collect();
        if parts.is_empty() {
            return "/".to_string();
        }
        if parts[0] == "Volumes" && parts.len() > 1 {
            return format!("/Volumes/{}", parts[1]);
        }
        return format!("/{}", parts[0]);
    }
    "#".to_string()
}

/// `parseMediaFilePath(path).ext`.
fn path_ext(path: &str) -> String {
    let basename = match path.rfind(['/', '\\']) {
        Some(i) => &path[i + 1..],
        None => path,
    };
    match basename.rfind('.') {
        Some(i) if i > 0 => basename[i..].to_string(),
        _ => String::new(),
    }
}

/// `getItemExtKey(item)`.
fn ext_key(item: &Value) -> String {
    let raw = if js_truthy(item.get("ext")) {
        js_string_nullish(item.get("ext"))
    } else {
        path_ext(&js_string_nullish(item.get("path")))
    };
    let trimmed = js_trim(&raw);
    let ext = trimmed.strip_prefix('.').unwrap_or(trimmed).to_lowercase();
    if ext.is_empty() {
        "#".to_string()
    } else {
        ext
    }
}

fn duration_key(d: f64) -> String {
    if !d.is_finite() || d < 0.0 {
        return "#".to_string();
    }
    let key = if d < 60.0 {
        "lt1m"
    } else if d < 600.0 {
        "1_10m"
    } else if d < 1800.0 {
        "10_30m"
    } else if d < 3600.0 {
        "30_60m"
    } else if d < 7200.0 {
        "1_2h"
    } else if d < 10800.0 {
        "2_3h"
    } else if d < 18000.0 {
        "3_5h"
    } else if d < 36000.0 {
        "5_10h"
    } else {
        "gte10h"
    };
    key.to_string()
}

/// Slack for the width-based estimate, so cropped encodes (1916x800) still
/// reach the standard tier their width belongs to.
const RESOLUTION_WIDTH_SLACK: f64 = 16.0;

/// `getEffectiveVideoHeight`: the short side, or the 16:9 height the long side
/// implies (cinema-wide 3840x1600 counts as 4K).
fn effective_video_height(width: f64, height: f64) -> Option<f64> {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return None;
    }
    let short = width.min(height);
    let long = width.max(height);
    Some(short.max(long * 9.0 / 16.0 + RESOLUTION_WIDTH_SLACK))
}

fn resolution_key(item: &Value) -> String {
    let Some(short) = effective_video_height(num(item, "width"), num(item, "height")) else {
        return "#".to_string();
    };
    let key = if short < 720.0 {
        "sd"
    } else if short < 1080.0 {
        "720p"
    } else if short < 1440.0 {
        "1080p"
    } else if short < 2160.0 {
        "1440p"
    } else {
        "2160p"
    };
    key.to_string()
}

/// JS `Math.round`.
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

// ---------------------------------------------------------------------------
// options + per-item group
// ---------------------------------------------------------------------------

/// `BuildItemGroupsOptions` as the server fills it.
#[derive(Debug, Clone, Default)]
pub struct GroupOptions {
    pub meta_id: Option<f64>,
    pub meta_type: Option<String>,
    /// `resolveTagName` (set once pinned-meta tags are attached).
    pub tag_names: Option<HashMap<i64, String>>,
    pub direction: String,
}

impl GroupOptions {
    fn resolve_tag_name(&self, tag_id: f64) -> Option<String> {
        let names = self.tag_names.as_ref()?;
        let name = names.get(&(tag_id as i64)).cloned().unwrap_or_default();
        Some(if name.is_empty() { format!("#{}", js_num_str(tag_id)) } else { name })
    }
}

fn is_tag_meta_type(t: &str) -> bool {
    t.is_empty() || t == "array" || t == "select"
}

fn filter_obj(meta_id: f64, type_: &str, field: &str, value: Value) -> Value {
    let mut m = Map::new();
    m.insert("metaId".to_string(), mil::js_number_from_f64(meta_id));
    m.insert("type".to_string(), Value::String(type_.to_string()));
    m.insert(field.to_string(), value);
    Value::Object(m)
}

/// `getItemPinnedMetaGroup(item, metaId, metaType, options)`.
fn pinned_meta_group(item: &Value, opts: &GroupOptions) -> (String, String, Value) {
    let Some(id) = opts.meta_id.filter(|v| v.is_finite()) else {
        return ("#".to_string(), "No value".to_string(), Value::Null);
    };
    let type_ = opts.meta_type.clone().unwrap_or_default();
    if is_tag_meta_type(&type_) {
        let filter_type = if type_.is_empty() { "array" } else { type_.as_str() };
        let mut tags: Vec<(f64, String)> = item
            .get("tags")
            .and_then(Value::as_array)
            .map(|rows| {
                rows.iter()
                    .filter_map(|entry| {
                        let tag_id = num(entry, "tagId");
                        if !tag_id.is_finite() || num(entry, "metaId") != id {
                            return None;
                        }
                        let name = opts
                            .resolve_tag_name(tag_id)
                            .filter(|n| !n.is_empty())
                            .unwrap_or_else(|| format!("#{}", js_num_str(tag_id)));
                        Some((tag_id, name))
                    })
                    .collect()
            })
            .unwrap_or_default();
        tags.sort_by(|a, b| base_compare(&a.1, &b.1));
        let Some((tag_id, name)) = tags.into_iter().next() else {
            return ("#".to_string(), "No value".to_string(), filter_obj(id, filter_type, "tagIds", Value::Array(vec![])));
        };
        return (
            js_num_str(tag_id),
            name,
            filter_obj(id, filter_type, "tagIds", Value::Array(vec![mil::js_number_from_f64(tag_id)])),
        );
    }
    let filter_type = if type_.is_empty() { "string" } else { type_.as_str() };
    let row = item.get("values").and_then(Value::as_array).and_then(|rows| rows.iter().find(|e| num(e, "metaId") == id));
    let value = row.and_then(|r| r.get("value"));
    match value {
        None | Some(Value::Null) => ("#".to_string(), "No value".to_string(), filter_obj(id, filter_type, "value", Value::Null)),
        Some(Value::String(s)) if s.is_empty() => {
            ("#".to_string(), "No value".to_string(), filter_obj(id, filter_type, "value", Value::Null))
        }
        Some(v) => {
            let label = js_string_nullish(Some(v));
            (label.clone(), label, filter_obj(id, filter_type, "value", v.clone()))
        }
    }
}

fn lookup(table: &[(&str, &str)], key: &str, unknown: &str) -> String {
    table.iter().find(|(k, _)| *k == key).map(|(_, l)| l.to_string()).unwrap_or_else(|| unknown.to_string())
}

/// `getGroupKeyAndLabel(item, groupBy, sortBy, options)` → (key, label, filter).
pub fn group_key_and_label(item: &Value, group_by: &str, sort_by: &str, opts: &GroupOptions) -> (String, String, Value) {
    let plain = |key: String, label: String| (key, label, Value::Null);
    match group_by {
        "firstLetter" => {
            let letter = first_letter_key(item.get("name"));
            plain(letter.clone(), letter)
        }
        "dateMonth" => {
            let Some((y, m, _)) = item_local_date(item, sort_by) else { return plain("#".into(), "#".into()) };
            plain(format!("{y}-{m:02}"), format!("{} {y}", MONTHS[m as usize - 1]))
        }
        "dateYear" => {
            let key = item_local_date(item, sort_by).map_or("#".to_string(), |(y, _, _)| y.to_string());
            plain(key.clone(), key)
        }
        "dateDay" => {
            let Some((y, m, d)) = item_local_date(item, sort_by) else { return plain("#".into(), "#".into()) };
            plain(format!("{y}-{m:02}-{d:02}"), format!("{} {d}, {y}", MONTHS[m as usize - 1]))
        }
        "rating" => {
            let v = num(item, "rating");
            if !v.is_finite() || v <= 0.0 {
                plain("0".into(), "No rating".into())
            } else {
                let key = js_num_str(v);
                plain(key.clone(), format!("★ {key}"))
            }
        }
        "favorite" => {
            let one = matches!(item.get("favorite"), Some(Value::Bool(true)))
                || item.get("favorite").and_then(Value::as_f64) == Some(1.0)
                || item.get("favorite").and_then(Value::as_str) == Some("1");
            if one {
                plain("1".into(), "Favorites".into())
            } else {
                plain("0".into(), "Other".into())
            }
        }
        "path" => {
            let key = parent_path_key(item.get("path"));
            plain(key.clone(), key)
        }
        "diskRoot" => {
            let key = disk_root_key(item.get("path"));
            plain(key.clone(), key)
        }
        "ext" => {
            let key = ext_key(item);
            let label = if key == "#" { "No extension".to_string() } else { format!(".{key}") };
            plain(key, label)
        }
        "filesize" => {
            let size = num(item, "filesize");
            let key = if !size.is_finite() || size < 0.0 { "#".to_string() } else { bucket_key(size, FILESIZE_BUCKETS, "gte50gb") };
            let label = bucket_label(&key, FILESIZE_BUCKETS, "Unknown size");
            plain(key, label)
        }
        "duration" => {
            let key = duration_key(num(item, "duration"));
            let label = lookup(DURATION_LABELS, &key, "Unknown duration");
            plain(key, label)
        }
        "views" => {
            let views = num(item, "views");
            let key = if !views.is_finite() || views < 0.0 { "#".to_string() } else { bucket_key(views, VIEWS_BUCKETS, "gte1001") };
            let label = bucket_label(&key, VIEWS_BUCKETS, "Unknown views");
            plain(key, label)
        }
        "codec" => {
            let codec = js_trim(&js_string_nullish(item.get("codec"))).to_lowercase();
            if codec.is_empty() {
                plain("#".into(), "Unknown codec".into())
            } else {
                plain(codec.clone(), codec)
            }
        }
        "fps" => {
            let fps = num(item, "fps");
            if !fps.is_finite() || fps <= 0.0 {
                plain("#".into(), "Unknown FPS".into())
            } else {
                let key = js_num_str(js_round(fps * 100.0) / 100.0);
                plain(key.clone(), format!("{key} fps"))
            }
        }
        "bitrate" => {
            let b = num(item, "bitrate");
            let key = if !b.is_finite() || b <= 0.0 { "#".to_string() } else { bucket_key(b, BITRATE_BUCKETS, "gte50m") };
            let label = bucket_label(&key, BITRATE_BUCKETS, "Unknown bitrate");
            plain(key, label)
        }
        "resolution" => {
            let key = resolution_key(item);
            let label = lookup(RESOLUTION_LABELS, &key, "Unknown resolution");
            plain(key, label)
        }
        "pinnedMeta" => pinned_meta_group(item, opts),
        _ => plain("none".into(), String::new()),
    }
}

// ---------------------------------------------------------------------------
// ordering + aggregation
// ---------------------------------------------------------------------------

fn order_index(order: &[&str], key: &str) -> i64 {
    order.iter().position(|k| *k == key).map_or(-1, |i| i as i64)
}

fn str_number(s: &str) -> f64 {
    mil::js_number_of(&Value::String(s.to_string())).unwrap_or(f64::NAN)
}

fn compare_numeric_keys(a: &str, b: &str) -> Ordering {
    let (na, nb) = (str_number(a), str_number(b));
    if na.is_finite() && nb.is_finite() {
        return na.partial_cmp(&nb).unwrap_or(Ordering::Equal);
    }
    natural_compare(a, b)
}

/// `compareGroupKeys(groupBy, a, b, {...options, labelA, labelB})`.
pub fn compare_group_keys(group_by: &str, a: &str, b: &str, label_a: &str, label_b: &str, opts: &GroupOptions) -> Ordering {
    if a == b {
        return Ordering::Equal;
    }
    if a == "#" {
        return Ordering::Greater;
    }
    if b == "#" {
        return Ordering::Less;
    }
    let meta_type = opts.meta_type.clone().unwrap_or_default();
    let by_index = |order: &[&str]| order_index(order, a).cmp(&order_index(order, b));
    let result = match group_by {
        "favorite" => {
            if a == "1" {
                Ordering::Less
            } else {
                Ordering::Greater
            }
        }
        "filesize" => by_index(&FILESIZE_BUCKETS.iter().map(|b| b.0).collect::<Vec<_>>()),
        "duration" => by_index(&DURATION_LABELS.iter().map(|b| b.0).collect::<Vec<_>>()),
        "views" => by_index(&VIEWS_BUCKETS.iter().map(|b| b.0).collect::<Vec<_>>()),
        "bitrate" => by_index(&BITRATE_BUCKETS.iter().map(|b| b.0).collect::<Vec<_>>()),
        "resolution" => by_index(&RESOLUTION_LABELS.iter().map(|b| b.0).collect::<Vec<_>>()),
        "rating" | "fps" => compare_numeric_keys(a, b),
        "pinnedMeta" if meta_type == "number" || meta_type == "rating" => compare_numeric_keys(a, b),
        "pinnedMeta" if is_tag_meta_type(&meta_type) => {
            let name = |label: &str, key: &str| -> String {
                if !label.is_empty() {
                    return label.to_string();
                }
                let n = str_number(key);
                if n.is_finite() {
                    if let Some(name) = opts.resolve_tag_name(n).filter(|s| !s.is_empty()) {
                        return name;
                    }
                }
                key.to_string()
            };
            natural_compare(&name(label_a, a), &name(label_b, b))
        }
        _ => natural_compare(a, b),
    };
    if opts.direction.to_lowercase() == "desc" {
        result.reverse()
    } else {
        result
    }
}

/// `aggregateGroupedItems(items, groupBy, sortBy, options)`.
pub struct Aggregated {
    pub groups: Vec<Value>,
    pub ordered_ids: Vec<Value>,
}

fn item_id(item: &Value) -> Option<Value> {
    let f = num(item, "id");
    f.is_finite().then(|| mil::js_number_from_f64(f))
}

pub fn aggregate_grouped_items(items: &[Value], group_by: &str, sort_by: &str, opts: &GroupOptions) -> Aggregated {
    let active = parse_group_by_setting(&Value::String(group_by.to_string())).group_by;
    if active == "none" || items.is_empty() {
        return Aggregated { groups: vec![], ordered_ids: items.iter().filter_map(item_id).collect() };
    }
    let mut annotated: Vec<(usize, String, String, Value)> = items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let (k, l, f) = group_key_and_label(item, &active, sort_by, opts);
            (i, k, l, f)
        })
        .collect();
    annotated.sort_by(|x, y| compare_group_keys(&active, &x.1, &y.1, &x.2, &y.2, opts).then(x.0.cmp(&y.0)));
    let mut groups: Vec<Value> = Vec::new();
    let mut index_by_key: HashMap<String, usize> = HashMap::new();
    for (_, key, label, filter) in &annotated {
        if let Some(&gi) = index_by_key.get(key) {
            if let Some(count) = groups[gi].get_mut("count") {
                *count = Value::from(count.as_i64().unwrap_or(0) + 1);
            }
            continue;
        }
        let mut m = Map::new();
        m.insert("key".to_string(), Value::String(key.clone()));
        m.insert("label".to_string(), Value::String(label.clone()));
        m.insert("count".to_string(), Value::from(1));
        m.insert("filter".to_string(), filter.clone());
        index_by_key.insert(key.clone(), groups.len());
        groups.push(Value::Object(m));
    }
    let ordered_ids = annotated.iter().filter_map(|(i, ..)| item_id(&items[*i])).collect();
    Aggregated { groups, ordered_ids }
}

/// `slicePage(items, page, limit)`.
pub fn slice_page<T: Clone>(items: &[T], page: i64, limit: Option<f64>) -> Vec<T> {
    let Some(page_limit) = mil::resolve_page_limit(limit) else { return items.to_vec() };
    let safe = page.max(1);
    let offset = ((safe - 1) * page_limit) as usize;
    items.iter().skip(offset).take(page_limit as usize).cloned().collect()
}

// ---------------------------------------------------------------------------
// tag list narrowing helpers (shared/tagAutocompleteMatch, transliterate,
// tagColorFilter)
// ---------------------------------------------------------------------------

fn found_by_chars(text: &str, query: &str) -> bool {
    let lower: Vec<u16> = text.to_lowercase().encode_utf16().collect();
    let mut from = 0usize;
    for unit in query.encode_utf16() {
        match lower.iter().skip(from).position(|u| *u == unit) {
            Some(p) => from += p + 1,
            None => return false,
        }
    }
    true
}

fn matches_autocomplete_text(text: &str, query: &str, substring: bool) -> bool {
    let trimmed = js_trim(query);
    if trimmed.is_empty() {
        return true;
    }
    let lower_query = trimmed.to_lowercase();
    if substring {
        return text.to_lowercase().contains(&lower_query);
    }
    found_by_chars(text, &lower_query)
}

/// `matchesTagAutocomplete({name, synonyms}, query, mode)`.
pub fn matches_tag_autocomplete(name: &str, synonyms: &str, query: &str, substring: bool) -> bool {
    if matches_autocomplete_text(name, query, substring) {
        return true;
    }
    synonyms.split(',').map(js_trim).filter(|s| !s.is_empty()).any(|s| matches_autocomplete_text(s, query, substring))
}

/// `getTagLetterKey(name)`.
pub fn tag_letter_key(name: &str) -> String {
    static RES: OnceLock<(Regex, Regex, Regex)> = OnceLock::new();
    let (cyr, lat, letter) = RES.get_or_init(|| {
        (
            Regex::new(r"\p{Script=Cyrillic}").unwrap(),
            Regex::new(r"[\p{Script=Latin}\p{Script=Greek}]").unwrap(),
            Regex::new(r"\p{L}").unwrap(),
        )
    });
    let Some(first) = js_trim(name).chars().next() else { return "#".to_string() };
    let s = first.to_string();
    if cyr.is_match(&s) {
        return first.to_uppercase().collect();
    }
    if lat.is_match(&s) {
        let base: String = s.nfd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)).collect();
        if let Some(l) = base.chars().next() {
            if letter.is_match(&l.to_string()) {
                return l.to_uppercase().collect();
            }
        }
    }
    "#".to_string()
}

/// `normalizeTagColorFilter(value)`.
pub fn normalize_tag_color_filter(value: Option<&Value>) -> Option<String> {
    let Some(Value::String(s)) = value else { return None };
    let t = js_trim(s).to_lowercase();
    if t.is_empty() {
        return None;
    }
    if t == "none" {
        return Some(t);
    }
    let hex = t.strip_prefix('#')?;
    ((3..=8).contains(&hex.len()) && hex.bytes().all(|b| b.is_ascii_hexdigit())).then_some(t)
}

fn parse_rgb(hex: &str) -> Option<(f64, f64, f64)> {
    let h = hex.strip_prefix('#')?;
    let p = |s: &str| u8::from_str_radix(s, 16).ok().map(f64::from);
    match h.len() {
        3 | 4 => {
            let c: Vec<String> = h.chars().take(3).map(|c| format!("{c}{c}")).collect();
            Some((p(&c[0])?, p(&c[1])?, p(&c[2])?))
        }
        6 | 8 => Some((p(&h[0..2])?, p(&h[2..4])?, p(&h[4..6])?)),
        _ => None,
    }
}

fn rgb_to_hsl((r, g, b): (f64, f64, f64)) -> (f64, f64, f64) {
    let (rn, gn, bn) = (r / 255.0, g / 255.0, b / 255.0);
    let max = rn.max(gn).max(bn);
    let min = rn.min(gn).min(bn);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d == 0.0 {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let mut h = if max == rn {
        ((gn - bn) / d) % 6.0
    } else if max == gn {
        (bn - rn) / d + 2.0
    } else {
        (rn - gn) / d + 4.0
    };
    h *= 60.0;
    if h < 0.0 {
        h += 360.0;
    }
    (h, s, l)
}

const RAINBOW: &[&str] = &["#e53935", "#fb8c00", "#fdd835", "#43a047", "#00acc1", "#2962ff", "#8e24aa"];

fn hue_distance(a: f64, b: f64) -> f64 {
    let d = (a - b).abs() % 360.0;
    if d > 180.0 {
        360.0 - d
    } else {
        d
    }
}

/// `approximateTagColor(value)`.
pub fn approximate_tag_color(value: Option<&Value>) -> Option<&'static str> {
    let normalized = normalize_tag_color_filter(value)?;
    if normalized == "none" {
        return None;
    }
    let (h, s, l) = rgb_to_hsl(parse_rgb(&normalized)?);
    if s < 0.15 || l <= 0.08 || l >= 0.93 {
        return None;
    }
    let hues: Vec<f64> = RAINBOW.iter().map(|c| rgb_to_hsl(parse_rgb(c).unwrap()).0).collect();
    let mut best = 0;
    for i in 1..hues.len() {
        if hue_distance(h, hues[i]) < hue_distance(h, hues[best]) {
            best = i;
        }
    }
    Some(RAINBOW[best])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn opts() -> GroupOptions {
        GroupOptions { direction: "asc".into(), ..Default::default() }
    }

    #[test]
    fn parses_settings() {
        assert_eq!(parse_group_by_setting(&json!(true)).group_by, "firstLetter");
        assert_eq!(parse_group_by_setting(&json!("pinnedMeta:12")), GroupBySetting { group_by: "pinnedMeta".into(), meta_id: Some(12.0) });
        assert_eq!(parse_group_by_setting(&json!("bogus")).group_by, "none");
        assert_eq!(resolve_list_group_by(&json!("ext"), "tag").group_by, "none");
        assert_eq!(resolve_list_group_by(&json!("ext"), "media").group_by, "ext");
    }

    #[test]
    fn keys() {
        let item = json!({"id": 1, "name": " éclair", "rating": null, "filesize": 5_000_000, "path": "D:\\Videos\\a.MP4", "fps": 29.97002997, "width": 1920, "height": 1080, "createdAt": "2024-03-05T10:00:00.000Z"});
        let o = opts();
        assert_eq!(group_key_and_label(&item, "firstLetter", "name", &o).0, "É");
        assert_eq!(group_key_and_label(&item, "rating", "name", &o).0, "0");
        assert_eq!(group_key_and_label(&item, "filesize", "name", &o).0, "1_10mb");
        assert_eq!(group_key_and_label(&item, "ext", "name", &o).0, "mp4");
        assert_eq!(group_key_and_label(&item, "diskRoot", "name", &o).0, "D:\\");
        assert_eq!(group_key_and_label(&item, "path", "name", &o).0, "D:\\Videos");
        assert_eq!(group_key_and_label(&item, "fps", "name", &o).0, "29.97");
        assert_eq!(group_key_and_label(&item, "resolution", "name", &o).0, "1080p");
        assert_eq!(group_key_and_label(&item, "dateYear", "createdAt", &o).0, "2024");
        assert_eq!(group_key_and_label(&json!({"id": 2}), "views", "id", &o).0, "#");
        assert_eq!(disk_root_key(Some(&json!("/Volumes/Disk/x.mp4"))), "/Volumes/Disk");
        assert_eq!(disk_root_key(Some(&json!("\\\\nas\\share\\x"))), "\\\\nas\\share");
        assert_eq!(disk_root_key(Some(&json!("file:///D:/V/a%20b.mp4"))), "D:\\");
    }

    #[test]
    fn aggregates() {
        let items = vec![json!({"id": 3, "rating": 2}), json!({"id": 1, "rating": 0}), json!({"id": 2, "rating": 5}), json!({"id": 4, "rating": 2})];
        let a = aggregate_grouped_items(&items, "rating", "rating", &opts());
        assert_eq!(a.ordered_ids, vec![json!(1), json!(3), json!(4), json!(2)]);
        assert_eq!(a.groups[1], json!({"key": "2", "label": "★ 2", "count": 2, "filter": null}));
        let mut d = opts();
        d.direction = "desc".into();
        let a = aggregate_grouped_items(&items, "rating", "rating", &d);
        assert_eq!(a.ordered_ids, vec![json!(2), json!(3), json!(4), json!(1)]);
    }

    #[test]
    fn pinned_tags() {
        let mut names = HashMap::new();
        names.insert(10, "beta".to_string());
        names.insert(11, "Alpha".to_string());
        let o = GroupOptions { meta_id: Some(5.0), meta_type: Some("array".into()), tag_names: Some(names), direction: "asc".into() };
        let items = vec![
            json!({"id": 1, "tags": [{"tagId": 10, "metaId": 5}]}),
            json!({"id": 2, "tags": [{"tagId": 10, "metaId": 5}, {"tagId": 11, "metaId": 5}]}),
            json!({"id": 3, "tags": []}),
        ];
        let a = aggregate_grouped_items(&items, "pinnedMeta", "id", &o);
        assert_eq!(a.ordered_ids, vec![json!(2), json!(1), json!(3)]);
        assert_eq!(a.groups[0], json!({"key": "11", "label": "Alpha", "count": 1, "filter": {"metaId": 5, "type": "array", "tagIds": [11]}}));
        assert_eq!(a.groups[2]["filter"], json!({"metaId": 5, "type": "array", "tagIds": []}));
    }

    #[test]
    fn tag_helpers() {
        assert!(matches_tag_autocomplete("favorite video", "", "fade", false));
        assert!(!matches_tag_autocomplete("favorite video", "", "fade", true));
        assert!(matches_tag_autocomplete("x", "foo, bar", "BA", true));
        assert_eq!(tag_letter_key(" Émile"), "E");
        assert_eq!(tag_letter_key("ёлка"), "Ё");
        assert_eq!(tag_letter_key("9lives"), "#");
        assert_eq!(tag_letter_key("漢字"), "#");
        assert_eq!(approximate_tag_color(Some(&json!("#f00"))), Some("#e53935"));
        assert_eq!(approximate_tag_color(Some(&json!("#808080"))), None);
        assert_eq!(normalize_tag_color_filter(Some(&json!(" NONE "))), Some("none".into()));
    }

    #[test]
    fn dates() {
        assert!(parse_date_string("2024-01-02").is_some());
        assert_eq!(parse_date_string("2024-01-02T00:00:00Z"), Some(1_704_153_600_000.0));
        assert_eq!(parse_date_string("2024-01-02 00:00:00.000 +00:00"), Some(1_704_153_600_000.0));
        assert_eq!(parse_date_string("garbage"), None);
    }
}
