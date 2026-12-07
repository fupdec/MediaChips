//! `pageSettings` table repository — a faithful port of
//! `api/db/repositories/pageSettings.ts`.
//!
//! The table has no id / timestamp columns; a row is the 13 settings columns in
//! schema order (page, size, view, limit, sortBy, sortDir, firstChar, colors,
//! metaId, mediaTypeId, tagId, filterId, tabId). Lookups are by a criteria
//! object: each known column with a non-null value becomes `col = ?`, a null
//! value becomes `col IS NULL`, and unknown keys are ignored (drizzle
//! `buildWhere`). Integer columns are emitted as JSON numbers, text/NULL as
//! string/null, matching `JSON.stringify(row)` on the Node side.

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{Map, Value};

/// Columns in schema order (used for SELECT / RETURNING).
const SELECT_COLS: &str = "page, size, view, \"limit\", sortBy, sortDir, firstChar, colors, \
                           metaId, mediaTypeId, tagId, filterId, tabId";

/// Known columns and whether each is an integer column (vs text). Order matters
/// for row serialization.
const COLUMNS: &[(&str, bool)] = &[
    ("page", true),
    ("size", true),
    ("view", true),
    ("limit", true),
    ("sortBy", false),
    ("sortDir", false),
    ("firstChar", false),
    ("colors", false),
    ("metaId", true),
    ("mediaTypeId", true),
    ("tagId", true),
    ("filterId", true),
    ("tabId", true),
];

fn is_known_column(key: &str) -> bool {
    COLUMNS.iter().any(|(name, _)| *name == key)
}

/// Read a "number" pageSettings column the way better-sqlite3 does: SQLite
/// affinity is INTEGER, but card `size` is often stored as REAL (e.g. 2.25).
/// Strict `get::<i64>` then fails with `Invalid column type Real`.
fn sql_number_to_json(v: SqlValue) -> Value {
    match v {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(n) => Value::from(n),
        SqlValue::Real(f) => {
            if f.fract() == 0.0 && f.is_finite() && f.abs() < 9.007_199_254_740_992e15 {
                Value::from(f as i64)
            } else if let Some(n) = serde_json::Number::from_f64(f) {
                Value::Number(n)
            } else {
                Value::Null
            }
        }
        SqlValue::Text(s) => {
            let trimmed = s.trim();
            if let Ok(i) = trimmed.parse::<i64>() {
                Value::from(i)
            } else if let Ok(f) = trimmed.parse::<f64>() {
                if let Some(n) = serde_json::Number::from_f64(f) {
                    Value::Number(n)
                } else {
                    Value::Null
                }
            } else {
                Value::Null
            }
        }
        SqlValue::Blob(_) => Value::Null,
    }
}

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    for (idx, (name, is_int)) in COLUMNS.iter().enumerate() {
        let v = if *is_int {
            sql_number_to_json(row.get::<_, SqlValue>(idx)?)
        } else {
            match row.get::<_, Option<String>>(idx)? {
                Some(s) => Value::String(s),
                None => Value::Null,
            }
        };
        obj.insert((*name).to_string(), v);
    }
    Ok(Value::Object(obj))
}

/// Map a JSON criteria/insert value to a bound SQL value the way better-sqlite3
/// does: null -> NULL, integral number -> INTEGER, other number -> REAL,
/// string -> TEXT. Booleans/arrays/objects are not valid bind values here (Node
/// would throw); they are coerced to NULL defensively.
fn json_to_sql(v: &Value) -> SqlValue {
    match v {
        Value::Null => SqlValue::Null,
        Value::String(s) => SqlValue::Text(s.clone()),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                SqlValue::Integer(i)
            } else if let Some(f) = n.as_f64() {
                if f.fract() == 0.0 && f.is_finite() && f.abs() < 9.007_199_254_740_992e15 {
                    SqlValue::Integer(f as i64)
                } else {
                    SqlValue::Real(f)
                }
            } else {
                SqlValue::Null
            }
        }
        _ => SqlValue::Null,
    }
}

/// Insert the nested `pageSetting` object supplied to `meta.create`:
/// `insert(pageSettings).values({ ...nestedPageSetting, metaId: row.id })`. Only
/// the known pageSettings columns are taken from `src` (unknown keys ignored);
/// `metaId` is always forced to the new meta id. `resolveDefaultView` is NOT
/// applied here — absent columns fall back to the table defaults.
pub fn insert_from_meta_create(
    conn: &Connection,
    meta_id: i64,
    src: &Map<String, Value>,
) -> rusqlite::Result<()> {
    let mut cols: Vec<&str> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for (name, _) in COLUMNS.iter() {
        if *name == "metaId" {
            continue;
        }
        if let Some(v) = src.get(*name) {
            cols.push(name);
            params.push(json_to_sql(v));
        }
    }
    cols.push("metaId");
    params.push(SqlValue::Integer(meta_id));
    let quoted: Vec<String> = cols.iter().map(|c| format!("\"{c}\"")).collect();
    let placeholders: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
    let sql = format!(
        "INSERT INTO pageSettings ({}) VALUES ({})",
        quoted.join(", "),
        placeholders.join(", ")
    );
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}

/// drizzle `buildWhere`: build the WHERE clause (and its bound params) for the
/// known-column criteria. Returns None when there is no usable condition.
fn build_where(criteria: &Map<String, Value>) -> Option<(String, Vec<SqlValue>)> {
    let mut clauses: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for (key, value) in criteria.iter() {
        if !is_known_column(key) {
            continue;
        }
        if value.is_null() {
            clauses.push(format!("\"{key}\" IS NULL"));
        } else {
            clauses.push(format!("\"{key}\" = ?"));
            params.push(json_to_sql(value));
        }
    }
    if clauses.is_empty() {
        None
    } else {
        Some((clauses.join(" AND "), params))
    }
}

/// `resolveDefaultView`: an explicit `view` wins (`Number(view) || 1`);
/// otherwise 1 unless `mediaTypeId` resolves to an image media type, which
/// defaults the view to 3.
fn resolve_default_view(conn: &Connection, criteria: &Map<String, Value>) -> rusqlite::Result<i64> {
    if let Some(view) = criteria.get("view") {
        if !view.is_null() {
            return Ok(number_or(view, 1));
        }
    }
    let media_type_id = match criteria.get("mediaTypeId") {
        Some(v) if !v.is_null() => v,
        _ => return Ok(1),
    };
    let id = number_or(media_type_id, 0);
    let ty: Option<String> = conn
        .query_row(
            "SELECT type FROM mediaTypes WHERE id = ?1",
            [id],
            |r| r.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten();
    let is_image = ty.map(|t| t.to_lowercase() == "image").unwrap_or(false);
    Ok(if is_image { 3 } else { 1 })
}

/// JS `Number(value) || fallback` for a JSON number/string. Zero and NaN fall
/// back; an integral result is returned as i64.
fn number_or(v: &Value, fallback: i64) -> i64 {
    let n: f64 = match v {
        Value::Number(num) => num.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => s.trim().parse::<f64>().unwrap_or(f64::NAN),
        _ => f64::NAN,
    };
    if n.is_nan() || n == 0.0 {
        fallback
    } else {
        n as i64
    }
}

/// `findOne`: first matching row (by rowid) or `null`.
pub fn find_one(conn: &Connection, criteria: &Map<String, Value>) -> rusqlite::Result<Value> {
    let Some((where_sql, params)) = build_where(criteria) else {
        return Ok(Value::Null);
    };
    let sql = format!("SELECT {SELECT_COLS} FROM pageSettings WHERE {where_sql} LIMIT 1");
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row(rusqlite::params_from_iter(params.iter()), row_to_json) {
        Ok(v) => Ok(v),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(Value::Null),
        Err(e) => Err(e),
    }
}

/// `findOrCreate`: returns `(row, created)`. On miss, insert the known criteria
/// columns plus the resolved default `view`, letting SQLite fill the rest from
/// the table's column defaults.
pub fn find_or_create(
    conn: &Connection,
    criteria: &Map<String, Value>,
) -> rusqlite::Result<(Value, bool)> {
    let existing = find_one(conn, criteria)?;
    if !existing.is_null() {
        return Ok((existing, false));
    }

    let view = resolve_default_view(conn, criteria)?;

    // Insert the known criteria columns (except `view`, which we override) in
    // schema order, plus the resolved `view`.
    let mut cols: Vec<&str> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for (name, _) in COLUMNS.iter() {
        if *name == "view" {
            continue;
        }
        if let Some(value) = criteria.get(*name) {
            cols.push(name);
            params.push(json_to_sql(value));
        }
    }
    cols.push("view");
    params.push(SqlValue::Integer(view));

    let quoted: Vec<String> = cols.iter().map(|c| format!("\"{c}\"")).collect();
    let placeholders: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
    let sql = format!(
        "INSERT INTO pageSettings ({}) VALUES ({}) RETURNING {SELECT_COLS}",
        quoted.join(", "),
        placeholders.join(", ")
    );
    let mut stmt = conn.prepare(&sql)?;
    let row = stmt.query_row(rusqlite::params_from_iter(params.iter()), row_to_json)?;
    Ok((row, true))
}

/// `update`: set the known `data` columns on every row matching `criteria`. A
/// criteria that yields no WHERE clause is a no-op (as in Node).
pub fn update(
    conn: &Connection,
    criteria: &Map<String, Value>,
    data: &Map<String, Value>,
) -> rusqlite::Result<()> {
    let Some((where_sql, where_params)) = build_where(criteria) else {
        return Ok(());
    };

    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for (name, _) in COLUMNS.iter() {
        if let Some(value) = data.get(*name) {
            sets.push(format!("\"{name}\" = ?"));
            params.push(json_to_sql(value));
        }
    }
    // Degenerate: drizzle `.set({})` would throw; with no columns we no-op.
    if sets.is_empty() {
        return Ok(());
    }
    params.extend(where_params);

    let sql = format!(
        "UPDATE pageSettings SET {} WHERE {where_sql}",
        sets.join(", ")
    );
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn scratch() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE pageSettings (
                page INTEGER DEFAULT 1,
                size INTEGER DEFAULT 3,
                view INTEGER DEFAULT 1,
                \"limit\" INTEGER DEFAULT 101,
                sortBy TEXT DEFAULT 'createdAt',
                sortDir TEXT DEFAULT 'asc',
                firstChar TEXT DEFAULT '',
                colors TEXT DEFAULT '',
                metaId INTEGER,
                mediaTypeId INTEGER,
                tagId INTEGER,
                filterId INTEGER,
                tabId INTEGER
            );",
        )
        .unwrap();
        conn
    }

    #[test]
    fn reads_real_size_like_better_sqlite() {
        let conn = scratch();
        // Declared INTEGER, stored REAL — common for card density (2.25).
        conn.execute(
            "INSERT INTO pageSettings (size, mediaTypeId, tagId, metaId, filterId, tabId)
             VALUES (2.25, 1, NULL, NULL, NULL, NULL)",
            [],
        )
        .unwrap();
        let mut criteria = Map::new();
        criteria.insert("mediaTypeId".into(), Value::from(1));
        criteria.insert("tagId".into(), Value::Null);
        criteria.insert("metaId".into(), Value::Null);
        criteria.insert("tabId".into(), Value::Null);
        let row = find_one(&conn, &criteria).unwrap();
        assert_eq!(row.get("size").and_then(|v| v.as_f64()), Some(2.25));
        assert_eq!(row.get("mediaTypeId").and_then(|v| v.as_i64()), Some(1));
    }
}
