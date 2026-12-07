//! Port of `api/db/textFunctions.ts`: SQL text helpers registered on every
//! library connection.
//!
//! - `mc_lower(text)`: Unicode lower-case (SQLite's LOWER() and LIKE fold only ASCII).
//! - `regexp(pattern, text)`: case-insensitive regex, also backs the REGEXP
//!   operator; an invalid pattern matches nothing.
//! - `mc_country_has(stored, name)` / `mc_country_count(stored)`: tag country
//!   lists parsed like the JS filter (`parseCountries`), so "Korea, Republic of"
//!   is one country and "Congo" does not match "Congo, The Democratic Republic of the".

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};

use regex::Regex;
use rusqlite::functions::{Context, FunctionFlags};
use rusqlite::types::ValueRef;
use rusqlite::Connection;

const REGEX_CACHE_LIMIT: usize = 64;
const COUNTRY_CACHE_LIMIT: usize = 512;

/// Small insertion-ordered cache: the oldest entry is evicted first (Map order in JS).
struct FifoCache<V> {
    map: HashMap<String, V>,
    order: VecDeque<String>,
    limit: usize,
}

impl<V: Clone> FifoCache<V> {
    fn new(limit: usize) -> Self {
        Self { map: HashMap::new(), order: VecDeque::new(), limit }
    }

    fn get_or_insert_with(&mut self, key: &str, make: impl FnOnce() -> V) -> V {
        if let Some(v) = self.map.get(key) {
            return v.clone();
        }
        let value = make();
        if self.map.len() >= self.limit {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
        self.order.push_back(key.to_string());
        self.map.insert(key.to_string(), value.clone());
        value
    }
}

fn regex_cache() -> &'static Mutex<FifoCache<Option<Regex>>> {
    static CACHE: OnceLock<Mutex<FifoCache<Option<Regex>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(FifoCache::new(REGEX_CACHE_LIMIT)))
}

fn country_cache() -> &'static Mutex<FifoCache<Vec<String>>> {
    static CACHE: OnceLock<Mutex<FifoCache<Vec<String>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(FifoCache::new(COUNTRY_CACHE_LIMIT)))
}

/// Case-insensitive regex, or None when the user typed an invalid pattern.
pub(crate) fn compile_filter_regex(pattern: &str) -> Option<Regex> {
    let mut cache = regex_cache().lock().unwrap_or_else(|e| e.into_inner());
    cache.get_or_insert_with(pattern, || {
        regex::RegexBuilder::new(pattern).case_insensitive(true).build().ok()
    })
}

/// `matchesFilterRegex(pattern, value)`.
pub(crate) fn matches_filter_regex(pattern: &str, value: Option<&str>) -> bool {
    let Some(value) = value else { return false };
    compile_filter_regex(pattern).is_some_and(|re| re.is_match(value))
}

fn parsed_countries(stored: &str) -> Vec<String> {
    let mut cache = country_cache().lock().unwrap_or_else(|e| e.into_inner());
    cache.get_or_insert_with(stored, || {
        match crate::services::saved_filter_media::parse_countries(stored) {
            serde_json::Value::Array(items) => items
                .into_iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        }
    })
}

pub(crate) fn country_list_has(stored: Option<&str>, name: Option<&str>) -> bool {
    match (stored, name) {
        (Some(stored), Some(name)) if !name.is_empty() => parsed_countries(stored).iter().any(|c| c == name),
        _ => false,
    }
}

pub(crate) fn country_list_count(stored: Option<&str>) -> i64 {
    stored.map_or(0, |s| parsed_countries(s).len() as i64)
}

/// `String(value)` for a SQLite argument; None for NULL.
fn arg_text(ctx: &Context<'_>, idx: usize) -> Option<String> {
    match ctx.get_raw(idx) {
        ValueRef::Null => None,
        ValueRef::Integer(i) => Some(i.to_string()),
        ValueRef::Real(f) => Some(ryu_js::Buffer::new().format(f).to_string()),
        ValueRef::Text(t) | ValueRef::Blob(t) => Some(String::from_utf8_lossy(t).into_owned()),
    }
}

/// `registerTextFunctions`: call once per connection.
pub fn register_text_functions(conn: &Connection) -> rusqlite::Result<()> {
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    conn.create_scalar_function("mc_lower", 1, flags, |ctx| {
        Ok(arg_text(ctx, 0).map(|s| s.to_lowercase()))
    })?;
    conn.create_scalar_function("regexp", 2, flags, |ctx| {
        let pattern = arg_text(ctx, 0).unwrap_or_default();
        let value = arg_text(ctx, 1);
        Ok(matches_filter_regex(&pattern, value.as_deref()) as i64)
    })?;
    conn.create_scalar_function("mc_country_has", 2, flags, |ctx| {
        Ok(country_list_has(arg_text(ctx, 0).as_deref(), arg_text(ctx, 1).as_deref()) as i64)
    })?;
    conn.create_scalar_function("mc_country_count", 1, flags, |ctx| {
        Ok(country_list_count(arg_text(ctx, 0).as_deref()))
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        register_text_functions(&c).unwrap();
        c
    }

    fn q<T: rusqlite::types::FromSql>(c: &Connection, sql: &str) -> T {
        c.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn mc_lower_folds_unicode() {
        let c = conn();
        assert_eq!(q::<String>(&c, "SELECT mc_lower('Отпуск ÄÖ')"), "отпуск äö");
        assert_eq!(q::<Option<String>>(&c, "SELECT mc_lower(NULL)"), None);
        assert_eq!(q::<i64>(&c, "SELECT mc_lower('ОТПУСК') LIKE '%отп%'"), 1);
    }

    #[test]
    fn regexp_is_case_insensitive_and_invalid_matches_nothing() {
        let c = conn();
        assert_eq!(q::<i64>(&c, "SELECT 'Hello World' REGEXP '^hello'"), 1);
        assert_eq!(q::<i64>(&c, "SELECT 'abc' REGEXP '('"), 0);
        assert_eq!(q::<i64>(&c, "SELECT NULL REGEXP 'a'"), 0);
        assert_eq!(q::<i64>(&c, "SELECT regexp('^1', 12)"), 1);
    }

    #[test]
    fn country_helpers_parse_like_js() {
        let c = conn();
        assert_eq!(q::<i64>(&c, "SELECT mc_country_has('Korea, Republic of,Japan', 'Japan')"), 1);
        assert_eq!(q::<i64>(&c, "SELECT mc_country_has('Korea, Republic of', 'Korea')"), 0);
        assert_eq!(q::<i64>(&c, "SELECT mc_country_count('Korea, Republic of,Japan')"), 2);
        assert_eq!(q::<i64>(&c, "SELECT mc_country_count('A' || char(30) || 'B')"), 2);
        assert_eq!(q::<i64>(&c, "SELECT mc_country_count(NULL)"), 0);
        assert_eq!(q::<i64>(&c, "SELECT mc_country_has('Japan', '')"), 0);
    }
}
