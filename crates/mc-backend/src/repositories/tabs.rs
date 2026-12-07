//! `tabs` table repository — a faithful port of
//! `api/db/repositories/tabs.ts`.
//!
//! Row shape in schema/column order: id, name, icon, url, order, metaId,
//! mediaTypeId, tagId, createdAt, updatedAt. Integer columns are emitted as
//! JSON numbers, text/NULL as string/null, matching `JSON.stringify(row)`.

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::timestamps::now_iso;

const RETURNING: &str =
    "id, name, icon, url, \"order\", metaId, mediaTypeId, tagId, createdAt, updatedAt";

/// (column, is_integer) in schema order, for row serialization.
const COLUMNS: &[(&str, bool)] = &[
    ("id", true),
    ("name", false),
    ("icon", false),
    ("url", false),
    ("order", true),
    ("metaId", true),
    ("mediaTypeId", true),
    ("tagId", true),
    ("createdAt", false),
    ("updatedAt", false),
];

/// Columns an update may set (everything except id and createdAt), in schema
/// order.
const SETTABLE: &[&str] = &["name", "icon", "url", "order", "metaId", "mediaTypeId", "tagId"];

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    for (idx, (name, is_int)) in COLUMNS.iter().enumerate() {
        let v = if *is_int {
            match row.get::<_, Option<i64>>(idx)? {
                Some(n) => Value::from(n),
                None => Value::Null,
            }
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

/// better-sqlite3-style bind: null -> NULL, integral number -> INTEGER, other
/// number -> REAL, string -> TEXT.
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

/// `data.<key> ?? null` as a bound value: absent/null -> NULL, else the value.
fn field(data: &Map<String, Value>, key: &str) -> SqlValue {
    data.get(key).map(json_to_sql).unwrap_or(SqlValue::Null)
}

/// `create`: assign `order` (explicit, else `max(order) + 1`) and insert.
pub fn create(conn: &Connection, data: &Map<String, Value>) -> rusqlite::Result<Value> {
    let ts = now_iso(conn)?;

    // order: when omitted, max(order) + 1 (empty table -> 0).
    let order: SqlValue = match data.get("order") {
        Some(v) if !v.is_null() => json_to_sql(v),
        _ => {
            let max_order: Option<i64> =
                conn.query_row("SELECT max(\"order\") FROM tabs", [], |r| r.get(0))?;
            SqlValue::Integer(max_order.unwrap_or(-1) + 1)
        }
    };

    let sql = format!(
        "INSERT INTO tabs (name, icon, url, \"order\", metaId, mediaTypeId, tagId, createdAt, updatedAt) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) RETURNING {RETURNING}"
    );
    let params = rusqlite::params![
        field(data, "name"),
        field(data, "icon"),
        field(data, "url"),
        order,
        field(data, "metaId"),
        field(data, "mediaTypeId"),
        field(data, "tagId"),
        ts,
        ts,
    ];
    let mut stmt = conn.prepare(&sql)?;
    stmt.query_row(params, row_to_json)
}

/// `findAll`: every row in rowid order.
pub fn find_all(conn: &Connection) -> rusqlite::Result<Value> {
    let sql = format!("SELECT {RETURNING} FROM tabs");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], row_to_json)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(Value::Array(out))
}

/// `updateById`: set the present settable columns plus `updatedAt`.
pub fn update_by_id(conn: &Connection, id: i64, data: &Map<String, Value>) -> rusqlite::Result<()> {
    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for col in SETTABLE {
        if let Some(value) = data.get(*col) {
            sets.push(format!("\"{col}\" = ?"));
            params.push(json_to_sql(value));
        }
    }
    sets.push("updatedAt = ?".into());
    params.push(SqlValue::Text(now_iso(conn)?));
    params.push(SqlValue::Integer(id));

    let sql = format!("UPDATE tabs SET {} WHERE id = ?", sets.join(", "));
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}

/// `deleteById`: plain delete (no cascade).
pub fn delete_by_id(conn: &Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM tabs WHERE id = ?1", [id])?;
    Ok(())
}
