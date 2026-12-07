//! `/api/metadata-transfer/*` — port of `api/routes/MetadataTransfer.routes.ts`,
//! `api/services/metadataTransfer/{service,sidecars}.ts` and
//! `shared/metadataTransfer.ts`.
//!
//! Differences from Node:
//!  * ZodError issues are approximated (same paths, zod-like codes/messages);
//!    the 400 `{message:'Invalid metadata document', errors}` envelope matches.
//!  * Generic (non-HttpError) failures answer 500 with the Rust error text.
//!  * `invalidateMediaDerivedCaches()` has no persistent-cache equivalent here.
//!  * The import token is only self-consistent within this backend (hash of
//!    the JS-style serialization of the bundle + local snapshot).

use std::collections::{HashMap, HashSet};
use std::io::Write as _;

use axum::body::{Body, Bytes};
use axum::extract::Query;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use rusqlite::types::Value as Sql;
use rusqlite::Connection;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::db;
use crate::paths::win32_is_absolute;
use crate::runtime;
use crate::services::fs_browse::check_access;
use crate::services::media_items_loader::js_number_from_f64;
use crate::validation::js_string_to_number;

type Row = Map<String, Value>;
type Query_ = HashMap<String, String>;

pub const METADATA_FORMAT: &str = "mediachips.metadata";
const METADATA_EXTENSION: &str = ".mediachips.json";
const MAX_ROWS: usize = 100_000;
const MAX_SAFE: f64 = 9_007_199_254_740_991.0;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub(crate) enum MtError {
    Zod(Vec<Value>),
    Http(u16, String, Row),
    Other(String),
}

impl From<rusqlite::Error> for MtError {
    fn from(e: rusqlite::Error) -> Self {
        MtError::Other(e.to_string())
    }
}

fn fail<T>(message: impl Into<String>) -> Result<T, MtError> {
    Err(MtError::Http(400, message.into(), Row::new()))
}

fn http_err<T>(status: u16, message: impl Into<String>) -> Result<T, MtError> {
    Err(MtError::Http(status, message.into(), Row::new()))
}

type R<T> = Result<T, MtError>;

// ---------------------------------------------------------------------------
// Schema (drizzle columns minus the excluded ones)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Bool,
    Num,
    Text,
}

struct Col {
    name: &'static str,
    kind: Kind,
    not_null: bool,
}

/// `name:k[!]` — k = b(oolean) / n(umber) / s(tring), `!` = notNull.
fn spec(key: &str) -> &'static str {
    match key {
        "fields" => "id:n! type:s name:s icon:s hint:s order:n views:n parentMetaId:n synonyms:b hidden:b nested:b marks:b bookmark:b parser:b pathRegex:s pathRegexReplace:s pathRegexCreateTags:b pathRegexEnabled:b country:b career:b scraper:b rating:b favorite:b chipVariant:s chipLabel:b color:b autoColorFromImage:b imageAspectRatio:n tagPageDesign:s categoryKind:s birthDateMetaId:n measurementUnit:s isLink:b ratingIcon:s ratingIconEmpty:s ratingIconHalf:s ratingMax:n ratingColor:s ratingHalf:b sortBy:s sortDir:s createdAt:s! updatedAt:s!",
        "tags" => "id:n! name:s! synonyms:s rating:n! favorite:b! bookmark:s country:s color:s views:n viewedAt:s metaId:n parentTagId:n createdAt:s! updatedAt:s!",
        "media" => "id:n! path:s! basename:s name:s ext:s filesize:n contentHash:s oshash:s visualHash:s visualHashTiles:s visualHashThumbnail:s rating:n favorite:b bookmark:s views:n viewedAt:s mediaCreatedAt:s mediaTypeId:n createdAt:s! updatedAt:s!",
        "mediaTypes" => "id:n! name:s icon:s extensions:s order:n hidden:b custom:b type:s createdAt:s! updatedAt:s!",
        "marks" => "id:n! type:s text:s time:n end:n tagId:n mediaId:n icon:s",
        "mediaTags" => "mediaId:n! tagId:n! metaId:n!",
        "tagTags" => "parentTagId:n! tagId:n! metaId:n!",
        "mediaValues" => "mediaId:n! metaId:n! value:s",
        "tagValues" => "tagId:n! metaId:n! value:s",
        "fieldAssignments" => "metaId:n! mediaTypeId:n! scraper:s show:b order:n",
        "fieldPins" => "metaId:n! pinnedMetaId:n! scraper:s show:b order:n",
        _ => "",
    }
}

fn columns(key: &str) -> Vec<Col> {
    spec(key)
        .split(' ')
        .filter(|s| !s.is_empty())
        .map(|s| {
            let (name, t) = s.split_once(':').unwrap_or((s, "s"));
            let kind = match t.as_bytes()[0] {
                b'b' => Kind::Bool,
                b'n' => Kind::Num,
                _ => Kind::Text,
            };
            Col { name, kind, not_null: t.ends_with('!') }
        })
        .collect()
}

fn table(key: &str) -> &'static str {
    match key {
        "fields" => "meta",
        "tags" => "tags",
        "media" => "media",
        "mediaTypes" => "mediaTypes",
        "marks" => "marks",
        "mediaTags" => "tagsInMedia",
        "tagTags" => "tagsInTags",
        "mediaValues" => "valuesInMedia",
        "tagValues" => "valuesInTags",
        "fieldAssignments" => "metaInMediaTypes",
        "fieldPins" => "pinnedMetas",
        _ => "",
    }
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

// ---------------------------------------------------------------------------
// JS value helpers
// ---------------------------------------------------------------------------

fn js_num(f: f64) -> String {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e21 {
        if f == 0.0 {
            return "0".into();
        }
        if f.abs() < MAX_SAFE {
            return format!("{}", f as i64);
        }
    }
    let mut b = ryu_js::Buffer::new();
    b.format(f).to_string()
}

fn num_text(n: &serde_json::Number) -> String {
    if let Some(i) = n.as_i64() {
        i.to_string()
    } else if let Some(u) = n.as_u64() {
        u.to_string()
    } else {
        js_num(n.as_f64().unwrap_or(0.0))
    }
}

/// `String(v)`.
fn js_str(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => num_text(n),
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(|x| if x.is_null() { String::new() } else { js_str(x) }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// `String(v ?? '')`.
fn js_str_or_empty(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(v) => js_str(v),
    }
}

/// Template-literal interpolation (`undefined` included).
fn js_tpl(v: Option<&Value>) -> String {
    v.map(js_str).unwrap_or_else(|| "undefined".into())
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `Number(v)` for ids; `None` for NaN.
fn js_number(v: Option<&Value>) -> Option<f64> {
    match v {
        None => None,
        Some(Value::Null) => Some(0.0),
        Some(Value::Bool(b)) => Some(if *b { 1.0 } else { 0.0 }),
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => js_string_to_number(s),
        Some(_) => None,
    }
}

fn id_of(v: Option<&Value>) -> i64 {
    js_number(v).filter(|f| f.is_finite()).map(|f| f as i64).unwrap_or(0)
}

/// Truthy `Number(v)` (`.filter(Boolean)`).
fn some_id(v: Option<&Value>) -> Option<i64> {
    js_number(v).filter(|f| f.is_finite() && *f != 0.0).map(|f| f as i64)
}

/// `a === b` for JSON scalars.
fn js_eq(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(Value::Number(x)), Some(Value::Number(y))) => x.as_f64() == y.as_f64(),
        (Some(x), Some(y)) => match (x, y) {
            (Value::Array(_), _) | (Value::Object(_), _) => false,
            _ => x == y,
        },
        _ => false,
    }
}

fn num_value(f: f64) -> Value {
    js_number_from_f64(f)
}

fn write_json(out: &mut String, v: &Value, indent: Option<usize>, depth: usize) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&num_text(n)),
        Value::String(s) => out.push_str(&serde_json::to_string(s).unwrap_or_default()),
        Value::Array(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if let Some(n) = indent {
                    out.push('\n');
                    out.push_str(&" ".repeat(n * (depth + 1)));
                }
                write_json(out, x, indent, depth + 1);
            }
            if let Some(n) = indent {
                out.push('\n');
                out.push_str(&" ".repeat(n * depth));
            }
            out.push(']');
        }
        Value::Object(m) => {
            if m.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if let Some(n) = indent {
                    out.push('\n');
                    out.push_str(&" ".repeat(n * (depth + 1)));
                }
                out.push_str(&serde_json::to_string(k).unwrap_or_default());
                out.push(':');
                if indent.is_some() {
                    out.push(' ');
                }
                write_json(out, x, indent, depth + 1);
            }
            if let Some(n) = indent {
                out.push('\n');
                out.push_str(&" ".repeat(n * depth));
            }
            out.push('}');
        }
    }
}

/// `JSON.stringify(v)`.
pub(crate) fn stringify(v: &Value) -> String {
    let mut s = String::new();
    write_json(&mut s, v, None, 0);
    s
}

fn stringify_pretty(v: &Value) -> String {
    let mut s = String::new();
    write_json(&mut s, v, Some(2), 0);
    s
}

fn canonical(v: &Value) -> String {
    match v {
        Value::Array(a) => {
            let mut items: Vec<String> = a.iter().map(canonical).collect();
            items.sort();
            stringify(&Value::Array(items.into_iter().map(Value::String).collect()))
        }
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            let mut out = Map::new();
            for k in keys {
                out.insert(k.clone(), Value::String(canonical(&m[k])));
            }
            stringify(&Value::Object(out))
        }
        _ => stringify(v),
    }
}

fn canonical_rows(rows: &[Row]) -> String {
    canonical(&Value::Array(rows.iter().cloned().map(Value::Object).collect()))
}

fn normalize(v: Option<&Value>) -> String {
    js_str_or_empty(v).trim().to_lowercase()
}

/// `metadataNativeValue(type, raw)`.
fn native_value(kind: &str, raw: &Value) -> Value {
    let s = match raw {
        Value::Null => return Value::Null,
        Value::String(s) => s,
        other => return other.clone(),
    };
    if s.is_empty() {
        return raw.clone();
    }
    if kind == "number" || kind == "rating" {
        if let Some(f) = js_string_to_number(s).filter(|f| f.is_finite()) {
            return num_value(f);
        }
    }
    if kind == "boolean" {
        if s == "true" || s == "1" {
            return Value::Bool(true);
        }
        if s == "false" || s == "0" {
            return Value::Bool(false);
        }
    }
    raw.clone()
}

fn to_sql(v: &Value) -> Sql {
    match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(*b as i64),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Sql::Integer(i)
            } else {
                let f = n.as_f64().unwrap_or(0.0);
                if f.fract() == 0.0 && f.abs() <= MAX_SAFE {
                    Sql::Integer(f as i64)
                } else {
                    Sql::Real(f)
                }
            }
        }
        Value::String(s) => Sql::Text(s.clone()),
        other => Sql::Text(stringify(other)),
    }
}

fn from_sql(v: Sql) -> Value {
    match v {
        Sql::Null => Value::Null,
        Sql::Integer(i) => json!(i),
        Sql::Real(f) => num_value(f),
        Sql::Text(s) => Value::String(s),
        Sql::Blob(b) => Value::String(String::from_utf8_lossy(&b).into_owned()),
    }
}

// ---------------------------------------------------------------------------
// DB access
// ---------------------------------------------------------------------------

fn query_rows(conn: &Connection, sql: &str, params: &[Sql]) -> R<Vec<Row>> {
    let mut stmt = conn.prepare(sql)?;
    let names: Vec<String> = stmt.column_names().into_iter().map(|s| s.to_string()).collect();
    let mut rows = stmt.query(rusqlite::params_from_iter(params.iter()))?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        let mut m = Row::new();
        for (i, n) in names.iter().enumerate() {
            m.insert(n.clone(), from_sql(r.get::<_, Sql>(i)?));
        }
        out.push(m);
    }
    Ok(out)
}

fn read(conn: &Connection, key: &str, where_: &str, params: &[Sql]) -> R<Vec<Row>> {
    let cs = columns(key);
    let active = if matches!(key, "media" | "tags" | "marks") { "(deletedAt IS NULL OR deletedAt = '')" } else { "" };
    let condition = [active, where_].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" AND ");
    let sql = format!(
        "SELECT {} FROM {}{}",
        cs.iter().map(|c| quote(c.name)).collect::<Vec<_>>().join(","),
        quote(table(key)),
        if condition.is_empty() { String::new() } else { format!(" WHERE {condition}") }
    );
    let mut rows = query_rows(conn, &sql, params)?;
    for row in rows.iter_mut() {
        for c in cs.iter().filter(|c| c.kind == Kind::Bool) {
            if let Some(v) = row.get_mut(c.name) {
                if !v.is_null() {
                    let b = truthy(Some(v));
                    *v = Value::Bool(b);
                }
            }
        }
    }
    Ok(rows)
}

fn ids_json(ids: &IdSet) -> String {
    format!("[{}]", ids.order.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(","))
}

fn selected(conn: &Connection, key: &str, column: &str, ids: &IdSet) -> R<Vec<Row>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    read(conn, key, &format!("{} IN (SELECT value FROM json_each(?))", quote(column)), &[Sql::Text(ids_json(ids))])
}

/// Insertion-ordered integer set (`new Set<number>()`).
#[derive(Default, Clone)]
struct IdSet {
    set: HashSet<i64>,
    order: Vec<i64>,
}

impl IdSet {
    fn add(&mut self, id: i64) {
        if self.set.insert(id) {
            self.order.push(id);
        }
    }
    fn has(&self, id: i64) -> bool {
        self.set.contains(&id)
    }
    fn len(&self) -> usize {
        self.order.len()
    }
    fn is_empty(&self) -> bool {
        self.order.is_empty()
    }
}

fn ids_of(rows: &[Row]) -> IdSet {
    let mut s = IdSet::default();
    for r in rows {
        s.add(id_of(r.get("id")));
    }
    s
}

fn write(conn: &Connection, key: &str, row: &Row, update_id: Option<i64>) -> R<i64> {
    let data: Vec<(&String, Sql)> = row.iter().filter(|(k, _)| k.as_str() != "id").map(|(k, v)| (k, to_sql(v))).collect();
    let values: Vec<Sql> = data.iter().map(|(_, v)| v.clone()).collect();
    if let Some(id) = update_id {
        let sql = format!(
            "UPDATE {} SET {} WHERE id = ?",
            quote(table(key)),
            data.iter().map(|(k, _)| format!("{} = ?", quote(k))).collect::<Vec<_>>().join(",")
        );
        let mut params = values;
        params.push(Sql::Integer(id));
        conn.execute(&sql, rusqlite::params_from_iter(params.iter()))?;
        return Ok(id);
    }
    let sql = format!(
        "INSERT INTO {} ({}) VALUES ({})",
        quote(table(key)),
        data.iter().map(|(k, _)| quote(k)).collect::<Vec<_>>().join(","),
        data.iter().map(|_| "?").collect::<Vec<_>>().join(",")
    );
    conn.execute(&sql, rusqlite::params_from_iter(values.iter()))?;
    Ok(conn.last_insert_rowid())
}

fn effective_media_tags(conn: &Connection, media: &[Row]) -> R<Vec<Row>> {
    let direct = selected(conn, "mediaTags", "mediaId", &ids_of(media))?;
    let folders = query_rows(
        conn,
        "SELECT fp.path AS folderPath, tf.tagId, tf.metaId
    FROM tagsInFolders tf JOIN folderPaths fp ON fp.id = tf.folderId
    JOIN tags t ON t.id = tf.tagId WHERE t.deletedAt IS NULL OR t.deletedAt = ''",
        &[],
    )?;
    let mut index: HashMap<String, Vec<(Value, Value)>> = HashMap::new();
    for f in &folders {
        let prefix = js_str_or_empty(f.get("folderPath")).replace('\\', "/");
        let prefix = prefix.trim_end_matches('/').to_lowercase();
        if prefix.is_empty() {
            continue;
        }
        index
            .entry(prefix)
            .or_default()
            .push((f.get("tagId").cloned().unwrap_or(Value::Null), f.get("metaId").cloned().unwrap_or(Value::Null)));
    }
    let mut inherited: Vec<Row> = Vec::new();
    if !index.is_empty() {
        for m in media {
            let Some(media_id) = js_number(m.get("id")).filter(|f| f.is_finite()) else { continue };
            let path = js_str_or_empty(m.get("path"));
            if path.is_empty() {
                continue;
            }
            let normalized = path.replace('\\', "/").to_lowercase();
            for (i, b) in normalized.bytes().enumerate() {
                if i == 0 || b != b'/' {
                    continue;
                }
                if let Some(entries) = index.get(&normalized[..i]) {
                    for (tag_id, meta_id) in entries {
                        let mut r = Row::new();
                        r.insert("mediaId".into(), num_value(media_id));
                        r.insert("tagId".into(), tag_id.clone());
                        r.insert("metaId".into(), meta_id.clone());
                        inherited.push(r);
                    }
                }
            }
        }
    }
    let mut keys: Vec<String> = Vec::new();
    let mut map: HashMap<String, Row> = HashMap::new();
    for r in direct.into_iter().chain(inherited) {
        let k = format!("{}:{}:{}", js_tpl(r.get("mediaId")), js_tpl(r.get("metaId")), js_tpl(r.get("tagId")));
        if !map.contains_key(&k) {
            keys.push(k.clone());
        }
        map.insert(k, r);
    }
    Ok(keys.into_iter().filter_map(|k| map.remove(&k)).collect())
}

// ---------------------------------------------------------------------------
// Zod-like bundle parsing (returns the parsed, schema-ordered bundle)
// ---------------------------------------------------------------------------

struct Issues(Vec<Value>);

fn type_name(v: Option<&Value>) -> &'static str {
    match v {
        None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}

impl Issues {
    fn push(&mut self, path: &[Value], code: &str, message: String, extra: Value) {
        let mut m = Row::new();
        m.insert("code".into(), json!(code));
        if let Value::Object(e) = extra {
            for (k, v) in e {
                m.insert(k, v);
            }
        }
        m.insert("path".into(), Value::Array(path.to_vec()));
        m.insert("message".into(), json!(message));
        self.0.push(Value::Object(m));
    }
    fn invalid_type(&mut self, path: &[Value], expected: &str, got: Option<&Value>) {
        let received = type_name(got);
        let message = if got.is_none() { "Required".to_string() } else { format!("Expected {expected}, received {received}") };
        self.push(path, "invalid_type", message, json!({"expected": expected, "received": received}));
    }
}

fn p(path: &[Value], extra: impl Into<Value>) -> Vec<Value> {
    let mut v = path.to_vec();
    v.push(extra.into());
    v
}

fn check_id(issues: &mut Issues, path: &[Value], v: Option<&Value>) -> bool {
    match v {
        Some(Value::Number(n)) => {
            let f = n.as_f64().unwrap_or(0.0);
            let mut ok = true;
            if f.fract() != 0.0 {
                issues.push(path, "invalid_type", "Expected integer, received float".into(), json!({"expected": "integer", "received": "float"}));
                ok = false;
            }
            if f <= 0.0 {
                issues.push(path, "too_small", "Number must be greater than 0".into(), json!({"minimum": 0, "type": "number", "inclusive": false, "exact": false}));
                ok = false;
            }
            if f > MAX_SAFE {
                issues.push(path, "too_big", "Number must be less than or equal to 9007199254740991".into(), json!({"maximum": MAX_SAFE as i64, "type": "number", "inclusive": true, "exact": false}));
                ok = false;
            }
            ok
        }
        other => {
            issues.invalid_type(path, "number", other);
            false
        }
    }
}

fn is_scalar(v: &Value) -> bool {
    !matches!(v, Value::Array(_) | Value::Object(_))
}

fn object_of<'a>(issues: &mut Issues, path: &[Value], v: Option<&'a Value>) -> Option<&'a Row> {
    match v {
        Some(Value::Object(m)) => Some(m),
        other => {
            issues.invalid_type(path, "object", other);
            None
        }
    }
}

fn unrecognized(issues: &mut Issues, path: &[Value], m: &Row, allowed: &[&str]) {
    let extra: Vec<&String> = m.keys().filter(|k| !allowed.contains(&k.as_str())).collect();
    if !extra.is_empty() {
        let list = extra.iter().map(|k| format!("'{k}'")).collect::<Vec<_>>().join(", ");
        issues.push(path, "unrecognized_keys", format!("Unrecognized key(s) in object: {list}"), json!({"keys": extra}));
    }
}

#[derive(Clone, Copy)]
enum F {
    Id,
    Scalar,
    StrNull,
    BoolNull,
    NumNull,
}

fn relation_shape(key: &str) -> &'static [(&'static str, F)] {
    match key {
        "mediaTags" => &[("mediaId", F::Id), ("tagId", F::Id), ("metaId", F::Id)],
        "tagTags" => &[("parentTagId", F::Id), ("tagId", F::Id), ("metaId", F::Id)],
        "mediaValues" => &[("metaId", F::Id), ("value", F::Scalar), ("rawValue", F::StrNull), ("mediaId", F::Id)],
        "tagValues" => &[("metaId", F::Id), ("value", F::Scalar), ("rawValue", F::StrNull), ("tagId", F::Id)],
        "fieldAssignments" => &[("metaId", F::Id), ("mediaTypeId", F::Id), ("scraper", F::StrNull), ("show", F::BoolNull), ("order", F::NumNull)],
        "fieldPins" => &[("metaId", F::Id), ("pinnedMetaId", F::Id), ("scraper", F::StrNull), ("show", F::BoolNull), ("order", F::NumNull)],
        _ => &[],
    }
}

const ENTITY_KEYS: [&str; 5] = ["fields", "tags", "media", "mediaTypes", "marks"];
const RELATION_KEYS: [&str; 6] = ["mediaTags", "tagTags", "mediaValues", "tagValues", "fieldAssignments", "fieldPins"];
const BUNDLE_KEYS: [&str; 14] = [
    "format", "version", "exportedAt", "fields", "tags", "media", "mediaTypes", "marks", "mediaTags", "tagTags", "mediaValues", "tagValues", "fieldAssignments", "fieldPins",
];

fn parse_bundle_into(issues: &mut Issues, path: &[Value], v: Option<&Value>) -> Row {
    let mut out = Row::new();
    let Some(m) = object_of(issues, path, v) else { return out };
    match m.get("format") {
        Some(Value::String(s)) if s == METADATA_FORMAT => {}
        other => issues.push(
            &p(path, "format"),
            "invalid_literal",
            if other.is_none() { "Required".into() } else { format!("Invalid literal value, expected \"{METADATA_FORMAT}\"") },
            json!({"expected": METADATA_FORMAT, "received": other.cloned().unwrap_or(Value::Null)}),
        ),
    }
    out.insert("format".into(), json!(METADATA_FORMAT));
    match m.get("version") {
        Some(Value::Number(n)) if n.as_f64() == Some(1.0) => {}
        other => issues.push(
            &p(path, "version"),
            "invalid_literal",
            if other.is_none() { "Required".into() } else { "Invalid literal value, expected 1".into() },
            json!({"expected": 1, "received": other.cloned().unwrap_or(Value::Null)}),
        ),
    }
    out.insert("version".into(), json!(1));
    match m.get("exportedAt") {
        Some(Value::String(s)) => {
            out.insert("exportedAt".into(), json!(s));
        }
        other => issues.invalid_type(&p(path, "exportedAt"), "string", other),
    }
    for key in ENTITY_KEYS.iter().chain(RELATION_KEYS.iter()) {
        let kp = p(path, *key);
        let arr = match m.get(*key) {
            Some(Value::Array(a)) => a,
            other => {
                issues.invalid_type(&kp, "array", other);
                continue;
            }
        };
        if arr.len() > MAX_ROWS {
            issues.push(&kp, "too_big", format!("Array must contain at most {MAX_ROWS} element(s)"), json!({"maximum": MAX_ROWS, "type": "array", "inclusive": true, "exact": false}));
        }
        let mut rows = Vec::with_capacity(arr.len());
        for (i, item) in arr.iter().enumerate() {
            let ip = p(&kp, i);
            let Some(r) = object_of(issues, &ip, Some(item)) else { continue };
            if ENTITY_KEYS.contains(key) {
                for (k, v) in r {
                    if !is_scalar(v) {
                        issues.push(&p(&ip, k.as_str()), "invalid_union", "Invalid input".into(), json!({}));
                    }
                }
                check_id(issues, &p(&ip, "id"), r.get("id"));
                rows.push(Value::Object(r.clone()));
            } else {
                let shape = relation_shape(key);
                let mut o = Row::new();
                for (name, f) in shape {
                    let fp = p(&ip, *name);
                    let v = r.get(*name);
                    match f {
                        F::Id => {
                            check_id(issues, &fp, v);
                        }
                        F::Scalar => match v {
                            Some(x) if is_scalar(x) => {}
                            None => issues.invalid_type(&fp, "string", None),
                            Some(_) => issues.push(&fp, "invalid_union", "Invalid input".into(), json!({})),
                        },
                        F::StrNull => {
                            if !matches!(v, Some(Value::String(_)) | Some(Value::Null)) {
                                issues.invalid_type(&fp, "string", v)
                            }
                        }
                        F::BoolNull => {
                            if !matches!(v, Some(Value::Bool(_)) | Some(Value::Null)) {
                                issues.invalid_type(&fp, "boolean", v)
                            }
                        }
                        F::NumNull => {
                            if !matches!(v, Some(Value::Number(_)) | Some(Value::Null)) {
                                issues.invalid_type(&fp, "number", v)
                            }
                        }
                    }
                    o.insert(name.to_string(), v.cloned().unwrap_or(Value::Null));
                }
                let names: Vec<&str> = shape.iter().map(|(n, _)| *n).collect();
                unrecognized(issues, &ip, r, &names);
                rows.push(Value::Object(o));
            }
        }
        out.insert(key.to_string(), Value::Array(rows));
    }
    unrecognized(issues, path, m, &BUNDLE_KEYS);
    out
}

pub(crate) fn parse_bundle(v: Option<&Value>) -> R<Row> {
    let mut issues = Issues(vec![]);
    let out = parse_bundle_into(&mut issues, &[], v);
    if issues.0.is_empty() { Ok(out) } else { Err(MtError::Zod(issues.0)) }
}

fn parse_media_ids(issues: &mut Issues, m: &Row) -> Vec<i64> {
    let path = [json!("mediaIds")];
    match m.get("mediaIds") {
        Some(Value::Array(a)) => {
            if a.is_empty() {
                issues.push(&path, "too_small", "Array must contain at least 1 element(s)".into(), json!({"minimum": 1, "type": "array", "inclusive": true, "exact": false}));
            }
            if a.len() > 10_000 {
                issues.push(&path, "too_big", "Array must contain at most 10000 element(s)".into(), json!({"maximum": 10000, "type": "array", "inclusive": true, "exact": false}));
            }
            let mut ids = Vec::new();
            for (i, v) in a.iter().enumerate() {
                if check_id(issues, &p(&path, i), Some(v)) {
                    ids.push(v.as_f64().unwrap_or(0.0) as i64);
                }
            }
            ids
        }
        other => {
            issues.invalid_type(&path, "array", other);
            vec![]
        }
    }
}

fn arr<'a>(b: &'a Row, key: &str) -> &'a [Value] {
    b.get(key).and_then(|v| v.as_array()).map(|a| a.as_slice()).unwrap_or(&[])
}

fn rows_of(b: &Row, key: &str) -> Vec<Row> {
    arr(b, key).iter().filter_map(|v| v.as_object().cloned()).collect()
}

fn obj(v: &Value) -> &Row {
    static EMPTY: std::sync::OnceLock<Row> = std::sync::OnceLock::new();
    v.as_object().unwrap_or_else(|| EMPTY.get_or_init(Row::new))
}

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

pub(crate) fn export_metadata(conn: &Connection, media_ids: &[i64]) -> R<Row> {
    let tx = conn.unchecked_transaction()?;
    let mut wanted = IdSet::default();
    for id in media_ids {
        wanted.add(*id);
    }
    let media = selected(conn, "media", "id", &wanted)?;
    if media.len() != wanted.len() {
        return fail("Some selected cards are missing or in Trash");
    }
    let ids = ids_of(&media);
    let mut type_ids = IdSet::default();
    for r in &media {
        if let Some(id) = some_id(r.get("mediaTypeId")) {
            type_ids.add(id);
        }
    }
    let media_types = selected(conn, "mediaTypes", "id", &type_ids)?;
    let media_tags = effective_media_tags(conn, &media)?;
    let media_values = selected(conn, "mediaValues", "mediaId", &ids)?;
    let marks = selected(conn, "marks", "mediaId", &ids)?;
    let mut tag_ids = IdSet::default();
    for r in media_tags.iter().chain(marks.iter()) {
        if let Some(id) = some_id(r.get("tagId")) {
            tag_ids.add(id);
        }
    }
    let (mut tags, mut tag_tags, mut tag_values);
    loop {
        tags = selected(conn, "tags", "id", &tag_ids)?;
        tag_tags = selected(conn, "tagTags", "parentTagId", &tag_ids)?;
        tag_values = selected(conn, "tagValues", "tagId", &tag_ids)?;
        let before = tag_ids.len();
        for r in tags.iter().chain(tag_tags.iter()) {
            for k in ["tagId", "parentTagId"] {
                if truthy(r.get(k)) {
                    tag_ids.add(id_of(r.get(k)));
                }
            }
        }
        if tag_ids.len() > MAX_ROWS {
            return fail("Too many related tags");
        }
        if before == tag_ids.len() {
            break;
        }
    }
    let field_assignments = selected(conn, "fieldAssignments", "mediaTypeId", &ids_of(&media_types))?;
    let mut field_ids = IdSet::default();
    for r in media_tags.iter().chain(&media_values).chain(&tags).chain(&tag_tags).chain(&tag_values).chain(&field_assignments) {
        if let Some(id) = some_id(r.get("metaId")) {
            field_ids.add(id);
        }
    }
    let (mut fields, mut field_pins);
    loop {
        fields = selected(conn, "fields", "id", &field_ids)?;
        field_pins = selected(conn, "fieldPins", "metaId", &field_ids)?;
        let before = field_ids.len();
        for r in &fields {
            if truthy(r.get("parentMetaId")) {
                field_ids.add(id_of(r.get("parentMetaId")));
            }
        }
        for r in &field_pins {
            field_ids.add(id_of(r.get("pinnedMetaId")));
        }
        if field_ids.len() > MAX_ROWS {
            return fail("Too many related fields");
        }
        if before == field_ids.len() {
            break;
        }
    }
    let exported_field_ids = ids_of(&fields);
    let has_field = |r: &Row| exported_field_ids.has(id_of(r.get("metaId")));
    let exported_tags: Vec<Row> = tags.iter().filter(|r| has_field(r)).cloned().collect();
    let exported_tag_ids = ids_of(&exported_tags);
    let has_tag = |r: &Row| exported_tag_ids.has(id_of(r.get("tagId")));
    let types: HashMap<i64, String> = fields.iter().map(|r| (id_of(r.get("id")), js_str_or_empty(r.get("type")))).collect();
    let values = |rows: &[Row]| -> Vec<Value> {
        rows.iter()
            .filter(|r| has_field(r))
            .map(|r| {
                let mut o = r.clone();
                let raw = r.get("value").cloned().unwrap_or(Value::Null);
                o.insert("rawValue".into(), raw.clone());
                let kind = types.get(&id_of(r.get("metaId"))).cloned().unwrap_or_default();
                o.insert("value".into(), native_value(&kind, &raw));
                Value::Object(o)
            })
            .collect()
    };
    let set = |r: &Row, k: &str, keep: bool| -> Value {
        let mut o = r.clone();
        if !keep {
            o.insert(k.into(), Value::Null);
        }
        Value::Object(o)
    };
    let tag_values_kept: Vec<Row> = tag_values.iter().filter(|r| has_tag(r)).cloned().collect();
    let to_values = |rows: Vec<Row>| Value::Array(rows.into_iter().map(Value::Object).collect());
    let mut raw = Row::new();
    raw.insert("format".into(), json!(METADATA_FORMAT));
    raw.insert("version".into(), json!(1));
    raw.insert("exportedAt".into(), json!(crate::timestamps::now_iso(conn)?));
    raw.insert(
        "fields".into(),
        Value::Array(fields.iter().map(|r| set(r, "parentMetaId", exported_field_ids.has(id_of(r.get("parentMetaId"))))).collect()),
    );
    raw.insert(
        "tags".into(),
        Value::Array(exported_tags.iter().map(|r| set(r, "parentTagId", exported_tag_ids.has(id_of(r.get("parentTagId"))))).collect()),
    );
    raw.insert("media".into(), to_values(media.clone()));
    raw.insert("mediaTypes".into(), to_values(media_types.clone()));
    raw.insert("marks".into(), Value::Array(marks.iter().map(|r| set(r, "tagId", has_tag(r))).collect()));
    raw.insert("mediaTags".into(), to_values(media_tags.iter().filter(|r| has_field(r) && has_tag(r)).cloned().collect()));
    raw.insert(
        "tagTags".into(),
        to_values(tag_tags.iter().filter(|r| has_field(r) && has_tag(r) && exported_tag_ids.has(id_of(r.get("parentTagId")))).cloned().collect()),
    );
    raw.insert("mediaValues".into(), Value::Array(values(&media_values)));
    raw.insert("tagValues".into(), Value::Array(values(&tag_values_kept)));
    raw.insert("fieldAssignments".into(), to_values(field_assignments.iter().filter(|r| has_field(r)).cloned().collect()));
    raw.insert(
        "fieldPins".into(),
        to_values(field_pins.iter().filter(|r| has_field(r) && exported_field_ids.has(id_of(r.get("pinnedMetaId")))).cloned().collect()),
    );
    let bundle = parse_bundle(Some(&Value::Object(raw)))?;
    validate_bundle(&bundle)?;
    drop(tx);
    Ok(bundle)
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

fn identity(key: &str, r: &Row) -> String {
    if key == "media" {
        js_tpl(r.get("path"))
    } else {
        format!("{}:{}", normalize(r.get("name")), if key == "fields" { js_tpl(r.get("parentMetaId")) } else { String::new() })
    }
}

fn validate_bundle(bundle: &Row) -> R<()> {
    let mut id_sets: HashMap<&str, IdSet> = HashMap::new();
    for key in ENTITY_KEYS {
        let cs = columns(key);
        let mut set = IdSet::default();
        for v in arr(bundle, key) {
            let row = obj(v);
            let id = id_of(row.get("id"));
            if set.has(id) {
                return fail(format!("Duplicate {key} ID {id}"));
            }
            set.add(id);
            for k in row.keys() {
                if !cs.iter().any(|c| c.name == k) {
                    return fail(format!("Unknown {key} column: {k}"));
                }
            }
            for c in &cs {
                let v = row.get(c.name);
                match v {
                    None => return fail(format!("Missing {key}.{}", c.name)),
                    Some(Value::Null) if c.not_null => return fail(format!("Missing {key}.{}", c.name)),
                    Some(Value::Null) => continue,
                    Some(x) => {
                        let ok = match c.kind {
                            Kind::Bool => x.is_boolean(),
                            Kind::Num => x.is_number(),
                            Kind::Text => x.is_string(),
                        };
                        if !ok {
                            return fail(format!("Invalid {key}.{} type", c.name));
                        }
                    }
                }
            }
        }
        id_sets.insert(key, set);
    }
    for key in ["tags", "fields", "media", "mediaTypes"] {
        let mut names = HashSet::new();
        for v in arr(bundle, key) {
            let r = obj(v);
            let name = identity(key, r);
            if !names.insert(name) {
                let label = if truthy(r.get("name")) { js_tpl(r.get("name")) } else { js_tpl(r.get("path")) };
                return fail(format!("Duplicate {key} identity: {label}"));
            }
        }
    }
    let rf = |key: &str, value: Option<&Value>, optional: bool| -> R<()> {
        if optional && matches!(value, Some(Value::Null)) {
            return Ok(());
        }
        let ok = match value {
            Some(Value::Number(n)) => {
                let f = n.as_f64().unwrap_or(f64::NAN);
                f.fract() == 0.0 && id_sets[key].has(f as i64)
            }
            _ => false,
        };
        if ok { Ok(()) } else { fail(format!("Dangling reference to {key}: {}", js_tpl(value))) }
    };
    let fields: HashMap<i64, &Row> = arr(bundle, "fields").iter().map(|v| (id_of(obj(v).get("id")), obj(v))).collect();
    let tags: HashMap<i64, &Row> = arr(bundle, "tags").iter().map(|v| (id_of(obj(v).get("id")), obj(v))).collect();
    let field_type = |id: Option<&Value>| -> Option<Value> {
        let f = js_number(id)?;
        if f.fract() != 0.0 {
            return None;
        }
        fields.get(&(f as i64)).map(|r| r.get("type").cloned().unwrap_or(Value::Null))
    };
    for v in arr(bundle, "fields") {
        let r = obj(v);
        if !["array", "string", "number", "boolean", "date", "rating"].contains(&js_tpl(r.get("type")).as_str()) {
            return fail("Unknown field type");
        }
        if js_str_or_empty(r.get("name")).trim().is_empty() {
            return fail("Empty field name");
        }
        rf("fields", r.get("parentMetaId"), true)?;
    }
    for v in arr(bundle, "tags") {
        let r = obj(v);
        if js_tpl(r.get("name")).trim().is_empty() {
            return fail("Empty tag name");
        }
        rf("fields", r.get("metaId"), false)?;
        rf("tags", r.get("parentTagId"), true)?;
        if field_type(r.get("metaId")) != Some(json!("array")) {
            return fail("A tag must belong to an array field");
        }
    }
    for v in arr(bundle, "media") {
        let r = obj(v);
        if js_str_or_empty(r.get("path")).trim().is_empty() {
            return fail("Empty media path");
        }
        rf("mediaTypes", r.get("mediaTypeId"), true)?;
    }
    for v in arr(bundle, "marks") {
        let r = obj(v);
        rf("media", r.get("mediaId"), false)?;
        rf("tags", r.get("tagId"), true)?;
    }
    for (key, owner_key, owner) in [("mediaTags", "mediaId", "media"), ("tagTags", "parentTagId", "tags")] {
        for v in arr(bundle, key) {
            let r = obj(v);
            rf(owner, r.get(owner_key), false)?;
            rf("tags", r.get("tagId"), false)?;
            rf("fields", r.get("metaId"), false)?;
            let tag_meta = tags.get(&id_of(r.get("tagId"))).and_then(|t| t.get("metaId"));
            if !js_eq(tag_meta, r.get("metaId")) {
                return fail("Tag category does not match relation");
            }
        }
    }
    for (key, owner_key, owner) in [("mediaValues", "mediaId", "media"), ("tagValues", "tagId", "tags")] {
        for v in arr(bundle, key) {
            let r = obj(v);
            rf(owner, r.get(owner_key), false)?;
            rf("fields", r.get("metaId"), false)?;
            let kind = match field_type(r.get("metaId")) {
                Some(t) => js_str(&t),
                None => "undefined".into(),
            };
            let native = native_value(&kind, r.get("rawValue").unwrap_or(&Value::Null));
            if kind == "array" || !js_eq(r.get("value"), Some(&native)) {
                return fail("Value type does not match its field or rawValue");
            }
        }
    }
    for v in arr(bundle, "fieldAssignments") {
        let r = obj(v);
        rf("fields", r.get("metaId"), false)?;
        rf("mediaTypes", r.get("mediaTypeId"), false)?;
    }
    for v in arr(bundle, "fieldPins") {
        let r = obj(v);
        rf("fields", r.get("metaId"), false)?;
        rf("fields", r.get("pinnedMetaId"), false)?;
    }
    for (key, keys) in [
        ("mediaTags", &["mediaId", "metaId", "tagId"][..]),
        ("tagTags", &["parentTagId", "metaId", "tagId"][..]),
        ("mediaValues", &["mediaId", "metaId"][..]),
        ("tagValues", &["tagId", "metaId"][..]),
        ("fieldAssignments", &["metaId", "mediaTypeId"][..]),
        ("fieldPins", &["metaId", "pinnedMetaId"][..]),
    ] {
        let mut seen = HashSet::new();
        for v in arr(bundle, key) {
            let r = obj(v);
            let k = keys.iter().map(|k| js_str_or_empty(r.get(*k))).collect::<Vec<_>>().join(":");
            if !seen.insert(k) {
                return fail(format!("Duplicate {key} relation"));
            }
        }
    }
    topological(&rows_of(bundle, "fields"), "parentMetaId")?;
    topological(&rows_of(bundle, "tags"), "parentTagId")?;
    Ok(())
}

fn topological(rows: &[Row], parent: &str) -> R<Vec<Row>> {
    let by_id: HashMap<i64, &Row> = rows.iter().map(|r| (id_of(r.get("id")), r)).collect();
    let mut done = HashSet::new();
    let mut out = Vec::new();
    for row in rows {
        let mut chain: Vec<&Row> = Vec::new();
        let mut visiting = HashSet::new();
        let mut current = Some(row);
        while let Some(cur) = current {
            let cid = id_of(cur.get("id"));
            if done.contains(&cid) {
                break;
            }
            if !visiting.insert(cid) {
                return fail(format!("Cycle in {parent}"));
            }
            chain.push(cur);
            let parent_id = cur.get(parent);
            current = if truthy(parent_id) { by_id.get(&id_of(parent_id)).copied() } else { None };
            if truthy(parent_id) && current.is_none() {
                return fail(format!("Dangling {parent}"));
            }
        }
        for entry in chain.into_iter().rev() {
            done.insert(id_of(entry.get("id")));
            out.push(entry.clone());
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Import / preview
// ---------------------------------------------------------------------------

struct Snapshot {
    token: String,
    matches: HashMap<&'static str, Vec<Row>>,
    effective_tags: Vec<Row>,
}

fn import_snapshot(conn: &Connection, bundle: &Row) -> R<Snapshot> {
    let mut hash = Sha256::new();
    hash.update(stringify(&Value::Object(bundle.clone())).as_bytes());
    let mut matches: HashMap<&'static str, Vec<Row>> = HashMap::new();
    for key in ["media", "tags", "fields", "mediaTypes"] {
        let ident = if key == "media" { "path" } else { "name" };
        let expression = if key == "media" { "path" } else { "lower(trim(name))" };
        let parameter = if key == "media" { "value" } else { "lower(trim(value))" };
        let list = Value::Array(arr(bundle, key).iter().map(|v| obj(v).get(ident).cloned().unwrap_or(Value::Null)).collect());
        let rows = read(conn, key, &format!("{expression} IN (SELECT {parameter} FROM json_each(?))"), &[Sql::Text(stringify(&list))])?;
        hash.update(canonical_rows(&rows).as_bytes());
        matches.insert(key, rows);
    }
    let media_ids = ids_of(&matches["media"]);
    let tag_ids = ids_of(&matches["tags"]);
    let field_ids = ids_of(&matches["fields"]);
    for (key, owner, ids) in [
        ("mediaTags", "mediaId", &media_ids),
        ("mediaValues", "mediaId", &media_ids),
        ("marks", "mediaId", &media_ids),
        ("tagTags", "parentTagId", &tag_ids),
        ("tagValues", "tagId", &tag_ids),
        ("fieldAssignments", "metaId", &field_ids),
        ("fieldPins", "metaId", &field_ids),
    ] {
        hash.update(canonical_rows(&selected(conn, key, owner, ids)?).as_bytes());
    }
    let effective_tags = effective_media_tags(conn, &matches["media"])?;
    hash.update(canonical_rows(&effective_tags).as_bytes());
    let seq = query_rows(conn, "SELECT name, seq FROM sqlite_sequence WHERE name IN ('media', 'tags', 'meta', 'mediaTypes')", &[])?;
    hash.update(canonical_rows(&seq).as_bytes());
    let token = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(Snapshot { token, matches, effective_tags })
}

pub(crate) struct ImportOptions {
    pub token: String,
    pub resolutions: Row,
}

struct Conflicts<'a> {
    list: Vec<Value>,
    options: Option<&'a ImportOptions>,
}

impl Conflicts<'_> {
    fn resolve(&mut self, key: &str, entity: &str, label: &str, current: Row, incoming: Row, blocked: bool) -> bool {
        let current = Value::Object(current);
        let incoming = Value::Object(incoming);
        if canonical(&current) == canonical(&incoming) {
            return false;
        }
        self.list.push(json!({"key": key, "entity": entity, "name": label, "current": current, "incoming": incoming, "blocked": blocked}));
        !blocked && self.options.and_then(|o| o.resolutions.get(key)).and_then(|v| v.as_str()) == Some("replace")
    }
}

fn without_id(r: &Row) -> Row {
    r.iter().filter(|(k, _)| k.as_str() != "id").map(|(k, v)| (k.clone(), v.clone())).collect()
}

fn mapped(map: &HashMap<i64, i64>, v: Option<&Value>) -> Value {
    map.get(&id_of(v)).map(|t| json!(t)).unwrap_or(Value::Null)
}

pub(crate) fn transfer_metadata(conn: &Connection, bundle: &Row, options: Option<&ImportOptions>) -> R<Value> {
    validate_bundle(bundle)?;
    let tx = conn.unchecked_transaction()?;
    let snap = import_snapshot(conn, bundle)?;
    let mut tags_by_media: HashMap<i64, Vec<Row>> = HashMap::new();
    for r in &snap.effective_tags {
        tags_by_media.entry(id_of(r.get("mediaId"))).or_default().push(r.clone());
    }
    if let Some(o) = options {
        if o.token != snap.token {
            return http_err(409, "Library changed. Preview the import again.");
        }
    }
    let initial_media = ids_of(&snap.matches["media"]);
    let initial_tags = ids_of(&snap.matches["tags"]);
    let mut conflicts = Conflicts { list: vec![], options };
    let mut maps: HashMap<&str, HashMap<i64, i64>> = ["fields", "tags", "media", "mediaTypes"].iter().map(|k| (*k, HashMap::new())).collect();

    for key in ["mediaTypes", "fields", "tags", "media"] {
        let mut by_identity: HashMap<String, Vec<&Row>> = HashMap::new();
        for row in &snap.matches[key] {
            by_identity.entry(identity(key, row)).or_default().push(row);
        }
        let ordered = match key {
            "fields" => topological(&rows_of(bundle, "fields"), "parentMetaId")?,
            "tags" => topological(&rows_of(bundle, "tags"), "parentTagId")?,
            _ => rows_of(bundle, key),
        };
        let mut matched = HashSet::new();
        for r in &ordered {
            let mut row = r.clone();
            if key == "fields" && truthy(row.get("parentMetaId")) {
                let v = mapped(&maps["fields"], row.get("parentMetaId"));
                row.insert("parentMetaId".into(), v);
            }
            if key == "tags" {
                let v = mapped(&maps["fields"], row.get("metaId"));
                row.insert("metaId".into(), v);
                if truthy(row.get("parentTagId")) {
                    let v = mapped(&maps["tags"], row.get("parentTagId"));
                    row.insert("parentTagId".into(), v);
                }
            }
            if key == "media" && truthy(row.get("mediaTypeId")) {
                let v = mapped(&maps["mediaTypes"], row.get("mediaTypeId"));
                row.insert("mediaTypeId".into(), v);
            }
            let candidates = by_identity.get(&identity(key, &row)).cloned().unwrap_or_default();
            if candidates.len() > 1 {
                return fail(format!("Ambiguous {key} match: {}", js_tpl(row.get("name"))));
            }
            let current = candidates.first().copied();
            if let Some(c) = current {
                if matched.contains(&id_of(c.get("id"))) {
                    return fail(format!("Multiple incoming {key} match the same item"));
                }
            }
            let target = match current {
                Some(c) => id_of(c.get("id")),
                None => write(conn, key, &row, None)?,
            };
            matched.insert(target);
            maps.get_mut(key).unwrap().insert(id_of(r.get("id")), target);
            let Some(current) = current else { continue };
            let blocked = ((key == "fields" || key == "mediaTypes") && !js_eq(current.get("type"), row.get("type")))
                || (key == "tags" && !js_eq(current.get("metaId"), row.get("metaId")));
            if key == "media" || key == "tags" {
                continue;
            }
            let ck = format!("{key}:{}", js_tpl(r.get("id")));
            if conflicts.resolve(&ck, key, &js_tpl(row.get("name")), without_id(current), without_id(&row), blocked) {
                write(conn, key, &row, Some(target))?;
            }
        }
    }

    let remap = |r: &Row| -> Row {
        let mut out = r.clone();
        for (column, map) in [("mediaId", "media"), ("metaId", "fields"), ("pinnedMetaId", "fields"), ("tagId", "tags"), ("parentTagId", "tags")] {
            if let Some(v) = out.get(column) {
                if !v.is_null() {
                    let nv = mapped(&maps[map], Some(v));
                    out.insert(column.into(), nv);
                }
            }
        }
        if let Some(raw) = out.get("rawValue").cloned() {
            out.insert("value".into(), raw);
            out = without_key(&out, "rawValue");
        }
        out
    };

    for key in ["tags", "media"] {
        for r in rows_of(bundle, key) {
            let source_id = id_of(r.get("id"));
            let target = maps[key].get(&source_id).copied().unwrap_or(0);
            let current = read(conn, key, "id = ?", &[Sql::Integer(target)])?.into_iter().next().unwrap_or_default();
            let mut incoming = r.clone();
            incoming.insert("id".into(), json!(target));
            if key == "tags" {
                incoming.insert("metaId".into(), mapped(&maps["fields"], r.get("metaId")));
                let parent = if truthy(r.get("parentTagId")) { mapped(&maps["tags"], r.get("parentTagId")) } else { Value::Null };
                incoming.insert("parentTagId".into(), parent);
            }
            if key == "media" {
                let t = if truthy(r.get("mediaTypeId")) { mapped(&maps["mediaTypes"], r.get("mediaTypeId")) } else { Value::Null };
                incoming.insert("mediaTypeId".into(), t);
            }
            let spec: &[(&str, &str)] = if key == "media" {
                &[("mediaTags", "mediaId"), ("mediaValues", "mediaId"), ("marks", "mediaId")]
            } else {
                &[("tagTags", "parentTagId"), ("tagValues", "tagId")]
            };
            let mut rels: Vec<(&str, Vec<Row>)> = Vec::new();
            for (rel, column) in spec {
                let rows = rows_of(bundle, rel)
                    .iter()
                    .filter(|x| js_eq(x.get(*column), r.get("id")))
                    .map(|x| without_key(&remap(x), "id"))
                    .collect();
                rels.push((rel, rows));
            }
            let mut current_rels: Vec<(&str, Vec<Row>)> = Vec::new();
            for (rel, column) in spec {
                let rows: Vec<Row> = if *rel == "mediaTags" {
                    tags_by_media.get(&target).cloned().unwrap_or_default()
                } else {
                    read(conn, rel, &format!("{} = ?", quote(column)), &[Sql::Integer(target)])?
                };
                current_rels.push((rel, rows.iter().map(|x| without_key(x, "id")).collect()));
            }
            let was_existing = if key == "media" { initial_media.has(target) } else { initial_tags.has(target) };
            let incoming_media_tags: Vec<String> = rels.iter().find(|(k, _)| *k == "mediaTags").map(|(_, v)| v.iter().map(|x| canonical(&Value::Object(x.clone()))).collect()).unwrap_or_default();
            let inherited_removal = if key == "media" {
                let direct: Vec<String> = read(conn, "mediaTags", "mediaId = ?", &[Sql::Integer(target)])?
                    .into_iter()
                    .map(|x| canonical(&Value::Object(x)))
                    .collect();
                tags_by_media.get(&target).map(|edges| {
                    edges.iter().any(|e| {
                        let c = canonical(&Value::Object(e.clone()));
                        !direct.contains(&c) && !incoming_media_tags.contains(&c)
                    })
                }).unwrap_or(false)
            } else {
                false
            };
            let blocked = (key == "tags" && !js_eq(current.get("metaId"), incoming.get("metaId"))) || inherited_removal;
            let apply = !was_existing || {
                let label = if truthy(r.get("name")) { js_tpl(r.get("name")) } else { js_tpl(r.get("path")) };
                let mut cur = without_id(&current);
                for (rel, rows) in &current_rels {
                    cur.insert(rel.to_string(), Value::Array(rows.iter().cloned().map(Value::Object).collect()));
                }
                let mut inc = without_id(&incoming);
                for (rel, rows) in &rels {
                    inc.insert(rel.to_string(), Value::Array(rows.iter().cloned().map(Value::Object).collect()));
                }
                conflicts.resolve(&format!("{key}:{}", js_tpl(r.get("id"))), key, &label, cur, inc, blocked)
            };
            if apply {
                write(conn, key, &incoming, Some(target))?;
                for (rel, rows) in &rels {
                    let column = if key == "media" { "mediaId" } else if *rel == "tagTags" { "parentTagId" } else { "tagId" };
                    conn.execute(
                        &format!(
                            "DELETE FROM {} WHERE {} = ?{}",
                            quote(table(rel)),
                            quote(column),
                            if *rel == "marks" { " AND (deletedAt IS NULL OR deletedAt = '')" } else { "" }
                        ),
                        [target],
                    )?;
                    for row in rows {
                        write(conn, rel, row, None)?;
                    }
                }
            }
        }
    }

    for key in ["fieldAssignments", "fieldPins"] {
        for r in rows_of(bundle, key) {
            let mut row = remap(&r);
            if key == "fieldAssignments" {
                row.insert("mediaTypeId".into(), mapped(&maps["mediaTypes"], r.get("mediaTypeId")));
            }
            let keys: [&str; 2] = if key == "fieldAssignments" { ["metaId", "mediaTypeId"] } else { ["metaId", "pinnedMetaId"] };
            let where_ = keys.iter().map(|k| format!("{} = ?", quote(k))).collect::<Vec<_>>().join(" AND ");
            let params: Vec<Sql> = keys.iter().map(|k| to_sql(row.get(*k).unwrap_or(&Value::Null))).collect();
            let current = read(conn, key, &where_, &params)?.into_iter().next();
            match current {
                None => {
                    write(conn, key, &row, None)?;
                }
                Some(current) => {
                    let ck = format!("{key}:{}", keys.iter().map(|k| js_str_or_empty(r.get(*k))).collect::<Vec<_>>().join(":"));
                    let label = keys.iter().map(|k| js_str_or_empty(row.get(*k))).collect::<Vec<_>>().join(" / ");
                    if conflicts.resolve(&ck, key, &label, current, row.clone(), false) {
                        conn.execute(&format!("DELETE FROM {} WHERE {where_}", quote(table(key))), rusqlite::params_from_iter(params.iter()))?;
                        write(conn, key, &row, None)?;
                    }
                }
            }
        }
    }

    for (key, parent) in [("tags", "parentTagId"), ("fields", "parentMetaId")] {
        let mut cache: HashMap<i64, Option<Row>> = HashMap::new();
        let mut done = HashSet::new();
        for target in maps[key].values() {
            let mut seen: Vec<i64> = Vec::new();
            let mut id = Some(*target);
            while let Some(cur) = id.filter(|i| *i != 0 && !done.contains(i)) {
                if seen.contains(&cur) {
                    return fail(format!("Import would create a cycle in {parent}"));
                }
                seen.push(cur);
                if !cache.contains_key(&cur) {
                    let row = read(conn, key, "id = ?", &[Sql::Integer(cur)])?.into_iter().next();
                    cache.insert(cur, row);
                }
                id = cache[&cur].as_ref().and_then(|row| if truthy(row.get(parent)) { Some(id_of(row.get(parent))) } else { None });
            }
            done.extend(seen);
        }
    }

    let result = json!({
        "token": snap.token,
        "conflicts": conflicts.list,
        "counts": {
            "media": arr(bundle, "media").len(),
            "fields": arr(bundle, "fields").len(),
            "tags": arr(bundle, "tags").len(),
            "marks": arr(bundle, "marks").len(),
        }
    });
    let Some(o) = options else {
        drop(tx);
        return Ok(result);
    };
    let list = &result["conflicts"];
    let list = list.as_array().cloned().unwrap_or_default();
    if list.iter().any(|c| c["blocked"].as_bool() == Some(true) || !o.resolutions.contains_key(c["key"].as_str().unwrap_or(""))) {
        let mut body = Row::new();
        body.insert("conflicts".into(), Value::Array(list));
        return Err(MtError::Http(409, "Resolve every conflict before importing".into(), body));
    }
    if o.resolutions.keys().any(|k| !list.iter().any(|c| c["key"].as_str() == Some(k.as_str()))) {
        return fail("Unknown conflict resolution");
    }
    tx.commit()?;
    Ok(result)
}

fn without_key(r: &Row, key: &str) -> Row {
    r.iter().filter(|(k, _)| k.as_str() != key).map(|(k, v)| (k.clone(), v.clone())).collect()
}

// ---------------------------------------------------------------------------
// Sidecars
// ---------------------------------------------------------------------------

fn xml(v: Option<&Value>) -> String {
    let s = js_str_or_empty(v);
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' => {}
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

pub(crate) fn metadata_xml(bundle: &Row, format: &str) -> String {
    let card = arr(bundle, "media").first().map(obj).cloned().unwrap_or_default();
    let tag_ids: HashSet<i64> = arr(bundle, "mediaTags")
        .iter()
        .map(obj)
        .filter(|r| js_eq(r.get("mediaId"), card.get("id")))
        .map(|r| id_of(r.get("tagId")))
        .collect();
    let keywords: Vec<Value> = arr(bundle, "tags")
        .iter()
        .map(obj)
        .filter(|r| tag_ids.contains(&id_of(r.get("id"))))
        .map(|r| r.get("name").cloned().unwrap_or(Value::Null))
        .collect();
    let rating = card.get("rating").and_then(|v| v.as_f64()).filter(|f| (0.0..=5.0).contains(f));
    let title = xml(if truthy(card.get("name")) { card.get("name") } else { card.get("basename") });
    let payload = xml(Some(&Value::String(stringify(&Value::Object(bundle.clone())))));
    if format == "nfo" {
        return format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<movie xmlns:mc=\"https://mediachips.app/ns/metadata/1.0/\">\n<title>{title}</title>\n<uniqueid type=\"mediachips\" default=\"true\">{}</uniqueid>\n{}{}\n<playcount>{}</playcount>\n<mc:metadata>{payload}</mc:metadata>\n</movie>\n",
            js_tpl(card.get("id")),
            rating.map(|r| format!("<userrating>{}</userrating>\n", js_num(r * 2.0))).unwrap_or_default(),
            keywords.iter().map(|k| format!("<tag>{}</tag>", xml(Some(k)))).collect::<Vec<_>>().join("\n"),
            xml(Some(card.get("views").filter(|v| !v.is_null()).unwrap_or(&json!(0)))),
        );
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n<rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:mc=\"https://mediachips.app/ns/metadata/1.0/\">\n<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">{title}</rdf:li></rdf:Alt></dc:title>\n<dc:subject><rdf:Bag>{}</rdf:Bag></dc:subject>\n{}{}<mc:metadata>{payload}</mc:metadata>\n</rdf:Description></rdf:RDF></x:xmpmeta>\n",
        keywords.iter().map(|k| format!("<rdf:li>{}</rdf:li>", xml(Some(k)))).collect::<String>(),
        rating.map(|r| format!("<xmp:Rating>{}</xmp:Rating>\n", js_num(r))).unwrap_or_default(),
        if truthy(card.get("mediaCreatedAt")) { format!("<xmp:CreateDate>{}</xmp:CreateDate>\n", xml(card.get("mediaCreatedAt"))) } else { String::new() },
    )
}

/// `path.win32.extname`.
fn win32_extname(p: &str) -> &str {
    let base_start = p.rfind(['/', '\\']).map(|i| i + 1).unwrap_or(0);
    let base_start = if base_start == 0 && p.len() >= 2 && p.as_bytes()[1] == b':' { 2 } else { base_start };
    let base = &p[base_start..];
    match base.rfind('.') {
        Some(i) if i > 0 && !base.chars().all(|c| c == '.') => &base[i..],
        _ => "",
    }
}

fn sidecars(conn: &Connection, media_ids: &[i64], formats: &[String], token: Option<&str>) -> R<Value> {
    let mut files: Vec<(String, String, bool)> = Vec::new();
    let mut seen = HashSet::new();
    let mut unique = IdSet::default();
    for id in media_ids {
        unique.add(*id);
    }
    let mut unique_formats: Vec<&String> = Vec::new();
    for f in formats {
        if !unique_formats.contains(&f) {
            unique_formats.push(f);
        }
    }
    for id in &unique.order {
        let mut bundle = export_metadata(conn, &[*id])?;
        let card = arr(&bundle, "media").first().map(obj).cloned().unwrap_or_default();
        bundle.insert("exportedAt".into(), json!(js_tpl(card.get("updatedAt"))));
        let original = js_tpl(card.get("path"));
        let is_file = std::fs::metadata(&original).map(|m| m.is_file()).unwrap_or(false);
        if !win32_is_absolute(&original) || original.contains("://") || original.contains("!/") || !is_file {
            return http_err(400, "Sidecars require an existing local original file");
        }
        let stem = &original[..original.len() - win32_extname(&original).len()];
        for format in &unique_formats {
            let target = if format.as_str() == "json" { format!("{original}{METADATA_EXTENSION}") } else { format!("{stem}.{format}") };
            if target == original || seen.contains(&target) {
                return http_err(409, format!("Sidecar paths collide: {target}"));
            }
            seen.insert(target.clone());
            let content = if format.as_str() == "json" {
                stringify_pretty(&Value::Object(bundle.clone())) + "\n"
            } else {
                metadata_xml(&bundle, format)
            };
            let exists = std::fs::symlink_metadata(&target).is_ok();
            files.push((target, content, exists));
        }
    }
    let plan = Value::Array(files.iter().map(|(p, c, e)| json!({"path": p, "content": c, "exists": e})).collect());
    let current = Sha256::digest(stringify(&plan).as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>();
    if let Some(t) = token {
        if t != current {
            return http_err(409, "Sidecar plan changed. Preview again.");
        }
        if files.iter().any(|f| f.2) {
            return http_err(409, "Sidecar files already exist");
        }
        let mut created: Vec<&String> = Vec::new();
        let mut result: std::io::Result<()> = Ok(());
        for (path, content, _) in &files {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(mut f) => {
                    created.push(path);
                    if let Err(e) = f.write_all(content.as_bytes()) {
                        result = Err(e);
                        break;
                    }
                }
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
        }
        if let Err(e) = result {
            for p in created {
                let _ = std::fs::remove_file(p);
            }
            return Err(MtError::Other(e.to_string()));
        }
    }
    Ok(json!({
        "token": current,
        "files": files.iter().map(|(p, _, e)| json!({"path": p, "exists": e})).collect::<Vec<_>>(),
        "written": token.is_some(),
    }))
}

// ---------------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------------

fn no_store(mut res: Response) -> Response {
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

fn json_response(status: u16, body: &Value) -> Response {
    no_store(
        Response::builder()
            .status(StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
            .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
            .body(Body::from(stringify(body)))
            .unwrap_or_default(),
    )
}

fn error_response(e: MtError) -> Response {
    match e {
        MtError::Zod(issues) => json_response(400, &json!({"message": "Invalid metadata document", "errors": issues})),
        MtError::Http(status, message, body) => {
            let mut m = Row::new();
            m.insert("message".into(), json!(if message.is_empty() { "Metadata transfer failed".to_string() } else { message }));
            for (k, v) in body {
                m.insert(k, v);
            }
            json_response(status, &Value::Object(m))
        }
        MtError::Other(message) => {
            eprintln!("metadata-transfer: {message}");
            json_response(500, &json!({"message": if message.is_empty() { "Metadata transfer failed".to_string() } else { message }}))
        }
    }
}

/// Router fallback: `res.sendStatus(404)`.
pub async fn not_found() -> Response {
    no_store(
        Response::builder()
            .status(StatusCode::NOT_FOUND)
            .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
            .body(Body::from("Not Found"))
            .unwrap_or_default(),
    )
}

fn db_path(q: &Query_) -> String {
    q.get("path").cloned().filter(|p| !p.is_empty()).or_else(runtime::active_db).unwrap_or_default()
}

fn open(path: &str) -> R<db::DbConn> {
    db::open_rw(path).map_err(|e| MtError::Other(e.to_string()))
}

/// Express 5 leaves `req.body` undefined without a JSON body.
fn parse_body(bytes: &Bytes) -> R<Option<Value>> {
    if bytes.is_empty() {
        return Ok(None);
    }
    serde_json::from_slice(bytes).map(Some).map_err(|_| MtError::Http(400, "Invalid metadata document".into(), Row::new()))
}

async fn run(f: impl FnOnce() -> R<Response> + Send + 'static) -> Response {
    match tokio::task::spawn_blocking(f).await {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => error_response(e),
        Err(e) => error_response(MtError::Other(e.to_string())),
    }
}

fn root_object(issues: &mut Issues, body: Option<&Value>) -> Option<Row> {
    object_of(issues, &[], body).cloned()
}

fn zod_or<T>(issues: Issues, v: T) -> R<T> {
    if issues.0.is_empty() { Ok(v) } else { Err(MtError::Zod(issues.0)) }
}

/// POST /api/metadata-transfer/export
pub async fn export(Query(q): Query<Query_>, body: Bytes) -> Response {
    let path = db_path(&q);
    run(move || {
        let body = parse_body(&body)?;
        let mut issues = Issues(vec![]);
        let ids = match root_object(&mut issues, body.as_ref()) {
            Some(m) => {
                let ids = parse_media_ids(&mut issues, &m);
                unrecognized(&mut issues, &[], &m, &["mediaIds"]);
                ids
            }
            None => vec![],
        };
        let ids = zod_or(issues, ids)?;
        let conn = open(&path)?;
        let bundle = export_metadata(&conn, &ids)?;
        let mut res = json_response(200, &Value::Object(bundle));
        res.headers_mut().insert(header::CONTENT_DISPOSITION, HeaderValue::from_static("attachment; filename=\"metadata.mediachips.json\""));
        Ok(res)
    })
    .await
}

/// POST /api/metadata-transfer/preview
pub async fn preview(Query(q): Query<Query_>, body: Bytes) -> Response {
    let path = db_path(&q);
    run(move || {
        let body = parse_body(&body)?;
        let bundle = parse_bundle(body.as_ref())?;
        let conn = open(&path)?;
        Ok(json_response(200, &transfer_metadata(&conn, &bundle, None)?))
    })
    .await
}

/// POST /api/metadata-transfer/preview-file
pub async fn preview_file(Query(q): Query<Query_>, body: Bytes) -> Response {
    let path = db_path(&q);
    run(move || {
        let body = parse_body(&body)?;
        let mut issues = Issues(vec![]);
        let mut file_path = String::new();
        if let Some(m) = root_object(&mut issues, body.as_ref()) {
            match m.get("filePath") {
                Some(Value::String(s)) if !s.is_empty() => file_path = s.clone(),
                Some(Value::String(_)) => issues.push(
                    &[json!("filePath")],
                    "too_small",
                    "String must contain at least 1 character(s)".into(),
                    json!({"minimum": 1, "type": "string", "inclusive": true, "exact": false}),
                ),
                other => issues.invalid_type(&[json!("filePath")], "string", other),
            }
        }
        let file_path = zod_or(issues, file_path)?;
        if !win32_is_absolute(&file_path) || win32_extname(&file_path).to_lowercase() != ".json" {
            return http_err(400, "Invalid metadata document");
        }
        let access = check_access(&file_path, false).map_err(|e| MtError::Http(e.status, e.message, Row::new()))?;
        const MAX: u64 = 50 * 1024 * 1024;
        let meta = std::fs::metadata(&access.physical).map_err(|e| MtError::Other(e.to_string()))?;
        if !meta.is_file() {
            return http_err(400, "Invalid metadata document");
        }
        if meta.len() > MAX {
            return http_err(413, "Metadata file exceeds 50 MB");
        }
        let bytes = std::fs::read(&access.physical).map_err(|e| MtError::Other(e.to_string()))?;
        if bytes.len() as u64 > MAX {
            return http_err(413, "Metadata file exceeds 50 MB");
        }
        let text = String::from_utf8_lossy(&bytes);
        let input: Value = serde_json::from_str(&text).map_err(|_| MtError::Http(400, "Invalid metadata document".into(), Row::new()))?;
        let bundle = parse_bundle(Some(&input))?;
        let conn = open(&path)?;
        let preview = transfer_metadata(&conn, &bundle, None)?;
        Ok(json_response(200, &json!({"bundle": Value::Object(bundle), "preview": preview})))
    })
    .await
}

/// POST /api/metadata-transfer/import
pub async fn import(Query(q): Query<Query_>, body: Bytes) -> Response {
    let path = db_path(&q);
    run(move || {
        let body = parse_body(&body)?;
        let mut issues = Issues(vec![]);
        let mut parsed = None;
        if let Some(m) = root_object(&mut issues, body.as_ref()) {
            let bundle = parse_bundle_into(&mut issues, &[json!("bundle")], m.get("bundle"));
            let token = match m.get("token") {
                Some(Value::String(s)) => {
                    if s.chars().count() != 64 {
                        let (code, msg) = if s.chars().count() < 64 {
                            ("too_small", "String must contain exactly 64 character(s)")
                        } else {
                            ("too_big", "String must contain exactly 64 character(s)")
                        };
                        issues.push(&[json!("token")], code, msg.into(), json!({"exact": true, "type": "string", "inclusive": true}));
                    }
                    s.clone()
                }
                other => {
                    issues.invalid_type(&[json!("token")], "string", other);
                    String::new()
                }
            };
            let resolutions = match m.get("resolutions") {
                Some(Value::Object(r)) => {
                    for (k, v) in r {
                        if !matches!(v.as_str(), Some("keep") | Some("replace")) {
                            issues.push(
                                &[json!("resolutions"), json!(k)],
                                "invalid_enum_value",
                                format!("Invalid enum value. Expected 'keep' | 'replace', received '{}'", js_str(v)),
                                json!({"options": ["keep", "replace"], "received": v}),
                            );
                        }
                    }
                    r.clone()
                }
                other => {
                    issues.invalid_type(&[json!("resolutions")], "object", other);
                    Row::new()
                }
            };
            unrecognized(&mut issues, &[], &m, &["bundle", "token", "resolutions"]);
            parsed = Some((bundle, ImportOptions { token, resolutions }));
        }
        let (bundle, options) = zod_or(issues, parsed)?.unwrap_or_else(|| (Row::new(), ImportOptions { token: String::new(), resolutions: Row::new() }));
        let conn = open(&path)?;
        Ok(json_response(200, &transfer_metadata(&conn, &bundle, Some(&options))?))
    })
    .await
}

/// POST /api/metadata-transfer/sidecars
pub async fn sidecars_handler(Query(q): Query<Query_>, body: Bytes) -> Response {
    let path = db_path(&q);
    run(move || {
        let body = parse_body(&body)?;
        let mut issues = Issues(vec![]);
        let mut parsed = None;
        if let Some(m) = root_object(&mut issues, body.as_ref()) {
            let ids = parse_media_ids(&mut issues, &m);
            let mut formats = Vec::new();
            match m.get("formats") {
                Some(Value::Array(a)) => {
                    if a.is_empty() {
                        issues.push(&[json!("formats")], "too_small", "Array must contain at least 1 element(s)".into(), json!({"minimum": 1, "type": "array", "inclusive": true, "exact": false}));
                    }
                    if a.len() > 3 {
                        issues.push(&[json!("formats")], "too_big", "Array must contain at most 3 element(s)".into(), json!({"maximum": 3, "type": "array", "inclusive": true, "exact": false}));
                    }
                    for (i, v) in a.iter().enumerate() {
                        match v.as_str() {
                            Some(s @ ("json" | "xmp" | "nfo")) => formats.push(s.to_string()),
                            _ => issues.push(
                                &[json!("formats"), json!(i)],
                                "invalid_enum_value",
                                format!("Invalid enum value. Expected 'json' | 'xmp' | 'nfo', received '{}'", js_str(v)),
                                json!({"options": ["json", "xmp", "nfo"], "received": v}),
                            ),
                        }
                    }
                }
                other => issues.invalid_type(&[json!("formats")], "array", other),
            }
            let token = match m.get("token") {
                None => None,
                Some(Value::String(s)) => {
                    if s.chars().count() != 64 {
                        let code = if s.chars().count() < 64 { "too_small" } else { "too_big" };
                        issues.push(&[json!("token")], code, "String must contain exactly 64 character(s)".into(), json!({"exact": true, "type": "string", "inclusive": true}));
                    }
                    Some(s.clone())
                }
                other => {
                    issues.invalid_type(&[json!("token")], "string", other);
                    None
                }
            };
            unrecognized(&mut issues, &[], &m, &["mediaIds", "formats", "token"]);
            parsed = Some((ids, formats, token));
        }
        let (ids, formats, token) = zod_or(issues, parsed)?.unwrap_or_default();
        let conn = open(&path)?;
        Ok(json_response(200, &sidecars(&conn, &ids, &formats, token.as_deref())?))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_value_matches_js() {
        assert_eq!(native_value("number", &json!(" 12 ")), json!(12));
        assert_eq!(native_value("rating", &json!("2.5")), json!(2.5));
        assert_eq!(native_value("number", &json!("abc")), json!("abc"));
        assert_eq!(native_value("boolean", &json!("1")), json!(true));
        assert_eq!(native_value("boolean", &json!("no")), json!("no"));
        assert_eq!(native_value("string", &json!("")), json!(""));
        assert_eq!(native_value("number", &Value::Null), Value::Null);
    }

    #[test]
    fn canonical_is_order_insensitive() {
        let a = json!({"b": 1, "a": [{"y": 2, "x": 1}, 3]});
        let b = json!({"a": [3, {"x": 1, "y": 2.0}], "b": 1.0});
        assert_eq!(canonical(&a), canonical(&b));
        assert_eq!(stringify(&json!({"a": 1.0, "b": [true, null, "x"]})), r#"{"a":1,"b":[true,null,"x"]}"#);
    }

    #[test]
    fn bundle_parsing_reorders_and_rejects() {
        let raw = json!({"format": METADATA_FORMAT, "version": 1, "exportedAt": "x", "fields": [], "tags": [], "media": [], "mediaTypes": [], "marks": [],
            "mediaTags": [], "tagTags": [], "mediaValues": [{"mediaId": 1, "rawValue": "1", "value": 1, "metaId": 2}], "tagValues": [], "fieldAssignments": [], "fieldPins": []});
        let b = parse_bundle(Some(&raw)).unwrap();
        let mv = obj(&arr(&b, "mediaValues")[0]);
        assert_eq!(mv.keys().cloned().collect::<Vec<_>>(), vec!["metaId", "value", "rawValue", "mediaId"]);
        let mut bad = raw.clone();
        bad["extra"] = json!(1);
        bad["media"] = json!([{"id": 0}]);
        match parse_bundle(Some(&bad)) {
            Err(MtError::Zod(issues)) => assert_eq!(issues.len(), 2),
            other => panic!("{other:?}"),
        }
        assert!(matches!(parse_bundle(None), Err(MtError::Zod(_))));
    }

    #[test]
    fn validate_detects_cycles_and_dangling() {
        let base = |fields: Value| {
            parse_bundle(Some(&json!({"format": METADATA_FORMAT, "version": 1, "exportedAt": "x", "fields": fields, "tags": [], "media": [], "mediaTypes": [], "marks": [],
                "mediaTags": [], "tagTags": [], "mediaValues": [], "tagValues": [], "fieldAssignments": [], "fieldPins": []})))
            .unwrap()
        };
        let field = |id: i64, parent: Value, name: &str| {
            let mut m = Row::new();
            for c in columns("fields") {
                m.insert(c.name.into(), Value::Null);
            }
            m.insert("id".into(), json!(id));
            m.insert("type".into(), json!("array"));
            m.insert("name".into(), json!(name));
            m.insert("parentMetaId".into(), parent);
            m.insert("createdAt".into(), json!("t"));
            m.insert("updatedAt".into(), json!("t"));
            Value::Object(m)
        };
        assert!(validate_bundle(&base(json!([field(1, Value::Null, "a"), field(2, json!(1), "b")]))).is_ok());
        match validate_bundle(&base(json!([field(1, json!(2), "a"), field(2, json!(1), "b")]))) {
            Err(MtError::Http(400, m, _)) => assert_eq!(m, "Cycle in parentMetaId"),
            other => panic!("{other:?}"),
        }
        match validate_bundle(&base(json!([field(1, json!(9), "a")]))) {
            Err(MtError::Http(400, m, _)) => assert_eq!(m, "Dangling reference to fields: 9"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn extname_and_xml() {
        assert_eq!(win32_extname("C:\\a\\b.mp4"), ".mp4");
        assert_eq!(win32_extname("C:\\a\\.hidden"), "");
        assert_eq!(win32_extname("C:\\a.b\\c"), "");
        assert_eq!(xml(Some(&json!("a<b>&\"'\u{1}"))), "a&lt;b&gt;&amp;&quot;&apos;");
    }
}
