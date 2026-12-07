//! Tolerant SQLite value readers.
//!
//! SQLite columns are dynamically typed: a row written by the Node app can hold
//! a REAL in an integer column or a number in a text column. better-sqlite3
//! hands back whatever storage class is stored, so these readers do the same
//! instead of failing the whole query (rusqlite's typed `get` errors on a
//! storage-class mismatch).

use rusqlite::types::ValueRef;
use serde_json::Value;

/// The stored value as JSON, by its actual storage class (better-sqlite3).
pub(crate) fn raw_value(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Value> {
    Ok(match row.get_ref(idx)? {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(n) => Value::from(n),
        ValueRef::Real(f) => crate::services::media_items_loader::js_number_from_f64(f),
        ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Blob(b) => Value::String(String::from_utf8_lossy(b).into_owned()),
    })
}

/// drizzle boolean mode: NULL -> null; otherwise `Number(value) === 1`.
pub(crate) fn raw_bool(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Value> {
    Ok(match row.get_ref(idx)? {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(n) => Value::Bool(n == 1),
        ValueRef::Real(f) => Value::Bool(f == 1.0),
        ValueRef::Text(t) => Value::Bool(
            String::from_utf8_lossy(t).trim().parse::<f64>().map(|f| f == 1.0).unwrap_or(false),
        ),
        ValueRef::Blob(_) => Value::Bool(false),
    })
}

/// A text value for typed Rust logic; numbers are stringified like JS `String()`.
pub(crate) fn opt_string(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Option<String>> {
    Ok(match raw_value(row, idx)? {
        Value::Null => None,
        Value::String(s) => Some(s),
        other => Some(other.to_string()),
    })
}

/// An integer for typed Rust logic: integral REALs and numeric text convert,
/// anything else reads as `None`.
pub(crate) fn opt_i64(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Option<i64>> {
    Ok(match row.get_ref(idx)? {
        ValueRef::Integer(n) => Some(n),
        ValueRef::Real(f) if f.is_finite() && f.fract() == 0.0 => Some(f as i64),
        ValueRef::Text(t) => {
            let s = String::from_utf8_lossy(t);
            let s = s.trim();
            s.parse::<i64>().ok().or_else(|| {
                s.parse::<f64>().ok().filter(|f| f.is_finite() && f.fract() == 0.0).map(|f| f as i64)
            })
        }
        _ => None,
    })
}
