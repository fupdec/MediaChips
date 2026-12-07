//! `faceEnrollments` table (`api/db/repositories/faceEnrollments.ts`).

use rusqlite::types::Value as SqlValue;
use rusqlite::{params, Connection};
use serde_json::{Map, Value};

use crate::repositories::faces::sql_to_json;

const COLUMNS: [&str; 7] = ["id", "tagId", "metaId", "source", "sourcePath", "embedding", "createdAt"];

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut m = Map::new();
    for (i, c) in COLUMNS.iter().enumerate() {
        m.insert((*c).to_string(), sql_to_json(row.get::<_, SqlValue>(i)?));
    }
    Ok(Value::Object(m))
}

/// `create({tagId, metaId, source, sourcePath, embedding})`.
pub fn create(
    conn: &Connection,
    tag_id: i64,
    meta_id: i64,
    source: &str,
    source_path: Option<&str>,
    embedding: &str,
) -> rusqlite::Result<()> {
    let source = if source.is_empty() { "tagImage" } else { source };
    let embedding = if embedding.is_empty() { "[]" } else { embedding };
    let created_at = crate::timestamps::now_iso(conn)?;
    conn.execute(
        "INSERT INTO \"faceEnrollments\" (\"tagId\", \"metaId\", \"source\", \"sourcePath\", \"embedding\", \"createdAt\") VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![tag_id, meta_id, source, source_path, embedding, created_at],
    )?;
    Ok(())
}

pub fn find_by_meta_id(conn: &Connection, meta_id: i64) -> rusqlite::Result<Vec<Value>> {
    let cols: Vec<String> = COLUMNS.iter().map(|c| format!("\"{c}\"")).collect();
    let mut stmt = conn.prepare(&format!(
        "SELECT {} FROM \"faceEnrollments\" WHERE \"metaId\" = ?1",
        cols.join(", ")
    ))?;
    let rows = stmt.query_map([meta_id], row_to_json)?;
    rows.collect()
}

pub fn count_by_meta_id(conn: &Connection, meta_id: i64) -> rusqlite::Result<i64> {
    conn.query_row("SELECT count(*) FROM \"faceEnrollments\" WHERE \"metaId\" = ?1", [meta_id], |r| r.get(0))
}

pub fn count_distinct_tags_by_meta_id(conn: &Connection, meta_id: i64) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT count(*) FROM (SELECT DISTINCT \"tagId\" FROM \"faceEnrollments\" WHERE \"metaId\" = ?1)",
        [meta_id],
        |r| r.get(0),
    )
}

pub fn delete_all(conn: &Connection) -> rusqlite::Result<usize> {
    conn.execute("DELETE FROM \"faceEnrollments\"", [])
}

pub fn find_by_tag_id(conn: &Connection, tag_id: i64) -> rusqlite::Result<Vec<Value>> {
    let cols: Vec<String> = COLUMNS.iter().map(|c| format!("\"{c}\"")).collect();
    let mut stmt = conn.prepare(&format!(
        "SELECT {} FROM \"faceEnrollments\" WHERE \"tagId\" = ?1",
        cols.join(", ")
    ))?;
    let rows = stmt.query_map([tag_id], row_to_json)?;
    rows.collect()
}

pub fn delete_by_tag_id(conn: &Connection, tag_id: i64) -> rusqlite::Result<usize> {
    conn.execute("DELETE FROM \"faceEnrollments\" WHERE \"tagId\" = ?1", [tag_id])
}
