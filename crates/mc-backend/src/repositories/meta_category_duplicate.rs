//! `duplicateTagCategory` — a faithful port of
//! `api/services/metaCategoryDuplicate.ts` (compiled `.js`) and the
//! `allocateCopyName` helper from `api/services/copyName.ts`.
//!
//! Duplicates an `array`-type meta (a "tag category"): it clones the meta row
//! (a fixed field projection, re-created so `id`/`views`/`oldId`/timestamps are
//! fresh), allocates a non-colliding name, ensures the array meta's resources,
//! and copies the source's `metaInMediaTypes` assignments and `pinnedMetas`
//! fields onto the new meta. Returns `{ meta, copied: { mediaTypeAssignments,
//! pinnedFields } }`.
//!
//! Faithful-port notes:
//!  * `source.id` coercion matches Node's `Number(input.id)`: non-finite or
//!    `<= 0` -> 400; a non-integer finite id binds no integer PK, so it falls
//!    through to the 404 ("Tag category not found") exactly as Node's findById
//!    does when drizzle binds e.g. `1.5`.
//!  * `arrayNames` is the set of normalized names of every `array` meta, built
//!    BEFORE the new row is created (so the clone never collides with itself).
//!  * `mediaTypeAssignments` counts the raw source rows (no meta-join drop);
//!    `pinnedFields` counts the meta-joined rows (missing-meta rows dropped by
//!    `pinnedMeta.findAll`) minus any self-pin.

use std::collections::HashSet;
use std::path::Path;

use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::repositories::{meta, pinned_metas};

/// Error channel mirroring `sendControllerError` for `duplicate`: an `HttpError`
/// (`{ message }` at its status) or a propagated DB error (500 fallback).
pub enum DuplicateErr {
    Http { status: u16, message: &'static str },
    Db(rusqlite::Error),
}

impl From<rusqlite::Error> for DuplicateErr {
    fn from(e: rusqlite::Error) -> Self {
        DuplicateErr::Db(e)
    }
}

fn http(status: u16, message: &'static str) -> DuplicateErr {
    DuplicateErr::Http { status, message }
}

/// The meta columns `buildCategoryPayload` copies from the source (name is
/// overridden with the allocated name). Everything NOT listed here — `id`,
/// `views`, `oldId`, `createdAt`, `updatedAt` — is left to `meta::create`
/// (fresh id/timestamps, drizzle default for `views`, SQL default for `oldId`).
const PAYLOAD_KEYS: &[&str] = &[
    "type",
    "icon",
    "hint",
    "order",
    "synonyms",
    "hidden",
    "nested",
    "marks",
    "bookmark",
    "parser",
    "pathRegex",
    "pathRegexReplace",
    "pathRegexCreateTags",
    "pathRegexEnabled",
    "country",
    "career",
    "scraper",
    "rating",
    "favorite",
    "chipVariant",
    "chipLabel",
    "color",
    "autoColorFromImage",
    "imageAspectRatio",
    "tagPageDesign",
    "measurementUnit",
    "isLink",
    "ratingIcon",
    "ratingIconEmpty",
    "ratingIconHalf",
    "ratingMax",
    "ratingColor",
    "ratingHalf",
    "sortBy",
    "sortDir",
    "parentMetaId",
];

/// `normalizeMetaName` = `String(name || '').trim().toLowerCase()`.
fn normalize_meta_name(name: Option<&str>) -> String {
    name.unwrap_or("").trim().to_lowercase()
}

/// `allocateCopyName`: `"<base> (copy)"`, then `"<base> (copy 2)"`, … until
/// `is_taken` returns false. `base` is trimmed and falls back to `fallback`
/// when empty.
fn allocate_copy_name(base: &str, is_taken: &dyn Fn(&str) -> bool, fallback: &str) -> String {
    let trimmed = {
        let t = base.trim();
        if t.is_empty() {
            fallback
        } else {
            t
        }
    };
    let first = format!("{trimmed} (copy)");
    if !is_taken(&first) {
        return first;
    }
    for n in 2..10000 {
        let candidate = format!("{trimmed} (copy {n})");
        if !is_taken(&candidate) {
            return candidate;
        }
    }
    // Node's final fallback is `${trimmed} (copy ${Date.now()})`; only reachable
    // when ~10k names are taken, which never happens in practice.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{trimmed} (copy {now})")
}

/// `Number(value)` for the validated `id` (a number or string union member).
fn js_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => crate::validation::js_string_to_number(s).unwrap_or(f64::NAN),
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::Null => 0.0,
        _ => f64::NAN,
    }
}

/// `duplicateTagCategory(db, { id, name })`.
///
/// `id_raw` is the validated `id` union value; `name_raw` is the validated
/// `name` (absent -> None, else a string or null Value). `db_sqlite_path` is the
/// `?path=` sqlite file whose parent holds the `meta` asset folder.
pub fn duplicate_tag_category(
    conn: &Connection,
    db_sqlite_path: &str,
    id_raw: &Value,
    name_raw: Option<&Value>,
) -> Result<Value, DuplicateErr> {
    // sourceId = Number(input.id); reject non-finite / <= 0.
    let source_id_f = js_number(id_raw);
    if !source_id_f.is_finite() || source_id_f <= 0.0 {
        return Err(http(400, "Category id is required"));
    }
    // A non-integer id binds no integer PK (Node: findById(1.5) -> null -> 404).
    if source_id_f.fract() != 0.0 {
        return Err(http(404, "Tag category not found"));
    }
    let source_id = source_id_f as i64;

    let source = match meta::find_by_id(conn, source_id)? {
        Some(s) => s,
        None => return Err(http(404, "Tag category not found")),
    };
    if source.get("type").and_then(Value::as_str) != Some("array") {
        return Err(http(400, "Only tag categories can be duplicated"));
    }

    // arrayNames: normalized names of every `array` meta (built before create).
    let mut array_names: HashSet<String> = HashSet::new();
    {
        let mut stmt = conn.prepare("SELECT name, type FROM meta")?;
        let rows = stmt.query_map([], |r| {
            let name: Option<String> = r.get(0)?;
            let typ: Option<String> = r.get(1)?;
            Ok((name, typ))
        })?;
        for row in rows {
            let (name, typ) = row?;
            if typ.as_deref() == Some("array") {
                array_names.insert(normalize_meta_name(name.as_deref()));
            }
        }
    }

    let is_taken = |candidate: &str| array_names.contains(&normalize_meta_name(Some(candidate)));

    // requestedName = typeof input.name === 'string' ? input.name.trim() : ''.
    let requested = match name_raw {
        Some(Value::String(s)) => s.trim().to_string(),
        _ => String::new(),
    };
    let name = if !requested.is_empty() {
        if is_taken(&requested) {
            allocate_copy_name(&requested, &is_taken, "Untitled")
        } else {
            requested
        }
    } else {
        let src_name = source.get("name").and_then(Value::as_str).unwrap_or("");
        allocate_copy_name(src_name, &is_taken, "Tags")
    };

    // buildCategoryPayload(source, name): fixed projection, name overridden.
    let mut payload: Map<String, Value> = Map::new();
    for key in PAYLOAD_KEYS {
        payload.insert(
            (*key).to_string(),
            source.get(*key).cloned().unwrap_or(Value::Null),
        );
    }
    payload.insert("name".into(), Value::String(name));

    let created = meta::create(conn, &payload)?;
    let created_id = created.get("id").and_then(Value::as_i64).unwrap_or(0);

    // mkdir <dirname(path)>/meta/<created id> (benign; mirrors Node, not covered
    // by the DB parity harness).
    let dir = Path::new(db_sqlite_path)
        .parent()
        .unwrap_or_else(|| Path::new(""))
        .join("meta")
        .join(created_id.to_string());
    let _ = std::fs::create_dir_all(&dir);

    meta::ensure_array_meta_resources(conn, created_id)?;

    // Copy metaInMediaTypes assignments (plain select, rowid order, no drop).
    let media_count = copy_media_assignments(conn, source_id, created_id)?;

    // Copy pinnedMetas fields (meta-joined; drop missing; skip self-pin).
    let pinned = pinned_metas::find_all(conn, Some(source_id), None)?;
    let pins = pinned.as_array().cloned().unwrap_or_default();
    let mut pinned_count = 0usize;
    for pin in &pins {
        let pinned_meta_id = pin.get("pinnedMetaId").and_then(Value::as_i64);
        if pinned_meta_id == Some(source_id) {
            continue; // never pin the clone onto the source's self-pin
        }
        pinned_count += 1;
        if let Some(pid) = pinned_meta_id {
            pinned_metas::create(
                conn,
                created_id,
                pid,
                pin.get("scraper"),
                pin.get("show"),
                pin.get("order"),
            )?;
        }
    }

    Ok(json!({
        "meta": created,
        "copied": {
            "mediaTypeAssignments": media_count,
            "pinnedFields": pinned_count,
        }
    }))
}

/// `select().from(metaInMediaTypes).where(eq(metaId, sourceId)).all()` then, for
/// each row, `metaInMediaTypesRepo.create({ metaId: newId, mediaTypeId,
/// scraper: scraper ?? null, show: show ?? true, order: order ?? null })`.
/// Returns the number of source rows (the raw `.length`).
fn copy_media_assignments(
    conn: &Connection,
    source_id: i64,
    created_id: i64,
) -> rusqlite::Result<usize> {
    // Raw rows in rowid order (no ORDER BY, matching drizzle `.all()`).
    let assignments: Vec<(i64, Option<String>, Option<i64>, Option<i64>)> = {
        let mut stmt = conn.prepare(
            "SELECT mediaTypeId, scraper, show, \"order\" FROM metaInMediaTypes WHERE metaId = ?1",
        )?;
        let rows = stmt.query_map([source_id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<i64>>(2)?,
                r.get::<_, Option<i64>>(3)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<_>>()?
    };

    for (media_type_id, scraper, show, order) in &assignments {
        let scraper_sql = match scraper {
            Some(s) => SqlValue::Text(s.clone()),
            None => SqlValue::Null, // scraper ?? null
        };
        // Node reads `show` as a drizzle boolean (`Number(stored) === 1`), then
        // re-encodes it, so any legacy non-0/1 value normalizes to 0/1. `?? true`
        // is a no-op since the column is non-null.
        let show_sql = SqlValue::Integer(if show == &Some(1) { 1 } else { 0 });
        let order_sql = match order {
            Some(o) => SqlValue::Integer(*o),
            None => SqlValue::Null, // order ?? null
        };
        conn.execute(
            "INSERT INTO metaInMediaTypes (metaId, mediaTypeId, scraper, show, \"order\") \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                SqlValue::Integer(created_id),
                SqlValue::Integer(*media_type_id),
                scraper_sql,
                show_sql,
                order_sql,
            ],
        )?;
    }
    Ok(assignments.len())
}
