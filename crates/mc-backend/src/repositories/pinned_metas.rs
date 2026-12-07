//! `pinnedMetas` join table repository — a faithful port of
//! `api/db/repositories/pinnedMeta.ts`.
//!
//! Composite primary key (metaId, pinnedMetaId); columns in schema order:
//! metaId, pinnedMetaId, scraper (text), show (boolean, default true), order
//! (int, nullable). `findAll` embeds, under a `meta` key, the meta row whose id
//! equals each row's `pinnedMetaId`, and drops rows whose meta is missing
//! (drizzle `attachMetaRows`).

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::repositories::meta;

const RETURNING: &str = "metaId, pinnedMetaId, scraper, show, \"order\"";

/// Settable columns on update (everything), used to filter a `.set(data)` map.
const SETTABLE: &[&str] = &["metaId", "pinnedMetaId", "scraper", "show", "order"];

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    obj.insert("metaId".into(), int_or_null(row, 0)?);
    obj.insert("pinnedMetaId".into(), int_or_null(row, 1)?);
    obj.insert(
        "scraper".into(),
        super::sqlval::raw_value(row, 2)?,
    );
    // drizzle boolean mode: NULL -> null; present -> Number(value) === 1.
    obj.insert(
        "show".into(),
        super::sqlval::raw_bool(row, 3)?,
    );
    obj.insert("order".into(), int_or_null(row, 4)?);
    Ok(Value::Object(obj))
}

fn int_or_null(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Value> {
    super::sqlval::raw_value(row, idx)
}

/// better-sqlite3-style bind: null -> NULL, boolean -> 0/1, integral number ->
/// INTEGER, other number -> REAL, string -> TEXT.
fn to_sql(v: &Value) -> SqlValue {
    match v {
        Value::Null => SqlValue::Null,
        Value::Bool(b) => SqlValue::Integer(if *b { 1 } else { 0 }),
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

/// `create`: insert with repo defaults (scraper ?? null, show ?? true, order ??
/// null) and return the new row.
pub fn create(
    conn: &Connection,
    meta_id: i64,
    pinned_meta_id: i64,
    scraper: Option<&Value>,
    show: Option<&Value>,
    order: Option<&Value>,
) -> rusqlite::Result<Value> {
    let scraper_sql = scraper.map(to_sql).unwrap_or(SqlValue::Null);
    let show_sql = match show {
        Some(Value::Bool(b)) => SqlValue::Integer(if *b { 1 } else { 0 }),
        _ => SqlValue::Integer(1), // ?? true
    };
    let order_sql = match order {
        Some(v) if !v.is_null() => to_sql(v),
        _ => SqlValue::Null,
    };
    let sql = format!(
        "INSERT INTO pinnedMetas (metaId, pinnedMetaId, scraper, show, \"order\") \
         VALUES (?1, ?2, ?3, ?4, ?5) RETURNING {RETURNING}"
    );
    let mut stmt = conn.prepare(&sql)?;
    stmt.query_row(
        rusqlite::params![
            SqlValue::Integer(meta_id),
            SqlValue::Integer(pinned_meta_id),
            scraper_sql,
            show_sql,
            order_sql,
        ],
        row_to_json,
    )
}

/// `bulkCreate(items)` (api/db/repositories/pinnedMeta.ts): bulk insert
/// `{metaId, pinnedMetaId, scraper ?? null, show ?? true, order ?? null}` per
/// row. `void` in Node. The importer always passes `scraper = null` and lets
/// `show`/`order` default, but the signature mirrors the general insert shape.
pub fn bulk_create(
    conn: &Connection,
    items: &[(i64, i64, Option<Value>, Option<bool>, Option<f64>)],
) -> rusqlite::Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let sql = "INSERT INTO pinnedMetas (metaId, pinnedMetaId, scraper, show, \"order\") \
               VALUES (?1, ?2, ?3, ?4, ?5)";
    let mut stmt = conn.prepare(sql)?;
    for (meta_id, pinned_meta_id, scraper, show, order) in items {
        let scraper_sql = match scraper {
            Some(v) if !v.is_null() => to_sql(v),
            _ => SqlValue::Null,
        };
        // show ?? true
        let show_sql = SqlValue::Integer(match show {
            Some(false) => 0,
            _ => 1,
        });
        // order ?? null
        let order_sql = match order {
            Some(f) if f.is_finite() => {
                if f.fract() == 0.0 && f.abs() < 9.007_199_254_740_992e15 {
                    SqlValue::Integer(*f as i64)
                } else {
                    SqlValue::Real(*f)
                }
            }
            _ => SqlValue::Null,
        };
        stmt.execute(rusqlite::params![
            SqlValue::Integer(*meta_id),
            SqlValue::Integer(*pinned_meta_id),
            scraper_sql,
            show_sql,
            order_sql,
        ])?;
    }
    Ok(())
}

/// `findAll(filters)`: filter by metaId/pinnedMetaId, order by `order` ASC, then
/// attach the meta row keyed by each row's pinnedMetaId (dropping missing).
pub fn find_all(
    conn: &Connection,
    meta_id: Option<i64>,
    pinned_meta_id: Option<i64>,
) -> rusqlite::Result<Value> {
    let mut clauses: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    if let Some(m) = meta_id {
        clauses.push("metaId = ?".into());
        params.push(SqlValue::Integer(m));
    }
    if let Some(p) = pinned_meta_id {
        clauses.push("pinnedMetaId = ?".into());
        params.push(SqlValue::Integer(p));
    }
    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {} ", clauses.join(" AND "))
    };
    let sql = format!("SELECT {RETURNING} FROM pinnedMetas {where_sql}ORDER BY \"order\" ASC");

    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), row_to_json)?
        .collect::<rusqlite::Result<_>>()?;

    // Attach meta keyed by pinnedMetaId; drop rows whose meta is missing.
    let ids: Vec<i64> = rows
        .iter()
        .filter_map(|r| r.get("pinnedMetaId").and_then(Value::as_i64))
        .collect();
    let mut distinct = ids.clone();
    distinct.sort_unstable();
    distinct.dedup();
    let meta_map = meta::fetch_by_ids(conn, &distinct)?;

    let mut out = Vec::new();
    for row in rows {
        let pid = row.get("pinnedMetaId").and_then(Value::as_i64);
        let meta_val = pid.and_then(|p| meta_map.get(&p)).cloned();
        if let Some(mv) = meta_val {
            if let Value::Object(mut obj) = row {
                obj.insert("meta".into(), mv);
                out.push(Value::Object(obj));
            }
        }
    }
    Ok(Value::Array(out))
}

/// `update`: set the present columns on the row with the composite key.
pub fn update(
    conn: &Connection,
    meta_id: i64,
    pinned_meta_id: i64,
    data: &Map<String, Value>,
) -> rusqlite::Result<()> {
    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for col in SETTABLE {
        if let Some(value) = data.get(*col) {
            sets.push(format!("\"{col}\" = ?"));
            params.push(to_sql(value));
        }
    }
    if sets.is_empty() {
        return Ok(());
    }
    params.push(SqlValue::Integer(meta_id));
    params.push(SqlValue::Integer(pinned_meta_id));
    let sql = format!(
        "UPDATE pinnedMetas SET {} WHERE metaId = ? AND pinnedMetaId = ?",
        sets.join(", ")
    );
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}

/// `delete(pinnedMetaId, metaId)`: remove the row with the composite key.
pub fn delete(conn: &Connection, pinned_meta_id: i64, meta_id: i64) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM pinnedMetas WHERE pinnedMetaId = ?1 AND metaId = ?2",
        [pinned_meta_id, meta_id],
    )?;
    Ok(())
}

/// `deleteByMetaId(metaId)`: remove every row in which this meta appears, as the
/// owner (`metaId`) or as the pinned target (`pinnedMetaId`) — drizzle
/// `delete(pinnedMetas).where(or(eq(metaId), eq(pinnedMetaId)))`.
pub fn delete_by_meta_id(conn: &Connection, meta_id: i64) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM pinnedMetas WHERE metaId = ?1 OR pinnedMetaId = ?1",
        [meta_id],
    )?;
    Ok(())
}
