//! Port of `api/db/changeHistory.ts` + `api/services/changeHistory.ts`.
//!
//! Field-level audit trail: TEMP triggers (installed per read-write connection by
//! [`install_change_history`]) write one `changeHistory` row per changed field of
//! media/tags/marks and per added/removed/changed relation row. Rows written inside
//! [`with_change_operation`] share one operation id + source; others get a random
//! id and source `system`. The routes list operations, show their fields and
//! restore them (all, or one field) when nothing changed them since.

use std::cell::RefCell;
use std::collections::HashSet;

use rusqlite::functions::FunctionFlags;
use rusqlite::types::{Value as SqlValue, ValueRef};
use rusqlite::{params_from_iter, Connection, OptionalExtension};
use serde_json::{json, Map, Value};

use crate::timestamps::now_iso;

pub const HISTORY_TABLE_SQL: &str = "CREATE TABLE IF NOT EXISTS changeHistory (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  operationId TEXT NOT NULL,
  source TEXT NOT NULL,
  occurredAt TEXT NOT NULL,
  entityType TEXT NOT NULL,
  entityId INTEGER NOT NULL,
  field TEXT NOT NULL,
  beforeValue TEXT NOT NULL,
  afterValue TEXT NOT NULL,
  restoredAt TEXT
)";

pub const MEDIA_FIELDS: &[&str] = &["name", "rating", "favorite", "bookmark", "views", "mediaCreatedAt", "mediaTypeId"];
pub const TAG_FIELDS: &[&str] =
    &["name", "synonyms", "rating", "favorite", "bookmark", "country", "color", "views", "metaId", "parentTagId"];
pub const MARK_FIELDS: &[&str] = &["type", "text", "time", "end", "tagId", "mediaId", "icon", "deletedAt"];

fn fields_for(entity: &str) -> &'static [&'static str] {
    match entity {
        "media" => MEDIA_FIELDS,
        "tag" => TAG_FIELDS,
        _ => MARK_FIELDS,
    }
}

fn table_for(entity: &str) -> &'static str {
    match entity {
        "media" => "media",
        "tag" => "tags",
        _ => "marks",
    }
}

fn owner_for(entity: &str) -> &'static str {
    if entity == "media" { "mediaId" } else { "tagId" }
}

// ------------------------------------------------------------ operation context

thread_local! {
    /// `AsyncLocalStorage<ChangeOperation>`: the SQL work of one operation runs
    /// synchronously on one thread, so a thread-local scope is the equivalent.
    static OPERATION: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

pub(crate) fn random_uuid() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut bytes = [0u8; 16];
    for chunk in bytes.chunks_mut(8) {
        let mut h = RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        chunk.copy_from_slice(&h.finish().to_le_bytes());
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

/// `withChangeOperation(source, action)`: nested calls join the outer operation.
pub fn with_change_operation<T>(source: &str, action: impl FnOnce() -> T) -> T {
    if OPERATION.with(|o| o.borrow().is_some()) {
        return action();
    }
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            OPERATION.with(|o| *o.borrow_mut() = None);
            crate::services::change_history_retention::schedule_history_prune();
        }
    }
    OPERATION.with(|o| *o.borrow_mut() = Some((random_uuid(), source.to_string())));
    let _reset = Reset;
    action()
}

fn table_exists(conn: &Connection, name: &str) -> bool {
    conn.query_row("SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1", [name], |_| Ok(()))
        .optional()
        .ok()
        .flatten()
        .is_some()
}

fn columns_of(conn: &Connection, table: &str) -> rusqlite::Result<HashSet<String>> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info(\"{table}\")"))?;
    let cols = stmt.query_map([], |r| r.get::<_, String>(1))?.collect::<rusqlite::Result<HashSet<_>>>()?;
    Ok(cols)
}

fn insert_sql(entity: &str, id: &str, field: &str, before: &str, after: &str) -> String {
    format!(
        "INSERT INTO changeHistory (operationId, source, occurredAt, entityType, entityId, field, beforeValue, afterValue)
    VALUES (COALESCE(mc_history_operation(), lower(hex(randomblob(16)))), mc_history_source(),
      strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), '{entity}', {id}, {field}, {before}, {after});"
    )
}

/// `installChangeHistory(sqlite)`: TEMP triggers belong to this connection only, so
/// other tools can still open the file; audit rows commit/roll back with the write.
///
/// `db_path` is the library sqlite path used to schedule background journal pruning.
#[allow(dead_code)] // used by unit tests without a filesystem path
pub fn install_change_history(conn: &Connection) -> rusqlite::Result<()> {
    install_change_history_at(conn, None)
}

/// Like [`install_change_history`], also registering `db_path` for retention.
pub fn install_change_history_at(conn: &Connection, db_path: Option<&str>) -> rusqlite::Result<()> {
    if !table_exists(conn, "media") {
        return Ok(());
    }
    conn.execute_batch(HISTORY_TABLE_SQL)?;
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS change_history_operation_idx ON changeHistory(operationId, id);
    CREATE INDEX IF NOT EXISTS change_history_entity_idx ON changeHistory(entityType, entityId, id)",
    )?;
    if let Some(path) = db_path {
        crate::services::change_history_retention::register_journaled_path(path);
    }
    conn.create_scalar_function("mc_history_operation", 0, FunctionFlags::SQLITE_UTF8, |_| {
        Ok(OPERATION.with(|o| o.borrow().as_ref().map(|(id, _)| id.clone())))
    })?;
    conn.create_scalar_function("mc_history_source", 0, FunctionFlags::SQLITE_UTF8, |_| {
        Ok(OPERATION.with(|o| o.borrow().as_ref().map(|(_, s)| s.clone())).unwrap_or_else(|| "system".into()))
    })?;

    let mut sql = String::new();
    for entity in ["media", "tag", "mark"] {
        let table = table_for(entity);
        let fields = fields_for(entity);
        let columns = columns_of(conn, table)?;
        for field in fields {
            if !columns.contains(*field) {
                continue;
            }
            sql.push_str(&format!(
                "CREATE TEMP TRIGGER IF NOT EXISTS mc_history_{table}_{field}
        AFTER UPDATE OF \"{field}\" ON main.\"{table}\" WHEN OLD.\"{field}\" IS NOT NEW.\"{field}\" BEGIN
        {} END;\n",
                insert_sql(
                    entity,
                    "NEW.id",
                    &format!("'{field}'"),
                    &format!("json_quote(OLD.\"{field}\")"),
                    &format!("json_quote(NEW.\"{field}\")")
                )
            ));
        }
        if entity == "mark" && fields.iter().all(|f| columns.contains(*f)) {
            let record = |side: &str| {
                let parts: Vec<String> = fields.iter().map(|f| format!("'{f}', {side}.\"{f}\"")).collect();
                format!("json_object('id', {side}.id, {})", parts.join(", "))
            };
            for event in ["INSERT", "DELETE"] {
                let side = if event == "INSERT" { "NEW" } else { "OLD" };
                let (before, after) =
                    if event == "INSERT" { ("'null'".to_string(), record(side)) } else { (record(side), "'null'".to_string()) };
                sql.push_str(&format!(
                    "CREATE TEMP TRIGGER IF NOT EXISTS mc_history_marks_{event} AFTER {event} ON main.marks BEGIN
          {} END;\n",
                    insert_sql("mark", &format!("{side}.id"), "'$record'", &before, &after)
                ));
            }
        }
    }
    for (table, entity, owner, kind) in [
        ("valuesInMedia", "media", "mediaId", "value"),
        ("valuesInTags", "tag", "tagId", "value"),
        ("tagsInMedia", "media", "mediaId", "tag"),
        ("tagsInTags", "tag", "parentTagId", "tag"),
    ] {
        if !table_exists(conn, table) {
            continue;
        }
        let is_value = kind == "value";
        let field = |side: &str| {
            if is_value {
                format!("'value:' || {side}.metaId")
            } else {
                format!("'tag:' || {side}.metaId || ':' || {side}.tagId")
            }
        };
        let value = |side: &str| if is_value { format!("json_object('value', {side}.value)") } else { "'true'".to_string() };
        let empty = if is_value { "'null'" } else { "'false'" };
        let mut keys = vec![owner, "metaId"];
        if !is_value {
            keys.push("tagId");
        }
        let same_keys = keys.iter().map(|k| format!("OLD.\"{k}\" IS NEW.\"{k}\"")).collect::<Vec<_>>().join(" AND ");
        let events: &[&str] = if is_value { &["INSERT", "DELETE", "UPDATE"] } else { &["INSERT", "DELETE"] };
        for event in events {
            let side = if *event == "DELETE" { "OLD" } else { "NEW" };
            let when =
                if *event == "UPDATE" { format!("WHEN {same_keys} AND OLD.value IS NOT NEW.value") } else { String::new() };
            let before = if *event == "INSERT" { empty.to_string() } else { value("OLD") };
            let after = if *event == "DELETE" { empty.to_string() } else { value("NEW") };
            sql.push_str(&format!(
                "CREATE TEMP TRIGGER IF NOT EXISTS mc_history_{table}_{event} AFTER {event} ON main.\"{table}\"
        {when} BEGIN
        {} END;\n",
                insert_sql(entity, &format!("{side}.\"{owner}\""), &field(side), &before, &after)
            ));
        }
        sql.push_str(&format!(
            "CREATE TEMP TRIGGER IF NOT EXISTS mc_history_{table}_keys AFTER UPDATE ON main.\"{table}\"
      WHEN NOT ({same_keys}) BEGIN
      {}
      {} END;\n",
            insert_sql(entity, &format!("OLD.\"{owner}\""), &field("OLD"), &value("OLD"), empty),
            insert_sql(entity, &format!("NEW.\"{owner}\""), &field("NEW"), empty, &value("NEW"))
        ));
    }
    conn.execute_batch(&sql)
}

// ------------------------------------------------------------------ queries

/// Collapse intermediate delete/insert writes into one visible field change.
fn fields_cte(where_: &str) -> String {
    format!(
        "WITH grouped AS (
  SELECT operationId, entityType, entityId, field, MIN(id) AS firstId, MAX(id) AS lastId
  FROM changeHistory {where_} GROUP BY operationId, entityType, entityId, field
), fields AS (
  SELECT g.*, first.beforeValue, last.afterValue, last.restoredAt
  FROM grouped g JOIN changeHistory first ON first.id=g.firstId JOIN changeHistory last ON last.id=g.lastId
  WHERE first.beforeValue != last.afterValue
)"
    )
}

fn ref_to_json(v: ValueRef) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => json!(i),
        ValueRef::Real(f) => serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null),
        ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Blob(_) => Value::Null,
    }
}

/// `listHistory`: one entry per operation, newest first, optionally only the
/// operations that touched one entity.
pub fn list_history(conn: &Connection, limit: i64, offset: i64, entity: Option<(&str, i64)>) -> rusqlite::Result<Value> {
    let where_ = if entity.is_some() { "WHERE entityType=? AND entityId=?" } else { "" };
    let sql = format!(
        "{}, matching AS (
    SELECT DISTINCT operationId FROM fields {where_}
  ) SELECT f.operationId AS id, MAX(h.source) AS source, MIN(h.occurredAt) AS occurredAt,
    COUNT(*) AS fields, COUNT(DISTINCT f.entityType || ':' || f.entityId) AS items,
    SUM(CASE WHEN f.restoredAt IS NULL THEN 1 ELSE 0 END) AS remaining
    FROM fields f JOIN matching m ON m.operationId=f.operationId
    JOIN changeHistory h ON h.id=f.lastId GROUP BY f.operationId
    ORDER BY MAX(f.lastId) DESC LIMIT ? OFFSET ?",
        fields_cte("")
    );
    let mut args: Vec<SqlValue> = Vec::new();
    if let Some((t, id)) = entity {
        args.push(SqlValue::Text(t.to_string()));
        args.push(SqlValue::Integer(id));
    }
    args.push(SqlValue::Integer(limit + 1));
    args.push(SqlValue::Integer(offset));
    let mut stmt = conn.prepare(&sql)?;
    let names = ["id", "source", "occurredAt", "fields", "items", "remaining"];
    let mut items = stmt
        .query_map(params_from_iter(args), |r| {
            let mut m = Map::new();
            for (i, n) in names.iter().enumerate() {
                m.insert((*n).into(), ref_to_json(r.get_ref(i)?));
            }
            Ok(Value::Object(m))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let has_more = items.len() as i64 > limit;
    items.truncate(limit.max(0) as usize);
    Ok(json!({ "items": items, "hasMore": has_more }))
}

#[derive(Debug, Clone)]
struct AuditRow {
    id: i64,
    entity_type: String,
    entity_id: i64,
    field: String,
    before_value: String,
    after_value: String,
    restored_at: Option<String>,
}

fn operation_fields(conn: &Connection, operation_id: &str, limit: i64, offset: i64) -> rusqlite::Result<Vec<AuditRow>> {
    let sql = format!(
        "{} SELECT firstId AS id, operationId, entityType, entityId,
    field, beforeValue, afterValue, restoredAt FROM fields ORDER BY lastId DESC LIMIT ? OFFSET ?",
        fields_cte("WHERE operationId=?")
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(rusqlite::params![operation_id, limit, offset], |r| {
            Ok(AuditRow {
                id: r.get(0)?,
                entity_type: r.get(2)?,
                entity_id: r.get(3)?,
                field: r.get(4)?,
                before_value: r.get(5)?,
                after_value: r.get(6)?,
                restored_at: r.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// `JSON.parse` of an audit value; integral floats come out as integers, as V8
/// prints them (`json_quote(3.0)` is `3.0`, which JS reads and prints as `3`).
fn parse_audit(text: &str) -> Value {
    fn norm(v: Value) -> Value {
        match v {
            Value::Number(n) if n.as_i64().is_none() && n.as_u64().is_none() => match n.as_f64() {
                Some(f) if f.fract() == 0.0 && f.abs() < 9.007_199_254_740_992e15 => json!(f as i64),
                _ => Value::Number(n),
            },
            Value::Array(a) => Value::Array(a.into_iter().map(norm).collect()),
            Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, norm(v))).collect()),
            other => other,
        }
    }
    norm(serde_json::from_str(text).unwrap_or(Value::Null))
}

fn name_text(v: Option<Value>) -> Option<String> {
    match v? {
        Value::Null => None,
        Value::String(s) if s.is_empty() => None,
        Value::String(s) => Some(s),
        Value::Number(n) if n.as_f64() == Some(0.0) => None,
        other => Some(other.to_string()),
    }
}

fn get_name(conn: &Connection, sql: &str, id: SqlValue) -> rusqlite::Result<Option<String>> {
    Ok(name_text(conn.query_row(sql, [id], |r| Ok(ref_to_json(r.get_ref(0)?))).optional()?))
}

/// JS `Number(text)` for the `kind:metaId:tagId` parts.
fn num_part(s: Option<&str>) -> SqlValue {
    match s.and_then(crate::validation::js_string_to_number) {
        Some(n) if n.fract() == 0.0 => SqlValue::Integer(n as i64),
        Some(n) => SqlValue::Real(n),
        None => SqlValue::Null,
    }
}

/// `historyDetails`: the operation's visible field changes with readable labels.
pub fn history_details(conn: &Connection, operation_id: &str, limit: i64, offset: i64) -> rusqlite::Result<Value> {
    let rows = operation_fields(conn, operation_id, limit + 1, offset)?;
    let has_more = rows.len() as i64 > limit;
    let mut items = Vec::new();
    for row in rows.into_iter().take(limit.max(0) as usize) {
        let table = table_for(&row.entity_type);
        let col = if row.entity_type == "mark" { "text" } else { "name" };
        let entity_name = get_name(conn, &format!("SELECT {col} AS name FROM \"{table}\" WHERE id=?"), SqlValue::Integer(row.entity_id))?;
        let parts: Vec<&str> = row.field.split(':').collect();
        let kind = parts.first().copied().unwrap_or("");
        let mut field_label = row.field.clone();
        if kind == "value" || kind == "tag" {
            let meta_text = parts.get(1).copied().unwrap_or("undefined");
            let meta = get_name(conn, "SELECT name FROM meta WHERE id=?", num_part(parts.get(1).copied()))?;
            let mut labels = vec![meta.unwrap_or_else(|| format!("#{meta_text}"))];
            if kind == "tag" {
                if let Some(tag) = get_name(conn, "SELECT name FROM tags WHERE id=?", num_part(parts.get(2).copied()))? {
                    labels.push(tag);
                }
            }
            field_label = labels.join(" · ");
        }
        items.push(json!({
            "id": row.id,
            "entityType": row.entity_type,
            "entityId": row.entity_id,
            "entityName": entity_name.unwrap_or_else(|| format!("#{}", row.entity_id)),
            "field": row.field,
            "fieldLabel": field_label,
            "before": parse_audit(&row.before_value),
            "after": parse_audit(&row.after_value),
            "restoredAt": row.restored_at,
        }));
    }
    Ok(json!({ "items": items, "hasMore": has_more }))
}

// ------------------------------------------------------------------ restore

#[derive(Debug)]
pub enum HistoryError {
    /// `HistoryConflict` -> 409 `{message}`.
    Conflict(String),
    Db(rusqlite::Error),
}

impl From<rusqlite::Error> for HistoryError {
    fn from(e: rusqlite::Error) -> Self {
        HistoryError::Db(e)
    }
}

fn conflict<T>(msg: impl Into<String>) -> Result<T, HistoryError> {
    Err(HistoryError::Conflict(msg.into()))
}

/// `JSON.stringify(a) === JSON.stringify(b)` with JS number semantics.
fn js_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| js_equal(p, q)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|((ka, va), (kb, vb))| ka == kb && js_equal(va, vb))
        }
        _ => a == b,
    }
}

/// JS truthiness of a parsed audit value.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn js_number(v: &Value) -> SqlValue {
    let n = match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => crate::validation::js_string_to_number(s),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        Value::Null => Some(0.0),
        _ => None,
    };
    match n {
        Some(f) if f.fract() == 0.0 => SqlValue::Integer(f as i64),
        Some(f) => SqlValue::Real(f),
        None => SqlValue::Null,
    }
}

/// Bind a parsed JSON value the way better-sqlite3 binds JS values.
fn to_sql(v: &Value) -> SqlValue {
    match v {
        Value::Null => SqlValue::Null,
        Value::Bool(b) => SqlValue::Integer(i64::from(*b)),
        Value::Number(n) => match n.as_i64() {
            Some(i) => SqlValue::Integer(i),
            None => SqlValue::Real(n.as_f64().unwrap_or(0.0)),
        },
        Value::String(s) => SqlValue::Text(s.clone()),
        other => SqlValue::Text(other.to_string()),
    }
}

fn row_map(conn: &Connection, sql: &str, args: Vec<SqlValue>) -> rusqlite::Result<Option<Map<String, Value>>> {
    let mut stmt = conn.prepare(sql)?;
    let names: Vec<String> = stmt.column_names().map(|s| s.to_string()).collect();
    stmt.query_row(params_from_iter(args), |r| {
        let mut m = Map::new();
        for (i, n) in names.iter().enumerate() {
            m.insert(n.clone(), ref_to_json(r.get_ref(i)?));
        }
        Ok(m)
    })
    .optional()
}

fn exists(conn: &Connection, sql: &str, args: Vec<SqlValue>) -> rusqlite::Result<bool> {
    Ok(conn.query_row(sql, params_from_iter(args), |_| Ok(())).optional()?.is_some())
}

fn require_active(conn: &Connection, table: &str, id: SqlValue) -> Result<(), HistoryError> {
    let shown = match &id {
        SqlValue::Integer(i) => i.to_string(),
        SqlValue::Real(f) => f.to_string(),
        _ => "NaN".into(),
    };
    if !exists(conn, &format!("SELECT 1 FROM \"{table}\" WHERE id=? AND (deletedAt IS NULL OR deletedAt='')"), vec![id])? {
        return conflict(format!("Missing or deleted {table} #{shown}"));
    }
    Ok(())
}

fn restore_field(conn: &Connection, row: &AuditRow) -> Result<(), HistoryError> {
    let before = parse_audit(&row.before_value);
    let after = parse_audit(&row.after_value);
    let entity = row.entity_type.as_str();
    let table = table_for(entity);
    let parts: Vec<&str> = row.field.split(':').collect();
    let kind = parts.first().copied().unwrap_or("");
    let meta_id = num_part(parts.get(1).copied());
    let tag_id = num_part(parts.get(2).copied());
    let changed = || conflict(format!("Field changed since this operation: {} #{} · {}", entity, row.entity_id, row.field));

    if row.field == "$record" && entity == "mark" {
        let existing = row_map(conn, "SELECT * FROM marks WHERE id=?", vec![SqlValue::Integer(row.entity_id)])?;
        let mut columns = vec!["id"];
        columns.extend_from_slice(MARK_FIELDS);
        let current = match &existing {
            Some(m) => Value::Object(columns.iter().map(|c| ((*c).to_string(), m.get(*c).cloned().unwrap_or(Value::Null))).collect()),
            None => Value::Null,
        };
        if !js_equal(&current, &after) {
            return changed();
        }
        if before.is_null() {
            conn.execute("DELETE FROM marks WHERE id=?", [row.entity_id])?;
        } else {
            require_active(conn, "media", to_sql(before.get("mediaId").unwrap_or(&Value::Null)))?;
            if let Some(t) = before.get("tagId").filter(|t| truthy(t)) {
                require_active(conn, "tags", to_sql(t))?;
            }
            if existing.is_some() {
                conn.execute("DELETE FROM marks WHERE id=?", [row.entity_id])?;
            }
            let cols = columns.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(",");
            let marks = columns.iter().map(|_| "?").collect::<Vec<_>>().join(",");
            let values: Vec<SqlValue> = columns.iter().map(|c| to_sql(before.get(*c).unwrap_or(&Value::Null))).collect();
            conn.execute(&format!("INSERT INTO marks ({cols}) VALUES ({marks})"), params_from_iter(values))?;
        }
        return Ok(());
    }

    // Soft-deleted marks can have their deletedAt field restored.
    let owner = row_map(conn, &format!("SELECT * FROM \"{table}\" WHERE id=?"), vec![SqlValue::Integer(row.entity_id)])?;
    let Some(owner) = owner.filter(|o| {
        !(o.get("deletedAt").is_some_and(truthy) && !(entity == "mark" && row.field == "deletedAt"))
    }) else {
        return conflict(format!("Missing or deleted {table} #{}", row.entity_id));
    };
    if entity == "mark" {
        require_active(conn, "media", js_number(owner.get("mediaId").unwrap_or(&Value::Null)))?;
    }
    if kind == "value" || kind == "tag" {
        if !exists(conn, "SELECT 1 FROM meta WHERE id=?", vec![meta_id.clone()])? {
            let shown = parts.get(1).copied().unwrap_or("NaN");
            return conflict(format!("Missing field #{shown}"));
        }
        let relation = match (kind, entity) {
            ("value", "media") => "valuesInMedia",
            ("value", _) => "valuesInTags",
            (_, "media") => "tagsInMedia",
            _ => "tagsInTags",
        };
        let owner_key = if kind == "tag" && entity == "tag" { "parentTagId" } else { owner_for(entity) };
        let where_ = format!("\"{owner_key}\"=? AND metaId=?{}", if kind == "tag" { " AND tagId=?" } else { "" });
        let mut args = vec![SqlValue::Integer(row.entity_id), meta_id.clone()];
        if kind == "tag" {
            args.push(tag_id.clone());
        }
        let existing = row_map(conn, &format!("SELECT * FROM \"{relation}\" WHERE {where_}"), args.clone())?;
        let current = if kind == "tag" {
            Value::Bool(existing.is_some())
        } else {
            match existing {
                Some(m) => json!({ "value": m.get("value").cloned().unwrap_or(Value::Null) }),
                None => Value::Null,
            }
        };
        if !js_equal(&current, &after) {
            return changed();
        }
        if kind == "tag" && truthy(&before) {
            require_active(conn, "tags", tag_id.clone())?;
        }
        conn.execute(&format!("DELETE FROM \"{relation}\" WHERE {where_}"), params_from_iter(args.clone()))?;
        if !before.is_null() && before != Value::Bool(false) {
            if kind == "tag" {
                conn.execute(
                    &format!("INSERT INTO \"{relation}\" (\"{owner_key}\", metaId, tagId) VALUES (?, ?, ?)"),
                    params_from_iter(args),
                )?;
            } else {
                conn.execute(
                    &format!("INSERT INTO \"{relation}\" (\"{owner_key}\", metaId, value) VALUES (?, ?, ?)"),
                    params_from_iter([SqlValue::Integer(row.entity_id), meta_id, to_sql(before.get("value").unwrap_or(&Value::Null))]),
                )?;
            }
        }
    } else {
        if !fields_for(entity).contains(&row.field.as_str()) {
            return conflict("Unsupported field");
        }
        if !js_equal(owner.get(&row.field).unwrap_or(&Value::Null), &after) {
            return changed();
        }
        if entity == "mark" && truthy(&before) && (row.field == "tagId" || row.field == "mediaId") {
            require_active(conn, if row.field == "tagId" { "tags" } else { "media" }, js_number(&before))?;
        }
        if truthy(&before) && entity != "mark" && (row.field == "metaId" || row.field == "mediaTypeId") {
            let target = if row.field == "metaId" { "meta" } else { "mediaTypes" };
            if !exists(conn, &format!("SELECT 1 FROM \"{target}\" WHERE id=?"), vec![js_number(&before)])? {
                return conflict("Required field or media type no longer exists");
            }
        }
        if truthy(&before) && entity == "tag" && row.field == "parentTagId" {
            require_active(conn, "tags", js_number(&before))?;
        }
        if entity != "mark" {
            let now = now_iso(conn)?;
            conn.execute(
                &format!("UPDATE \"{table}\" SET \"{}\"=?, updatedAt=? WHERE id=?", row.field),
                params_from_iter([to_sql(&before), SqlValue::Text(now), SqlValue::Integer(row.entity_id)]),
            )?;
        } else {
            conn.execute(
                &format!("UPDATE \"{table}\" SET \"{}\"=? WHERE id=?", row.field),
                params_from_iter([to_sql(&before), SqlValue::Integer(row.entity_id)]),
            )?;
        }
    }
    Ok(())
}

/// `restoreHistory`: puts back every unrestored field of the operation (or just
/// `field_id`) in one immediate transaction. Returns `{restored, markIds}`.
pub fn restore_history(conn: &Connection, operation_id: &str, field_id: Option<i64>) -> Result<Value, HistoryError> {
    let result = with_change_operation("history:restore", || -> Result<Value, HistoryError> {
        conn.execute_batch("BEGIN IMMEDIATE")?;
        let run = || -> Result<Value, HistoryError> {
            let fields: Vec<AuditRow> = operation_fields(conn, operation_id, -1, 0)?
                .into_iter()
                .filter(|r| r.restored_at.is_none() && field_id.is_none_or(|f| r.id == f))
                .collect();
            if fields.is_empty() {
                return conflict("No unrestored changes found");
            }
            for row in &fields {
                restore_field(conn, row)?;
                let now = now_iso(conn)?;
                conn.execute(
                    "UPDATE changeHistory SET restoredAt=? WHERE operationId=? AND entityType=? AND entityId=? AND field=?",
                    rusqlite::params![now, operation_id, row.entity_type, row.entity_id, row.field],
                )?;
            }
            let mut mark_ids: Vec<i64> = Vec::new();
            for row in &fields {
                if row.entity_type == "mark" && (row.field == "time" || row.field == "$record") && !mark_ids.contains(&row.entity_id) {
                    mark_ids.push(row.entity_id);
                }
            }
            Ok(json!({ "restored": fields.len(), "markIds": mark_ids }))
        };
        match run() {
            Ok(v) => {
                conn.execute_batch("COMMIT")?;
                Ok(v)
            }
            Err(e) => {
                let _ = conn.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    });
    match result {
        Err(HistoryError::Db(rusqlite::Error::SqliteFailure(e, _))) if e.code == rusqlite::ErrorCode::ConstraintViolation => {
            conflict("Restored value conflicts with existing library data")
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE meta (id INTEGER PRIMARY KEY, name TEXT);
             CREATE TABLE mediaTypes (id INTEGER PRIMARY KEY, name TEXT);
             CREATE TABLE media (id INTEGER PRIMARY KEY, name TEXT, rating INTEGER DEFAULT 0, favorite INTEGER DEFAULT 0,
               bookmark INTEGER DEFAULT 0, views INTEGER DEFAULT 0, mediaCreatedAt TEXT, mediaTypeId INTEGER,
               deletedAt TEXT, updatedAt TEXT);
             CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT, metaId INTEGER, deletedAt TEXT, updatedAt TEXT);
             CREATE TABLE marks (id INTEGER PRIMARY KEY, type TEXT, text TEXT, time REAL, end REAL, tagId INTEGER,
               mediaId INTEGER, icon TEXT, deletedAt TEXT);
             CREATE TABLE tagsInMedia (id INTEGER PRIMARY KEY, mediaId INTEGER, metaId INTEGER, tagId INTEGER);
             CREATE TABLE valuesInMedia (id INTEGER PRIMARY KEY, mediaId INTEGER, metaId INTEGER, value TEXT);
             INSERT INTO meta VALUES (1, 'Cast');
             INSERT INTO media (id, name) VALUES (1, 'clip');
             INSERT INTO tags (id, name, metaId) VALUES (5, 'Ann', 1);",
        )
        .unwrap();
        install_change_history(&conn).unwrap();
        conn
    }

    #[test]
    fn records_and_restores_a_field_and_a_tag() {
        let conn = lib();
        with_change_operation("bulk-edit", || {
            conn.execute("UPDATE media SET rating=4 WHERE id=1", []).unwrap();
            conn.execute("INSERT INTO tagsInMedia (mediaId, metaId, tagId) VALUES (1, 1, 5)", []).unwrap();
        });
        let list = list_history(&conn, 50, 0, None).unwrap();
        let op = &list["items"][0];
        assert_eq!(op["source"], "bulk-edit");
        assert_eq!(op["fields"], 2);
        assert_eq!(op["items"], 1);
        let id = op["id"].as_str().unwrap().to_string();
        let details = history_details(&conn, &id, 50, 0).unwrap();
        assert_eq!(details["items"][0]["fieldLabel"], "Cast · Ann");
        assert_eq!(details["items"][0]["after"], true);
        assert_eq!(details["items"][1]["field"], "rating");
        assert_eq!(details["items"][1]["entityName"], "clip");

        let out = restore_history(&conn, &id, None).unwrap();
        assert_eq!(out["restored"], 2);
        let rating: i64 = conn.query_row("SELECT rating FROM media WHERE id=1", [], |r| r.get(0)).unwrap();
        assert_eq!(rating, 0);
        let links: i64 = conn.query_row("SELECT COUNT(*) FROM tagsInMedia", [], |r| r.get(0)).unwrap();
        assert_eq!(links, 0);
        // The restore is its own operation, and the first one has nothing left.
        let list = list_history(&conn, 50, 0, Some(("media", 1))).unwrap();
        assert_eq!(list["items"][0]["source"], "history:restore");
        assert_eq!(list["items"][1]["remaining"], 0);
        assert!(matches!(restore_history(&conn, &id, None), Err(HistoryError::Conflict(m)) if m == "No unrestored changes found"));
    }

    #[test]
    fn refuses_a_field_changed_since() {
        let conn = lib();
        with_change_operation("edit", || conn.execute("UPDATE media SET name='a' WHERE id=1", []).unwrap());
        conn.execute("UPDATE media SET name='b' WHERE id=1", []).unwrap();
        let list = list_history(&conn, 50, 0, None).unwrap();
        let first = list["items"][1]["id"].as_str().unwrap().to_string();
        assert_eq!(list["items"][0]["source"], "system");
        match restore_history(&conn, &first, None) {
            Err(HistoryError::Conflict(m)) => assert_eq!(m, "Field changed since this operation: media #1 · name"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn restores_a_deleted_mark_record() {
        let conn = lib();
        conn.execute("INSERT INTO marks (id, type, text, time, mediaId) VALUES (9, 'bookmark', 'x', 3.0, 1)", []).unwrap();
        with_change_operation("delete", || conn.execute("DELETE FROM marks WHERE id=9", []).unwrap());
        let list = list_history(&conn, 1, 0, None).unwrap();
        assert_eq!(list["hasMore"], true);
        let id = list["items"][0]["id"].as_str().unwrap().to_string();
        let out = restore_history(&conn, &id, None).unwrap();
        assert_eq!(out["markIds"], json!([9]));
        let text: String = conn.query_row("SELECT text FROM marks WHERE id=9", [], |r| r.get(0)).unwrap();
        assert_eq!(text, "x");
    }
}
