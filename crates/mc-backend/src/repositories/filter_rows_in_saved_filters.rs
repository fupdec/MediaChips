//! `filterRowsInSavedFilters` join table repository — a faithful port of
//! `api/db/repositories/filterRowsInSavedFilters.ts`.
//!
//! Composite primary key (filterId, rowId). The FilterRowsInSavedFilter
//! controller only exposes `findByFilterId`, which returns one entry per linked
//! filter row — `{ filterId, rowId, filterRow }` — ordered by the filter row's
//! `order` then `id`, with `filterRow` the full row. Orphan links (no filterRow)
//! are dropped, since the result maps over the fetched rows.

use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::repositories::filter_rows;

/// `findOrCreate(filterId, rowId)`: insert the link if absent (Node does a plain
/// insert guarded by an existence check). Return value is unused by callers.
pub fn find_or_create(conn: &Connection, filter_id: i64, row_id: i64) -> rusqlite::Result<()> {
    let exists: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM filterRowsInSavedFilters WHERE filterId = ?1 AND rowId = ?2",
            [filter_id, row_id],
            |r| r.get(0),
        )
        .ok();
    if exists.is_none() {
        conn.execute(
            "INSERT INTO filterRowsInSavedFilters (filterId, rowId) VALUES (?1, ?2)",
            [filter_id, row_id],
        )?;
    }
    Ok(())
}

/// `findByFilterIds`: raw link rows `{ filterId, rowId }` for the given saved
/// filter ids (`inArray(filterId, filterIds)`), in table scan order. Returned as
/// `(filterId, rowId)` pairs; the caller re-sorts the final per-filter lists by
/// (order, id), so link order is not observable. Empty input -> empty.
pub fn find_by_filter_ids(conn: &Connection, filter_ids: &[i64]) -> rusqlite::Result<Vec<(i64, i64)>> {
    if filter_ids.is_empty() {
        return Ok(Vec::new());
    }
    let ph = vec!["?"; filter_ids.len()].join(", ");
    let sql = format!(
        "SELECT filterId, rowId FROM filterRowsInSavedFilters WHERE filterId IN ({ph})"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(filter_ids.iter()), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// `findByFilterId`: linked filter rows for a saved filter, each wrapped as
/// `{ filterId, rowId, filterRow }`.
pub fn find_by_filter_id(conn: &Connection, filter_id: i64) -> rusqlite::Result<Value> {
    // Links for this filter (every link's filterId equals filter_id).
    let row_ids: Vec<i64> = {
        let mut stmt =
            conn.prepare("SELECT rowId FROM filterRowsInSavedFilters WHERE filterId = ?1")?;
        let ids = stmt
            .query_map([filter_id], |r| r.get::<_, i64>(0))?
            .collect::<rusqlite::Result<_>>()?;
        ids
    };
    if row_ids.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }

    let rows = filter_rows::fetch_ordered_by_ids(conn, &row_ids)?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let row_id = row.get("id").and_then(Value::as_i64);
        let mut obj = Map::new();
        obj.insert("filterId".into(), Value::from(filter_id));
        obj.insert(
            "rowId".into(),
            row_id.map(Value::from).unwrap_or(Value::Null),
        );
        obj.insert("filterRow".into(), row);
        out.push(Value::Object(obj));
    }
    Ok(Value::Array(out))
}
