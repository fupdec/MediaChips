//! `filterRows` table — reusable row serialization, ported from the drizzle
//! `filterRows` schema (`api/db/schema/filterRows.ts`). FilterRowsInSavedFilter
//! embeds a full filter row under `filterRow`; FilterRow (and SavedFilter) will
//! reuse this when ported. Columns serialize in schema order and JSON types:
//! boolean-mode `active`/`lock` as JSON booleans (1 -> true, else/NULL -> false),
//! integers/NULL as number/null, text/NULL as string/null.

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::timestamps::now_iso;

/// Columns `pickFilterRowFields` may write (drizzle FILTER_ROW_MUTABLE_COLUMNS).
/// SQL column order does not affect the result, so a fixed order is fine.
const MUTABLE: &[&str] = &[
    "param", "type", "cond", "val", "active", "note", "lock", "union", "metaId", "order",
];

/// Map a JSON payload value to a bound SQLite value, matching better-sqlite3's
/// binding (which drizzle passes values through to): a JS number binds as REAL,
/// so an integral number in a TEXT-affinity column (e.g. `param`) stores as
/// "9.0", while an INTEGER-affinity column (e.g. `order`, `metaId`) losslessly
/// converts the REAL back to an integer. Booleans map to 1/0 (drizzle boolean
/// mode), strings to text, null to null. Arrays/objects fall back to text (valid
/// inputs never reach a bound column with a non-scalar).
fn bind(v: &Value) -> SqlValue {
    match v {
        Value::Null => SqlValue::Null,
        Value::Bool(b) => SqlValue::Integer(if *b { 1 } else { 0 }),
        Value::Number(n) => SqlValue::Real(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => SqlValue::Text(s.clone()),
        other => SqlValue::Text(other.to_string()),
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Int,
    Bool,
    Text,
}
use Kind::*;

/// (column, kind) in schema order. `order` and `union` are SQL keywords, so the
/// SELECT list quotes every name.
const COLUMNS: &[(&str, Kind)] = &[
    ("id", Int),
    ("param", Text),
    ("type", Text),
    ("cond", Text),
    ("val", Text),
    ("active", Bool),
    ("note", Text),
    ("lock", Bool),
    ("union", Text),
    ("metaId", Int),
    ("order", Int),
    ("createdAt", Text),
    ("updatedAt", Text),
];

fn select_list() -> String {
    COLUMNS
        .iter()
        .map(|(n, _)| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Serialize a row whose columns are exactly `COLUMNS` (in order) to JSON.
pub fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    for (idx, (name, kind)) in COLUMNS.iter().enumerate() {
        let v = match kind {
            Int => match row.get::<_, Option<i64>>(idx)? {
                Some(n) => Value::from(n),
                None => Value::Null,
            },
            // drizzle boolean mode: NULL passes through as null; a present value
            // maps via Number(value) === 1 (1 -> true, anything else -> false).
            Bool => match row.get::<_, Option<i64>>(idx)? {
                Some(n) => Value::Bool(n == 1),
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

/// `findById`: full filter row by id, or None.
pub fn find_by_id(conn: &Connection, id: i64) -> rusqlite::Result<Option<Value>> {
    let sql = format!("SELECT {} FROM filterRows WHERE id = ?1", select_list());
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([id], row_to_json) {
        Ok(v) => Ok(Some(v)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e),
    }
}

/// `create`: insert the present mutable fields plus createdAt/updatedAt (both
/// nowIso), returning the full row.
pub fn create(conn: &Connection, fields: &Map<String, Value>) -> rusqlite::Result<Value> {
    let ts = now_iso(conn)?;
    let present: Vec<(&str, SqlValue)> = MUTABLE
        .iter()
        .filter_map(|c| fields.get(*c).map(|v| (*c, bind(v))))
        .collect();

    let mut cols: Vec<String> = present.iter().map(|(c, _)| format!("\"{c}\"")).collect();
    cols.push("\"createdAt\"".into());
    cols.push("\"updatedAt\"".into());
    let placeholders = vec!["?"; cols.len()].join(", ");
    let sql = format!(
        "INSERT INTO filterRows ({}) VALUES ({}) RETURNING {}",
        cols.join(", "),
        placeholders,
        select_list()
    );
    let mut params: Vec<SqlValue> = present.into_iter().map(|(_, v)| v).collect();
    params.push(SqlValue::Text(ts.clone()));
    params.push(SqlValue::Text(ts));

    let mut stmt = conn.prepare(&sql)?;
    stmt.query_row(rusqlite::params_from_iter(params.iter()), row_to_json)
}

/// `updateById`: set the present mutable fields plus updatedAt (nowIso), then
/// return the full row (callers that need it read the returned value).
pub fn update_by_id(
    conn: &Connection,
    id: i64,
    fields: &Map<String, Value>,
) -> rusqlite::Result<Option<Value>> {
    let ts = now_iso(conn)?;
    let present: Vec<(&str, SqlValue)> = MUTABLE
        .iter()
        .filter_map(|c| fields.get(*c).map(|v| (*c, bind(v))))
        .collect();

    let mut sets: Vec<String> = present.iter().map(|(c, _)| format!("\"{c}\" = ?")).collect();
    sets.push("\"updatedAt\" = ?".into());
    let sql = format!("UPDATE filterRows SET {} WHERE id = ?", sets.join(", "));
    let mut params: Vec<SqlValue> = present.into_iter().map(|(_, v)| v).collect();
    params.push(SqlValue::Text(ts));
    params.push(SqlValue::Integer(id));
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    find_by_id(conn, id)
}

/// `deleteById`.
pub fn delete_by_id(conn: &Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM filterRows WHERE id = ?1", [id])?;
    Ok(())
}

/// Fetch filter rows whose id is in `ids`, ordered by `order` ASC then `id` ASC
/// (matching drizzle `orderBy(asc(order), asc(id))`; SQLite sorts NULL first).
pub fn fetch_ordered_by_ids(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<Value>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let ph = vec!["?"; ids.len()].join(", ");
    let sql = format!(
        "SELECT {} FROM filterRows WHERE id IN ({ph}) ORDER BY \"order\" ASC, id ASC",
        select_list()
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map(rusqlite::params_from_iter(ids.iter()), row_to_json)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}
