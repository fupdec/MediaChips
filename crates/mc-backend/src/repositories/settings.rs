//! `settings` table repository — a faithful port of
//! `api/db/repositories/settings.ts`.
//!
//! The table is `{ id INTEGER PK autoincrement, option TEXT unique, value TEXT,
//! createdAt TEXT notNull, updatedAt TEXT notNull }`. Rows serialize in schema
//! (column) order; `value` is nullable TEXT (null or string), `id` an integer,
//! the timestamps non-null strings.

use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::timestamps::now_iso;

/// Columns in schema order — drives SELECT and row serialization.
const COLUMNS: &[&str] = &["id", "option", "value", "createdAt", "updatedAt"];

fn select_list() -> String {
    COLUMNS
        .iter()
        .map(|n| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    // id INTEGER
    obj.insert(
        "id".into(),
        match row.get::<_, Option<i64>>(0)? {
            Some(n) => Value::from(n),
            None => Value::Null,
        },
    );
    // option TEXT (unique, nullable in schema)
    obj.insert(
        "option".into(),
        match row.get::<_, Option<String>>(1)? {
            Some(s) => Value::String(s),
            None => Value::Null,
        },
    );
    // value TEXT nullable
    obj.insert(
        "value".into(),
        match row.get::<_, Option<String>>(2)? {
            Some(s) => Value::String(s),
            None => Value::Null,
        },
    );
    // createdAt TEXT notNull
    obj.insert(
        "createdAt".into(),
        match row.get::<_, Option<String>>(3)? {
            Some(s) => Value::String(s),
            None => Value::Null,
        },
    );
    // updatedAt TEXT notNull
    obj.insert(
        "updatedAt".into(),
        match row.get::<_, Option<String>>(4)? {
            Some(s) => Value::String(s),
            None => Value::Null,
        },
    );
    Ok(Value::Object(obj))
}

/// `findAll()`: `db.select().from(settings).all()` — all rows in rowid order.
pub fn find_all(conn: &Connection) -> rusqlite::Result<Vec<Value>> {
    let sql = format!("SELECT {} FROM settings", select_list());
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], row_to_json)?;
    rows.collect()
}

/// `findByOption(option)`: the row for `option` or `null`.
pub fn find_by_option(conn: &Connection, option: &str) -> rusqlite::Result<Value> {
    let sql = format!("SELECT {} FROM settings WHERE option = ?1", select_list());
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([option], row_to_json) {
        Ok(v) => Ok(v),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(Value::Null),
        Err(e) => Err(e),
    }
}

/// `upsertByOption(option, value)`: UPDATE when the option exists, else INSERT.
/// `serializedValue = value == null ? null : String(value)`; both timestamps use
/// a single `nowIso()` on insert, only `updatedAt` on update.
pub fn upsert_by_option(
    conn: &Connection,
    option: &str,
    serialized_value: Option<&str>,
) -> rusqlite::Result<bool> {
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM settings WHERE option = ?1",
            [option],
            |r| r.get(0),
        )
        .ok();
    let timestamp = now_iso(conn)?;
    if existing.is_some() {
        conn.execute(
            "UPDATE settings SET value = ?1, updatedAt = ?2 WHERE option = ?3",
            rusqlite::params![serialized_value, timestamp, option],
        )?;
        Ok(false)
    } else {
        conn.execute(
            "INSERT INTO settings (option, value, createdAt, updatedAt) \
             VALUES (?1, ?2, ?3, ?3)",
            rusqlite::params![option, serialized_value, timestamp],
        )?;
        Ok(true)
    }
}
