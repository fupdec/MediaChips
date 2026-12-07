//! `tagsInFilterRows` join table repository — a faithful port of
//! `api/db/repositories/tagsInFilterRows.ts`.
//!
//! Triple composite primary key (tagId, rowId, metaId). The TagsInFilterRow
//! controller only exposes `findByRowId` (raw rows, no embed); the other repo
//! methods will be added when FilterRow / SavedFilter are ported.

use rusqlite::Connection;
use serde_json::{Map, Value};

const COLS: &str = "tagId, rowId, metaId";

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    obj.insert("tagId".into(), int_or_null(row, 0)?);
    obj.insert("rowId".into(), int_or_null(row, 1)?);
    obj.insert("metaId".into(), int_or_null(row, 2)?);
    Ok(Value::Object(obj))
}

fn int_or_null(row: &rusqlite::Row, idx: usize) -> rusqlite::Result<Value> {
    Ok(match row.get::<_, Option<i64>>(idx)? {
        Some(n) => Value::from(n),
        None => Value::Null,
    })
}

/// `findByRowId`: all rows for a filter row, in rowid (insertion) order.
pub fn find_by_row_id(conn: &Connection, row_id: i64) -> rusqlite::Result<Value> {
    let sql = format!("SELECT {COLS} FROM tagsInFilterRows WHERE rowId = ?1");
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map([row_id], row_to_json)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Value::Array(rows))
}

/// `findByRowIds`: raw rows for the given filter-row ids (`inArray(rowId, ids)`),
/// in table scan (rowid) order. Returned as `(rowId, tagId)` pairs — the only
/// fields `normalizeFilterRow` reads. Empty input -> empty.
pub fn find_by_row_ids(conn: &Connection, row_ids: &[i64]) -> rusqlite::Result<Vec<(i64, i64)>> {
    if row_ids.is_empty() {
        return Ok(Vec::new());
    }
    let ph = vec!["?"; row_ids.len()].join(", ");
    let sql = format!("SELECT rowId, tagId FROM tagsInFilterRows WHERE rowId IN ({ph})");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(row_ids.iter()), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// `deleteByRowId`.
pub fn delete_by_row_id(conn: &Connection, row_id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM tagsInFilterRows WHERE rowId = ?1", [row_id])?;
    Ok(())
}

/// `findOrCreate(tagId, rowId, metaId)`: existing -> that row; else insert ON
/// CONFLICT DO NOTHING and return it; on a raced empty insert, re-select.
pub fn find_or_create(
    conn: &Connection,
    tag_id: i64,
    row_id: i64,
    meta_id: i64,
) -> rusqlite::Result<Value> {
    if let Some(row) = select_one(conn, tag_id, row_id, meta_id)? {
        return Ok(row);
    }
    let sql = format!(
        "INSERT INTO tagsInFilterRows (tagId, rowId, metaId) VALUES (?1, ?2, ?3) \
         ON CONFLICT DO NOTHING RETURNING {COLS}"
    );
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([tag_id, row_id, meta_id], row_to_json) {
        Ok(row) => Ok(row),
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            drop(stmt);
            Ok(select_one(conn, tag_id, row_id, meta_id)?.unwrap_or(Value::Null))
        }
        Err(e) => Err(e),
    }
}

fn select_one(
    conn: &Connection,
    tag_id: i64,
    row_id: i64,
    meta_id: i64,
) -> rusqlite::Result<Option<Value>> {
    let sql = format!(
        "SELECT {COLS} FROM tagsInFilterRows WHERE tagId = ?1 AND rowId = ?2 AND metaId = ?3"
    );
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([tag_id, row_id, meta_id], row_to_json) {
        Ok(v) => Ok(Some(v)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e),
    }
}
