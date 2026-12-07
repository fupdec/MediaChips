//! `metaSettings` table repository — a faithful port of
//! `api/db/repositories/metaSettings.ts`.
//!
//! The table is keyed by `metaId` and has no timestamps. Rows carry 14
//! boolean-mode columns (serialized as JSON booleans: 1 -> true, other present
//! values -> false, NULL -> null, matching drizzle), one REAL column
//! (`imageAspectRatio`, emitted as an integer when integral so `1.0` prints as
//! `1`), integer columns, and text columns — all in schema/column order.

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{Map, Value};

#[derive(Clone, Copy)]
enum Kind {
    Int,
    Bool,
    Real,
    Text,
}
use Kind::*;

/// (column, kind) in schema order — drives both SELECT and row serialization.
const COLUMNS: &[(&str, Kind)] = &[
    ("metaId", Int),
    ("synonyms", Bool),
    ("hidden", Bool),
    ("nested", Bool),
    ("marks", Bool),
    ("bookmark", Bool),
    ("parser", Bool),
    ("country", Bool),
    ("career", Bool),
    ("scraper", Bool),
    ("rating", Bool),
    ("favorite", Bool),
    ("chipOutlined", Bool),
    ("chipLabel", Bool),
    ("color", Bool),
    ("imageAspectRatio", Real),
    ("isLink", Bool),
    ("ratingIcon", Text),
    ("ratingIconEmpty", Text),
    ("ratingIconHalf", Text),
    ("ratingMax", Int),
    ("ratingColor", Text),
    ("ratingHalf", Bool),
    ("sortBy", Text),
    ("sortDir", Text),
];

fn select_list() -> String {
    COLUMNS
        .iter()
        .map(|(n, _)| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

fn row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    for (idx, (name, kind)) in COLUMNS.iter().enumerate() {
        let v = match kind {
            Int => super::sqlval::raw_value(row, idx)?,
            // drizzle boolean mode: NULL passes through as null; a present value
            // maps via Number(value) === 1 (1 -> true, anything else -> false).
            Bool => super::sqlval::raw_bool(row, idx)?,
            Real => super::sqlval::raw_value(row, idx)?,
            Text => super::sqlval::raw_value(row, idx)?,
        };
        obj.insert((*name).to_string(), v);
    }
    Ok(Value::Object(obj))
}

/// Bind a validated JSON value: boolean -> 0/1, integral number -> INTEGER,
/// other number -> REAL, string -> TEXT, null -> NULL.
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

fn is_known_column(key: &str) -> bool {
    COLUMNS.iter().any(|(n, _)| *n == key)
}

/// JS truthiness, used for drizzle boolean-mode encoding of unvalidated values:
/// false/0/""/null/NaN are falsy, everything else (including arrays/objects and
/// non-empty strings) is truthy.
fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// Encode an INSERT value for a `metaSettings` column during `meta.create`,
/// where the nested `metaSetting` object is unvalidated. Boolean-mode columns
/// follow drizzle's customType: NULL short-circuits to SQL NULL, otherwise
/// `value ? 1 : 0` using JS truthiness. Non-boolean columns bind generically.
fn encode_write(kind: Kind, v: &Value) -> SqlValue {
    match kind {
        Bool => match v {
            Value::Null => SqlValue::Null,
            _ => SqlValue::Integer(if js_truthy(v) { 1 } else { 0 }),
        },
        _ => to_sql(v),
    }
}

/// drizzle `metaSettings` schema static column defaults (`api/db/schema/
/// metaSettings.ts`). On an INSERT, drizzle inlines these for any defaulted
/// column absent from the `.values({...})` object — it does NOT rely on the SQL
/// table's own DEFAULT, which can drift (e.g. `parser`, whose SQL default is `0`
/// while the drizzle schema default is `true`). So `insert_from_meta_create`
/// must inject these to stay byte-for-byte with the Node repo. Every column has
/// a default, so an omitted setting is never left to SQL.
fn drizzle_default(name: &str) -> SqlValue {
    let b = |v: bool| SqlValue::Integer(if v { 1 } else { 0 });
    let t = |s: &str| SqlValue::Text(s.to_string());
    match name {
        "synonyms" | "hidden" | "nested" | "marks" | "bookmark" | "country" | "career"
        | "scraper" | "rating" | "chipOutlined" | "chipLabel" | "color" | "isLink"
        | "ratingHalf" => b(false),
        "parser" | "favorite" => b(true),
        "imageAspectRatio" => SqlValue::Integer(1),
        "ratingIcon" => t("star"),
        "ratingIconEmpty" => t("star-outline"),
        "ratingIconHalf" => t("star-half-full"),
        "ratingMax" => SqlValue::Integer(5),
        "ratingColor" => t("#ffab00"),
        "sortBy" => t("createdAt"),
        "sortDir" => t("asc"),
        _ => SqlValue::Null,
    }
}

/// Insert the nested `metaSetting` object supplied to `meta.create`:
/// `insert(metaSettings).values({ metaId: row.id, ...pickMetaSettingFields(metaSetting) })`.
/// `pickMetaSettingFields` keeps only the known setting columns (every column
/// except `metaId`); absent columns get their drizzle static default (inlined by
/// drizzle on insert).
pub fn insert_from_meta_create(
    conn: &Connection,
    meta_id: i64,
    src: &Map<String, Value>,
) -> rusqlite::Result<()> {
    let mut cols: Vec<&str> = vec!["metaId"];
    let mut params: Vec<SqlValue> = vec![SqlValue::Integer(meta_id)];
    for (name, kind) in COLUMNS.iter() {
        if *name == "metaId" {
            continue;
        }
        if let Some(v) = src.get(*name) {
            cols.push(name);
            params.push(encode_write(*kind, v));
        } else {
            // drizzle inlines its static default for an omitted defaulted column.
            cols.push(name);
            params.push(drizzle_default(name));
        }
    }
    let quoted: Vec<String> = cols.iter().map(|c| format!("\"{c}\"")).collect();
    let placeholders: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
    let sql = format!(
        "INSERT INTO metaSettings ({}) VALUES ({})",
        quoted.join(", "),
        placeholders.join(", ")
    );
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}

/// `findByMetaId`: the row for `metaId` or `null`.
pub fn find_by_meta_id(conn: &Connection, meta_id: i64) -> rusqlite::Result<Value> {
    let sql = format!(
        "SELECT {} FROM metaSettings WHERE metaId = ?1",
        select_list()
    );
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([meta_id], row_to_json) {
        Ok(v) => Ok(v),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(Value::Null),
        Err(e) => Err(e),
    }
}

/// `updateByMetaId`: set the present known columns (drizzle `.set(data)` ignores
/// unknown keys). metaSettings has no updatedAt.
pub fn update_by_meta_id(
    conn: &Connection,
    meta_id: i64,
    data: &Map<String, Value>,
) -> rusqlite::Result<()> {
    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for (key, value) in data.iter() {
        if !is_known_column(key) {
            continue;
        }
        sets.push(format!("\"{key}\" = ?"));
        params.push(to_sql(value));
    }
    // drizzle `.set({})` would throw; with no known columns we no-op.
    if sets.is_empty() {
        return Ok(());
    }
    params.push(SqlValue::Integer(meta_id));
    let sql = format!(
        "UPDATE metaSettings SET {} WHERE metaId = ?",
        sets.join(", ")
    );
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}
