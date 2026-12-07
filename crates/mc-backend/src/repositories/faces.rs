//! `faces` table (`api/db/repositories/faces.ts`).
//!
//! Rows are returned as JSON objects in drizzle's select column order, with
//! values typed like better-sqlite3 hands them back (INTEGER → integer, REAL →
//! f64, TEXT → string, NULL → null).

use rusqlite::types::Value as SqlValue;
use rusqlite::{params, Connection};
use serde_json::{Map, Value};

const COLUMNS: [&str; 14] = [
    "id", "mediaId", "timestamp", "score", "x", "y", "width", "height", "cropPath", "embedding",
    "tagId", "matchScore", "matchStatus", "createdAt",
];

fn select_sql(where_clause: &str) -> String {
    let cols: Vec<String> = COLUMNS.iter().map(|c| format!("\"{c}\"")).collect();
    format!("SELECT {} FROM faces {where_clause}", cols.join(", "))
}

pub(crate) fn sql_to_json(v: SqlValue) -> Value {
    match v {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(i) => Value::from(i),
        SqlValue::Real(f) => serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null),
        SqlValue::Text(s) => Value::String(s),
        SqlValue::Blob(_) => Value::Null,
    }
}

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut m = Map::new();
    for (i, c) in COLUMNS.iter().enumerate() {
        m.insert((*c).to_string(), sql_to_json(row.get::<_, SqlValue>(i)?));
    }
    Ok(Value::Object(m))
}

pub fn find_by_id(conn: &Connection, id: i64) -> rusqlite::Result<Option<Value>> {
    let mut stmt = conn.prepare(&select_sql("WHERE \"id\" = ?1"))?;
    let mut rows = stmt.query_map([id], row_to_json)?;
    rows.next().transpose()
}

pub fn find_by_media_id(conn: &Connection, media_id: i64) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = conn.prepare(&select_sql("WHERE \"mediaId\" = ?1"))?;
    let rows = stmt.query_map([media_id], row_to_json)?;
    rows.collect()
}

fn count(conn: &Connection, sql: &str) -> rusqlite::Result<i64> {
    conn.query_row(sql, [], |r| r.get::<_, i64>(0))
}

pub fn count_all(conn: &Connection) -> rusqlite::Result<i64> {
    count(conn, "SELECT count(*) FROM faces")
}

pub fn count_matched(conn: &Connection) -> rusqlite::Result<i64> {
    count(conn, "SELECT count(*) FROM faces WHERE \"tagId\" IS NOT NULL")
}

pub fn count_distinct_media_ids(conn: &Connection) -> rusqlite::Result<i64> {
    count(conn, "SELECT count(distinct \"mediaId\") FROM faces")
}

/// `findDistinctMediaIds()`: `SELECT DISTINCT mediaId`, `Number` + finite filter.
pub fn find_distinct_media_ids(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare("SELECT DISTINCT \"mediaId\" FROM faces")?;
    let rows = stmt.query_map([], |r| r.get::<_, SqlValue>(0))?;
    let mut out = Vec::new();
    for v in rows {
        match v? {
            SqlValue::Integer(i) => out.push(i),
            SqlValue::Real(f) if f.is_finite() => out.push(f as i64),
            _ => {}
        }
    }
    Ok(out)
}

/// `updateMatch(id, {tagId, matchScore, matchStatus})` (each `?? null`).
pub fn update_match(
    conn: &Connection,
    id: i64,
    tag_id: Option<i64>,
    match_score: Option<f64>,
    match_status: Option<&str>,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE faces SET \"tagId\" = ?1, \"matchScore\" = ?2, \"matchStatus\" = ?3 WHERE \"id\" = ?4",
        params![tag_id, match_score, match_status, id],
    )?;
    Ok(())
}

pub fn clear_all_matches(conn: &Connection) -> rusqlite::Result<usize> {
    conn.execute("UPDATE faces SET \"tagId\" = NULL, \"matchScore\" = NULL, \"matchStatus\" = NULL", [])
}

pub fn update_crop_path(conn: &Connection, id: i64, crop_path: Option<&str>) -> rusqlite::Result<()> {
    conn.execute("UPDATE faces SET \"cropPath\" = ?1 WHERE \"id\" = ?2", params![crop_path, id])?;
    Ok(())
}

pub fn clear_crop_paths_except_media_id(conn: &Connection, media_id: i64) -> rusqlite::Result<usize> {
    conn.execute("UPDATE faces SET \"cropPath\" = NULL WHERE \"mediaId\" <> ?1", [media_id])
}

/// `deleteByMediaId(mediaId)`: `DELETE FROM faces WHERE mediaId = ?`, returning
/// the number of rows removed.
pub fn delete_by_media_id(conn: &Connection, media_id: i64) -> rusqlite::Result<usize> {
    conn.execute("DELETE FROM faces WHERE \"mediaId\" = ?1", [media_id])
}

pub fn clear_all_crop_paths(conn: &Connection) -> rusqlite::Result<usize> {
    conn.execute("UPDATE faces SET \"cropPath\" = NULL", [])
}

/// One row for `bulkCreate` (`mapDetectionsToPersistedFaceRows`).
pub struct FaceInsert {
    pub media_id: i64,
    pub timestamp: Option<String>,
    pub score: f64,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub crop_path: Option<String>,
    pub embedding: Option<String>,
}

/// `bulkCreate(items)`: one shared `createdAt`, tag/match columns null.
pub fn bulk_create(conn: &Connection, items: &[FaceInsert]) -> rusqlite::Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let created_at = crate::timestamps::now_iso(conn)?;
    let mut stmt = conn.prepare(
        "INSERT INTO faces (\"mediaId\", \"timestamp\", \"score\", \"x\", \"y\", \"width\", \"height\", \"cropPath\", \"embedding\", \"tagId\", \"matchScore\", \"matchStatus\", \"createdAt\") \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, NULL, NULL, ?10)",
    )?;
    for it in items {
        stmt.execute(params![
            it.media_id,
            it.timestamp,
            it.score,
            it.x,
            it.y,
            it.width,
            it.height,
            it.crop_path,
            it.embedding,
            created_at
        ])?;
    }
    Ok(())
}
