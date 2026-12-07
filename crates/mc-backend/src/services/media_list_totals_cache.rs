//! Port of `api/services/mediaListTotalsCache.ts`.
//!
//! Short-lived caches for the media list totals (`totalFiltered` /
//! `totalFilesize` per filter set, `total` per media type), so paging and
//! re-sorting a library does not recount it on every request. Writes clear
//! them through `media_cache_invalidation::invalidate_media_derived_caches`.
//! Unlike Node, every key also carries the database path, since the Rust
//! backend can switch libraries without restarting.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::services::media_filter_sql::normalize_active_filters;

const FILTERED_TOTALS_TTL: Duration = Duration::from_secs(30);
const UNFILTERED_TOTAL_TTL: Duration = Duration::from_secs(60);
const MAX_FILTERED_ENTRIES: usize = 100;

/// `{totalFiltered, totalFilesize}` as the loader emits them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FilteredTotals {
    pub total_filtered: Value,
    pub total_filesize: Value,
}

/// `resolveCachedListTotals(...)` result.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ListTotals {
    pub total_unfiltered: Value,
    pub total_filtered: Value,
    pub total_filesize: Value,
}

#[derive(Default)]
struct Caches {
    filtered: HashMap<String, (Instant, FilteredTotals)>,
    /// Insertion order of `filtered` keys (a JS `Map` iterates that way).
    filtered_order: VecDeque<String>,
    unfiltered: HashMap<String, (Instant, Value)>,
}

static CACHES: Mutex<Option<Caches>> = Mutex::new(None);

fn caches() -> MutexGuard<'static, Option<Caches>> {
    CACHES.lock().unwrap_or_else(|e| e.into_inner())
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `buildFilteredTotalsCacheKey(...)`, prefixed with the database path.
pub(crate) fn build_filtered_totals_cache_key(
    db_path: &str,
    media_type_id: &Value,
    filters: &[Value],
    filters_join: &Value,
    find_duplicates: &Value,
    duplicates_by: &Value,
) -> String {
    let active: Vec<Value> = normalize_active_filters(filters)
        .iter()
        .map(|f| {
            let field = |k: &str| f.get(k).cloned();
            let mut o = serde_json::Map::new();
            for k in ["param", "type", "cond", "val", "active"] {
                // JSON.stringify drops undefined fields.
                if let Some(v) = field(k) {
                    o.insert(k.to_string(), v);
                }
            }
            Value::Object(o)
        })
        .collect();
    let duplicates_by = if truthy(Some(duplicates_by)) {
        duplicates_by.clone()
    } else {
        Value::from("filesize")
    };
    let key = json!({
        "mediaTypeId": media_type_id,
        "find_duplicates": truthy(Some(find_duplicates)),
        "duplicates_by": duplicates_by,
        "filtersJoin": if filters_join.as_str() == Some("or") { "or" } else { "and" },
        "filters": active,
    });
    format!("{db_path}\u{0}{key}")
}

/// `Number(mediaTypeId)` as a map key, prefixed with the database path.
fn unfiltered_key(db_path: &str, media_type_id: &Value) -> String {
    let n = match media_type_id {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) if s.trim().is_empty() => 0.0,
        Value::String(s) => s.trim().parse::<f64>().unwrap_or(f64::NAN),
        _ => f64::NAN,
    };
    format!("{db_path}\u{0}{n}")
}

fn get_filtered_at(key: &str, now: Instant) -> Option<FilteredTotals> {
    let mut guard = caches();
    let c = guard.as_mut()?;
    match c.filtered.get(key) {
        Some((expires, v)) if *expires > now => Some(v.clone()),
        Some(_) => {
            c.filtered.remove(key);
            c.filtered_order.retain(|k| k != key);
            None
        }
        None => None,
    }
}

fn set_filtered_at(key: &str, value: FilteredTotals, now: Instant) {
    let mut guard = caches();
    let c = guard.get_or_insert_with(Caches::default);
    if c.filtered.insert(key.to_string(), (now + FILTERED_TOTALS_TTL, value)).is_none() {
        c.filtered_order.push_back(key.to_string());
    }
    if c.filtered.len() > MAX_FILTERED_ENTRIES {
        if let Some(oldest) = c.filtered_order.pop_front() {
            c.filtered.remove(&oldest);
        }
    }
}

fn get_unfiltered_at(db_path: &str, media_type_id: &Value, now: Instant) -> Option<Value> {
    let key = unfiltered_key(db_path, media_type_id);
    let mut guard = caches();
    let c = guard.as_mut()?;
    match c.unfiltered.get(&key) {
        Some((expires, v)) if *expires > now => Some(v.clone()),
        Some(_) => {
            c.unfiltered.remove(&key);
            None
        }
        None => None,
    }
}

fn set_unfiltered_at(db_path: &str, media_type_id: &Value, total: Value, now: Instant) {
    let key = unfiltered_key(db_path, media_type_id);
    caches()
        .get_or_insert_with(Caches::default)
        .unfiltered
        .insert(key, (now + UNFILTERED_TOTAL_TTL, total));
}

/// `resolveCachedListTotals(...)`: a hit needs both entries fresh.
pub(crate) fn get_cached_list_totals(key: &str, db_path: &str, media_type_id: &Value) -> Option<ListTotals> {
    let now = Instant::now();
    let filtered = get_filtered_at(key, now);
    let unfiltered = get_unfiltered_at(db_path, media_type_id, now);
    let (filtered, total_unfiltered) = (filtered?, unfiltered?);
    Some(ListTotals {
        total_unfiltered,
        total_filtered: filtered.total_filtered,
        total_filesize: filtered.total_filesize,
    })
}

/// `setCachedFilteredTotals` + `setCachedUnfilteredTotal` after a recount.
pub(crate) fn set_cached_list_totals(key: &str, db_path: &str, media_type_id: &Value, totals: &ListTotals) {
    let now = Instant::now();
    set_filtered_at(
        key,
        FilteredTotals {
            total_filtered: totals.total_filtered.clone(),
            total_filesize: totals.total_filesize.clone(),
        },
        now,
    );
    set_unfiltered_at(db_path, media_type_id, totals.total_unfiltered.clone(), now);
}

/// `clearMediaListTotalsCache()`.
pub(crate) fn clear_media_list_totals_cache() {
    *caches() = None;
}

#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    fn lock() -> MutexGuard<'static, ()> {
        TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn totals(n: i64) -> ListTotals {
        ListTotals {
            total_unfiltered: Value::from(n * 10),
            total_filtered: Value::from(n),
            total_filesize: Value::from(n * 100),
        }
    }

    #[test]
    fn key_matches_node_normalization() {
        let filters = vec![
            json!({"param": "rating", "type": "number", "cond": ">=", "val": 4, "active": true, "extra": 1}),
            json!({"param": "name", "type": "string", "cond": "", "val": "x", "active": true}),
            json!({"param": "views", "type": "number", "cond": ">", "val": 1, "active": false}),
        ];
        let key = build_filtered_totals_cache_key("db", &json!(3), &filters, &Value::Null, &Value::Null, &json!(""));
        assert_eq!(
            key,
            "db\u{0}{\"mediaTypeId\":3,\"find_duplicates\":false,\"duplicates_by\":\"filesize\",\"filtersJoin\":\"and\",\"filters\":[{\"param\":\"rating\",\"type\":\"number\",\"cond\":\">=\",\"val\":4,\"active\":true}]}"
        );
        let or = build_filtered_totals_cache_key("db", &json!(3), &filters, &json!("or"), &json!(true), &json!("name"));
        assert!(or.contains("\"find_duplicates\":true,\"duplicates_by\":\"name\",\"filtersJoin\":\"or\""));
        let other_db = build_filtered_totals_cache_key("db2", &json!(3), &filters, &Value::Null, &Value::Null, &json!(""));
        assert_ne!(key, other_db);
        assert_eq!(unfiltered_key("db", &json!("3")), unfiltered_key("db", &json!(3)));
    }

    #[test]
    fn hit_needs_both_entries_and_clear_drops_them() {
        let _g = lock();
        clear_media_list_totals_cache();
        let mt = json!(7);
        assert_eq!(get_cached_list_totals("k", "db", &mt), None);
        set_cached_list_totals("k", "db", &mt, &totals(2));
        assert_eq!(get_cached_list_totals("k", "db", &mt), Some(totals(2)));
        assert_eq!(get_cached_list_totals("k", "other", &mt), None);
        assert_eq!(get_cached_list_totals("k2", "db", &mt), None);
        clear_media_list_totals_cache();
        assert_eq!(get_cached_list_totals("k", "db", &mt), None);
    }

    #[test]
    fn entries_expire_after_their_ttl() {
        let _g = lock();
        clear_media_list_totals_cache();
        let mt = json!(1);
        let t0 = Instant::now();
        set_filtered_at("k", FilteredTotals { total_filtered: json!(1), total_filesize: json!(2) }, t0);
        set_unfiltered_at("db", &mt, json!(5), t0);
        assert!(get_filtered_at("k", t0 + Duration::from_secs(29)).is_some());
        assert!(get_filtered_at("k", t0 + Duration::from_secs(30)).is_none());
        assert!(get_unfiltered_at("db", &mt, t0 + Duration::from_secs(59)).is_some());
        assert!(get_unfiltered_at("db", &mt, t0 + Duration::from_secs(60)).is_none());
        clear_media_list_totals_cache();
    }

    #[test]
    fn filtered_cache_keeps_the_newest_hundred() {
        let _g = lock();
        clear_media_list_totals_cache();
        let now = Instant::now();
        for i in 0..=MAX_FILTERED_ENTRIES {
            set_filtered_at(&format!("k{i}"), FilteredTotals { total_filtered: json!(i), total_filesize: json!(0) }, now);
        }
        assert!(get_filtered_at("k0", now).is_none());
        assert!(get_filtered_at("k1", now).is_some());
        assert!(get_filtered_at(&format!("k{MAX_FILTERED_ENTRIES}"), now).is_some());
        clear_media_list_totals_cache();
    }
}
