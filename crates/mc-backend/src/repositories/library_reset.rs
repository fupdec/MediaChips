//! LibraryReset repository subset — the pure-SQL counts aggregation ported from
//! `getLibraryResetCounts` (`api/services/libraryReset.ts`).
//!
//! Only the read-only `getCounts` path is ported. The destructive reset
//! generators (`iterateLibraryResetMedia` / `iterateLibraryResetTags`) are NOT
//! ported: they stream NDJSON progress and delete media/tag rows plus on-disk
//! assets through media/entity-trash services, so they belong with the deferred
//! service-coupled endpoints.

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::validation::js_string_to_number;

/// Mirror the `WHERE` fragment `notInTrashSql(alias)` from `shared/entityTrash.ts`:
/// `(<alias>.deletedAt IS NULL OR <alias>.deletedAt = '')`.
const MEDIA_COUNTS_SQL: &str = "SELECT mediaTypeId, COUNT(*) AS count FROM media \
     WHERE (media.deletedAt IS NULL OR media.deletedAt = '') GROUP BY mediaTypeId";
const TAGS_COUNTS_SQL: &str = "SELECT metaId, COUNT(*) AS count FROM tags \
     WHERE (tags.deletedAt IS NULL OR tags.deletedAt = '') GROUP BY metaId";

/// JS `Number(x)` over a stored SQLite value. Matches the coercion the Node
/// service applies with `Number(row.mediaTypeId)` / `Number(row.metaId)`:
/// NULL -> 0, integer/real -> itself, text -> JS numeric parse, blob -> NaN.
fn js_number(v: &SqlValue) -> f64 {
    match v {
        SqlValue::Null => 0.0,
        SqlValue::Integer(n) => *n as f64,
        SqlValue::Real(f) => *f,
        SqlValue::Text(s) => js_string_to_number(s).unwrap_or(f64::NAN),
        SqlValue::Blob(_) => f64::NAN,
    }
}

/// Minimal JS `String(number)` for the (practically unreachable) case of a
/// non-integer positive group key in an integer-affinity column. The realistic
/// inputs are positive integers, handled as array-index keys below.
fn js_number_to_string(n: f64) -> String {
    // Rust's default float formatting matches JS for the finite, non-exponential
    // magnitudes a mediaTypeId / metaId could ever take.
    let s = format!("{n}");
    s
}

/// Reproduce the Node loop:
/// ```js
/// const count = Number(row.count) || 0
/// total += count
/// const id = Number(row.<key>)
/// if (Number.isFinite(id) && id > 0) byKey[id] = count
/// ```
/// and the resulting object's key order (V8 enumerates array-index keys in
/// ascending numeric order first, then any remaining string keys in insertion
/// order). `COUNT(*)` is always a non-negative integer, so `count` stays i64.
fn aggregate(conn: &Connection, sql: &str) -> rusqlite::Result<(Value, i64)> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, SqlValue>(0)?, row.get::<_, i64>(1)?))
    })?;

    let mut total: i64 = 0;
    // Array-index-like integer keys, and any leftover non-integer string keys.
    let mut int_entries: Vec<(u64, i64)> = Vec::new();
    let mut str_entries: Vec<(String, i64)> = Vec::new();

    for r in rows {
        let (idv, count) = r?;
        total += count;
        let id = js_number(&idv);
        if id.is_finite() && id > 0.0 {
            if id.fract() == 0.0 && id < 4_294_967_295.0 {
                let key = id as u64;
                match int_entries.iter_mut().find(|(k, _)| *k == key) {
                    Some(e) => e.1 = count, // last write wins, like reassigning the property
                    None => int_entries.push((key, count)),
                }
            } else {
                let key = js_number_to_string(id);
                match str_entries.iter_mut().find(|(k, _)| *k == key) {
                    Some(e) => e.1 = count,
                    None => str_entries.push((key, count)),
                }
            }
        }
    }

    int_entries.sort_by_key(|(k, _)| *k);
    let mut map = Map::new();
    for (k, c) in int_entries {
        map.insert(k.to_string(), Value::from(c));
    }
    for (k, c) in str_entries {
        map.insert(k, Value::from(c));
    }
    Ok((Value::Object(map), total))
}

/// `getLibraryResetCounts(db)` -> `{mediaByType, mediaTotal, tagsByMeta, tagsTotal}`.
pub fn get_counts(conn: &Connection) -> rusqlite::Result<Value> {
    let (media_by_type, media_total) = aggregate(conn, MEDIA_COUNTS_SQL)?;
    let (tags_by_meta, tags_total) = aggregate(conn, TAGS_COUNTS_SQL)?;

    let mut obj = Map::new();
    obj.insert("mediaByType".to_string(), media_by_type);
    obj.insert("mediaTotal".to_string(), Value::from(media_total));
    obj.insert("tagsByMeta".to_string(), tags_by_meta);
    obj.insert("tagsTotal".to_string(), Value::from(tags_total));
    Ok(Value::Object(obj))
}
