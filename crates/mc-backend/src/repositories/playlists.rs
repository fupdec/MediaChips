//! `playlists` table repository — a faithful port of the CRUD subset of
//! `api/db/repositories/playlists.ts` (create, findAll, updateById). The
//! bulkCreate / findByOldId / deleteById helpers and the trash cascade are not
//! ported yet (their controller endpoints depend on the entity-trash service).

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::timestamps::now_iso;

#[derive(Clone, Copy)]
enum Kind {
    Int,
    Bool,
    Text,
}
use Kind::*;

/// Columns in drizzle schema-declaration order (drives JSON key order).
const COLUMNS: &[(&str, Kind)] = &[
    ("id", Int),
    ("name", Text),
    ("favorite", Bool),
    ("oldId", Text),
    ("deletedAt", Text),
    ("createdAt", Text),
    ("updatedAt", Text),
];

/// Real columns `updateById` may set (drizzle ignores keys that are not columns;
/// `updatedAt` is always overwritten, so it is excluded here).
const UPDATE_COLUMNS: &[&str] = &["name", "favorite", "oldId", "deletedAt", "createdAt", "id"];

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
            // drizzle boolean mode: NULL -> null; 1 -> true; anything else -> false.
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

fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        other => other.to_string(),
    }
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

fn get<'a>(p: &'a Map<String, Value>, k: &str) -> Option<&'a Value> {
    p.get(k).filter(|v| !v.is_null())
}

/// `create`: insert name/favorite/oldId/createdAt/updatedAt with the repo's
/// coercions, returning the row.
pub fn create(conn: &Connection, data: &Map<String, Value>) -> rusqlite::Result<Value> {
    let ts = now_iso(conn)?;
    // name: data.name ?? null
    let name = match data.get("name") {
        Some(v) if !v.is_null() => SqlValue::Text(js_string(v)),
        _ => SqlValue::Null,
    };
    // favorite: data.favorite ?? false
    let favorite = match data.get("favorite") {
        Some(Value::Bool(b)) => SqlValue::Integer(if *b { 1 } else { 0 }),
        Some(v) if !v.is_null() => bind(v),
        _ => SqlValue::Integer(0),
    };
    // oldId: data.oldId == null ? null : String(oldId)
    let old_id = match get(data, "oldId") {
        Some(v) => SqlValue::Text(js_string(v)),
        None => SqlValue::Null,
    };
    // createdAt / updatedAt: data.X ?? nowIso()
    let created_at = match get(data, "createdAt") {
        Some(v) => bind(v),
        None => SqlValue::Text(ts.clone()),
    };
    let updated_at = match get(data, "updatedAt") {
        Some(v) => bind(v),
        None => SqlValue::Text(ts.clone()),
    };

    let sql = format!(
        "INSERT INTO playlists (name, favorite, oldId, createdAt, updatedAt) \
         VALUES (?,?,?,?,?) RETURNING {}",
        select_list()
    );
    let params = [name, favorite, old_id, created_at, updated_at];
    let mut stmt = conn.prepare(&sql)?;
    stmt.query_row(rusqlite::params_from_iter(params.iter()), row_to_json)
}

/// `findAll`: non-deleted rows ordered by name ASC (SQLite sorts NULL first).
pub fn find_all(conn: &Connection) -> rusqlite::Result<Value> {
    let sql = format!(
        "SELECT {} FROM playlists WHERE (deletedAt IS NULL OR deletedAt = '') \
         ORDER BY name ASC",
        select_list()
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Value> = stmt
        .query_map([], row_to_json)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Value::Array(rows))
}

/// `getManualPlaylistsSummary(db)` (`api/services/playlistSummary.ts`): the slim
/// card payload — `{ id, name, count, previewIds }` per playlist, with up to 4
/// preview media ids ordered by `order ASC, mediaId ASC`. Playlists come from
/// `findAll` (name ASC); an empty catalog returns `[]`.
pub fn summary(conn: &Connection) -> rusqlite::Result<Value> {
    let playlists = match find_all(conn)? {
        Value::Array(a) => a,
        _ => Vec::new(),
    };
    if playlists.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }

    // counts: playlistId -> COUNT(*)
    let mut counts: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT playlistId, COUNT(*) AS count FROM mediaInPlaylists GROUP BY playlistId",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<i64>>(1)?))
        })?;
        for row in rows {
            let (pid, count) = row?;
            if let Some(pid) = pid {
                counts.insert(pid, count.unwrap_or(0));
            }
        }
    }

    // previewRows: up to 4 ids per playlist, grouped in query order.
    let mut previews: std::collections::HashMap<i64, Vec<Value>> = std::collections::HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT playlistId, mediaId FROM ( \
               SELECT playlistId, mediaId, \
                 ROW_NUMBER() OVER ( \
                   PARTITION BY playlistId ORDER BY \"order\" ASC, mediaId ASC \
                 ) AS rn \
               FROM mediaInPlaylists \
             ) WHERE rn <= 4 ORDER BY playlistId ASC, rn ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<i64>>(1)?))
        })?;
        for row in rows {
            let (pid, mid) = row?;
            if let Some(pid) = pid {
                previews
                    .entry(pid)
                    .or_default()
                    .push(mid.map(Value::from).unwrap_or(Value::Null));
            }
        }
    }

    let out: Vec<Value> = playlists
        .into_iter()
        .map(|p| {
            let id = p.get("id").and_then(Value::as_i64).unwrap_or(0);
            let name = match p.get("name") {
                Some(Value::String(s)) => Value::String(s.clone()),
                _ => Value::String(String::new()),
            };
            let count = counts.get(&id).copied().unwrap_or(0);
            let preview = previews.remove(&id).unwrap_or_default();
            let mut obj = Map::new();
            obj.insert("id".into(), Value::from(id));
            obj.insert("name".into(), name);
            obj.insert("count".into(), Value::from(count));
            obj.insert("previewIds".into(), Value::Array(preview));
            Value::Object(obj)
        })
        .collect();
    Ok(Value::Array(out))
}

/// `updateById`: set the real columns present in `data` (unknown keys ignored,
/// matching drizzle) plus updatedAt = nowIso.
pub fn update_by_id(conn: &Connection, id: i64, data: &Map<String, Value>) -> rusqlite::Result<()> {
    let ts = now_iso(conn)?;
    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for c in UPDATE_COLUMNS {
        if let Some(v) = data.get(*c) {
            sets.push(format!("\"{c}\" = ?"));
            params.push(bind(v));
        }
    }
    sets.push("\"updatedAt\" = ?".into());
    params.push(SqlValue::Text(ts));
    params.push(SqlValue::Integer(id));
    let sql = format!("UPDATE playlists SET {} WHERE id = ?", sets.join(", "));
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
    Ok(())
}

/// `bulkCreate(items)` (api/db/repositories/playlists.ts): bulk insert
/// name/favorite/oldId/createdAt/updatedAt with the repo's coercions
/// (`favorite ?? false`, `oldId == null ? null : String`, `createdAt/updatedAt
/// ?? nowIso`), one shared timestamp. `void` in Node.
pub fn bulk_create(conn: &Connection, items: &[Map<String, Value>]) -> rusqlite::Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let ts = now_iso(conn)?;
    let sql = "INSERT INTO playlists (name, favorite, oldId, createdAt, updatedAt) \
               VALUES (?1, ?2, ?3, ?4, ?5)";
    let mut stmt = conn.prepare(sql)?;
    for data in items {
        // name: data.name ?? null
        let name = match data.get("name") {
            Some(v) if !v.is_null() => SqlValue::Text(js_string(v)),
            _ => SqlValue::Null,
        };
        // favorite: data.favorite ?? false (drizzle boolean mode value ? 1 : 0)
        let favorite = match data.get("favorite") {
            Some(Value::Bool(b)) => SqlValue::Integer(if *b { 1 } else { 0 }),
            Some(v) if !v.is_null() => bind(v),
            _ => SqlValue::Integer(0),
        };
        // oldId: == null ? null : String(oldId)
        let old_id = match get(data, "oldId") {
            Some(v) => SqlValue::Text(js_string(v)),
            None => SqlValue::Null,
        };
        let created_at = match get(data, "createdAt") {
            Some(v) => bind(v),
            None => SqlValue::Text(ts.clone()),
        };
        let updated_at = match get(data, "updatedAt") {
            Some(v) => bind(v),
            None => SqlValue::Text(ts.clone()),
        };
        stmt.execute(rusqlite::params![name, favorite, old_id, created_at, updated_at])?;
    }
    Ok(())
}

/// `findByOldId(oldId)`: `WHERE oldId = String(oldId ?? '')`, first row or null.
pub fn find_by_old_id(conn: &Connection, old_id: &Value) -> rusqlite::Result<Value> {
    let key = match old_id {
        Value::Null => String::new(),
        other => js_string(other),
    };
    let sql = format!("SELECT {} FROM playlists WHERE oldId = ?1", select_list());
    let mut stmt = conn.prepare(&sql)?;
    match stmt.query_row([key], row_to_json) {
        Ok(v) => Ok(v),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(Value::Null),
        Err(e) => Err(e),
    }
}
