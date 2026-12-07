//! `media` table — focused projections used by controllers that embed a media
//! row, plus the full-entity read subset of `api/db/repositories/media.ts`:
//!
//!   findById(id)   -> the full media row (every column, schema order) or null
//!   getStats(db)   -> `{ total, filesize }` over the non-deleted library
//!   countWithTag / countsWithTag(tagId) -> distinct media counts for a tag
//!     (direct + folder-inherited; SQL fast path when there are no folder links)
//!   countByIdsAndMediaType -> Set-scan of type ids (preview-health)
//!
//! The projection consts below give an embed the exact drizzle projection order
//! and JSON types; `FULL_COLUMNS` drives the full `db.select().from(media)`
//! serializer. The remaining write / service-coupled media endpoints (items,
//! ids, similar*, merge, trash, thumbs, update, deleteOne) are not ported here:
//! they depend on media services.

use std::collections::{HashMap, HashSet};

use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Map, Value};

use crate::paths::build_folder_path_like_patterns;
use crate::timestamps::now_iso;

#[derive(Clone, Copy)]
enum Kind {
    Int,
    Bool,
    Text,
}
use Kind::*;

/// `PLAYLIST_MEDIA_COLUMNS` (api/db/repositories/mediaInPlaylists.ts): the
/// playback / edit-dialog projection, in object order.
const PLAYLIST_PROJECTION: &[(&str, Kind)] = &[
    ("id", Int),
    ("path", Text),
    ("name", Text),
    ("basename", Text),
    ("ext", Text),
    ("mediaTypeId", Int),
    ("filesize", Int),
    ("rating", Int),
    ("favorite", Bool),
    ("views", Int),
    ("viewedAt", Text),
];

/// `MARK_MEDIA_COLUMNS` (api/db/repositories/marks.ts): the marker / clip media
/// projection, in object order.
const MARK_PROJECTION: &[(&str, Kind)] = &[
    ("id", Int),
    ("path", Text),
    ("name", Text),
    ("basename", Text),
    ("ext", Text),
    ("mediaTypeId", Int),
];

fn col_list(cols: &[(&str, Kind)]) -> String {
    cols.iter()
        .map(|(n, _)| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

fn row_to_json(row: &rusqlite::Row, cols: &[(&str, Kind)]) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    for (idx, (name, kind)) in cols.iter().enumerate() {
        let v = match kind {
            Int => super::sqlval::raw_value(row, idx)?,
            // drizzle boolean mode: NULL passes through as null; a present value
            // maps via Number(value) === 1 (1 -> true, anything else -> false).
            Bool => super::sqlval::raw_bool(row, idx)?,
            Text => super::sqlval::raw_value(row, idx)?,
        };
        obj.insert((*name).to_string(), v);
    }
    Ok(Value::Object(obj))
}

/// Fetch the mark/clip media projection for the given media ids, as an id ->
/// JSON map.
pub fn fetch_mark_projection_by_ids(
    conn: &Connection,
    ids: &[i64],
) -> rusqlite::Result<HashMap<i64, Value>> {
    let mut map = HashMap::new();
    if ids.is_empty() {
        return Ok(map);
    }
    let ph = vec!["?"; ids.len()].join(", ");
    let sql = format!(
        "SELECT {} FROM media WHERE id IN ({ph})",
        col_list(MARK_PROJECTION)
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(ids.iter()), |row| {
        let id: i64 = row.get(0)?;
        Ok((id, row_to_json(row, MARK_PROJECTION)?))
    })?;
    for r in rows {
        let (id, json) = r?;
        map.insert(id, json);
    }
    Ok(map)
}

// ---- full media entity (findById / getStats) ---------------------------------

/// Every `media` column in schema-declaration order — the order drizzle yields
/// from `db.select().from(media)`, which is the JSON key order of a `MediaRow`.
/// The bool flag marks the two `{mode:'boolean'}` columns, whose read mapping
/// differs from a plain integer column.
const FULL_COLUMNS: &[(&str, bool)] = &[
    ("id", false),
    ("path", false),
    ("basename", false),
    ("name", false),
    ("ext", false),
    ("filesize", false),
    ("contentHash", false),
    ("oshash", false),
    ("visualHash", false),
    ("visualHashTiles", false),
    ("rating", false),
    ("favorite", true),
    ("bookmark", false),
    ("views", false),
    ("oldId", false),
    ("viewedAt", false),
    ("mediaCreatedAt", false),
    ("deletedAt", false),
    ("trashOriginalPath", false),
    ("trashPurgeFile", true),
    ("mediaTypeId", false),
    ("createdAt", false),
    ("updatedAt", false),
];

fn full_col_list() -> String {
    FULL_COLUMNS
        .iter()
        .map(|(n, _)| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

/// drizzle sqlite boolean mode `mapFromDriverValue`: `Number(value) === 1`.
/// (NULL is handled by the caller — drizzle skips the mapper for a null value.)
fn js_number_is_one(v: &SqlValue) -> bool {
    match v {
        SqlValue::Integer(n) => *n == 1,
        SqlValue::Real(f) => *f == 1.0,
        SqlValue::Text(s) => {
            let t = s.trim();
            // JS `Number("")` is 0; otherwise a full-string numeric parse.
            !t.is_empty() && t.parse::<f64>().map(|f| f == 1.0).unwrap_or(false)
        }
        // Blob: JS `Number(buffer)` is NaN -> not 1. (Null never reaches here.)
        _ => false,
    }
}

/// Serialize a full media row exactly as drizzle would hand it back: every
/// non-boolean column is mapped by the value SQLite actually stored (a REAL in
/// an int-affinity column stays a float rather than erroring), and the two
/// boolean-mode columns map null -> null, else `Number(value) === 1`.
fn full_row_to_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    for (idx, (name, is_bool)) in FULL_COLUMNS.iter().enumerate() {
        let raw = row.get::<_, SqlValue>(idx)?;
        let v = if *is_bool {
            match raw {
                SqlValue::Null => Value::Null,
                other => Value::Bool(js_number_is_one(&other)),
            }
        } else {
            match raw {
                SqlValue::Null => Value::Null,
                SqlValue::Integer(n) => Value::from(n),
                SqlValue::Real(f) => serde_json::Number::from_f64(f)
                    .map(Value::Number)
                    .unwrap_or(Value::Null),
                SqlValue::Text(s) => Value::String(s),
                SqlValue::Blob(_) => Value::Null,
            }
        };
        obj.insert((*name).to_string(), v);
    }
    Ok(Value::Object(obj))
}

/// `findById(id) ?? null`: the full media row, or `None` when no row matches.
/// `getOneById` does NOT filter soft-deleted rows, so a trashed row is returned.
pub fn find_by_id(conn: &Connection, id: i64) -> rusqlite::Result<Option<Value>> {
    let sql = format!("SELECT {} FROM media WHERE id = ?1", full_col_list());
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query_map([id], full_row_to_json)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

/// `findByIds(ids)` (api/db/repositories/media.ts): full media rows for the given
/// ids via `inArray(media.id, ids)`. An empty id list returns `[]` without
/// touching the DB (drizzle's `inArray([])` yields no rows). Rows come back in
/// the DB's natural order, like `.all()`; callers key them by `id` into a Map,
/// so order is immaterial.
pub fn find_by_ids(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<Value>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = ids
        .iter()
        .map(|_| "?")
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT {} FROM media WHERE id IN ({placeholders})",
        full_col_list()
    );
    let mut stmt = conn.prepare(&sql)?;
    let params: Vec<&dyn rusqlite::ToSql> =
        ids.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
    let rows = stmt.query_map(params.as_slice(), full_row_to_json)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// `findByZipArchivePrefix(zipPath)` (api/db/repositories/media.ts): every media
/// row whose `path` begins with `<zipPath>!/` — the virtual-zip gallery members
/// of one archive. The prefix is LIKE-escaped (`\`, `%`, `_`) under `ESCAPE '\'`,
/// matching the drizzle `sql` the repo builds, and an empty prefix returns `[]`
/// without touching the DB.
pub fn find_by_zip_archive_prefix(
    conn: &Connection,
    zip_path: &str,
) -> rusqlite::Result<Vec<Value>> {
    if zip_path.is_empty() {
        return Ok(Vec::new());
    }
    let escaped = zip_path
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    let pattern = format!("{escaped}!/%");
    let sql = format!(
        "SELECT {} FROM media WHERE \"path\" LIKE ?1 ESCAPE '\\'",
        full_col_list()
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([pattern], full_row_to_json)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// `searchByPathLike(query)` (api/db/repositories/media.ts): every full media row
/// whose `path` matches `%query%`. The Node repo builds the drizzle `sql`
/// `${media.path} LIKE ${`%${query}%`}` — the whole `%query%` string is bound as a
/// single parameter with NO `ESCAPE` clause, so any `%` / `_` inside `query` act
/// as LIKE wildcards (faithful to Node). SQLite's default `LIKE` is
/// case-insensitive for ASCII, matching how the Node query behaves. `query` is
/// `String(req.body.query || '')`, so an empty query binds `%%` and returns every
/// row. Rows come back in the DB's natural order, like `.all()`.
pub fn search_by_path_like(conn: &Connection, query: &str) -> rusqlite::Result<Vec<Value>> {
    let sql = format!("SELECT {} FROM media WHERE \"path\" LIKE ?1", full_col_list());
    let pattern = format!("%{query}%");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([pattern], full_row_to_json)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// `findPaths()` (api/db/repositories/media.ts): `db.select({ path }).from(media)
/// .all().map(row => row.path).filter(Boolean)` — every media `path` in the DB's
/// natural (rowid) order, dropping null and empty strings (JS `Boolean("")` is
/// false). A `path` column is TEXT, so the only falsy values are null / "".
pub fn find_paths(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT \"path\" FROM \"media\"")?;
    let rows = stmt.query_map([], |r| r.get::<_, Option<String>>(0))?;
    let mut out = Vec::new();
    for r in rows {
        if let Some(p) = r? {
            if !p.is_empty() {
                out.push(p);
            }
        }
    }
    Ok(out)
}

/// One row of `findAllForMissingScanOrderedById()` — the minimal projection the
/// missing-media finder needs (`{ id, path, filesize, oshash }`). `filesize` is
/// read tolerantly as an optional number (INTEGER/REAL → f64, anything else →
/// `None`, matching the finder's `Number(item.filesize) || 0` on a missing key).
pub struct MissingScanRow {
    pub id: i64,
    pub path: String,
    pub filesize: Option<f64>,
    pub oshash: Option<String>,
}

/// `countAll()` — `SELECT count(*) FROM media`.
pub fn count_all(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("SELECT count(*) FROM \"media\"", [], |r| r.get(0))
}

/// `countByMediaType(mediaTypeId)` — `SELECT count(*) FROM media WHERE mediaTypeId = ?`.
pub fn count_by_media_type(conn: &Connection, media_type_id: i64) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT count(*) FROM \"media\" WHERE \"mediaTypeId\" = ?1",
        [media_type_id],
        |r| r.get(0),
    )
}

/// `countByIdsAndMediaType(mediaTypeId, ids)` — how many of `ids` exist for this
/// media type. Callers pass every generated thumb id (100k+ on big libraries): one
/// indexed id scan plus a Set lookup is ~4× faster than hundreds of chunked
/// `IN (...)` queries and blocks the server less. An empty id set returns 0
/// without touching the DB.
pub fn count_by_ids_and_media_type(
    conn: &Connection,
    media_type_id: i64,
    ids: &[i64],
) -> rusqlite::Result<i64> {
    let mut unique: Vec<i64> = Vec::new();
    let mut seen = HashSet::new();
    for &id in ids {
        if id > 0 && seen.insert(id) {
            unique.push(id);
        }
    }
    if unique.is_empty() {
        return Ok(0);
    }
    let mut type_ids: HashSet<i64> = HashSet::new();
    {
        let mut stmt = conn.prepare("SELECT \"id\" FROM \"media\" WHERE \"mediaTypeId\" = ?1")?;
        let rows = stmt.query_map([media_type_id], |r| r.get::<_, i64>(0))?;
        for r in rows {
            type_ids.insert(r?);
        }
    }
    let mut total: i64 = 0;
    for id in unique {
        if type_ids.contains(&id) {
            total += 1;
        }
    }
    Ok(total)
}

/// `findNextByMediaTypeAfterId(mediaTypeId, lastId)` — the lowest-id media row of
/// this type whose `id > lastId`, or `None`. Does not filter soft-deleted rows
/// (mirrors the repo's `db.select()` with no `notDeleted` predicate).
pub fn find_next_by_media_type_after_id(
    conn: &Connection,
    media_type_id: i64,
    last_id: i64,
) -> rusqlite::Result<Option<Value>> {
    let sql = format!(
        "SELECT {} FROM media WHERE \"mediaTypeId\" = ?1 AND \"id\" > ?2 ORDER BY \"id\" ASC LIMIT 1",
        full_col_list()
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query_map([media_type_id, last_id], full_row_to_json)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

/// `findAllForMissingScanOrderedById()` (api/db/repositories/media.ts): the
/// `{ id, path, filesize, oshash }` of every media row ordered by `id` ascending.
pub fn find_all_for_missing_scan_ordered_by_id(
    conn: &Connection,
) -> rusqlite::Result<Vec<MissingScanRow>> {
    let mut stmt = conn.prepare(
        "SELECT \"id\", \"path\", \"filesize\", \"oshash\" FROM \"media\" ORDER BY \"id\" ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(MissingScanRow {
            id: r.get::<_, i64>(0)?,
            path: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            filesize: r.get::<_, Option<f64>>(2).ok().flatten(),
            oshash: r.get::<_, Option<String>>(3)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// One row of the `scanFolderDuplicates` library lookup — the projection
/// `SELECT id, path, basename, filesize, oshash, contentHash FROM media WHERE
/// mediaTypeId = :mediaTypeId`. `filesize` is read tolerantly as an optional
/// number (the Node side applies `Number(row.filesize) || 0`).
pub struct DupLibraryRow {
    pub id: i64,
    pub path: Option<String>,
    pub basename: Option<String>,
    pub filesize: Option<f64>,
    pub oshash: Option<String>,
    /// Part of the Node `SELECT` projection; retained for parity though the
    /// duplicate scan never reads it (fingerprinting is oshash-only).
    #[allow(dead_code)]
    pub content_hash: Option<String>,
}

/// `queryAll(... WHERE mediaTypeId = :mediaTypeId)` for the duplicate scan. Rows
/// come back in rowid order (no ORDER BY in the Node query), which is the order
/// the index builders consume them in.
pub fn find_for_duplicate_scan_by_type(
    conn: &Connection,
    media_type_id: i64,
) -> rusqlite::Result<Vec<DupLibraryRow>> {
    let mut stmt = conn.prepare(
        "SELECT \"id\", \"path\", \"basename\", \"filesize\", \"oshash\", \"contentHash\" \
         FROM \"media\" WHERE \"mediaTypeId\" = ?1",
    )?;
    let rows = stmt.query_map([media_type_id], |r| {
        Ok(DupLibraryRow {
            id: r.get::<_, i64>(0)?,
            path: r.get::<_, Option<String>>(1)?,
            basename: r.get::<_, Option<String>>(2)?,
            filesize: r.get::<_, Option<f64>>(3).ok().flatten(),
            oshash: r.get::<_, Option<String>>(4)?,
            content_hash: r.get::<_, Option<String>>(5)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// `deleteById(id)`: `DELETE FROM media WHERE id = ?`. With `foreign_keys=ON`
/// (set by `open_rw`), the schema's `ON DELETE CASCADE` relations remove the
/// dependent rows (tags-in-media, marks, values, …), exactly as under Node.
pub fn delete_by_id(conn: &Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM media WHERE id = ?1", [id])?;
    Ok(())
}

/// `findByPathVariants(variants)` (api/db/repositories/media.ts): the full media
/// row whose lower-cased `path` equals any of the (already lower-cased) lookup
/// variants, or `None`. An empty variant list returns `None` (Node's
/// `undefined`) before touching the DB. SQLite's `lower()` is ASCII-only, and the
/// stored `path` is compared to the JS-`toLowerCase()`d bind value — the caller
/// passes each variant already lower-cased (full Unicode) exactly as Node does.
pub fn find_by_path_variants(
    conn: &Connection,
    variants: &[String],
) -> rusqlite::Result<Option<Value>> {
    if variants.is_empty() {
        return Ok(None);
    }
    let where_clause = variants
        .iter()
        .enumerate()
        // v3.2: a verified copy path also identifies the card.
        .map(|(i, _)| {
            let n = i + 1;
            format!(
                "(lower(\"path\") = ?{n} OR EXISTS (SELECT 1 FROM verifiedMediaCopies vmc \
                 WHERE vmc.mediaId = media.id AND lower(vmc.path) = ?{n}))"
            )
        })
        .collect::<Vec<_>>()
        .join(" OR ");
    let sql = format!("SELECT {} FROM media WHERE {where_clause}", full_col_list());
    let mut stmt = conn.prepare(&sql)?;
    let lowered: Vec<String> = variants.iter().map(|v| v.to_lowercase()).collect();
    let mut rows = stmt.query_map(rusqlite::params_from_iter(lowered.iter()), full_row_to_json)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

/// `findByOshash(oshash, mediaTypeId)`: `String(oshash||'').trim()`, empty →
/// `undefined`; otherwise `eq(oshash)` plus, when `mediaTypeId` is neither `null`
/// nor `''`, `eq(mediaTypeId)`, and `.get()` returns the first row.
pub fn find_by_oshash(
    conn: &Connection,
    oshash: &str,
    media_type_id: Option<i64>,
) -> rusqlite::Result<Option<Value>> {
    let hash = oshash.trim();
    if hash.is_empty() {
        return Ok(None);
    }
    let (sql, with_type) = match media_type_id {
        Some(_) => (
            format!(
                "SELECT {} FROM media WHERE \"oshash\" = ?1 AND \"mediaTypeId\" = ?2",
                full_col_list()
            ),
            true,
        ),
        None => (
            format!("SELECT {} FROM media WHERE \"oshash\" = ?1", full_col_list()),
            false,
        ),
    };
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = if with_type {
        stmt.query_map(
            rusqlite::params![hash, media_type_id.unwrap()],
            full_row_to_json,
        )?
    } else {
        stmt.query_map(rusqlite::params![hash], full_row_to_json)?
    };
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

// ---- getBasicsByIds (mediaItemsLoader.loadMediaBasicsByIds) -------------------

/// The `loadMediaBasicsByIds` projection, in SELECT order — the JSON key order
/// of each row object. `width`/`height` are the COALESCE aliases, `duration`
/// comes from `videoMetadata`. Unlike `find_by_id` these go through the raw
/// `queryAll` path (not drizzle), so `favorite` stays the stored integer 0/1
/// rather than a boolean, and every value is whatever SQLite actually stored.
const BASICS_COLUMNS: &[&str] = &[
    "id",
    "path",
    "name",
    "basename",
    "filesize",
    "mediaTypeId",
    "rating",
    "views",
    "favorite",
    "createdAt",
    "duration",
    "width",
    "height",
];

/// `JSON.stringify(Number)` for a REAL value as better-sqlite3 hands it back: a
/// finite integral double prints as an integer (JS numbers do not distinguish
/// `120.0` from `120`), a fractional one keeps its decimal form, and a
/// non-finite value stringifies to `null`.
fn js_real_to_json(f: f64) -> Value {
    if !f.is_finite() {
        return Value::Null;
    }
    if f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0 {
        Value::from(f as i64)
    } else {
        serde_json::Number::from_f64(f)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

/// A raw `queryAll` cell serialized exactly as better-sqlite3 + `JSON.stringify`
/// would: integers stay integers, reals follow JS number stringification, text
/// stays text, NULL -> null. (A blob would JSON.stringify to a `{type:'Buffer'}`
/// object in Node, but none of the basics columns can hold one.)
fn sql_value_to_js_json(v: SqlValue) -> Value {
    match v {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(n) => Value::from(n),
        SqlValue::Real(f) => js_real_to_json(f),
        SqlValue::Text(s) => Value::String(s),
        SqlValue::Blob(_) => Value::Null,
    }
}

/// `loadMediaBasicsByIds(db, ids)` (api/services/mediaItemsLoader.ts): a flat
/// `media` + metadata projection for the given ids, in whatever order SQLite
/// yields (the query has no ORDER BY — the same plan runs identically here and
/// under better-sqlite3). The caller has already applied `ids.filter(Boolean)`
/// and the JS->SQLite bind conversion; an empty list returns `[]` without
/// touching the DB (Node's `if (!ids.length) return []`). Duplicate ids do not
/// duplicate rows (`IN` is set membership). `:ids` expands to `?, ?, …` exactly
/// as `bindNamedParameters` does for a non-empty array.
pub fn load_media_basics_by_ids(
    conn: &Connection,
    ids: &[SqlValue],
) -> rusqlite::Result<Vec<Value>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let ph = vec!["?"; ids.len()].join(", ");
    let sql = format!(
        "SELECT \
           media.id, \
           media.path, \
           media.name, \
           media.basename, \
           media.filesize, \
           media.mediaTypeId, \
           media.rating, \
           media.views, \
           media.favorite, \
           media.createdAt, \
           videoMetadata.duration, \
           COALESCE(videoMetadata.width, imageMetadata.width) AS width, \
           COALESCE(videoMetadata.height, imageMetadata.height) AS height \
         FROM media \
         LEFT JOIN videoMetadata ON media.id = videoMetadata.mediaId \
         LEFT JOIN imageMetadata ON media.id = imageMetadata.mediaId \
         WHERE media.id IN ({ph})"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(ids.iter()), |row| {
        let mut obj = Map::new();
        for (idx, name) in BASICS_COLUMNS.iter().enumerate() {
            obj.insert((*name).to_string(), sql_value_to_js_json(row.get::<_, SqlValue>(idx)?));
        }
        Ok(Value::Object(obj))
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// `getStats`: `{ total, filesize }` over non-deleted media
/// (`deletedAt IS NULL OR deletedAt = ''`). `total` is `COUNT(*)`; `filesize` is
/// `COALESCE(SUM(filesize), 0)`, kept as whatever numeric type SQLite returns
/// (an integer sum, or a float when any summed value is a REAL).
pub fn get_stats(conn: &Connection) -> rusqlite::Result<Value> {
    let sql = "SELECT \
                 COUNT(*) AS total, \
                 COALESCE(SUM(filesize), 0) AS filesize \
               FROM media \
               WHERE deletedAt IS NULL OR deletedAt = ''";
    let mut stmt = conn.prepare(sql)?;
    let (total, filesize) = stmt.query_row([], |row| {
        let total: i64 = row.get(0)?;
        let filesize = row.get::<_, SqlValue>(1)?;
        Ok((total, filesize))
    })?;
    let filesize_val = match filesize {
        SqlValue::Integer(n) => Value::from(n),
        SqlValue::Real(f) => serde_json::Number::from_f64(f)
            .map(Value::Number)
            .unwrap_or_else(|| Value::from(0)),
        _ => Value::from(0),
    };
    Ok(json!({ "total": total, "filesize": filesize_val }))
}

/// One row of `listWithTag` / the folder-inherited half of `countsWithTag`.
#[derive(Debug, Clone, Copy)]
pub struct MediaTagCountRow {
    #[allow(dead_code)] // exposed for Node parity / future callers
    pub id: i64,
    pub media_type_id: Option<i64>,
}

/// Result of `countsWithTag(tagId)` — total distinct media plus per-type split
/// (rows without a media type are counted in `count` but omitted from
/// `by_media_type`).
#[derive(Debug, Clone)]
pub struct CountsWithTag {
    pub count: usize,
    pub by_media_type: HashMap<i64, usize>,
}

impl CountsWithTag {
    pub fn to_json(&self) -> Value {
        let mut by = Map::new();
        let mut keys: Vec<i64> = self.by_media_type.keys().copied().collect();
        keys.sort_unstable();
        for id in keys {
            by.insert(id.to_string(), Value::from(self.by_media_type[&id] as u64));
        }
        json!({
            "count": self.count,
            "byMediaType": by,
        })
    }
}

/// `listWithTag(tagId)`: media with the tag directly or through a tagged folder,
/// with their media type. Soft-deleted rows are included (same as Node).
pub fn list_with_tag(conn: &Connection, tag: f64) -> rusqlite::Result<Vec<MediaTagCountRow>> {
    let mut found: HashMap<i64, Option<i64>> = HashMap::new();

    {
        let mut stmt = conn.prepare(
            "SELECT media.id, media.mediaTypeId FROM media \
             INNER JOIN tagsInMedia ON tagsInMedia.mediaId = media.id \
             WHERE tagsInMedia.tagId = ?1",
        )?;
        let rows = stmt.query_map([tag], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i64>>(1)?))
        })?;
        for r in rows {
            let (id, media_type_id) = r?;
            found.insert(id, media_type_id);
        }
    }

    let folder_paths: Vec<String> = {
        let mut stmt = conn.prepare(
            "SELECT folderPaths.path FROM folderPaths \
             INNER JOIN tagsInFolders ON tagsInFolders.folderId = folderPaths.id \
             WHERE tagsInFolders.tagId = ?1",
        )?;
        let rows = stmt.query_map([tag], |row| super::sqlval::opt_string(row, 0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?.unwrap_or_default());
        }
        out
    };

    for folder_path in folder_paths {
        let patterns = build_folder_path_like_patterns(&folder_path);
        if patterns.is_empty() {
            continue;
        }
        let where_clause = patterns
            .iter()
            .map(|_| "media.path LIKE ? ESCAPE '\\'")
            .collect::<Vec<_>>()
            .join(" OR ");
        let sql = format!("SELECT media.id, media.mediaTypeId FROM media WHERE {where_clause}");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(patterns.iter()), |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i64>>(1)?))
        })?;
        for r in rows {
            let (id, media_type_id) = r?;
            found.insert(id, media_type_id);
        }
    }

    Ok(found
        .into_iter()
        .map(|(id, media_type_id)| MediaTagCountRow { id, media_type_id })
        .collect())
}

/// `countsWithTag(tagId)`: total and per-media-type counts from one pass.
/// Common case (no folder links) counts in SQL instead of materializing rows.
pub fn counts_with_tag(conn: &Connection, tag: f64) -> rusqlite::Result<CountsWithTag> {
    let has_folder_links: bool = conn.query_row(
        "SELECT EXISTS (\
             SELECT 1 FROM tagsInFolders WHERE tagId = ?1 LIMIT 1\
         )",
        [tag],
        |r| r.get::<_, i64>(0).map(|v| v != 0),
    )?;

    if !has_folder_links {
        let mut stmt = conn.prepare(
            "SELECT media.mediaTypeId, COUNT(DISTINCT media.id) \
             FROM media \
             INNER JOIN tagsInMedia ON tagsInMedia.mediaId = media.id \
             WHERE tagsInMedia.tagId = ?1 \
             GROUP BY media.mediaTypeId",
        )?;
        let rows = stmt.query_map([tag], |row| {
            Ok((row.get::<_, Option<i64>>(0)?, row.get::<_, i64>(1)?))
        })?;
        let mut by_media_type: HashMap<i64, usize> = HashMap::new();
        let mut total: usize = 0;
        for r in rows {
            let (media_type_id, n) = r?;
            let n = n.max(0) as usize;
            total += n;
            if let Some(tid) = media_type_id {
                by_media_type.insert(tid, n);
            }
        }
        return Ok(CountsWithTag {
            count: total,
            by_media_type,
        });
    }

    let rows = list_with_tag(conn, tag)?;
    let mut by_media_type: HashMap<i64, usize> = HashMap::new();
    for row in &rows {
        if let Some(tid) = row.media_type_id {
            *by_media_type.entry(tid).or_insert(0) += 1;
        }
    }
    Ok(CountsWithTag {
        count: rows.len(),
        by_media_type,
    })
}

/// `countWithTag(tagId)`: distinct media that carry the tag (direct + folder).
/// Delegates to `countsWithTag` so the common (no-folder) path stays in SQL.
///
/// `tagId` is bound as the coerced number it already is in the controller. The
/// tag-id columns have integer affinity, so an integral `f64` (`5.0`) binds as
/// REAL and still matches the stored INTEGER `5` by SQLite numeric comparison.
pub fn count_with_tag(conn: &Connection, tag: f64) -> rusqlite::Result<usize> {
    Ok(counts_with_tag(conn, tag)?.count)
}

// ---- updateById (PUT /api/Media/:id, POST /api/Media/updatePath) -------------

/// `MEDIA_MUTABLE_COLUMNS` (api/db/repositories/media.ts) — the only columns
/// `pickMediaFields` keeps from an update body. The flag marks the two
/// `{mode:'boolean'}` columns, whose drizzle write-mapping differs from a plain
/// column. `pickMediaFields` does NO coercion: every value is handed straight to
/// drizzle, which applies the per-column `mapToDriverValue` below.
const MEDIA_MUTABLE_COLUMNS: &[(&str, bool)] = &[
    ("path", false),
    ("basename", false),
    ("name", false),
    ("ext", false),
    ("filesize", false),
    ("contentHash", false),
    ("oshash", false),
    ("visualHash", false),
    ("visualHashTiles", false),
    ("rating", false),
    ("favorite", true),
    ("bookmark", false),
    ("views", false),
    ("oldId", false),
    ("viewedAt", false),
    ("mediaCreatedAt", false),
    ("deletedAt", false),
    ("trashOriginalPath", false),
    ("trashPurgeFile", true),
    ("mediaTypeId", false),
];

/// JS truthiness of a JSON value (for drizzle boolean `value ? 1 : 0`): null is
/// falsy, `false`/`0`/`""` are falsy, every object and array is truthy.
fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// better-sqlite3 binds a JS number as INTEGER when it is an integral value in
/// the safe range, else as REAL.
fn number_to_sql(n: &serde_json::Number) -> SqlValue {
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

/// Map one mutable-column value to the SQLite bind value drizzle +
/// better-sqlite3 produce, or an error mirroring better-sqlite3's bind throw.
///
/// * A boolean-mode column: `null` -> NULL; any other value -> `value ? 1 : 0`
///   (JS truthiness), matching drizzle's `mapToDriverValue`.
/// * A plain column: drizzle's identity map, then better-sqlite3 binds the raw
///   JS value — only number / string / null bind; a boolean, array or object
///   throws `TypeError: SQLite3 can only bind …`, which the controller turns
///   into a 500 exactly as Node does.
fn media_set_value(is_bool: bool, v: &Value) -> Result<SqlValue, String> {
    if is_bool {
        Ok(match v {
            Value::Null => SqlValue::Null,
            other => SqlValue::Integer(if js_truthy(other) { 1 } else { 0 }),
        })
    } else {
        match v {
            Value::Null => Ok(SqlValue::Null),
            Value::Number(n) => Ok(number_to_sql(n)),
            Value::String(s) => Ok(SqlValue::Text(s.clone())),
            Value::Bool(_) | Value::Array(_) | Value::Object(_) => Err(
                "SQLite3 can only bind numbers, strings, bigints, buffers, and null".into(),
            ),
        }
    }
}

/// `updateById(id, data, { silent })`: `pickMediaFields` keeps the present
/// mutable columns (no coercion), `updatedAt = nowIso()` is appended unless
/// `silent`, then `db.update(media).set(payload)`. An empty payload makes
/// drizzle throw "No values to set" (only reachable when `silent` and no mutable
/// field is present); a non-bindable value makes better-sqlite3 throw — both
/// surface as `Err` -> the controller's 500. Unknown keys are ignored.
pub fn update_by_id(
    conn: &Connection,
    id: i64,
    data: &Map<String, Value>,
    silent: bool,
) -> Result<(), String> {
    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for (col, is_bool) in MEDIA_MUTABLE_COLUMNS {
        if let Some(v) = data.get(*col) {
            sets.push(format!("\"{col}\" = ?"));
            params.push(media_set_value(*is_bool, v)?);
        }
    }
    if !silent {
        sets.push("\"updatedAt\" = ?".into());
        params.push(SqlValue::Text(now_iso(conn).map_err(|e| e.to_string())?));
    }
    if sets.is_empty() {
        return Err("No values to set".into());
    }
    params.push(SqlValue::Integer(id));
    let sql = format!("UPDATE media SET {} WHERE id = ?", sets.join(", "));
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// `updateByIds(ids, data, { silent })`: the batch sibling of `update_by_id` —
/// `pickMediaFields` keeps the present mutable columns (no coercion),
/// `updatedAt = nowIso()` is appended unless `silent`, then
/// `db.update(media).set(payload).where(inArray(media.id, ids))`. Node returns
/// early on an empty id list (before the payload is built), so empty ids are a
/// no-op with no "No values to set" error. A non-bindable value surfaces as the
/// controller's 500, exactly as in `update_by_id`.
pub fn update_by_ids(
    conn: &Connection,
    ids: &[i64],
    data: &Map<String, Value>,
    silent: bool,
) -> Result<(), String> {
    if ids.is_empty() {
        return Ok(());
    }
    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    for (col, is_bool) in MEDIA_MUTABLE_COLUMNS {
        if let Some(v) = data.get(*col) {
            sets.push(format!("\"{col}\" = ?"));
            params.push(media_set_value(*is_bool, v)?);
        }
    }
    if !silent {
        sets.push("\"updatedAt\" = ?".into());
        params.push(SqlValue::Text(now_iso(conn).map_err(|e| e.to_string())?));
    }
    if sets.is_empty() {
        return Err("No values to set".into());
    }
    let ph = vec!["?"; ids.len()].join(", ");
    for id in ids {
        params.push(SqlValue::Integer(*id));
    }
    let sql = format!("UPDATE media SET {} WHERE id IN ({ph})", sets.join(", "));
    conn.execute(&sql, rusqlite::params_from_iter(params.iter()))
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ---- media trash (GET /api/Media/trash, POST /api/Media/trash/restore) -------
//
// `api/services/mediaTrash.ts` — all pure-DB (raw better-sqlite3, so the values
// handed to `mapTrashRow` / the restore logic are the raw stored values, NOT
// drizzle-mapped ones). The FS-entangled purge / hard-delete paths
// (`getTrashMediaForPurge` + `hardDeleteTargets`, used by purgeTrash /
// purgeExpiredTrash / the permanent branch of deleteOne) delete real files and
// generated assets, so they are deliberately NOT ported.

/// `MEDIA_TRASH_RETENTION_DAYS` (shared/mediaTrash.ts) — surfaced in the
/// listTrash response. Same value as the entity-trash retention (30).
pub const MEDIA_TRASH_RETENTION_DAYS: i64 = 30;

/// `clampLimit(limit) = min(max(Number(limit) || 200, 1), 500)`. `limit` is the
/// already-`Number()`-coerced request value (the controller's
/// `Number.isFinite(limit) ? limit : 200`); JS `|| 200` folds the remaining
/// 0 / NaN into 200. The result may still be fractional (e.g. a `?limit=2.9`).
fn clamp_trash_limit(limit: f64) -> f64 {
    let base = if limit == 0.0 || limit.is_nan() { 200.0 } else { limit };
    base.max(1.0).min(500.0)
}

/// The SQLite bind for the `LIMIT` parameter, mirroring better-sqlite3's bind
/// choice: an integral number binds as INTEGER (a valid LIMIT), a fractional
/// one binds as REAL — which SQLite's LIMIT clause rejects with "datatype
/// mismatch", surfacing as the controller's 500 exactly as Node does.
fn trash_limit_bind(limit: f64) -> SqlValue {
    let clamped = clamp_trash_limit(limit);
    if clamped.fract() == 0.0 {
        SqlValue::Integer(clamped as i64)
    } else {
        SqlValue::Real(clamped)
    }
}

/// JS `Boolean(x)` over a raw SQLite value: NULL / 0 / 0.0 / '' are falsy,
/// everything else (incl. a NaN-free non-zero number, a non-empty string, a
/// blob) is truthy.
fn sql_js_boolean(v: &SqlValue) -> bool {
    match v {
        SqlValue::Null => false,
        SqlValue::Integer(n) => *n != 0,
        SqlValue::Real(f) => *f != 0.0 && !f.is_nan(),
        SqlValue::Text(s) => !s.is_empty(),
        SqlValue::Blob(_) => true,
    }
}

/// `x == null ? null : String(x)` — NULL -> JSON null; else the JS string form.
/// (mediaTrash's string columns are TEXT, so the Text branch is what runs.)
fn sql_string_or_null(v: SqlValue) -> Value {
    match v {
        SqlValue::Null => Value::Null,
        SqlValue::Text(s) => Value::String(s),
        SqlValue::Integer(n) => Value::String(n.to_string()),
        SqlValue::Real(f) => Value::String(if f.fract() == 0.0 && f.is_finite() {
            (f as i64).to_string()
        } else {
            f.to_string()
        }),
        SqlValue::Blob(b) => Value::String(String::from_utf8_lossy(&b).into_owned()),
    }
}

/// `x == null ? null : Number(x)` — NULL -> JSON null; else the JS numeric form
/// (a non-numeric string -> `Number` NaN, which `JSON.stringify` renders null).
/// These columns are INTEGER, so the Integer branch is what runs.
fn sql_number_or_null(v: SqlValue) -> Value {
    match v {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(n) => Value::from(n),
        SqlValue::Real(f) => serde_json::Number::from_f64(f)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        SqlValue::Text(s) => match crate::validation::js_string_to_number(&s) {
            Some(n) if n.is_finite() => serde_json::Number::from_f64(n)
                .map(Value::Number)
                .unwrap_or(Value::Null),
            _ => Value::Null,
        },
        SqlValue::Blob(_) => Value::Null,
    }
}

/// `String(x || '')`: JS-falsy (NULL, 0, '', NaN) -> ''; else the JS string
/// form. In trash rows `deletedAt` is always a non-empty ISO string (the WHERE
/// guarantees it), so only that branch is reached in practice.
fn sql_js_string_or_empty(v: &SqlValue) -> String {
    match v {
        SqlValue::Null => String::new(),
        SqlValue::Integer(0) => String::new(),
        SqlValue::Integer(n) => n.to_string(),
        SqlValue::Real(f) => {
            if *f == 0.0 || f.is_nan() {
                String::new()
            } else if f.fract() == 0.0 {
                (*f as i64).to_string()
            } else {
                f.to_string()
            }
        }
        // '' is falsy -> String('') = ''; a non-empty string passes through.
        SqlValue::Text(s) => s.clone(),
        SqlValue::Blob(_) => String::new(),
    }
}

/// `mapTrashRow(row)` (mediaTrash.ts) — object key order is significant (it is
/// the JSON response order): id, name, basename, path, originalPath,
/// mediaTypeId, deletedAt, purgeFile, filesize.
fn map_trash_media_row(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let id: i64 = row.get(0)?;
    let name = sql_string_or_null(row.get::<_, SqlValue>(1)?);
    let basename = sql_string_or_null(row.get::<_, SqlValue>(2)?);
    let path = sql_string_or_null(row.get::<_, SqlValue>(3)?);
    let original_path = sql_string_or_null(row.get::<_, SqlValue>(4)?);
    let media_type_id = sql_number_or_null(row.get::<_, SqlValue>(5)?);
    let deleted_at = sql_js_string_or_empty(&row.get::<_, SqlValue>(6)?);
    let purge_file = sql_js_boolean(&row.get::<_, SqlValue>(7)?);
    let filesize = sql_number_or_null(row.get::<_, SqlValue>(8)?);

    let mut m = Map::new();
    m.insert("id".into(), Value::from(id));
    m.insert("name".into(), name);
    m.insert("basename".into(), basename);
    m.insert("path".into(), path);
    m.insert("originalPath".into(), original_path);
    m.insert("mediaTypeId".into(), media_type_id);
    m.insert("deletedAt".into(), Value::String(deleted_at));
    m.insert("purgeFile".into(), Value::Bool(purge_file));
    m.insert("filesize".into(), filesize);
    Ok(Value::Object(m))
}

/// `listTrashMedia(db, limit)`: trashed media (`deletedAt` present and
/// non-empty), newest-deleted first, capped by `clampLimit`.
pub fn list_trash_media(conn: &Connection, limit: f64) -> rusqlite::Result<Vec<Value>> {
    let sql = "SELECT id, name, basename, path, trashOriginalPath, mediaTypeId, \
               deletedAt, trashPurgeFile, filesize FROM media \
               WHERE deletedAt IS NOT NULL AND deletedAt != '' \
               ORDER BY deletedAt DESC LIMIT ?";
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt
        .query_map([trash_limit_bind(limit)], map_trash_media_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// `countTrashMedia(db)`: count of trashed media rows.
pub fn count_trash_media(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) AS count FROM media WHERE deletedAt IS NOT NULL AND deletedAt != ''",
        [],
        |r| r.get::<_, i64>(0),
    )
}

/// `restoreTrashMedia(db, mediaIds)`: for each id, re-home the row at its
/// `trashOriginalPath` and clear the trash fields — skipping a row that is not
/// in trash, has no stored original path, or whose original path now collides
/// with a live (non-trashed) row. Returns the ids actually restored, in input
/// order. `updatedAt` is stamped once for the whole batch.
pub fn restore_trash_media(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<i64>> {
    let updated_at = now_iso(conn)?;
    let mut restored = Vec::new();
    for &id in ids {
        // queryGet(id) -> { trashOriginalPath, deletedAt } | undefined
        let row: Option<(SqlValue, SqlValue)> = conn
            .query_row(
                "SELECT trashOriginalPath, deletedAt FROM media WHERE id = ? LIMIT 1",
                [id],
                |r| Ok((r.get::<_, SqlValue>(0)?, r.get::<_, SqlValue>(1)?)),
            )
            .optional()?;
        let (trash_original, deleted_at) = match row {
            Some(t) => t,
            // `!row?.deletedAt` — a missing row is falsy -> skip.
            None => continue,
        };
        // `if (!row?.deletedAt) continue` — not actually in trash.
        if !sql_js_boolean(&deleted_at) {
            continue;
        }
        // `const originalPath = String(row.trashOriginalPath || '')` — skip empty.
        let original_path = sql_js_string_or_empty(&trash_original);
        if original_path.is_empty() {
            continue;
        }
        // Conflict: another live row already occupies the original path.
        let conflict: Option<i64> = conn
            .query_row(
                "SELECT id FROM media WHERE path = ? AND id != ? \
                 AND (deletedAt IS NULL OR deletedAt = '') LIMIT 1",
                rusqlite::params![original_path, id],
                |r| r.get::<_, i64>(0),
            )
            .optional()?;
        if conflict.is_some() {
            continue;
        }
        conn.execute(
            "UPDATE media SET path = ?, deletedAt = NULL, trashOriginalPath = NULL, \
             trashPurgeFile = 0, updatedAt = ? WHERE id = ?",
            rusqlite::params![original_path, updated_at, id],
        )?;
        restored.push(id);
    }
    Ok(restored)
}

/// `getTrashMediaForPurge(db, ids)` (mediaTrash.ts): the still-trashed rows for
/// the given ids, mapped as `mapTrashRow`, in SQLite result order (the order the
/// controller iterates to build `deletedIds`). Empty input -> empty, matching the
/// Node early return.
pub fn get_trash_media_for_purge(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<Value>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
    let sql = format!(
        "SELECT id, name, basename, path, trashOriginalPath, mediaTypeId, \
         deletedAt, trashPurgeFile, filesize FROM media \
         WHERE id IN ({placeholders}) AND deletedAt IS NOT NULL AND deletedAt != ''"
    );
    let params: Vec<SqlValue> = ids.iter().map(|id| SqlValue::Integer(*id)).collect();
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), map_trash_media_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// `listExpiredTrashIds(db, nowMs = Date.now(), retentionDays = 30)`
/// (mediaTrash.ts): ids of trashed media whose `deletedAt` is past retention,
/// finite and > 0, in SQLite result order. Uses SQLite's clock for `nowMs`
/// (the `Date.now()` analogue), mirroring the entity-trash port.
pub fn list_expired_trash_ids(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    use crate::repositories::entity_trash::{is_past_trash_retention, now_epoch_ms};
    let now_ms = now_epoch_ms(conn)?;
    let mut stmt = conn.prepare(
        "SELECT id, deletedAt FROM media WHERE deletedAt IS NOT NULL AND deletedAt != ''",
    )?;
    let rows = stmt
        .query_map([], |r| {
            let id: i64 = r.get(0)?;
            let deleted_at: Option<String> = r.get(1)?;
            Ok((id, deleted_at.unwrap_or_default()))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .filter(|(_, deleted_at)| {
            is_past_trash_retention(deleted_at, now_ms, MEDIA_TRASH_RETENTION_DAYS)
        })
        .map(|(id, _)| id)
        .filter(|id| *id > 0)
        .collect())
}

/// Result of `findVisualSimilarIds`: `{ seedId, hasVisualHash, ids }`.
/// `ids` is `[seedId, ...neighborIds]` (seed first) when the seed has a hash.
pub struct VisualSimilar {
    pub seed_id: i64,
    pub has_visual_hash: bool,
    pub ids: Vec<i64>,
}

/// `findVisualSimilarIds(db, seedId, { limit })` from
/// `api/services/visualHashBackfill.ts` — a pure DB + arithmetic port:
///
///  1. load the seed row's grid hash / tiles / media type; empty hash → no match;
///  2. lean-load same-media-type grid hashes and keep those within the BK radius
///     of the seed (equivalent to the BK-tree near-neighbor query);
///  3. hydrate tiles for those candidates and rank by `areVisuallySimilar`,
///     ordering by grid Hamming distance then id, limited to `limit` neighbors.
pub fn find_visual_similar_ids(
    conn: &Connection,
    seed_id: i64,
    limit: usize,
) -> rusqlite::Result<VisualSimilar> {
    use crate::services::visual_hash as vh;

    // Seed row (id, visualHash, visualHashTiles, mediaTypeId).
    let seed = conn
        .query_row(
            "SELECT m.id AS id, m.visualHash AS visualHash, \
             m.visualHashTiles AS visualHashTiles, m.mediaTypeId AS mediaTypeId \
             FROM media m WHERE m.id = ?1",
            [seed_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    super::sqlval::opt_string(row, 1)?,
                    super::sqlval::opt_string(row, 2)?,
                    super::sqlval::opt_i64(row, 3)?,
                ))
            },
        )
        .optional()?;
    let (sid, seed_hash_raw, seed_tiles_raw, type_id) = match seed {
        Some(t) => t,
        None => {
            return Ok(VisualSimilar {
                seed_id,
                has_visual_hash: false,
                ids: Vec::new(),
            })
        }
    };
    let seed_hash = seed_hash_raw.unwrap_or_default().trim().to_string();
    if seed_hash.is_empty() {
        return Ok(VisualSimilar {
            seed_id: sid,
            has_visual_hash: false,
            ids: Vec::new(),
        });
    }
    let seed_fp_hash = seed_hash.to_ascii_lowercase();
    let seed_fp_tiles = vh::decode_tiles(&seed_tiles_raw.unwrap_or_default());

    // Lean grid hashes for the seed's media type (`mediaTypeVisualHashClause`:
    // a concrete id → `AND m.mediaTypeId = ?`; NULL → `AND mt.type = 'video'`).
    let map_lean = |row: &rusqlite::Row| {
        Ok((row.get::<_, i64>(0)?, super::sqlval::opt_string(row, 1)?))
    };
    let lean_rows: Vec<(i64, Option<String>)> = if let Some(tid) = type_id {
        let mut stmt = conn.prepare(
            "SELECT m.id AS id, m.visualHash AS visualHash \
             FROM media m INNER JOIN mediaTypes mt ON m.mediaTypeId = mt.id \
             WHERE m.visualHash IS NOT NULL AND m.visualHash != '' \
             AND m.mediaTypeId = ?1",
        )?;
        let rows = stmt.query_map([tid], map_lean)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    } else {
        let mut stmt = conn.prepare(
            "SELECT m.id AS id, m.visualHash AS visualHash \
             FROM media m INNER JOIN mediaTypes mt ON m.mediaTypeId = mt.id \
             WHERE m.visualHash IS NOT NULL AND m.visualHash != '' \
             AND mt.type = 'video'",
        )?;
        let rows = stmt.query_map([], map_lean)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    let radius = vh::bk_radius();
    let mut candidate_ids: Vec<i64> = Vec::new();
    for (id, hash_opt) in lean_rows {
        if id == sid {
            continue;
        }
        let hash = hash_opt.unwrap_or_default();
        let hash = hash.trim().to_ascii_lowercase();
        if hash.is_empty() {
            continue;
        }
        if vh::hamming_distance_hex(&seed_fp_hash, &hash) <= radius {
            candidate_ids.push(id);
        }
    }

    // Hydrate tiles for the candidates (`loadVisualHashRows(db, null, ids)`),
    // chunked to stay within SQLite's bound-parameter limit.
    let mut scored: Vec<(u32, i64)> = Vec::new();
    for chunk in candidate_ids.chunks(900) {
        let ph = vec!["?"; chunk.len()].join(", ");
        let sql = format!(
            "SELECT m.id AS id, m.visualHash AS visualHash, \
             m.visualHashTiles AS visualHashTiles FROM media m \
             WHERE m.id IN ({ph}) AND m.visualHash IS NOT NULL AND m.visualHash != ''"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(chunk.iter()), |row| {
            Ok((
                row.get::<_, i64>(0)?,
                super::sqlval::opt_string(row, 1)?,
                super::sqlval::opt_string(row, 2)?,
            ))
        })?;
        for r in rows {
            let (id, hash_opt, tiles_opt) = r?;
            if id == sid {
                continue;
            }
            let fp_hash = hash_opt.unwrap_or_default().trim().to_ascii_lowercase();
            if fp_hash.is_empty() {
                continue;
            }
            let fp_tiles = vh::decode_tiles(&tiles_opt.unwrap_or_default());
            if !vh::are_visually_similar(&seed_fp_hash, &seed_fp_tiles, &fp_hash, &fp_tiles) {
                continue;
            }
            let distance = vh::hamming_distance_hex(&seed_fp_hash, &fp_hash);
            scored.push((distance, id));
        }
    }

    // Sort by grid distance then id, keep the first `limit` neighbors.
    scored.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut ids = vec![sid];
    ids.extend(scored.into_iter().take(limit).map(|(_, id)| id));

    Ok(VisualSimilar {
        seed_id: sid,
        has_visual_hash: true,
        ids,
    })
}

/// Fetch the playlist projection for the given media ids, as an id -> JSON map.
pub fn fetch_playlist_projection_by_ids(
    conn: &Connection,
    ids: &[i64],
) -> rusqlite::Result<HashMap<i64, Value>> {
    let mut map = HashMap::new();
    if ids.is_empty() {
        return Ok(map);
    }
    let ph = vec!["?"; ids.len()].join(", ");
    let sql = format!(
        "SELECT {} FROM media WHERE id IN ({ph})",
        col_list(PLAYLIST_PROJECTION)
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(ids.iter()), |row| {
        let id: i64 = row.get(0)?;
        Ok((id, row_to_json(row, PLAYLIST_PROJECTION)?))
    })?;
    for r in rows {
        let (id, json) = r?;
        map.insert(id, json);
    }
    Ok(map)
}

// ---- import helpers (plugin-jellyfin / plugin-emby import engine) -------------

/// `findOldIdMappings()` (api/db/repositories/media.ts): `{ id, oldId }` for
/// every media row, no filter — drizzle `select({ id, oldId }).from(media)`.
pub fn find_old_id_mappings(conn: &Connection) -> rusqlite::Result<Vec<(i64, Option<String>)>> {
    let mut stmt = conn.prepare("SELECT \"id\", \"oldId\" FROM media")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, super::sqlval::opt_string(row, 1)?))
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// `findOrCreateByPath(pathValue, defaults)` (api/db/repositories/media.ts):
/// return the existing row for an exact `path` match as `(row, false)`, else
/// insert a new row (`basename/name/ext/contentHash ?? null`, `filesize ?? 0`,
/// `mediaTypeId == null ? null : Number`, `createdAt = updatedAt = nowIso()`) and
/// return `(row, true)`. The remaining columns take their SQL defaults, and the
/// returned row is the full drizzle `.returning()` projection.
#[allow(clippy::too_many_arguments)]
pub fn find_or_create_by_path(
    conn: &Connection,
    path_value: &str,
    basename: Option<&str>,
    name: Option<&str>,
    ext: Option<&str>,
    filesize: Option<f64>,
    content_hash: Option<&str>,
    media_type_id: Option<i64>,
) -> rusqlite::Result<(Value, bool)> {
    let sql_sel = format!("SELECT {} FROM media WHERE \"path\" = ?1", full_col_list());
    {
        let mut stmt = conn.prepare(&sql_sel)?;
        let mut rows = stmt.query_map([path_value], full_row_to_json)?;
        if let Some(r) = rows.next() {
            return Ok((r?, false));
        }
    }
    let ts = now_iso(conn)?;
    // `defaults.filesize ?? 0`, bound as better-sqlite3 would (integral -> INTEGER).
    let fs = filesize.unwrap_or(0.0);
    let fs_sql = if fs.fract() == 0.0 && fs.is_finite() && fs.abs() < 9.007_199_254_740_992e15 {
        SqlValue::Integer(fs as i64)
    } else {
        SqlValue::Real(fs)
    };
    let sql_ins = format!(
        "INSERT INTO media \
         (\"path\", \"basename\", \"name\", \"ext\", \"filesize\", \"contentHash\", \
          \"mediaTypeId\", \"createdAt\", \"updatedAt\") \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8) RETURNING {}",
        full_col_list()
    );
    let params = rusqlite::params![
        path_value,
        basename,
        name,
        ext,
        fs_sql,
        content_hash,
        media_type_id,
        ts,
    ];
    let mut stmt = conn.prepare(&sql_ins)?;
    let row = stmt.query_row(params, full_row_to_json)?;
    Ok((row, true))
}

/// `findByBasenameFilesizeAndMediaType(basename, filesize, mediaTypeId)`: empty
/// basename → `undefined`; otherwise `eq(basename) AND eq(filesize) AND
/// eq(mediaTypeId, Number(mediaTypeId))`, `.get()` first row. The caller passes
/// the already-coerced `Number(mediaTypeId)` as `media_type_id`; a `NaN`
/// coercion (an absent/non-numeric id) → `None`, which binds SQLite NULL so the
/// `"mediaTypeId" = NULL` clause matches no row — exactly as better-sqlite3's
/// `NaN` bind (stored as NULL) never equals a stored id.
pub fn find_by_basename_filesize_and_media_type(
    conn: &Connection,
    basename: &str,
    filesize: f64,
    media_type_id: Option<i64>,
) -> rusqlite::Result<Option<Value>> {
    if basename.is_empty() {
        return Ok(None);
    }
    // `defaults.filesize` is bound as better-sqlite3 would (integral -> INTEGER).
    let fs_sql = if filesize.fract() == 0.0 && filesize.is_finite() && filesize.abs() < 9.007_199_254_740_992e15
    {
        SqlValue::Integer(filesize as i64)
    } else {
        SqlValue::Real(filesize)
    };
    let sql = format!(
        "SELECT {} FROM media \
         WHERE \"basename\" = ?1 AND \"filesize\" = ?2 AND \"mediaTypeId\" = ?3",
        full_col_list()
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query_map(
        rusqlite::params![basename, fs_sql, media_type_id],
        full_row_to_json,
    )?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

/// A thin row for `bulk_create_lite` (path + stat), mirroring the `MediaInsert`
/// subset that `bulkCreateLite` persists.
pub struct LiteRow {
    pub path: String,
    pub basename: Option<String>,
    pub name: Option<String>,
    pub ext: Option<String>,
    pub filesize: f64,
    pub media_type_id: Option<f64>,
}

/// `bulkCreateLite(items)`: thin-row bulk insert for fast import. Each row is an
/// `INSERT … ON CONFLICT DO NOTHING RETURNING id, path`, so an existing `path`
/// is silently skipped. Returns only the newly inserted `(id, path)` pairs, in
/// input order. A single timestamp is used for the whole call (as Node does).
pub fn bulk_create_lite(
    conn: &Connection,
    items: &[LiteRow],
) -> rusqlite::Result<Vec<(i64, String)>> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let ts = now_iso(conn)?;
    let sql = "INSERT INTO media \
         (\"path\", \"basename\", \"name\", \"ext\", \"filesize\", \"mediaTypeId\", \
          \"createdAt\", \"updatedAt\") \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7) \
         ON CONFLICT DO NOTHING \
         RETURNING \"id\", \"path\"";
    let mut stmt = conn.prepare(sql)?;
    let mut out: Vec<(i64, String)> = Vec::with_capacity(items.len());
    for item in items {
        // `item.filesize ?? 0`, bound integral -> INTEGER like better-sqlite3.
        let fs = if item.filesize.is_finite() { item.filesize } else { 0.0 };
        let fs_sql = if fs.fract() == 0.0 && fs.abs() < 9.007_199_254_740_992e15 {
            SqlValue::Integer(fs as i64)
        } else {
            SqlValue::Real(fs)
        };
        // `item.mediaTypeId == null ? null : Number(item.mediaTypeId)`.
        let mt_sql = match item.media_type_id {
            None => SqlValue::Null,
            Some(v) if v.fract() == 0.0 && v.is_finite() && v.abs() < 9.007_199_254_740_992e15 => {
                SqlValue::Integer(v as i64)
            }
            Some(v) if v.is_finite() => SqlValue::Real(v),
            Some(_) => SqlValue::Null,
        };
        let params = rusqlite::params![
            item.path,
            item.basename,
            item.name,
            item.ext,
            fs_sql,
            mt_sql,
            ts,
        ];
        let mut rows = stmt.query_map(params, |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        if let Some(r) = rows.next() {
            out.push(r?);
        }
    }
    Ok(out)
}

/// better-sqlite3-style bind for a JSON number with a `?? default` fallback:
/// null/absent -> `default`; integral finite -> INTEGER; other finite -> REAL.
fn num_or(v: Option<&Value>, default: i64) -> SqlValue {
    match v {
        None | Some(Value::Null) => SqlValue::Integer(default),
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                SqlValue::Integer(i)
            } else if let Some(f) = n.as_f64() {
                if f.fract() == 0.0 && f.is_finite() && f.abs() < 9.007_199_254_740_992e15 {
                    SqlValue::Integer(f as i64)
                } else {
                    SqlValue::Real(f)
                }
            } else {
                SqlValue::Integer(default)
            }
        }
        // A non-number present value: Node would pass it straight to drizzle;
        // defensively coerce bool and fall back otherwise.
        Some(Value::Bool(b)) => SqlValue::Integer(if *b { 1 } else { 0 }),
        Some(_) => SqlValue::Integer(default),
    }
}

/// `item.X ?? null` as a text/null bind (used for `bookmark`).
fn text_or_null(v: Option<&Value>) -> SqlValue {
    match v {
        None | Some(Value::Null) => SqlValue::Null,
        Some(Value::String(s)) => SqlValue::Text(s.clone()),
        Some(Value::Bool(b)) => SqlValue::Text(b.to_string()),
        Some(Value::Number(n)) => SqlValue::Text(n.to_string()),
        Some(other) => SqlValue::Text(other.to_string()),
    }
}

/// JS `String(value)` for `oldId` (`item.oldId == null ? null : String(oldId)`).
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        other => other.to_string(),
    }
}

/// `bulkCreate(items)` (api/db/repositories/media.ts): bulk insert full media
/// rows with the repo's `?? default` coercions, per-row (drizzle chunks but the
/// result is identical since there is no RETURNING). `void` in Node — ids are
/// discovered afterward via `findOldIdMappings`. A single timestamp is used for
/// the whole call; `createdAt`/`updatedAt` fall back to it when absent/null.
pub fn bulk_create(conn: &Connection, items: &[Map<String, Value>]) -> rusqlite::Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let ts = now_iso(conn)?;
    let sql = "INSERT INTO media \
         (\"path\", \"basename\", \"name\", \"ext\", \"filesize\", \"contentHash\", \
          \"rating\", \"favorite\", \"bookmark\", \"views\", \"oldId\", \"mediaTypeId\", \
          \"createdAt\", \"updatedAt\") \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)";
    let mut stmt = conn.prepare(sql)?;
    for item in items {
        // path ?? ''
        let path = match item.get("path") {
            Some(Value::String(s)) => s.clone(),
            Some(v) if !v.is_null() => js_string(v),
            _ => String::new(),
        };
        // basename/name/ext ?? null
        let basename = text_or_null(item.get("basename"));
        let name = text_or_null(item.get("name"));
        let ext = text_or_null(item.get("ext"));
        // filesize ?? 0
        let filesize = num_or(item.get("filesize"), 0);
        // contentHash ?? null
        let content_hash = text_or_null(item.get("contentHash"));
        // rating ?? 0
        let rating = num_or(item.get("rating"), 0);
        // favorite ?? false, drizzle boolean mode -> value ? 1 : 0
        let favorite = match item.get("favorite") {
            None | Some(Value::Null) => 0i64,
            Some(v) => {
                if crate::validation::js_boolean(v) {
                    1
                } else {
                    0
                }
            }
        };
        // bookmark ?? null
        let bookmark = text_or_null(item.get("bookmark"));
        // views ?? 0
        let views = num_or(item.get("views"), 0);
        // oldId == null ? null : String(oldId)
        let old_id = match item.get("oldId") {
            None | Some(Value::Null) => SqlValue::Null,
            Some(v) => SqlValue::Text(js_string(v)),
        };
        // mediaTypeId == null ? null : Number(mediaTypeId)
        let media_type_id = num_or(item.get("mediaTypeId"), 0);
        let media_type_id = match item.get("mediaTypeId") {
            None | Some(Value::Null) => SqlValue::Null,
            Some(_) => media_type_id,
        };
        // createdAt/updatedAt ?? timestamp
        let created_at = match item.get("createdAt") {
            Some(Value::String(s)) => SqlValue::Text(s.clone()),
            Some(v) if !v.is_null() => SqlValue::Text(js_string(v)),
            _ => SqlValue::Text(ts.clone()),
        };
        let updated_at = match item.get("updatedAt") {
            Some(Value::String(s)) => SqlValue::Text(s.clone()),
            Some(v) if !v.is_null() => SqlValue::Text(js_string(v)),
            _ => SqlValue::Text(ts.clone()),
        };
        stmt.execute(rusqlite::params![
            path,
            basename,
            name,
            ext,
            filesize,
            content_hash,
            rating,
            SqlValue::Integer(favorite),
            bookmark,
            views,
            old_id,
            media_type_id,
            created_at,
            updated_at,
        ])?;
    }
    Ok(())
}

/// `findByPaths(paths, mediaTypeId?)` → `(id, path)` pairs in rowid order.
pub fn find_by_paths(conn: &Connection, paths: &[String], media_type_id: Option<i64>) -> rusqlite::Result<Vec<(i64, Option<String>)>> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let ph = vec!["?"; paths.len()].join(", ");
    let mut vals: Vec<rusqlite::types::Value> = paths.iter().map(|p| rusqlite::types::Value::Text(p.clone())).collect();
    let sql = match media_type_id {
        Some(t) => {
            vals.push(rusqlite::types::Value::Integer(t));
            format!("SELECT id, path FROM media WHERE path IN ({ph}) AND mediaTypeId = ?")
        }
        None => format!("SELECT id, path FROM media WHERE path IN ({ph})"),
    };
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(vals.iter()), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?)))?;
    rows.collect()
}

/// `findByMediaType(mediaTypeId)` projected to `(id, path)`.
pub fn find_id_path_by_media_type(conn: &Connection, media_type_id: i64) -> rusqlite::Result<Vec<(i64, Option<String>)>> {
    let mut stmt = conn.prepare("SELECT id, path FROM media WHERE mediaTypeId = ?1")?;
    let rows = stmt.query_map([media_type_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?)))?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn seed_tag_counts() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE media (id INTEGER PRIMARY KEY, path TEXT, mediaTypeId INTEGER);
             CREATE TABLE tagsInMedia (mediaId INTEGER, tagId INTEGER, metaId INTEGER);
             CREATE TABLE folderPaths (id INTEGER PRIMARY KEY, path TEXT);
             CREATE TABLE tagsInFolders (folderId INTEGER, tagId INTEGER, metaId INTEGER);
             INSERT INTO media (id, path, mediaTypeId) VALUES
               (1, '/lib/a.mp4', 10),
               (2, '/lib/b.mp4', 10),
               (3, '/lib/c.jpg', 11),
               (4, '/tagged/d.jpg', 11),
               (5, '/tagged/sub/e.mp4', NULL);
             INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES
               (1, 7, 1), (2, 7, 1), (3, 7, 1),
               (3, 7, 2),
               (1, 8, 1);
             INSERT INTO folderPaths (id, path) VALUES (1, '/tagged');
             INSERT INTO tagsInFolders (folderId, tagId, metaId) VALUES (1, 8, 1);",
        )
        .unwrap();
        conn
    }

    #[test]
    fn counts_with_tag_uses_direct_links_once_per_media() {
        let conn = seed_tag_counts();
        let counts = counts_with_tag(&conn, 7.0).unwrap();
        assert_eq!(counts.count, 3);
        assert_eq!(counts.by_media_type.get(&10), Some(&2));
        assert_eq!(counts.by_media_type.get(&11), Some(&1));
        assert_eq!(count_with_tag(&conn, 7.0).unwrap(), 3);
    }

    #[test]
    fn counts_with_tag_includes_folder_inheritance_without_double_count() {
        let conn = seed_tag_counts();
        let counts = counts_with_tag(&conn, 8.0).unwrap();
        assert_eq!(counts.count, 3);
        assert_eq!(counts.by_media_type.get(&10), Some(&1));
        assert_eq!(counts.by_media_type.get(&11), Some(&1));
        assert_eq!(count_with_tag(&conn, 8.0).unwrap(), 3);
    }

    #[test]
    fn counts_with_tag_empty_for_unknown_tag() {
        let conn = seed_tag_counts();
        let counts = counts_with_tag(&conn, 99.0).unwrap();
        assert_eq!(counts.count, 0);
        assert!(counts.by_media_type.is_empty());
    }

    #[test]
    fn count_by_ids_and_media_type_uses_set_scan() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE media (id INTEGER PRIMARY KEY, mediaTypeId INTEGER);
             INSERT INTO media (id, mediaTypeId) VALUES (1, 10), (2, 10), (3, 11);",
        )
        .unwrap();
        assert_eq!(
            count_by_ids_and_media_type(&conn, 10, &[1, 1, 2, 3, 99, 0, -5]).unwrap(),
            2
        );
        assert_eq!(count_by_ids_and_media_type(&conn, 11, &[1, 3]).unwrap(), 1);
        assert_eq!(count_by_ids_and_media_type(&conn, 10, &[]).unwrap(), 0);
    }
}
