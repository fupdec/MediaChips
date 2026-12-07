//! `savedFilters` table repository — a faithful port of the CRUD subset of
//! `api/db/repositories/savedFilters.ts` (create, findOrCreate, findById,
//! findAllNamed, updateById) plus the dynamic-playlist selectors
//! (findDynamicPlaylists / findDynamicPlaylistsFull). The trash helpers are not
//! ported yet (their controller endpoints depend on the entity-trash service,
//! deferred).

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::timestamps::now_iso;

#[derive(Clone, Copy)]
enum Kind {
    Int,
    Text,
}
use Kind::*;

/// Columns in schema order.
const COLUMNS: &[(&str, Kind)] = &[
    ("id", Int),
    ("name", Text),
    ("metaId", Int),
    ("mediaTypeId", Int),
    ("tagId", Int),
    ("tabId", Int),
    ("sortBy", Text),
    ("sortDir", Text),
    ("size", Int),
    ("view", Int),
    ("groupBy", Text),
    ("filtersJoin", Text),
    ("icon", Text),
    ("deletedAt", Text),
    ("createdAt", Text),
    ("updatedAt", Text),
];

/// Columns `pickSavedFilterFields` may update.
const MUTABLE: &[&str] = &[
    "name", "metaId", "mediaTypeId", "tagId", "tabId", "sortBy", "sortDir", "size", "view",
    "groupBy", "filtersJoin", "icon",
];

fn select_list() -> String {
    COLUMNS
        .iter()
        .map(|(n, _)| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    for (idx, (name, kind)) in COLUMNS.iter().enumerate() {
        let v = match kind {
            Int => match row.get::<_, Option<i64>>(idx)? {
                Some(n) => Value::from(n),
                None => Value::Null,
            },
            Text => match row.get::<_, Option<String>>(idx)? {
                Some(s) => Value::String(s),
                None => Value::Null,
            },
        };
        obj.insert((*name).to_string(), v);
    }
    Ok(Value::Object(obj))
}

// --- JS coercion helpers (mirroring the repo's field normalizers) ----------

fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        other => other.to_string(),
    }
}

fn js_number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                Some(0.0)
            } else {
                t.parse::<f64>().ok()
            }
        }
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::Null => Some(0.0),
        _ => None,
    }
}

/// `nullableText`: null/absent -> NULL; else String(value), empty -> NULL.
fn nullable_text(v: &Value) -> Option<String> {
    if v.is_null() {
        return None;
    }
    let s = js_string(v);
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// `nullableNumber`: null/"" -> NULL; else Number(value), non-finite -> NULL.
fn nullable_number(v: &Value) -> Option<f64> {
    if v.is_null() {
        return None;
    }
    if let Value::String(s) = v {
        if s.is_empty() {
            return None;
        }
    }
    js_number(v).filter(|n| n.is_finite())
}

/// `filtersJoinValue`: 'or' stays 'or', anything else -> 'and'.
fn filters_join(v: &Value) -> &'static str {
    if v.as_str() == Some("or") {
        "or"
    } else {
        "and"
    }
}

fn opt_num_sql(o: Option<f64>) -> SqlValue {
    match o {
        Some(f) => SqlValue::Real(f),
        None => SqlValue::Null,
    }
}

fn opt_text_sql(o: Option<String>) -> SqlValue {
    match o {
        Some(s) => SqlValue::Text(s),
        None => SqlValue::Null,
    }
}

fn get<'a>(p: &'a Map<String, Value>, k: &str) -> &'a Value {
    p.get(k).unwrap_or(&Value::Null)
}

// --- CRUD -----------------------------------------------------------------

/// `create`: insert with the repo's per-field coercions, returning the row.
pub fn create(conn: &Connection, payload: &Map<String, Value>) -> rusqlite::Result<Value> {
    let ts = now_iso(conn)?;
    // id-like fields: null -> NULL, else Number(value).
    let id_field = |k: &str| opt_num_sql(if get(payload, k).is_null() {
        None
    } else {
        js_number(get(payload, k))
    });

    let params: Vec<SqlValue> = vec![
        opt_text_sql(if get(payload, "name").is_null() {
            None
        } else {
            Some(js_string(get(payload, "name")))
        }),
        id_field("metaId"),
        id_field("mediaTypeId"),
        id_field("tagId"),
        id_field("tabId"),
        opt_text_sql(nullable_text(get(payload, "sortBy"))),
        opt_text_sql(nullable_text(get(payload, "sortDir"))),
        opt_num_sql(nullable_number(get(payload, "size"))),
        opt_num_sql(nullable_number(get(payload, "view"))),
        opt_text_sql(nullable_text(get(payload, "groupBy"))),
        SqlValue::Text(filters_join(get(payload, "filtersJoin")).to_string()),
        opt_text_sql(nullable_text(get(payload, "icon"))),
        SqlValue::Text(ts.clone()),
        SqlValue::Text(ts),
    ];
    let sql = format!(
        "INSERT INTO savedFilters \
         (name, metaId, mediaTypeId, tagId, tabId, sortBy, sortDir, size, view, groupBy, \
          filtersJoin, icon, createdAt, updatedAt) \
         VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?) RETURNING {}",
        select_list()
    );
    let mut stmt = conn.prepare(&sql)?;
    stmt.query_row(rusqlite::params_from_iter(params.iter()), row_to_json)
}

/// `findOrCreate`: match a non-deleted row by (name, mediaTypeId, metaId, tagId,
/// tabId) using NULL-aware equality; return it with created=false, else create.
pub fn find_or_create(
    conn: &Connection,
    payload: &Map<String, Value>,
) -> rusqlite::Result<(Value, bool)> {
    let keys = ["name", "mediaTypeId", "metaId", "tagId", "tabId"];
    let mut clauses = vec!["(deletedAt IS NULL OR deletedAt = '')".to_string()];
    let mut params: Vec<SqlValue> = Vec::new();
    for k in keys {
        let v = get(payload, k);
        if v.is_null() {
            clauses.push(format!("\"{k}\" IS NULL"));
        } else {
            clauses.push(format!("\"{k}\" = ?"));
            params.push(if k == "name" {
                SqlValue::Text(js_string(v))
            } else {
                opt_num_sql(js_number(v))
            });
        }
    }
    let sql = format!(
        "SELECT {} FROM savedFilters WHERE {}",
        select_list(),
        clauses.join(" AND ")
    );
    let found = {
        let mut stmt = conn.prepare(&sql)?;
        match stmt.query_row(rusqlite::params_from_iter(params.iter()), row_to_json) {
            Ok(v) => Some(v),
            Err(rusqlite::Error::QueryReturnedNoRows) => None,
            Err(e) => return Err(e),
        }
    };
    match found {
        Some(row) => Ok((row, false)),
        None => Ok((create(conn, payload)?, true)),
    }
}

/// `findById`.
pub fn find_by_id(conn: &Connection, id: i64) -> rusqlite::Result<Option<Value>> {
    let sql = format!("SELECT {} FROM savedFilters WHERE id = ?1", select_list());
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([id], row_to_json) {
        Ok(v) => Ok(Some(v)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e),
    }
}

/// `findAllNamed`: named, non-deleted rows (rowid order), post-filtered by any
/// mutable-column keys present in `filters` using JS loose inequality (`!=`).
pub fn find_all_named(conn: &Connection, filters: &Map<String, Value>) -> rusqlite::Result<Value> {
    let sql = format!(
        "SELECT {} FROM savedFilters WHERE name IS NOT NULL \
         AND (deletedAt IS NULL OR deletedAt = '')",
        select_list()
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map([], row_to_json)?
        .collect::<rusqlite::Result<_>>()?;

    let active: Vec<(&String, &Value)> = filters
        .iter()
        .filter(|(k, _)| MUTABLE.contains(&k.as_str()))
        .collect();

    let kept: Vec<Value> = rows
        .into_iter()
        .filter(|row| {
            for (k, v) in &active {
                let rv = row.get(k.as_str()).unwrap_or(&Value::Null);
                if js_loose_ne(rv, v) {
                    return false;
                }
            }
            true
        })
        .collect();
    Ok(Value::Array(kept))
}

/// `findDynamicPlaylists(mediaTypeId)`: `select({ id, name })` over non-deleted,
/// named rows for that media type, ordered by name ASC. Each row is `{id,name}`.
pub fn find_dynamic_playlists(conn: &Connection, media_type_id: i64) -> rusqlite::Result<Vec<Value>> {
    let sql = "SELECT id, name FROM savedFilters \
               WHERE (deletedAt IS NULL OR deletedAt = '') AND name IS NOT NULL \
               AND mediaTypeId = ?1 ORDER BY name ASC";
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt
        .query_map([media_type_id], |r| {
            let mut obj = Map::new();
            obj.insert(
                "id".into(),
                match r.get::<_, Option<i64>>(0)? {
                    Some(n) => Value::from(n),
                    None => Value::Null,
                },
            );
            obj.insert(
                "name".into(),
                match r.get::<_, Option<String>>(1)? {
                    Some(s) => Value::String(s),
                    None => Value::Null,
                },
            );
            Ok(Value::Object(obj))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// `findDynamicPlaylistsFull(mediaTypeId)`: full `select()` with the same
/// where/order as `findDynamicPlaylists`.
pub fn find_dynamic_playlists_full(
    conn: &Connection,
    media_type_id: i64,
) -> rusqlite::Result<Vec<Value>> {
    let sql = format!(
        "SELECT {} FROM savedFilters \
         WHERE (deletedAt IS NULL OR deletedAt = '') AND name IS NOT NULL \
         AND mediaTypeId = ?1 ORDER BY name ASC",
        select_list()
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map([media_type_id], row_to_json)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// `updateById`: set the present mutable fields (filtersJoin normalized) plus
/// updatedAt. Values bind as better-sqlite3 would (numbers as REAL).
pub fn update_by_id(conn: &Connection, id: i64, data: &Map<String, Value>) -> rusqlite::Result<()> {
    let ts = now_iso(conn)?;
    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for c in MUTABLE {
        if let Some(v) = data.get(*c) {
            sets.push(format!("\"{c}\" = ?"));
            if *c == "filtersJoin" {
                params.push(SqlValue::Text(filters_join(v).to_string()));
            } else {
                params.push(bind(v));
            }
        }
    }
    sets.push("\"updatedAt\" = ?".into());
    params.push(SqlValue::Text(ts));
    params.push(SqlValue::Integer(id));
    let sql = format!("UPDATE savedFilters SET {} WHERE id = ?", sets.join(", "));
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}

/// Bind a JSON value like better-sqlite3 (number -> REAL; bool -> 1/0; string ->
/// text; null -> null).
fn bind(v: &Value) -> SqlValue {
    match v {
        Value::Null => SqlValue::Null,
        Value::Bool(b) => SqlValue::Integer(if *b { 1 } else { 0 }),
        Value::Number(n) => SqlValue::Real(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => SqlValue::Text(s.clone()),
        other => SqlValue::Text(other.to_string()),
    }
}

/// JS `a != b` for the scalar cases these filters use.
fn js_loose_ne(a: &Value, b: &Value) -> bool {
    !js_loose_eq(a, b)
}

fn js_loose_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Null, _) | (_, Value::Null) => false,
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        // Mixed types: coerce to number (JS ==).
        _ => match (to_num(a), to_num(b)) {
            (Some(x), Some(y)) => x == y,
            _ => false,
        },
    }
}

fn to_num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                Some(0.0)
            } else {
                t.parse::<f64>().ok()
            }
        }
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}
