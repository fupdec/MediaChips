//! Port of `api/services/filterItems.ts` (`filterItems`) plus the
//! `getItemSortIteratee` half of `api/utils/metaValueSort.ts`: the in-memory
//! JS filter engine behind the legacy list loaders (reached only when a filter
//! shape has no SQL translation).
//!
//! Semantics mirrored from JS:
//!   * `Number(x)` / `String(x)` / truthiness coercions,
//!   * `Array.prototype.includes` (SameValueZero),
//!   * lodash `groupBy` + `for…in` key order (integer-like keys ascending first),
//!   * lodash `orderBy` (`compareAscending`, stable, `desc` negates),
//!   * lodash `shuffle` (Fisher–Yates over `Math.random`).

use std::cmp::Ordering;
use std::collections::HashMap;

use serde_json::Value;

use crate::services::items_group_by as igb;
use crate::services::media_filter_sql as mfs;
use crate::services::media_items_loader as mil;

/// `Number(x)`; `None` is JS `undefined`.
pub(crate) fn js_to_number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => string_to_number(s),
        Some(Value::Array(a)) => match a.len() {
            0 => 0.0,
            1 => string_to_number(&mil::js_value_to_string(&a[0])),
            _ => f64::NAN,
        },
        Some(Value::Object(_)) => f64::NAN,
    }
}

fn string_to_number(s: &str) -> f64 {
    let t = s.trim_matches(|c: char| c.is_whitespace() || c == '\u{FEFF}');
    if t.is_empty() {
        return 0.0;
    }
    let radix = |p: &str, r: u32| u64::from_str_radix(p, r).map(|n| n as f64).unwrap_or(f64::NAN);
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return radix(h, 16);
    }
    if let Some(o) = t.strip_prefix("0o").or_else(|| t.strip_prefix("0O")) {
        return radix(o, 8);
    }
    if let Some(b) = t.strip_prefix("0b").or_else(|| t.strip_prefix("0B")) {
        return radix(b, 2);
    }
    match t {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    let valid = t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'));
    if !valid {
        return f64::NAN;
    }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

/// `String(x ?? '')`.
fn js_string_nullish(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(other) => mil::js_value_to_string(other),
    }
}

fn js_truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn is_truthy_value(v: Option<&Value>) -> bool {
    match v {
        Some(Value::String(s)) => s == "1" || s == "true" || s == "TRUE",
        Some(Value::Number(n)) => n.as_f64() == Some(1.0),
        Some(Value::Bool(b)) => *b,
        _ => false,
    }
}

fn is_blank(v: Option<&Value>) -> bool {
    matches!(v, None | Some(Value::Null)) || v.and_then(Value::as_str) == Some("")
}

/// SameValueZero (`Array.prototype.includes`).
fn same_value_zero(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            x == y || (x.is_nan() && y.is_nan())
        }
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Null, Value::Null) => true,
        _ => false,
    }
}

fn includes(list: &[Value], v: &Value) -> bool {
    list.iter().any(|x| same_value_zero(x, v))
}

/// lodash `isEmpty` for the shapes that reach it here.
fn lodash_is_empty(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(_)) | Some(Value::Number(_)) => true,
        Some(Value::String(s)) => s.is_empty(),
        Some(Value::Array(a)) => a.is_empty(),
        Some(Value::Object(o)) => o.is_empty(),
    }
}

fn compare_number(sign: &str, filter_value: f64, item_value: f64) -> bool {
    let (a, b) = (filter_value, item_value);
    if a.is_nan() || b.is_nan() {
        return false;
    }
    match sign {
        "equal" | "=" => b == a,
        "not equal" | "!==" => b != a,
        "greater than" | ">" => b > a,
        "less than" | "<" => b < a,
        "greater than or equal" | ">=" => b >= a,
        "less than or equal" | "<=" => b <= a,
        _ => false,
    }
}

fn js_date_time(v: Option<&Value>) -> f64 {
    igb::parse_date_string(&js_string_nullish(v)).unwrap_or(f64::NAN)
}

/// `parseStoredDate`: timestamps without a zone ("2026-07-06 23:30:00", from
/// CURRENT_TIMESTAMP) are UTC, as SQLite reads them.
pub(crate) fn parse_stored_date(raw: Option<&Value>) -> f64 {
    let text = js_string_nullish(raw);
    let text = text.trim();
    let b = text.as_bytes();
    let naive = b.len() >= 16
        && mfs::is_ymd(&text[..10])
        && (b[10] == b' ' || b[10] == b'T')
        && is_naive_time(&text[11..]);
    if naive {
        igb::parse_date_string(&format!("{}T{}Z", &text[..10], &text[11..])).unwrap_or(f64::NAN)
    } else {
        igb::parse_date_string(text).unwrap_or(f64::NAN)
    }
}

/// `HH:MM(:SS(.f+)?)?`
fn is_naive_time(t: &str) -> bool {
    let b = t.as_bytes();
    let d = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    if !(d(0) && d(1) && b.get(2) == Some(&b':') && d(3) && d(4)) {
        return false;
    }
    match b.len() {
        5 => true,
        8 => b[5] == b':' && d(6) && d(7),
        n if n >= 10 => b[5] == b':' && d(6) && d(7) && b[8] == b'.' && b[9..].iter().all(u8::is_ascii_digit),
        _ => false,
    }
}

/// `dayTime(date, raw)`: midnight UTC of the local day for timestamps (raw
/// longer than 10 chars), of the UTC day for bare dates.
fn day_time(ms: f64, raw: &str) -> f64 {
    const DAY: f64 = 86_400_000.0;
    let shifted = if raw.trim().encode_utf16().count() > 10 {
        ms + igb::local_offset_at(ms).whole_seconds() as f64 * 1000.0
    } else {
        ms
    };
    (shifted / DAY).floor() * DAY
}

/// `catalogSourceOnlyMatch(tokens, values)`: kinds and `connection:` tokens are
/// compared as separate groups (a Drive card carries one of each).
fn catalog_source_only_match(tokens: &[Value], values: &[Value]) -> bool {
    const PREFIX: &str = "connection:";
    let values: Vec<String> = values.iter().map(mil::js_value_to_string).collect();
    let mut own: Vec<&str> = Vec::new();
    for t in tokens {
        if let Value::String(s) = t {
            if !own.contains(&s.as_str()) {
                own.push(s);
            }
        }
    }
    let groups: Vec<(bool, Vec<&String>)> = [false, true]
        .into_iter()
        .map(|conn| (conn, values.iter().filter(|v| v.starts_with(PREFIX) == conn).collect::<Vec<_>>()))
        .filter(|(_, vs)| !vs.is_empty())
        .collect();
    if groups.is_empty() {
        return false;
    }
    groups.iter().all(|(conn, vs)| {
        let same: Vec<&str> = own.iter().copied().filter(|t| t.starts_with(PREFIX) == *conn).collect();
        same.len() == vs.len() && vs.iter().all(|v| same.contains(&v.as_str()))
    })
}

/// Prepare active filters once: lower/trim string vals, parse ext lists, resolve metaId.
fn prepare_filters(filters_all: &[Value]) -> Vec<Value> {
    filters_all
        .iter()
        .filter(|f| is_active(f))
        .map(|filter| {
            let typ = filter.get("type").and_then(Value::as_str).unwrap_or("").to_string();
            let param = filter.get("param").and_then(Value::as_str).map(str::to_string);
            let meta_id = filter.get("param").and_then(mfs::resolve_meta_id_param);
            let mut prepared = filter.clone();
            if let Some(obj) = prepared.as_object_mut() {
                if typ == "string" {
                    if let Some(Value::String(s)) = obj.get("val") {
                        let normalized = s.to_lowercase().trim().to_string();
                        obj.insert("val".into(), Value::String(normalized));
                    }
                }
                if (typ == "array" || typ == "select") && param.as_deref() == Some("ext") {
                    let val = obj.get("val").cloned().unwrap_or(Value::Null);
                    let parsed = mfs::parse_ext_list(&val)
                        .into_iter()
                        .map(Value::String)
                        .collect::<Vec<_>>();
                    obj.insert("val".into(), Value::Array(parsed));
                }
                match meta_id {
                    Some(mid) => {
                        obj.insert("metaId".into(), mil::js_number_from_f64(mid));
                    }
                    None => {
                        obj.insert("metaId".into(), Value::Null);
                    }
                }
            }
            prepared
        })
        .collect()
}

/// One filter against one item (the body of the `for (const filter of filters)` loop).
fn filter_matches(filter: &Value, item: &Value) -> Result<bool, String> {
    let by = filter.get("param");
    let cond = filter.get("cond").map(mil::js_value_to_string).unwrap_or_default();
    let typ = filter.get("type").and_then(Value::as_str).unwrap_or("");
    let mut val: Value = filter.get("val").cloned().unwrap_or(Value::Null);
    let val_defined = filter.get("val").is_some();
    let meta_id = match filter.get("metaId") {
        Some(Value::Null) | None => by.and_then(mfs::resolve_meta_id_param),
        Some(v) => {
            let n = js_to_number(Some(v));
            if n.is_finite() {
                Some(n)
            } else {
                None
            }
        }
    };

    let item_val: Option<Value> = if let Some(mid) = meta_id {
        item.get("values")
            .and_then(Value::as_array)
            .and_then(|vs| vs.iter().find(|e| js_to_number(e.get("metaId")) == mid))
            .and_then(|e| e.get("value").cloned())
    } else {
        match by {
            Some(Value::String(s)) => item.get(s.as_str()).cloned(),
            Some(Value::Number(n)) => item.get(mil::js_value_to_string(&Value::Number(n.clone())).as_str()).cloned(),
            _ => None,
        }
    };
    let item_val = item_val.as_ref();

    let is_match = match typ {
        "boolean" => {
            let m = is_truthy_value(item_val);
            if cond == "!=" { !m } else { m }
        }
        "date" => {
            let item_t = parse_stored_date(item_val);
            let filter_t = js_date_time(if val_defined { Some(&val) } else { None });
            if item_t.is_nan() || filter_t.is_nan() {
                false
            } else if matches!(&val, Value::String(s) if mfs::is_ymd(s)) {
                // Same rule as buildDateComparison: timestamps count by their local day.
                compare_number(
                    &cond,
                    day_time(filter_t, &js_string_nullish(Some(&val))),
                    day_time(item_t, &js_string_nullish(item_val)),
                )
            } else {
                compare_number(&cond, filter_t, item_t)
            }
        }
        "number" | "rating" => {
            let val_ref = if val_defined { Some(&val) } else { None };
            if is_blank(item_val) || is_blank(val_ref) {
                false
            } else {
                compare_number(&cond, js_to_number(val_ref), js_to_number(item_val))
            }
        }
        "string" => {
            let item_text = js_string_nullish(item_val);
            let filter_text = match &val {
                Value::Array(a) => js_string_nullish(a.first()),
                other => js_string_nullish(if val_defined { Some(other) } else { None }),
            };
            match cond.as_str() {
                "includes" | "like" => !item_text.is_empty() && item_text.to_lowercase().contains(&filter_text),
                "excludes" | "not like" => item_text.is_empty() || !item_text.to_lowercase().contains(&filter_text),
                "under folder" => {
                    let folder = filter_text.trim_end_matches(['\\', '/']);
                    if folder.is_empty() || item_text.is_empty() {
                        false
                    } else {
                        let lower_item = item_text.to_lowercase();
                        let lower_folder = folder.to_lowercase();
                        lower_item.starts_with(&format!("{lower_folder}/")) || lower_item.starts_with(&format!("{lower_folder}\\"))
                    }
                }
                "starts with" => !item_text.is_empty() && item_text.to_lowercase().starts_with(&filter_text.to_lowercase()),
                "is null" => !js_truthy(item_val),
                "not null" => js_truthy(item_val),
                // An invalid pattern typed by the user matches nothing instead of failing the whole list.
                "regex" => crate::services::text_functions::matches_filter_regex(&filter_text, Some(&item_text)),
                _ => false,
            }
        }
        "array" | "select" => {
            let param = by.and_then(Value::as_str);
            let mut tags: Vec<Value> = Vec::new();
            if param == Some("country") {
                if !lodash_is_empty(item.get("country")) {
                    let stored = js_string_nullish(item.get("country"));
                    if let Value::Array(a) = crate::services::saved_filter_media::parse_countries(&stored) {
                        tags = a;
                    }
                }
            } else if param == Some("ext") {
                if let Some(ext) = mfs::normalize_ext(item_val.unwrap_or(&Value::Null)) {
                    tags = vec![Value::String(ext)];
                }
                // Ext lists are normalized in `prepare_filters`; keep a defensive parse for
                // callers that invoke `filter_matches` directly.
                if !matches!(val, Value::Array(_)) {
                    val = Value::Array(mfs::parse_ext_list(&val).into_iter().map(Value::String).collect());
                }
            } else if param == Some("source") {
                let tokens = match item.get("sourceTokens") {
                    Some(Value::String(s)) => {
                        serde_json::from_str::<Value>(s).map_err(|e| format!("Unexpected token in JSON: {e}"))?
                    }
                    Some(other) => other.clone(),
                    None => Value::Null,
                };
                if let Value::Array(a) = tokens {
                    tags = a;
                }
            } else if param == Some("availability") {
                let a = item.get("availability");
                let s = if js_truthy(a) { mil::js_value_to_string(a.unwrap()) } else { "unknown".to_string() };
                tags = vec![Value::String(s)];
            } else if let Some(mid) = meta_id {
                tags = item
                    .get("tags")
                    .and_then(Value::as_array)
                    .map(|ts| {
                        ts.iter()
                            .filter(|e| js_to_number(e.get("metaId")) == mid)
                            .map(|e| e.get("tagId").cloned().unwrap_or(Value::Null))
                            .collect()
                    })
                    .unwrap_or_default();
            }
            let filter_values: Vec<Value> = match &val {
                Value::Array(a) => a.clone(),
                _ => Vec::new(),
            };
            match cond.as_str() {
                "is null" => tags.is_empty(),
                "not null" => !tags.is_empty(),
                "not in" => !tags.iter().any(|t| includes(&filter_values, t)),
                // A file has one format, so "excludes all" means none of them (same as SQL).
                "not in all" if param == Some("ext") => !tags.iter().any(|t| includes(&filter_values, t)),
                "not in all" => {
                    if filter_values.is_empty() {
                        !tags.is_empty()
                    } else {
                        !filter_values.iter().all(|e| includes(&tags, e))
                    }
                }
                "in only" if param == Some("source") => catalog_source_only_match(&tags, &filter_values),
                "in only" => {
                    !filter_values.is_empty()
                        && tags.len() == filter_values.len()
                        && filter_values.iter().all(|e| includes(&tags, e))
                }
                _ if !filter_values.is_empty() && !tags.is_empty() => match cond.as_str() {
                    "in" => tags.iter().any(|t| includes(&filter_values, t)),
                    "in all" => filter_values.iter().all(|e| includes(&tags, e)),
                    _ => false,
                },
                _ => false,
            }
        }
        _ => false,
    };
    Ok(is_match)
}

fn is_active(filter: &Value) -> bool {
    let active = match filter.get("active") {
        Some(Value::Bool(true)) => true,
        Some(Value::Number(n)) => n.as_f64() == Some(1.0),
        Some(Value::String(s)) => s == "1",
        _ => false,
    };
    active && js_truthy(filter.get("cond"))
}

/// Whether `key` is a canonical array index (`for…in` visits those first, ascending).
fn array_index(key: &str) -> Option<u32> {
    if key.is_empty() || (key.len() > 1 && key.starts_with('0')) || !key.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    key.parse::<u64>().ok().filter(|n| *n < 4_294_967_295).map(|n| n as u32)
}

fn group_key(v: Option<&Value>) -> String {
    match v {
        None => "undefined".to_string(),
        Some(Value::Null) => "null".to_string(),
        Some(other) => mil::js_value_to_string(other),
    }
}

/// `find_duplicates` branch: lodash `groupBy` + `for…in`, keep groups of size > 1.
fn duplicate_items(items: Vec<Value>, duplicates_by: &str) -> Vec<Value> {
    let field = if duplicates_by == "path" { "path" } else { "filesize" };
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<Value>> = HashMap::new();
    for item in items {
        let key = group_key(item.get(field));
        if !groups.contains_key(&key) {
            order.push(key.clone());
        }
        groups.entry(key).or_default().push(item);
    }
    let (mut indexed, named): (Vec<String>, Vec<String>) = order.into_iter().partition(|k| array_index(k).is_some());
    indexed.sort_by_key(|k| array_index(k).unwrap_or(0));
    let mut out = Vec::new();
    for key in indexed.into_iter().chain(named) {
        if let Some(list) = groups.remove(&key) {
            if list.len() > 1 {
                out.extend(list);
            }
        }
    }
    out
}

/// JS `a > b` / `a < b` (abstract relational comparison) for JSON primitives.
fn js_less(a: Option<&Value>, b: Option<&Value>) -> bool {
    if let (Some(Value::String(x)), Some(Value::String(y))) = (a, b) {
        return x.encode_utf16().cmp(y.encode_utf16()) == Ordering::Less;
    }
    let prim = |v: Option<&Value>| -> f64 {
        match v {
            Some(Value::Array(_)) | Some(Value::Object(_)) => string_to_number(&mil::js_value_to_string(v.unwrap())),
            other => js_to_number(other),
        }
    };
    let (x, y) = (prim(a), prim(b));
    !x.is_nan() && !y.is_nan() && x < y
}

fn js_strict_eq(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(Value::Number(x)), Some(Value::Number(y))) => x.as_f64() == y.as_f64(),
        (Some(Value::Array(_)), _) | (Some(Value::Object(_)), _) => false,
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

/// lodash `compareAscending(value, other)`.
fn compare_ascending(value: Option<&Value>, other: Option<&Value>) -> Ordering {
    if js_strict_eq(value, other) {
        return Ordering::Equal;
    }
    let is_nan = |v: Option<&Value>| matches!(v, Some(Value::Number(n)) if n.as_f64().is_none_or(f64::is_nan));
    let val_defined = value.is_some();
    let val_null = matches!(value, Some(Value::Null));
    let val_reflexive = !is_nan(value);
    let oth_defined = other.is_some();
    let oth_null = matches!(other, Some(Value::Null));
    let oth_reflexive = !is_nan(other);
    if (!oth_null && js_less(other, value))
        || (val_null && oth_defined && oth_reflexive)
        || (!val_defined && oth_reflexive)
        || !val_reflexive
    {
        return Ordering::Greater;
    }
    if (!val_null && js_less(value, other))
        || (oth_null && val_defined && val_reflexive)
        || (!oth_defined && val_reflexive)
        || !oth_reflexive
    {
        return Ordering::Less;
    }
    Ordering::Equal
}

/// `getItemSortIteratee(sortBy, sortMetaType)` applied to one item.
fn sort_value(item: &Value, sort_by: &str, meta: Option<(f64, &str)>) -> Option<Value> {
    if let Some((meta_id, meta_type)) = meta {
        let raw = item
            .get("values")
            .and_then(Value::as_array)
            .and_then(|vs| vs.iter().find(|e| js_to_number(e.get("metaId")) == meta_id))
            .and_then(|e| e.get("value"));
        return Some(match meta_type {
            "number" | "rating" => {
                let n = js_to_number(raw);
                mil::js_number_from_f64(if n.is_finite() { n } else { 0.0 })
            }
            "boolean" => Value::from(i64::from(is_truthy_value(raw))),
            _ => match raw {
                None | Some(Value::Null) => Value::String(String::new()),
                Some(v) => v.clone(),
            },
        });
    }
    item.get(sort_by).cloned()
}

/// `filterItems(filters, type, items, sortBy, direction, find_duplicates,
/// duplicates_by, sortMetaType, filtersJoin)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn filter_items(
    filters_all: &[Value],
    items: Vec<Value>,
    sort_by: &str,
    direction: &str,
    find_duplicates: bool,
    duplicates_by: &str,
    sort_meta_type: Option<&str>,
    filters_join: Option<&str>,
) -> Result<Vec<Value>, String> {
    let filters = prepare_filters(filters_all);
    let join_or = mfs::normalize_filters_join_mode(filters_join) == "or";

    let mut result: Vec<Value> = if find_duplicates {
        duplicate_items(items, duplicates_by)
    } else {
        let mut kept = Vec::with_capacity(items.len());
        'items: for item in items {
            for f in &filters {
                let is_match = filter_matches(f, &item)?;
                if join_or && is_match {
                    kept.push(item);
                    continue 'items;
                }
                if !join_or && !is_match {
                    continue 'items;
                }
            }
            // Empty filters keep everything; AND that never failed keeps the row;
            // OR that never matched drops it.
            if filters.is_empty() || !join_or {
                kept.push(item);
            }
        }
        kept
    };

    if sort_by == "shuffle" {
        let mut i = result.len();
        while i > 1 {
            i -= 1;
            let j = ((crate::services::media_hybrid_similarity::js_random() * (i + 1) as f64).floor() as usize).min(i);
            result.swap(i, j);
        }
        return Ok(result);
    }

    let meta = sort_meta_type.filter(|t| !t.is_empty()).and_then(|t| {
        let id = string_to_number(sort_by);
        (id.is_finite() && id.fract() == 0.0 && !sort_by.trim().is_empty()).then_some((id, t))
    });
    let desc = direction == "desc";
    let mut keyed: Vec<(Option<Value>, Value)> =
        result.into_iter().map(|item| (sort_value(&item, sort_by, meta), item)).collect();
    keyed.sort_by(|(a, _), (b, _)| {
        let o = compare_ascending(a.as_ref(), b.as_ref());
        if desc { o.reverse() } else { o }
    });
    Ok(keyed.into_iter().map(|(_, item)| item).collect())
}

/// `runFilterItemsSync` totals: `{ items, totalFiltered, totalFilesize }`.
pub(crate) fn total_filesize(items: &[Value]) -> Value {
    let sum: f64 = items
        .iter()
        .map(|i| {
            let n = js_to_number(i.get("filesize"));
            if n.is_nan() { 0.0 } else { n }
        })
        .sum();
    mil::js_number_from_f64(sum)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ids(v: &[Value]) -> Vec<i64> {
        v.iter().map(|i| i["id"].as_i64().unwrap()).collect()
    }

    #[test]
    fn filters_sorts_and_duplicates() {
        let items = vec![
            json!({"id": 1, "name": "Alpha", "path": "C:/a/x.mp4", "filesize": 10, "ext": ".mp4", "rating": 3,
                   "tags": [{"tagId": 5, "metaId": 2}], "values": [{"metaId": 7, "value": "12"}]}),
            json!({"id": 2, "name": "beta", "path": "C:/b/y.mkv", "filesize": 10, "ext": ".mkv", "rating": null,
                   "tags": [], "values": [{"metaId": 7, "value": "3"}]}),
            json!({"id": 3, "name": "Gamma", "path": "C:/a/sub/z.mp4", "filesize": 7, "ext": ".mp4", "rating": 5,
                   "tags": [{"tagId": 5, "metaId": 2}, {"tagId": 6, "metaId": 2}], "values": []}),
        ];
        let run = |filters: Value, sort: &str, dir: &str| {
            ids(&filter_items(filters.as_array().unwrap(), items.clone(), sort, dir, false, "filesize", None, None).unwrap())
        };
        assert_eq!(run(json!([{"active": true, "param": "name", "type": "string", "cond": "includes", "val": " A "}]), "id", "asc"), vec![1, 2, 3]);
        assert_eq!(run(json!([{"active": true, "param": "path", "type": "string", "cond": "under folder", "val": "c:/a/"}]), "id", "asc"), vec![1, 3]);
        assert_eq!(run(json!([{"active": true, "param": "rating", "type": "rating", "cond": ">=", "val": 3}]), "id", "desc"), vec![3, 1]);
        assert_eq!(run(json!([{"active": true, "param": "2", "type": "array", "cond": "in all", "val": [5, 6]}]), "id", "asc"), vec![3]);
        assert_eq!(run(json!([{"active": true, "param": "2", "type": "array", "cond": "is null", "val": []}]), "id", "asc"), vec![2]);
        assert_eq!(run(json!([{"active": true, "param": "ext", "type": "array", "cond": "in", "val": "MKV"}]), "id", "asc"), vec![2]);
        assert_eq!(run(json!([{"active": true, "param": "name", "type": "string", "cond": "regex", "val": "^g"}]), "id", "asc"), vec![3]);
        // String sort is UTF-16 code-unit order (uppercase first); nulls sort last ascending.
        assert_eq!(run(json!([]), "name", "asc"), vec![1, 3, 2]);
        assert_eq!(run(json!([]), "rating", "asc"), vec![1, 3, 2]);
        // OR join.
        assert_eq!(
            ids(&filter_items(
                json!([{"active": 1, "param": "id", "type": "number", "cond": "=", "val": 1},
                       {"active": "1", "param": "id", "type": "number", "cond": "=", "val": "3"}]).as_array().unwrap(),
                items.clone(), "id", "asc", false, "filesize", None, Some("or")
            ).unwrap()),
            vec![1, 3]
        );
        // Meta value sort.
        let sorted = filter_items(&[], items.clone(), "7", "desc", false, "filesize", Some("number"), None).unwrap();
        assert_eq!(ids(&sorted), vec![1, 2, 3]);
        // Duplicates by filesize keep only groups larger than one.
        let dups = filter_items(&[], items.clone(), "id", "asc", true, "filesize", None, None).unwrap();
        assert_eq!(ids(&dups), vec![1, 2]);
        assert_eq!(total_filesize(&dups), json!(20));
    }
}
