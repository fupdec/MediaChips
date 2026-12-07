//! Library merge — a functional port of `importLibraryIntoActive` from
//! `api/services/libraryMerge/importLibrary.ts` (plus `matchMedia.ts` and
//! `copyAssets.ts`), the engine behind `POST /api/Task/streamMergeLibrary`.
//!
//! It folds one library (the *source*, opened read-only) into the active library
//! (the *target*, opened read-write), remapping foreign keys across every table.
//! Media is matched by path / contentHash / oshash (target wins; empty target
//! scalars are null-filled from source); unmatched media is created with full
//! 1:1 metadata; tags / meta / playlists / folders / filters are matched or
//! created; marks are copied (near-duplicates within 1.5s collapsed); faces are
//! copied for created media (and for matched media only when the target has none).
//! When `copy_assets`, the on-disk generated assets of created entities are
//! copied too.
//!
//! The whole run is synchronous (no `rusqlite::Connection` is held across an
//! await): the controller buffers the progress events this engine pushes and
//! sends them as one NDJSON body. Any error bubbles up as `Err(String)`, which
//! the controller renders as a `{type:'error', message}` event (the outer catch
//! in Node: `apiErrorMessage(err) || 'Library merge failed'`).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::types::Value as RVal;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Map, Value};

use crate::db;
use crate::paths::build_path_lookup_variants;
use crate::repositories::media as media_repo;
use crate::timestamps::now_iso;

// `shared/generatedMediaFolders.ts`.
const GMF_THUMBS: &str = "media/videos/thumbs";
const GMF_GRIDS: &str = "media/videos/grids";
const GMF_MARKS: &str = "media/videos/marks";
const GMF_FACES: &str = "media/videos/faces";
const GMF_IMAGE_THUMBS: &str = "media/images/thumbs";
const GMF_AUDIO_THUMBS: &str = "media/audios/thumbs";

const TIMELINE_PARTS: [i64; 10] = [5, 15, 25, 35, 45, 55, 65, 75, 85, 95];
const TAG_IMAGE_SUFFIXES: [&str; 6] = ["main", "avatar", "alt", "header", "custom1", "custom2"];

// ---------------------------------------------------------------------------
// RVal helpers (mirroring JS scalar semantics on raw SQLite values)
// ---------------------------------------------------------------------------

/// `String(value || '').trim().toLowerCase()` for a name-ish column.
fn normalize_name(v: &RVal) -> String {
    match v {
        RVal::Text(s) => s.trim().to_lowercase(),
        RVal::Integer(0) => String::new(),
        RVal::Integer(n) => n.to_string().trim().to_lowercase(),
        RVal::Real(f) if *f == 0.0 => String::new(),
        RVal::Real(f) => f.to_string().trim().to_lowercase(),
        _ => String::new(),
    }
}

/// `isEmptyScalar(v)` = `v == null || v === '' || v === 0`.
fn is_empty_scalar(v: &RVal) -> bool {
    match v {
        RVal::Null => true,
        RVal::Text(s) => s.is_empty(),
        RVal::Integer(0) => true,
        RVal::Real(f) => *f == 0.0,
        _ => false,
    }
}

/// JS truthiness of a raw scalar (null/0/''/false falsy).
fn rval_truthy(v: &RVal) -> bool {
    match v {
        RVal::Null => false,
        RVal::Text(s) => !s.is_empty(),
        RVal::Integer(n) => *n != 0,
        RVal::Real(f) => *f != 0.0 && !f.is_nan(),
        RVal::Blob(b) => !b.is_empty(),
    }
}

/// `String(value ?? '')` as a map key (`null` → `""`).
fn key_string(v: &RVal) -> String {
    match v {
        RVal::Null => String::new(),
        RVal::Text(s) => s.clone(),
        RVal::Integer(n) => n.to_string(),
        RVal::Real(f) => f.to_string(),
        RVal::Blob(_) => String::new(),
    }
}

/// A foreign-key id as `i64` (ids are integers).
fn rval_i64(v: &RVal) -> Option<i64> {
    match v {
        RVal::Integer(n) => Some(*n),
        RVal::Real(f) => Some(*f as i64),
        _ => None,
    }
}

/// Convert a raw scalar into a `serde_json::Value` (for `media::update_by_id`).
fn rval_to_json(v: &RVal) -> Value {
    match v {
        RVal::Null => Value::Null,
        RVal::Integer(n) => json!(n),
        RVal::Real(f) => serde_json::Number::from_f64(*f).map(Value::Number).unwrap_or(Value::Null),
        RVal::Text(s) => Value::String(s.clone()),
        RVal::Blob(_) => Value::Null,
    }
}

// ---------------------------------------------------------------------------
// Generic table reader + insert helpers
// ---------------------------------------------------------------------------

/// A whole table read with `SELECT *` (rowid order), preserving raw column types
/// so BLOB columns (face / clip embeddings) round-trip faithfully.
struct Rows {
    cols: Vec<String>,
    idx: HashMap<String, usize>,
    rows: Vec<Vec<RVal>>,
}

impl Rows {
    fn get<'a>(&'a self, row: &'a [RVal], name: &str) -> &'a RVal {
        match self.idx.get(name) {
            Some(i) => &row[*i],
            None => &RVal::Null,
        }
    }
}

fn read_table(conn: &Connection, table: &str) -> Result<Rows, String> {
    // A table absent from this schema version (e.g. `textContent`, which the
    // drizzle schema declares but no migration creates) has nothing to copy:
    // treat it as empty rather than erroring, so the merge stays robust across
    // schema revisions. Tables the engine writes to are all present in the
    // migrations, so a missing table here is always read-only-empty.
    let exists: bool = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type IN ('table','view') AND name = ?",
            rusqlite::params![table],
            |_| Ok(()),
        )
        .is_ok();
    if !exists {
        return Ok(Rows {
            cols: Vec::new(),
            idx: HashMap::new(),
            rows: Vec::new(),
        });
    }
    read_table_sql(conn, &format!("SELECT * FROM \"{table}\""))
}

fn read_table_sql(conn: &Connection, sql: &str) -> Result<Rows, String> {
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let cols: Vec<String> = stmt
        .column_names()
        .into_iter()
        .map(|s| s.to_string())
        .collect();
    let n = cols.len();
    let mut rows: Vec<Vec<RVal>> = Vec::new();
    let mut q = stmt.query([]).map_err(|e| e.to_string())?;
    while let Some(r) = q.next().map_err(|e| e.to_string())? {
        let mut v = Vec::with_capacity(n);
        for i in 0..n {
            v.push(r.get::<usize, RVal>(i).map_err(|e| e.to_string())?);
        }
        rows.push(v);
    }
    let idx = cols
        .iter()
        .enumerate()
        .map(|(i, c)| (c.clone(), i))
        .collect();
    Ok(Rows { cols, idx, rows })
}

/// `INSERT [OR IGNORE] INTO table (…) VALUES (…)` copying every source column
/// except `exclude`, with `overrides` replacing / appending columns. Returns the
/// inserted rowid (meaningful only for a plain, non-ignored insert).
fn insert_copy(
    conn: &Connection,
    table: &str,
    src: &Rows,
    row: &[RVal],
    exclude: &[&str],
    overrides: Vec<(&str, RVal)>,
    or_ignore: bool,
) -> Result<i64, String> {
    let override_names: HashSet<&str> = overrides.iter().map(|(k, _)| *k).collect();
    let mut cols: Vec<String> = Vec::new();
    let mut vals: Vec<RVal> = Vec::new();
    for (i, c) in src.cols.iter().enumerate() {
        if exclude.contains(&c.as_str()) || override_names.contains(c.as_str()) {
            continue;
        }
        cols.push(c.clone());
        vals.push(row[i].clone());
    }
    for (k, v) in overrides {
        cols.push(k.to_string());
        vals.push(v);
    }
    exec_insert(conn, table, &cols, vals, or_ignore)
}

/// `INSERT [OR IGNORE] INTO table (cols…) VALUES (…)` from an explicit column set.
fn insert_explicit(
    conn: &Connection,
    table: &str,
    pairs: Vec<(&str, RVal)>,
    or_ignore: bool,
) -> Result<i64, String> {
    let cols: Vec<String> = pairs.iter().map(|(k, _)| k.to_string()).collect();
    let vals: Vec<RVal> = pairs.into_iter().map(|(_, v)| v).collect();
    exec_insert(conn, table, &cols, vals, or_ignore)
}

fn exec_insert(
    conn: &Connection,
    table: &str,
    cols: &[String],
    vals: Vec<RVal>,
    or_ignore: bool,
) -> Result<i64, String> {
    let col_sql = cols
        .iter()
        .map(|c| format!("\"{c}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let ph = vec!["?"; cols.len()].join(", ");
    let verb = if or_ignore { "INSERT OR IGNORE" } else { "INSERT" };
    let sql = format!("{verb} INTO \"{table}\" ({col_sql}) VALUES ({ph})");
    conn.execute(&sql, rusqlite::params_from_iter(vals.iter()))
        .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

/// `map.get(id) ?? null` with a `null` id → `null`.
fn remap_or_null(map: &HashMap<i64, i64>, v: &RVal) -> Option<i64> {
    rval_i64(v).and_then(|id| map.get(&id).copied())
}

// ---------------------------------------------------------------------------
// Progress helpers
// ---------------------------------------------------------------------------

fn prog(events: &mut Vec<Value>, phase: &str, processed: usize, total: usize) {
    events.push(json!({
        "type": "progress",
        "phase": phase,
        "processed": processed,
        "total": total,
    }));
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

pub struct MergeParams<'a> {
    pub source_db_path: &'a str,
    pub source_library_path: &'a str,
    pub target_library_path: &'a str,
    pub copy_assets: bool,
}

/// Run the merge. `target` is the active library (read-write); the source library
/// is opened read-only from `params.source_db_path`. Progress events are appended
/// to `events`; the returned `Value` is the counts object (`{...counts, ok:true}`).
pub fn run_merge(
    target: &Connection,
    params: MergeParams,
    events: &mut Vec<Value>,
) -> Result<Value, String> {
    let source = db::open_readonly(params.source_db_path).map_err(|e| e.to_string())?;
    assert_compatible_schema(&source, target)?;

    let stamp = now_iso(target).map_err(|e| e.to_string())?;

    // Counts.
    let mut media_matched = 0i64;
    let mut media_created = 0i64;
    let mut media_types_created = 0i64;
    let mut meta_created = 0i64;
    let mut tags_created = 0i64;
    let mut links_added = 0i64;
    let mut playlists_created = 0i64;
    let mut marks_added = 0i64;
    let mut faces_added = 0i64;
    let mut folders_created = 0i64;
    let mut filters_created = 0i64;
    let mut assets_copied = 0i64;
    let mut errors: Vec<Value> = Vec::new();

    // Remap tables (source id -> target id).
    let mut media_type_map: HashMap<i64, i64> = HashMap::new();
    let mut meta_map: HashMap<i64, i64> = HashMap::new();
    let mut tag_map: HashMap<i64, i64> = HashMap::new();
    let mut media_map: HashMap<i64, i64> = HashMap::new();
    let mut created_media_ids: Vec<i64> = Vec::new();
    let created_media_set: &mut HashSet<i64> = &mut HashSet::new();
    let mut created_tag_ids: Vec<i64> = Vec::new();
    let mut playlist_map: HashMap<i64, i64> = HashMap::new();
    let mut folder_path_map: HashMap<i64, i64> = HashMap::new();
    let mut watched_folder_map: HashMap<i64, i64> = HashMap::new();
    let mut filter_row_map: HashMap<i64, i64> = HashMap::new();
    let mut saved_filter_map: HashMap<i64, i64> = HashMap::new();
    let mut tab_map: HashMap<i64, i64> = HashMap::new();
    let mut mark_id_pairs: Vec<(i64, i64)> = Vec::new();

    // --- mediaTypes ---
    let src_media_types = read_table(&source, "mediaTypes")?;
    let tgt_media_types = read_table(target, "mediaTypes")?;
    prog(events, "mediaTypes", 0, src_media_types.rows.len());
    // Target lookup kept in memory: (id, type_text, normalized_name).
    let mut tgt_mt: Vec<(i64, String, String)> = tgt_media_types
        .rows
        .iter()
        .map(|r| {
            (
                rval_i64(tgt_media_types.get(r, "id")).unwrap_or(0),
                key_string(tgt_media_types.get(r, "type")),
                normalize_name(tgt_media_types.get(r, "name")),
            )
        })
        .collect();
    for row in &src_media_types.rows {
        let src_id = rval_i64(src_media_types.get(row, "id")).unwrap_or(0);
        let r_type = key_string(src_media_types.get(row, "type"));
        let r_name = normalize_name(src_media_types.get(row, "name"));
        let existing = tgt_mt
            .iter()
            .find(|(_, t, _)| !t.is_empty() && *t == r_type)
            .or_else(|| tgt_mt.iter().find(|(_, _, n)| !n.is_empty() && *n == r_name))
            .map(|(id, _, _)| *id);
        if let Some(id) = existing {
            media_type_map.insert(src_id, id);
        } else {
            let new_id = insert_copy(
                target,
                "mediaTypes",
                &src_media_types,
                row,
                &["id"],
                vec![
                    ("createdAt", RVal::Text(stamp.clone())),
                    ("updatedAt", RVal::Text(stamp.clone())),
                ],
                false,
            )?;
            media_type_map.insert(src_id, new_id);
            tgt_mt.push((new_id, r_type, r_name));
            media_types_created += 1;
        }
    }
    prog(events, "mediaTypes", src_media_types.rows.len(), src_media_types.rows.len());

    // --- meta ---
    let src_meta = read_table(&source, "meta")?;
    let tgt_meta = read_table(target, "meta")?;
    prog(events, "meta", 0, src_meta.rows.len());
    let meta_key = |rs: &Rows, r: &[RVal]| -> String {
        format!("{}::{}", key_string(rs.get(r, "type")), normalize_name(rs.get(r, "name")))
    };
    // Target lookups.
    let mut tgt_meta_by_key: HashMap<String, i64> = HashMap::new();
    let mut tgt_meta_by_old_id: HashMap<String, i64> = HashMap::new();
    for r in &tgt_meta.rows {
        let id = rval_i64(tgt_meta.get(r, "id")).unwrap_or(0);
        tgt_meta_by_key.insert(meta_key(&tgt_meta, r), id);
        let old = tgt_meta.get(r, "oldId");
        if rval_truthy(old) {
            tgt_meta_by_old_id.insert(key_string(old), id);
        }
    }
    for row in &src_meta.rows {
        let src_id = rval_i64(src_meta.get(row, "id")).unwrap_or(0);
        let old = src_meta.get(row, "oldId");
        let mut existing = if rval_truthy(old) {
            tgt_meta_by_old_id.get(&key_string(old)).copied()
        } else {
            None
        };
        if existing.is_none() {
            existing = tgt_meta_by_key.get(&meta_key(&src_meta, row)).copied();
        }
        if let Some(id) = existing {
            meta_map.insert(src_id, id);
        } else {
            let created_at = src_meta.get(row, "createdAt");
            let created_at = if rval_truthy(created_at) {
                created_at.clone()
            } else {
                RVal::Text(stamp.clone())
            };
            let new_id = insert_copy(
                target,
                "meta",
                &src_meta,
                row,
                &["id", "parentMetaId", "createdAt", "updatedAt"],
                vec![
                    ("parentMetaId", RVal::Null),
                    ("createdAt", created_at),
                    ("updatedAt", RVal::Text(stamp.clone())),
                ],
                false,
            )?;
            meta_map.insert(src_id, new_id);
            tgt_meta_by_key.insert(meta_key(&src_meta, row), new_id);
            if rval_truthy(old) {
                tgt_meta_by_old_id.insert(key_string(old), new_id);
            }
            meta_created += 1;
        }
    }
    // Second pass: remap parentMetaId.
    for row in &src_meta.rows {
        let parent = src_meta.get(row, "parentMetaId");
        if !rval_truthy(parent) && !matches!(parent, RVal::Integer(_)) {
            continue;
        }
        let src_id = rval_i64(src_meta.get(row, "id")).unwrap_or(0);
        let parent_id = match rval_i64(parent) {
            Some(p) => p,
            None => continue,
        };
        let (Some(&tid), Some(&ptid)) = (meta_map.get(&src_id), meta_map.get(&parent_id)) else {
            continue;
        };
        target
            .execute(
                "UPDATE \"meta\" SET \"parentMetaId\" = ?, \"updatedAt\" = ? WHERE \"id\" = ?",
                rusqlite::params![ptid, stamp, tid],
            )
            .map_err(|e| e.to_string())?;
    }

    // metaSettings (PK = metaId).
    let src_meta_settings = read_table(&source, "metaSettings")?;
    for row in &src_meta_settings.rows {
        let Some(&tgt_meta_id) = meta_map.get(&rval_i64(src_meta_settings.get(row, "metaId")).unwrap_or(-1)) else {
            continue;
        };
        let exists: bool = target
            .query_row(
                "SELECT 1 FROM \"metaSettings\" WHERE \"metaId\" = ?",
                rusqlite::params![tgt_meta_id],
                |_| Ok(()),
            )
            .is_ok();
        if exists {
            continue;
        }
        insert_copy(
            target,
            "metaSettings",
            &src_meta_settings,
            row,
            &["metaId"],
            vec![("metaId", RVal::Integer(tgt_meta_id))],
            false,
        )?;
    }

    // metaInMediaTypes.
    let src_mimt = read_table(&source, "metaInMediaTypes")?;
    for row in &src_mimt.rows {
        let (Some(&tmeta), Some(&tmt)) = (
            meta_map.get(&rval_i64(src_mimt.get(row, "metaId")).unwrap_or(-1)),
            media_type_map.get(&rval_i64(src_mimt.get(row, "mediaTypeId")).unwrap_or(-1)),
        ) else {
            continue;
        };
        insert_explicit(
            target,
            "metaInMediaTypes",
            vec![
                ("metaId", RVal::Integer(tmeta)),
                ("mediaTypeId", RVal::Integer(tmt)),
                ("scraper", src_mimt.get(row, "scraper").clone()),
                ("show", src_mimt.get(row, "show").clone()),
                ("order", src_mimt.get(row, "order").clone()),
            ],
            true,
        )?;
    }

    // pinnedMetas.
    let src_pinned = read_table(&source, "pinnedMetas")?;
    for row in &src_pinned.rows {
        let (Some(&a), Some(&b)) = (
            meta_map.get(&rval_i64(src_pinned.get(row, "metaId")).unwrap_or(-1)),
            meta_map.get(&rval_i64(src_pinned.get(row, "pinnedMetaId")).unwrap_or(-1)),
        ) else {
            continue;
        };
        insert_explicit(
            target,
            "pinnedMetas",
            vec![
                ("metaId", RVal::Integer(a)),
                ("pinnedMetaId", RVal::Integer(b)),
                ("scraper", src_pinned.get(row, "scraper").clone()),
                ("show", src_pinned.get(row, "show").clone()),
                ("order", src_pinned.get(row, "order").clone()),
            ],
            true,
        )?;
    }

    // --- tags ---
    let src_tags = read_table(&source, "tags")?;
    let src_tag_rows: Vec<&Vec<RVal>> = src_tags
        .rows
        .iter()
        .filter(|r| !rval_truthy(src_tags.get(r, "deletedAt")))
        .collect();
    let tgt_tags = read_table(target, "tags")?;
    prog(events, "tags", 0, src_tag_rows.len());
    let mut tgt_tag_by_old_id: HashMap<String, i64> = HashMap::new();
    let mut tgt_tag_by_name: HashMap<String, i64> = HashMap::new();
    for r in &tgt_tags.rows {
        if rval_truthy(tgt_tags.get(r, "deletedAt")) {
            continue;
        }
        let id = rval_i64(tgt_tags.get(r, "id")).unwrap_or(0);
        let old = tgt_tags.get(r, "oldId");
        if rval_truthy(old) {
            tgt_tag_by_old_id.insert(key_string(old), id);
        }
        tgt_tag_by_name.insert(normalize_name(tgt_tags.get(r, "name")), id);
    }
    // id -> metaId (for later tag-asset copy).
    let mut src_tag_meta_id: HashMap<i64, Option<i64>> = HashMap::new();
    for row in &src_tag_rows {
        let src_id = rval_i64(src_tags.get(row, "id")).unwrap_or(0);
        src_tag_meta_id.insert(src_id, rval_i64(src_tags.get(row, "metaId")));
        let old = src_tags.get(row, "oldId");
        let name_raw = src_tags.get(row, "name");
        let norm_name = normalize_name(name_raw);
        let mut existing = if rval_truthy(old) {
            tgt_tag_by_old_id.get(&key_string(old)).copied()
        } else {
            None
        };
        if existing.is_none() {
            existing = tgt_tag_by_name.get(&norm_name).copied();
        }
        if let Some(id) = existing {
            tag_map.insert(src_id, id);
            continue;
        }
        let tgt_meta_id = remap_or_null(&meta_map, src_tags.get(row, "metaId"));
        let name_val = if tgt_tag_by_name.contains_key(&norm_name) {
            RVal::Text(format!("{} (import)", key_string(name_raw)))
        } else {
            name_raw.clone()
        };
        let created_at = src_tags.get(row, "createdAt");
        let created_at = if rval_truthy(created_at) {
            created_at.clone()
        } else {
            RVal::Text(stamp.clone())
        };
        let insert_result = insert_explicit(
            target,
            "tags",
            vec![
                ("oldId", old.clone()),
                ("name", name_val.clone()),
                ("synonyms", src_tags.get(row, "synonyms").clone()),
                ("rating", src_tags.get(row, "rating").clone()),
                ("favorite", src_tags.get(row, "favorite").clone()),
                ("bookmark", src_tags.get(row, "bookmark").clone()),
                ("country", src_tags.get(row, "country").clone()),
                ("color", src_tags.get(row, "color").clone()),
                ("views", src_tags.get(row, "views").clone()),
                ("viewedAt", src_tags.get(row, "viewedAt").clone()),
                ("metaId", tgt_meta_id.map(RVal::Integer).unwrap_or(RVal::Null)),
                ("parentTagId", RVal::Null),
                ("deletedAt", RVal::Null),
                ("trashOriginalName", RVal::Null),
                ("createdAt", created_at),
                ("updatedAt", RVal::Text(stamp.clone())),
            ],
            false,
        );
        match insert_result {
            Ok(new_id) => {
                tag_map.insert(src_id, new_id);
                tgt_tag_by_name.insert(normalize_name(&name_val), new_id);
                if rval_truthy(old) {
                    tgt_tag_by_old_id.insert(key_string(old), new_id);
                }
                created_tag_ids.push(src_id);
                tags_created += 1;
            }
            Err(e) => {
                if let Some(&fallback) = tgt_tag_by_name.get(&norm_name) {
                    tag_map.insert(src_id, fallback);
                } else {
                    errors.push(Value::String(format!("Tag \"{}\": {e}", key_string(name_raw))));
                }
            }
        }
    }
    prog(events, "tags", src_tag_rows.len(), src_tag_rows.len());

    // tags second pass: parentTagId.
    for row in &src_tag_rows {
        let src_id = rval_i64(src_tags.get(row, "id")).unwrap_or(0);
        let parent = src_tags.get(row, "parentTagId");
        let (Some(&tid), Some(pid)) = (tag_map.get(&src_id), rval_i64(parent)) else {
            continue;
        };
        let Some(&ptid) = tag_map.get(&pid) else { continue };
        target
            .execute(
                "UPDATE \"tags\" SET \"parentTagId\" = ?, \"updatedAt\" = ? WHERE \"id\" = ?",
                rusqlite::params![ptid, stamp, tid],
            )
            .map_err(|e| e.to_string())?;
    }

    // tagsInTags.
    let src_tit = read_table(&source, "tagsInTags")?;
    for row in &src_tit.rows {
        let (Some(&parent), Some(&child), Some(meta)) = (
            tag_map.get(&rval_i64(src_tit.get(row, "parentTagId")).unwrap_or(-1)),
            tag_map.get(&rval_i64(src_tit.get(row, "tagId")).unwrap_or(-1)),
            Some(remap_or_null(&meta_map, src_tit.get(row, "metaId"))),
        ) else {
            continue;
        };
        let Some(meta) = meta else { continue };
        insert_explicit(
            target,
            "tagsInTags",
            vec![
                ("parentTagId", RVal::Integer(parent)),
                ("tagId", RVal::Integer(child)),
                ("metaId", RVal::Integer(meta)),
            ],
            true,
        )?;
    }

    // valuesInTags.
    let src_vit = read_table(&source, "valuesInTags")?;
    for row in &src_vit.rows {
        let (Some(&tag_id), Some(meta)) = (
            tag_map.get(&rval_i64(src_vit.get(row, "tagId")).unwrap_or(-1)),
            remap_or_null(&meta_map, src_vit.get(row, "metaId")).map(Some).unwrap_or(None).into(),
        ) else {
            continue;
        };
        let Some(meta) = meta else { continue };
        insert_explicit(
            target,
            "valuesInTags",
            vec![
                ("tagId", RVal::Integer(tag_id)),
                ("metaId", RVal::Integer(meta)),
                ("value", src_vit.get(row, "value").clone()),
            ],
            true,
        )?;
    }

    // --- media ---
    let src_media = read_table(&source, "media")?;
    let src_media_rows: Vec<&Vec<RVal>> = src_media
        .rows
        .iter()
        .filter(|r| !rval_truthy(src_media.get(r, "deletedAt")))
        .collect();
    let mut tgt_media = read_table(target, "media")?;
    // Indexes into tgt_media.rows.
    let mut by_path: HashMap<String, usize> = HashMap::new();
    let mut by_content_hash: HashMap<String, usize> = HashMap::new();
    let mut by_oshash: HashMap<String, usize> = HashMap::new();
    let mut tgt_old_ids: HashSet<String> = HashSet::new();
    for i in 0..tgt_media.rows.len() {
        index_media_row(&tgt_media, i, &mut by_path, &mut by_content_hash, &mut by_oshash, false);
        let old = tgt_media.get(&tgt_media.rows[i], "oldId");
        if rval_truthy(old) {
            tgt_old_ids.insert(key_string(old));
        }
    }

    prog(events, "media", 0, src_media_rows.len());
    for row in &src_media_rows {
        let src_id = rval_i64(src_media.get(row, "id")).unwrap_or(0);
        let matched = find_in_indexes(&src_media, row, &tgt_media, &by_path, &by_content_hash, &by_oshash);

        if let Some(midx) = matched {
            let target_id = rval_i64(tgt_media.get(&tgt_media.rows[midx], "id")).unwrap_or(0);
            media_map.insert(src_id, target_id);
            media_matched += 1;
            let mut patch = build_null_fill_patch(&tgt_media, &tgt_media.rows[midx], &src_media, row);
            // mediaTypeId fill.
            let tgt_mt_null = is_null(tgt_media.get(&tgt_media.rows[midx], "mediaTypeId"));
            let src_mt = src_media.get(row, "mediaTypeId");
            if tgt_mt_null {
                if let Some(mt) = remap_or_null(&media_type_map, src_mt) {
                    patch.insert("mediaTypeId".into(), json!(mt));
                }
            }
            if !patch.is_empty() {
                if let Some(old) = patch.get("oldId") {
                    if let Some(s) = old.as_str() {
                        if tgt_old_ids.contains(s) {
                            patch.remove("oldId");
                        }
                    }
                }
                if !patch.is_empty() {
                    media_repo::update_by_id(target, target_id, &patch, false)?;
                    // Object.assign(matched, patch): reflect in memory.
                    apply_patch_in_memory(&mut tgt_media, midx, &patch);
                }
            }
        } else {
            let tgt_mt = remap_or_null(&media_type_map, src_media.get(row, "mediaTypeId"));
            let src_old = src_media.get(row, "oldId");
            let old_val = if rval_truthy(src_old) && tgt_old_ids.contains(&key_string(src_old)) {
                RVal::Null
            } else {
                src_old.clone()
            };
            let created_at = src_media.get(row, "createdAt");
            let created_at = if rval_truthy(created_at) {
                created_at.clone()
            } else {
                RVal::Text(stamp.clone())
            };
            let insert_result = insert_copy(
                target,
                "media",
                &src_media,
                row,
                &[
                    "id",
                    "mediaTypeId",
                    "oldId",
                    "createdAt",
                    "updatedAt",
                ],
                vec![
                    ("mediaTypeId", tgt_mt.map(RVal::Integer).unwrap_or(RVal::Null)),
                    ("oldId", old_val.clone()),
                    ("createdAt", created_at),
                    ("updatedAt", RVal::Text(stamp.clone())),
                ],
                false,
            );
            match insert_result {
                Ok(new_id) => {
                    media_map.insert(src_id, new_id);
                    created_media_ids.push(src_id);
                    created_media_set.insert(src_id);
                    if rval_truthy(&old_val) {
                        tgt_old_ids.insert(key_string(&old_val));
                    }
                    // Build the created target row in memory + index it.
                    let new_idx = push_created_media_row(&mut tgt_media, &src_media, row, new_id, &old_val, tgt_mt);
                    index_media_row(&tgt_media, new_idx, &mut by_path, &mut by_content_hash, &mut by_oshash, true);
                    media_created += 1;
                }
                Err(e) => {
                    let again = find_in_indexes(&src_media, row, &tgt_media, &by_path, &by_content_hash, &by_oshash);
                    if let Some(aidx) = again {
                        let tid = rval_i64(tgt_media.get(&tgt_media.rows[aidx], "id")).unwrap_or(0);
                        media_map.insert(src_id, tid);
                        media_matched += 1;
                    } else {
                        errors.push(Value::String(format!(
                            "Media \"{}\": {e}",
                            key_string(src_media.get(row, "path"))
                        )));
                    }
                }
            }
        }
    }
    prog(events, "media", src_media_rows.len(), src_media_rows.len());

    // --- 1:1 metadata (created media only) ---
    prog(events, "links", 0, 1);
    for table in ["videoMetadata", "imageMetadata", "textContent", "mediaClipEmbeddings"] {
        let src_tbl = read_table(&source, table)?;
        for row in &src_tbl.rows {
            let src_media_id = rval_i64(src_tbl.get(row, "mediaId")).unwrap_or(-1);
            if !created_media_set.contains(&src_media_id) {
                continue;
            }
            let Some(&tgt_media_id) = media_map.get(&src_media_id) else { continue };
            if let Err(e) = insert_copy(
                target,
                table,
                &src_tbl,
                row,
                &["mediaId"],
                vec![("mediaId", RVal::Integer(tgt_media_id))],
                true,
            ) {
                errors.push(Value::String(format!("Metadata for media {src_media_id}: {e}")));
            }
        }
    }

    // tagsInMedia.
    let src_tim = read_table(&source, "tagsInMedia")?;
    let mut imported_assignments: HashSet<String> = HashSet::new();
    let mut source_assignment_keys: HashSet<String> = HashSet::new();
    for row in &src_tim.rows {
        let src_media = rval_i64(src_tim.get(row, "mediaId")).unwrap_or(-1);
        let src_tag = rval_i64(src_tim.get(row, "tagId")).unwrap_or(-1);
        let src_meta = src_tim.get(row, "metaId");
        source_assignment_keys.insert(format!(
            "{src_media}:{src_tag}:{}",
            rval_i64(src_meta).unwrap_or(0)
        ));
        let (Some(&media_id), Some(&tag_id), Some(meta)) = (
            media_map.get(&src_media),
            tag_map.get(&src_tag),
            Some(remap_or_null(&meta_map, src_meta)),
        ) else {
            continue;
        };
        let Some(meta) = meta else { continue };
        match insert_explicit(
            target,
            "tagsInMedia",
            vec![
                ("mediaId", RVal::Integer(media_id)),
                ("tagId", RVal::Integer(tag_id)),
                ("metaId", RVal::Integer(meta)),
            ],
            true,
        ) {
            Ok(_) => {
                links_added += 1;
                imported_assignments.insert(format!("{media_id}:{tag_id}:{meta}"));
            }
            Err(_) => {}
        }
    }

    // Preserve automatic-tag prediction provenance across a library merge.
    let has_ata = |conn: &Connection| {
        conn.query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='automaticTagAssignments'",
            [],
            |_| Ok(()),
        )
        .optional()
        .ok()
        .flatten()
        .is_some()
    };
    if has_ata(&source) && has_ata(target) {
        let src_ata = read_table(&source, "automaticTagAssignments")?;
        for row in &src_ata.rows {
            let src_media = rval_i64(src_ata.get(row, "mediaId")).unwrap_or(-1);
            let src_tag = rval_i64(src_ata.get(row, "tagId")).unwrap_or(-1);
            let src_meta_val = src_ata.get(row, "metaId");
            let Some(&media_id) = media_map.get(&src_media) else { continue };
            let Some(&tag_id) = tag_map.get(&src_tag) else { continue };
            let Some(meta_id) = remap_or_null(&meta_map, src_meta_val) else { continue };
            let original = source_assignment_keys.contains(&format!(
                "{src_media}:{src_tag}:{}",
                rval_i64(src_meta_val).unwrap_or(0)
            ));
            let key = format!("{media_id}:{tag_id}:{meta_id}");
            let target_has = target
                .query_row(
                    "SELECT 1 FROM tagsInMedia WHERE mediaId = ?1 AND tagId = ?2 AND metaId = ?3",
                    rusqlite::params![media_id, tag_id, meta_id],
                    |_| Ok(()),
                )
                .optional()
                .map_err(|e| e.to_string())?
                .is_some();
            if !imported_assignments.contains(&key) && (original || target_has) {
                continue;
            }
            let neighbor_ids = match src_ata.get(row, "neighborIds") {
                RVal::Text(s) => serde_json::from_str::<Vec<Value>>(s)
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|v| v.as_i64().and_then(|id| media_map.get(&id).copied()))
                    .collect::<Vec<_>>(),
                _ => Vec::new(),
            };
            let created_at = src_ata.get(row, "createdAt").clone();
            let _ = insert_explicit(
                target,
                "automaticTagAssignments",
                vec![
                    ("mediaId", RVal::Integer(media_id)),
                    ("tagId", RVal::Integer(tag_id)),
                    ("metaId", RVal::Integer(meta_id)),
                    ("neighborIds", RVal::Text(serde_json::to_string(&neighbor_ids).unwrap_or_else(|_| "[]".into()))),
                    ("createdAt", created_at),
                ],
                true,
            );
        }
    }

    // valuesInMedia.
    let src_vim = read_table(&source, "valuesInMedia")?;
    for row in &src_vim.rows {
        let (Some(&media_id), Some(meta)) = (
            media_map.get(&rval_i64(src_vim.get(row, "mediaId")).unwrap_or(-1)),
            remap_or_null(&meta_map, src_vim.get(row, "metaId")),
        ) else {
            continue;
        };
        insert_explicit(
            target,
            "valuesInMedia",
            vec![
                ("mediaId", RVal::Integer(media_id)),
                ("metaId", RVal::Integer(meta)),
                ("value", src_vim.get(row, "value").clone()),
            ],
            true,
        )?;
    }
    prog(events, "links", 1, 1);

    // --- playlists ---
    let src_playlists = read_table(&source, "playlists")?;
    let src_playlist_rows: Vec<&Vec<RVal>> = src_playlists
        .rows
        .iter()
        .filter(|r| !rval_truthy(src_playlists.get(r, "deletedAt")))
        .collect();
    let tgt_playlists = read_table(target, "playlists")?;
    prog(events, "playlists", 0, src_playlist_rows.len());
    let mut tgt_playlist_by_name: HashMap<String, i64> = HashMap::new();
    for r in &tgt_playlists.rows {
        if rval_truthy(tgt_playlists.get(r, "deletedAt")) {
            continue;
        }
        tgt_playlist_by_name
            .entry(normalize_name(tgt_playlists.get(r, "name")))
            .or_insert_with(|| rval_i64(tgt_playlists.get(r, "id")).unwrap_or(0));
    }
    for row in &src_playlist_rows {
        let src_id = rval_i64(src_playlists.get(row, "id")).unwrap_or(0);
        let norm = normalize_name(src_playlists.get(row, "name"));
        if let Some(&existing) = tgt_playlist_by_name.get(&norm) {
            playlist_map.insert(src_id, existing);
        } else {
            let created_at = src_playlists.get(row, "createdAt");
            let created_at = if rval_truthy(created_at) {
                created_at.clone()
            } else {
                RVal::Text(stamp.clone())
            };
            let new_id = insert_explicit(
                target,
                "playlists",
                vec![
                    ("name", src_playlists.get(row, "name").clone()),
                    ("favorite", src_playlists.get(row, "favorite").clone()),
                    ("oldId", src_playlists.get(row, "oldId").clone()),
                    ("deletedAt", RVal::Null),
                    ("createdAt", created_at),
                    ("updatedAt", RVal::Text(stamp.clone())),
                ],
                false,
            )?;
            playlist_map.insert(src_id, new_id);
            tgt_playlist_by_name.insert(norm, new_id);
            playlists_created += 1;
        }
    }

    // mediaInPlaylists.
    let src_mip = read_table(&source, "mediaInPlaylists")?;
    for row in &src_mip.rows {
        let (Some(&media_id), Some(&playlist_id)) = (
            media_map.get(&rval_i64(src_mip.get(row, "mediaId")).unwrap_or(-1)),
            playlist_map.get(&rval_i64(src_mip.get(row, "playlistId")).unwrap_or(-1)),
        ) else {
            continue;
        };
        insert_explicit(
            target,
            "mediaInPlaylists",
            vec![
                ("mediaId", RVal::Integer(media_id)),
                ("playlistId", RVal::Integer(playlist_id)),
                ("order", src_mip.get(row, "order").clone()),
            ],
            true,
        )?;
    }

    // --- marks ---
    let src_marks = read_table(&source, "marks")?;
    let src_mark_rows: Vec<&Vec<RVal>> = src_marks
        .rows
        .iter()
        .filter(|r| !rval_truthy(src_marks.get(r, "deletedAt")))
        .collect();
    prog(events, "marks", 0, src_mark_rows.len());
    // Cache of existing (type, tagId, time) per target media id.
    let mut existing_marks: HashMap<i64, Vec<(String, Option<i64>, f64)>> = HashMap::new();
    let mut media_ids_with_new_marks: Vec<i64> = Vec::new();
    for row in &src_mark_rows {
        let src_media_id = rval_i64(src_marks.get(row, "mediaId"));
        let Some(src_media_id) = src_media_id else { continue };
        let Some(&media_id) = media_map.get(&src_media_id) else { continue };
        let tag_id = remap_or_null(&tag_map, src_marks.get(row, "tagId"));

        let cache = existing_marks.entry(media_id).or_insert_with(|| {
            load_existing_marks(target, media_id)
        });
        let row_type = key_string(src_marks.get(row, "type"));
        let row_time = rval_time(src_marks.get(row, "time"));
        let near_dup = cache.iter().any(|(t, tg, tm)| {
            t == &row_type && tg == &tag_id && (tm - row_time).abs() <= 1.5
        });
        if near_dup {
            continue;
        }
        let new_id = insert_explicit(
            target,
            "marks",
            vec![
                ("type", src_marks.get(row, "type").clone()),
                ("text", src_marks.get(row, "text").clone()),
                ("time", src_marks.get(row, "time").clone()),
                ("end", src_marks.get(row, "end").clone()),
                ("tagId", tag_id.map(RVal::Integer).unwrap_or(RVal::Null)),
                ("mediaId", RVal::Integer(media_id)),
                ("deletedAt", RVal::Null),
            ],
            false,
        )?;
        let src_mark_id = rval_i64(src_marks.get(row, "id")).unwrap_or(0);
        mark_id_pairs.push((src_mark_id, new_id));
        if !media_ids_with_new_marks.contains(&media_id) {
            media_ids_with_new_marks.push(media_id);
        }
        cache.push((row_type, tag_id, row_time));
        marks_added += 1;
    }
    // Cleanup near-duplicates per media.
    for media_id in &media_ids_with_new_marks {
        let rows = load_mark_rows_for_dedup(target, *media_id)?;
        for id in plan_near_duplicate_mark_ids_to_delete(&rows, 1.5) {
            target
                .execute("DELETE FROM \"marks\" WHERE \"id\" = ?", rusqlite::params![id])
                .map_err(|e| e.to_string())?;
        }
    }

    // --- faces ---
    let mut tgt_media_with_faces: HashSet<i64> = HashSet::new();
    {
        let mut stmt = target
            .prepare("SELECT \"mediaId\" FROM \"faces\"")
            .map_err(|e| e.to_string())?;
        let ids = stmt
            .query_map([], |r| r.get::<usize, RVal>(0))
            .map_err(|e| e.to_string())?;
        for id in ids {
            if let Some(n) = rval_i64(&id.map_err(|e| e.to_string())?) {
                tgt_media_with_faces.insert(n);
            }
        }
    }
    let src_faces = read_table(&source, "faces")?;
    prog(events, "faces", 0, src_faces.rows.len());
    for row in &src_faces.rows {
        let src_media_id = rval_i64(src_faces.get(row, "mediaId")).unwrap_or(-1);
        let Some(&media_id) = media_map.get(&src_media_id) else { continue };
        if !created_media_set.contains(&src_media_id) && tgt_media_with_faces.contains(&media_id) {
            continue;
        }
        let tag_id = remap_or_null(&tag_map, src_faces.get(row, "tagId"));
        let created_at = src_faces.get(row, "createdAt");
        let created_at = if rval_truthy(created_at) {
            created_at.clone()
        } else {
            RVal::Text(stamp.clone())
        };
        insert_explicit(
            target,
            "faces",
            vec![
                ("mediaId", RVal::Integer(media_id)),
                ("timestamp", src_faces.get(row, "timestamp").clone()),
                ("score", src_faces.get(row, "score").clone()),
                ("x", src_faces.get(row, "x").clone()),
                ("y", src_faces.get(row, "y").clone()),
                ("width", src_faces.get(row, "width").clone()),
                ("height", src_faces.get(row, "height").clone()),
                ("cropPath", src_faces.get(row, "cropPath").clone()),
                ("embedding", src_faces.get(row, "embedding").clone()),
                ("tagId", tag_id.map(RVal::Integer).unwrap_or(RVal::Null)),
                ("matchScore", src_faces.get(row, "matchScore").clone()),
                ("matchStatus", src_faces.get(row, "matchStatus").clone()),
                ("createdAt", created_at),
            ],
            false,
        )?;
        tgt_media_with_faces.insert(media_id);
        faces_added += 1;
    }

    // faceEnrollments.
    let src_fe = read_table(&source, "faceEnrollments")?;
    for row in &src_fe.rows {
        let (Some(&tag_id), Some(meta)) = (
            tag_map.get(&rval_i64(src_fe.get(row, "tagId")).unwrap_or(-1)),
            remap_or_null(&meta_map, src_fe.get(row, "metaId")),
        ) else {
            continue;
        };
        let created_at = src_fe.get(row, "createdAt");
        let created_at = if rval_truthy(created_at) {
            created_at.clone()
        } else {
            RVal::Text(stamp.clone())
        };
        insert_explicit(
            target,
            "faceEnrollments",
            vec![
                ("tagId", RVal::Integer(tag_id)),
                ("metaId", RVal::Integer(meta)),
                ("source", src_fe.get(row, "source").clone()),
                ("sourcePath", src_fe.get(row, "sourcePath").clone()),
                ("embedding", src_fe.get(row, "embedding").clone()),
                ("createdAt", created_at),
            ],
            false,
        )?;
    }

    // --- folders ---
    let src_folders = read_table(&source, "folderPaths")?;
    let tgt_folders = read_table(target, "folderPaths")?;
    prog(events, "folders", 0, src_folders.rows.len());
    let mut tgt_folder_by_path: HashMap<String, i64> = HashMap::new();
    for r in &tgt_folders.rows {
        tgt_folder_by_path
            .entry(key_string(tgt_folders.get(r, "path")))
            .or_insert_with(|| rval_i64(tgt_folders.get(r, "id")).unwrap_or(0));
    }
    for row in &src_folders.rows {
        let src_id = rval_i64(src_folders.get(row, "id")).unwrap_or(0);
        let p = key_string(src_folders.get(row, "path"));
        if let Some(&existing) = tgt_folder_by_path.get(&p) {
            folder_path_map.insert(src_id, existing);
        } else {
            let created_at = src_folders.get(row, "createdAt");
            let created_at = if rval_truthy(created_at) {
                created_at.clone()
            } else {
                RVal::Text(stamp.clone())
            };
            let new_id = insert_explicit(
                target,
                "folderPaths",
                vec![
                    ("path", src_folders.get(row, "path").clone()),
                    ("createdAt", created_at),
                    ("updatedAt", RVal::Text(stamp.clone())),
                ],
                false,
            )?;
            folder_path_map.insert(src_id, new_id);
            tgt_folder_by_path.insert(p, new_id);
            folders_created += 1;
        }
    }

    // tagsInFolders.
    let src_tif = read_table(&source, "tagsInFolders")?;
    for row in &src_tif.rows {
        let (Some(&folder_id), Some(&tag_id), Some(meta)) = (
            folder_path_map.get(&rval_i64(src_tif.get(row, "folderId")).unwrap_or(-1)),
            tag_map.get(&rval_i64(src_tif.get(row, "tagId")).unwrap_or(-1)),
            Some(remap_or_null(&meta_map, src_tif.get(row, "metaId"))),
        ) else {
            continue;
        };
        let Some(meta) = meta else { continue };
        insert_explicit(
            target,
            "tagsInFolders",
            vec![
                ("folderId", RVal::Integer(folder_id)),
                ("tagId", RVal::Integer(tag_id)),
                ("metaId", RVal::Integer(meta)),
            ],
            true,
        )?;
    }

    // watchedFolders.
    let src_watched = read_table(&source, "watchedFolders")?;
    let tgt_watched = read_table(target, "watchedFolders")?;
    let mut tgt_watched_by_path: HashMap<String, i64> = HashMap::new();
    for r in &tgt_watched.rows {
        tgt_watched_by_path
            .entry(key_string(tgt_watched.get(r, "path")))
            .or_insert_with(|| rval_i64(tgt_watched.get(r, "id")).unwrap_or(0));
    }
    for row in &src_watched.rows {
        let src_id = rval_i64(src_watched.get(row, "id")).unwrap_or(0);
        let p = key_string(src_watched.get(row, "path"));
        if let Some(&existing) = tgt_watched_by_path.get(&p) {
            watched_folder_map.insert(src_id, existing);
        } else {
            let created_at = src_watched.get(row, "createdAt");
            let created_at = if rval_truthy(created_at) {
                created_at.clone()
            } else {
                RVal::Text(stamp.clone())
            };
            let new_id = insert_explicit(
                target,
                "watchedFolders",
                vec![
                    ("path", src_watched.get(row, "path").clone()),
                    ("name", src_watched.get(row, "name").clone()),
                    ("watch", src_watched.get(row, "watch").clone()),
                    ("icon", src_watched.get(row, "icon").clone()),
                    ("excludedPaths", src_watched.get(row, "excludedPaths").clone()),
                    ("createdAt", created_at),
                    ("updatedAt", RVal::Text(stamp.clone())),
                ],
                false,
            )?;
            watched_folder_map.insert(src_id, new_id);
            tgt_watched_by_path.insert(p, new_id);
            folders_created += 1;
        }
    }

    // mediaTypesInWatchedFolders.
    let src_mtiwf = read_table(&source, "mediaTypesInWatchedFolders")?;
    for row in &src_mtiwf.rows {
        let (Some(&folder_id), Some(&mt)) = (
            watched_folder_map.get(&rval_i64(src_mtiwf.get(row, "folderId")).unwrap_or(-1)),
            media_type_map.get(&rval_i64(src_mtiwf.get(row, "mediaTypeId")).unwrap_or(-1)),
        ) else {
            continue;
        };
        insert_explicit(
            target,
            "mediaTypesInWatchedFolders",
            vec![
                ("folderId", RVal::Integer(folder_id)),
                ("mediaTypeId", RVal::Integer(mt)),
            ],
            true,
        )?;
    }

    // --- filters / tabs ---
    let src_filter_rows = read_table(&source, "filterRows")?;
    prog(events, "filters", 0, src_filter_rows.rows.len());
    for row in &src_filter_rows.rows {
        let src_id = rval_i64(src_filter_rows.get(row, "id")).unwrap_or(0);
        let created_at = src_filter_rows.get(row, "createdAt");
        let created_at = if rval_truthy(created_at) {
            created_at.clone()
        } else {
            RVal::Text(stamp.clone())
        };
        let new_id = insert_explicit(
            target,
            "filterRows",
            vec![
                ("param", src_filter_rows.get(row, "param").clone()),
                ("type", src_filter_rows.get(row, "type").clone()),
                ("cond", src_filter_rows.get(row, "cond").clone()),
                ("val", src_filter_rows.get(row, "val").clone()),
                ("active", src_filter_rows.get(row, "active").clone()),
                ("note", src_filter_rows.get(row, "note").clone()),
                ("lock", src_filter_rows.get(row, "lock").clone()),
                ("union", src_filter_rows.get(row, "union").clone()),
                ("metaId", remap_or_null(&meta_map, src_filter_rows.get(row, "metaId")).map(RVal::Integer).unwrap_or(RVal::Null)),
                ("order", src_filter_rows.get(row, "order").clone()),
                ("createdAt", created_at),
                ("updatedAt", RVal::Text(stamp.clone())),
            ],
            false,
        )?;
        filter_row_map.insert(src_id, new_id);
        filters_created += 1;
    }

    // tagsInFilterRows.
    let src_tifr = read_table(&source, "tagsInFilterRows")?;
    for row in &src_tifr.rows {
        let (Some(&tag_id), Some(&row_id), Some(meta)) = (
            tag_map.get(&rval_i64(src_tifr.get(row, "tagId")).unwrap_or(-1)),
            filter_row_map.get(&rval_i64(src_tifr.get(row, "rowId")).unwrap_or(-1)),
            Some(remap_or_null(&meta_map, src_tifr.get(row, "metaId"))),
        ) else {
            continue;
        };
        let Some(meta) = meta else { continue };
        insert_explicit(
            target,
            "tagsInFilterRows",
            vec![
                ("tagId", RVal::Integer(tag_id)),
                ("rowId", RVal::Integer(row_id)),
                ("metaId", RVal::Integer(meta)),
            ],
            true,
        )?;
    }

    // tabs.
    let src_tabs = read_table(&source, "tabs")?;
    for row in &src_tabs.rows {
        let src_id = rval_i64(src_tabs.get(row, "id")).unwrap_or(0);
        let created_at = src_tabs.get(row, "createdAt");
        let created_at = if rval_truthy(created_at) {
            created_at.clone()
        } else {
            RVal::Text(stamp.clone())
        };
        let new_id = insert_explicit(
            target,
            "tabs",
            vec![
                ("name", src_tabs.get(row, "name").clone()),
                ("icon", src_tabs.get(row, "icon").clone()),
                ("url", src_tabs.get(row, "url").clone()),
                ("order", src_tabs.get(row, "order").clone()),
                ("metaId", remap_or_null(&meta_map, src_tabs.get(row, "metaId")).map(RVal::Integer).unwrap_or(RVal::Null)),
                ("mediaTypeId", remap_or_null(&media_type_map, src_tabs.get(row, "mediaTypeId")).map(RVal::Integer).unwrap_or(RVal::Null)),
                ("tagId", remap_or_null(&tag_map, src_tabs.get(row, "tagId")).map(RVal::Integer).unwrap_or(RVal::Null)),
                ("createdAt", created_at),
                ("updatedAt", RVal::Text(stamp.clone())),
            ],
            false,
        )?;
        tab_map.insert(src_id, new_id);
        filters_created += 1;
    }

    // savedFilters.
    let src_saved = read_table(&source, "savedFilters")?;
    for row in &src_saved.rows {
        if rval_truthy(src_saved.get(row, "deletedAt")) {
            continue;
        }
        let src_id = rval_i64(src_saved.get(row, "id")).unwrap_or(0);
        let created_at = src_saved.get(row, "createdAt");
        let created_at = if rval_truthy(created_at) {
            created_at.clone()
        } else {
            RVal::Text(stamp.clone())
        };
        let new_id = insert_explicit(
            target,
            "savedFilters",
            vec![
                ("name", src_saved.get(row, "name").clone()),
                ("metaId", remap_or_null(&meta_map, src_saved.get(row, "metaId")).map(RVal::Integer).unwrap_or(RVal::Null)),
                ("mediaTypeId", remap_or_null(&media_type_map, src_saved.get(row, "mediaTypeId")).map(RVal::Integer).unwrap_or(RVal::Null)),
                ("tagId", remap_or_null(&tag_map, src_saved.get(row, "tagId")).map(RVal::Integer).unwrap_or(RVal::Null)),
                ("tabId", remap_or_null(&tab_map, src_saved.get(row, "tabId")).map(RVal::Integer).unwrap_or(RVal::Null)),
                ("sortBy", src_saved.get(row, "sortBy").clone()),
                ("sortDir", src_saved.get(row, "sortDir").clone()),
                ("size", src_saved.get(row, "size").clone()),
                ("view", src_saved.get(row, "view").clone()),
                ("groupBy", src_saved.get(row, "groupBy").clone()),
                ("filtersJoin", src_saved.get(row, "filtersJoin").clone()),
                ("icon", src_saved.get(row, "icon").clone()),
                ("deletedAt", RVal::Null),
                ("createdAt", created_at),
                ("updatedAt", RVal::Text(stamp.clone())),
            ],
            false,
        )?;
        saved_filter_map.insert(src_id, new_id);
        filters_created += 1;
    }

    // filterRowsInSavedFilters.
    let src_frisf = read_table(&source, "filterRowsInSavedFilters")?;
    for row in &src_frisf.rows {
        let (Some(&filter_id), Some(&row_id)) = (
            saved_filter_map.get(&rval_i64(src_frisf.get(row, "filterId")).unwrap_or(-1)),
            filter_row_map.get(&rval_i64(src_frisf.get(row, "rowId")).unwrap_or(-1)),
        ) else {
            continue;
        };
        insert_explicit(
            target,
            "filterRowsInSavedFilters",
            vec![
                ("filterId", RVal::Integer(filter_id)),
                ("rowId", RVal::Integer(row_id)),
            ],
            true,
        )?;
    }
    prog(events, "filters", src_filter_rows.rows.len(), src_filter_rows.rows.len());

    // --- assets ---
    if params.copy_assets {
        let total_assets = created_media_ids.len() + created_tag_ids.len() + mark_id_pairs.len();
        prog(events, "assets", 0, total_assets);
        for &source_media_id in &created_media_ids {
            let Some(&target_media_id) = media_map.get(&source_media_id) else { continue };
            assets_copied += copy_generated_media_assets(
                params.source_library_path,
                params.target_library_path,
                source_media_id,
                target_media_id,
            );
        }
        for &source_tag_id in &created_tag_ids {
            let Some(&target_tag_id) = tag_map.get(&source_tag_id) else { continue };
            let Some(Some(source_meta_id)) = src_tag_meta_id.get(&source_tag_id).copied() else {
                continue;
            };
            let Some(&target_meta_id) = meta_map.get(&source_meta_id) else { continue };
            assets_copied += copy_tag_assets(
                params.source_library_path,
                params.target_library_path,
                source_meta_id,
                target_meta_id,
                source_tag_id,
                target_tag_id,
            );
        }
        for (src_mark_id, tgt_mark_id) in &mark_id_pairs {
            if copy_mark_asset(
                params.source_library_path,
                params.target_library_path,
                *src_mark_id,
                *tgt_mark_id,
            ) {
                assets_copied += 1;
            }
        }
        prog(events, "assets", total_assets, total_assets);
    }

    Ok(json!({
        "mediaMatched": media_matched,
        "mediaCreated": media_created,
        "mediaTypesCreated": media_types_created,
        "metaCreated": meta_created,
        "tagsCreated": tags_created,
        "linksAdded": links_added,
        "playlistsCreated": playlists_created,
        "marksAdded": marks_added,
        "facesAdded": faces_added,
        "foldersCreated": folders_created,
        "filtersCreated": filters_created,
        "assetsCopied": assets_copied,
        "errors": Value::Array(errors),
        "ok": true,
    }))
}

// ---------------------------------------------------------------------------
// assertCompatibleSchema
// ---------------------------------------------------------------------------

fn assert_compatible_schema(source: &Connection, target: &Connection) -> Result<(), String> {
    let count = |conn: &Connection| -> Option<i64> {
        conn.query_row(
            "SELECT COUNT(*) as count FROM __drizzle_migrations",
            [],
            |r| r.get::<usize, i64>(0),
        )
        .ok()
    };
    let source_count = count(source).ok_or_else(|| "Source library has no migration history".to_string())?;
    let target_count = count(target).ok_or_else(|| "Target library has no migration history".to_string())?;
    if source_count != target_count {
        return Err(format!(
            "Incompatible schema versions (source migrations={source_count}, target={target_count}). Open each library once so migrations can catch up, then retry."
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Media index helpers
// ---------------------------------------------------------------------------

fn is_null(v: &RVal) -> bool {
    matches!(v, RVal::Null)
}

fn index_media_row(
    rows: &Rows,
    i: usize,
    by_path: &mut HashMap<String, usize>,
    by_content_hash: &mut HashMap<String, usize>,
    by_oshash: &mut HashMap<String, usize>,
    overwrite_hash: bool,
) {
    let row = &rows.rows[i];
    if rval_truthy(rows.get(row, "deletedAt")) {
        return;
    }
    let path = rows.get(row, "path");
    if rval_truthy(path) {
        for variant in build_path_lookup_variants(&key_string(path)) {
            by_path.insert(variant.to_lowercase(), i);
        }
    }
    let media_type_id = key_string(rows.get(row, "mediaTypeId"));
    let content_hash = rows.get(row, "contentHash");
    if rval_truthy(content_hash) {
        let ch = key_string(content_hash);
        let typed = format!("{media_type_id}::{ch}");
        if overwrite_hash {
            by_content_hash.insert(typed, i);
            by_content_hash.insert(ch, i);
        } else {
            by_content_hash.entry(typed).or_insert(i);
            by_content_hash.entry(ch).or_insert(i);
        }
    }
    let oshash = rows.get(row, "oshash");
    if rval_truthy(oshash) {
        let os = key_string(oshash);
        let typed = format!("{media_type_id}::{os}");
        if overwrite_hash {
            by_oshash.insert(typed, i);
            by_oshash.insert(os, i);
        } else {
            by_oshash.entry(typed).or_insert(i);
            by_oshash.entry(os).or_insert(i);
        }
    }
}

fn find_in_indexes(
    src: &Rows,
    row: &[RVal],
    tgt: &Rows,
    by_path: &HashMap<String, usize>,
    by_content_hash: &HashMap<String, usize>,
    by_oshash: &HashMap<String, usize>,
) -> Option<usize> {
    let path = src.get(row, "path");
    if rval_truthy(path) {
        for variant in build_path_lookup_variants(&key_string(path)) {
            if let Some(&hit) = by_path.get(&variant.to_lowercase()) {
                return Some(hit);
            }
        }
    }
    let media_type_id = key_string(src.get(row, "mediaTypeId"));
    let content_hash = src.get(row, "contentHash");
    if rval_truthy(content_hash) {
        let ch = key_string(content_hash);
        if let Some(&hit) = by_content_hash
            .get(&format!("{media_type_id}::{ch}"))
            .or_else(|| by_content_hash.get(&ch))
        {
            return Some(hit);
        }
    }
    let oshash = src.get(row, "oshash");
    if rval_truthy(oshash) {
        let os = key_string(oshash);
        if let Some(&hit) = by_oshash
            .get(&format!("{media_type_id}::{os}"))
            .or_else(|| by_oshash.get(&os))
        {
            return Some(hit);
        }
    }
    let _ = tgt;
    None
}

/// `buildNullFillPatch(target, source)` as a `serde_json` patch for `update_by_id`.
fn build_null_fill_patch(tgt: &Rows, tgt_row: &[RVal], src: &Rows, src_row: &[RVal]) -> Map<String, Value> {
    const KEYS: [&str; 12] = [
        "basename", "name", "ext", "filesize", "contentHash", "oshash", "visualHash",
        "visualHashTiles", "bookmark", "viewedAt", "mediaCreatedAt", "oldId",
    ];
    let mut patch = Map::new();
    for key in KEYS {
        let t = tgt.get(tgt_row, key);
        let s = src.get(src_row, key);
        if is_empty_scalar(t) && !is_empty_scalar(s) {
            patch.insert(key.to_string(), rval_to_json(s));
        }
    }
    let t_fav = tgt.get(tgt_row, "favorite");
    let s_fav = src.get(src_row, "favorite");
    if !rval_truthy(t_fav) && rval_truthy(s_fav) {
        patch.insert("favorite".into(), Value::Bool(true));
    }
    let t_rating = tgt.get(tgt_row, "rating");
    let s_rating = src.get(src_row, "rating");
    if !rval_truthy(t_rating) && rval_truthy(s_rating) {
        patch.insert("rating".into(), rval_to_json(s_rating));
    }
    let t_views = tgt.get(tgt_row, "views");
    let s_views = src.get(src_row, "views");
    if !rval_truthy(t_views) && rval_truthy(s_views) {
        patch.insert("views".into(), rval_to_json(s_views));
    }
    patch
}

/// Reflect an applied patch into the in-memory target media row.
fn apply_patch_in_memory(tgt: &mut Rows, midx: usize, patch: &Map<String, Value>) {
    for (k, v) in patch {
        if let Some(&ci) = tgt.idx.get(k.as_str()) {
            tgt.rows[midx][ci] = json_to_rval(v);
        }
    }
}

fn json_to_rval(v: &Value) -> RVal {
    match v {
        Value::Null => RVal::Null,
        Value::Bool(b) => RVal::Integer(if *b { 1 } else { 0 }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                RVal::Integer(i)
            } else {
                RVal::Real(n.as_f64().unwrap_or(0.0))
            }
        }
        Value::String(s) => RVal::Text(s.clone()),
        _ => RVal::Null,
    }
}

/// Push a freshly-created media row into the in-memory target table so later
/// source rows can match it, mirroring Node's `indexMediaRow(indexes, created)`.
fn push_created_media_row(
    tgt: &mut Rows,
    src: &Rows,
    src_row: &[RVal],
    new_id: i64,
    old_val: &RVal,
    media_type_id: Option<i64>,
) -> usize {
    let mut r: Vec<RVal> = vec![RVal::Null; tgt.cols.len()];
    let set = |r: &mut Vec<RVal>, tgt: &Rows, name: &str, v: RVal| {
        if let Some(&ci) = tgt.idx.get(name) {
            r[ci] = v;
        }
    };
    set(&mut r, tgt, "id", RVal::Integer(new_id));
    set(&mut r, tgt, "path", src.get(src_row, "path").clone());
    set(&mut r, tgt, "contentHash", src.get(src_row, "contentHash").clone());
    set(&mut r, tgt, "oshash", src.get(src_row, "oshash").clone());
    set(&mut r, tgt, "oldId", old_val.clone());
    set(
        &mut r,
        tgt,
        "mediaTypeId",
        media_type_id.map(RVal::Integer).unwrap_or(RVal::Null),
    );
    tgt.rows.push(r);
    tgt.rows.len() - 1
}

// ---------------------------------------------------------------------------
// Marks
// ---------------------------------------------------------------------------

fn rval_time(v: &RVal) -> f64 {
    match v {
        RVal::Integer(n) => *n as f64,
        RVal::Real(f) => *f,
        RVal::Text(s) => s.trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn load_existing_marks(conn: &Connection, media_id: i64) -> Vec<(String, Option<i64>, f64)> {
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT \"type\", \"tagId\", \"time\", \"deletedAt\" FROM \"marks\" WHERE \"mediaId\" = ?",
    ) {
        if let Ok(rows) = stmt.query_map(rusqlite::params![media_id], |r| {
            Ok((
                r.get::<usize, RVal>(0)?,
                r.get::<usize, RVal>(1)?,
                r.get::<usize, RVal>(2)?,
                r.get::<usize, RVal>(3)?,
            ))
        }) {
            for row in rows.flatten() {
                if rval_truthy(&row.3) {
                    continue;
                }
                out.push((key_string(&row.0), rval_i64(&row.1), rval_time(&row.2)));
            }
        }
    }
    out
}

/// A mark row for the near-duplicate cleanup pass.
struct DedupMark {
    id: i64,
    type_: String,
    text: String,
    time: f64,
    end: Option<f64>,
    tag_id: Option<i64>,
}

fn load_mark_rows_for_dedup(conn: &Connection, media_id: i64) -> Result<Vec<DedupMark>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT \"id\", \"type\", \"text\", \"time\", \"end\", \"tagId\", \"deletedAt\" \
             FROM \"marks\" WHERE \"mediaId\" = ?",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params![media_id], |r| {
            Ok((
                r.get::<usize, i64>(0)?,
                r.get::<usize, RVal>(1)?,
                r.get::<usize, RVal>(2)?,
                r.get::<usize, RVal>(3)?,
                r.get::<usize, RVal>(4)?,
                r.get::<usize, RVal>(5)?,
                r.get::<usize, RVal>(6)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        let row = row.map_err(|e| e.to_string())?;
        if rval_truthy(&row.6) {
            continue;
        }
        out.push(DedupMark {
            id: row.0,
            type_: key_string(&row.1),
            text: key_string(&row.2),
            time: rval_time(&row.3),
            end: match &row.4 {
                RVal::Null => None,
                other => Some(rval_time(other)),
            },
            tag_id: rval_i64(&row.5),
        });
    }
    Ok(out)
}

/// `planNearDuplicateMarkIdsToDelete(rows, 1.5)` from `mediaMergeRemap.ts`.
fn plan_near_duplicate_mark_ids_to_delete(rows: &[DedupMark], window_sec: f64) -> Vec<i64> {
    let mut to_delete: HashSet<i64> = HashSet::new();
    let mut order: Vec<i64> = Vec::new();

    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    let mut group_order: Vec<String> = Vec::new();
    for (idx, row) in rows.iter().enumerate() {
        let key = format!(
            "{}:{}",
            row.type_,
            row.tag_id.map(|t| t.to_string()).unwrap_or_default()
        );
        if !groups.contains_key(&key) {
            group_order.push(key.clone());
        }
        groups.entry(key).or_default().push(idx);
    }

    let richness = |row: &DedupMark| -> f64 {
        let duration = match row.end {
            Some(end) => (end - row.time).max(0.0),
            None => 0.0,
        };
        let text_len = row.text.trim().encode_utf16().count() as f64;
        (if duration > 0.0 { 1000.0 + duration } else { 0.0 })
            + (if text_len > 0.0 { 10.0 + text_len } else { 0.0 })
            + (if row.tag_id.is_some() { 1.0 } else { 0.0 })
    };

    for key in &group_order {
        let idxs = &groups[key];
        let mut sorted: Vec<usize> = idxs.clone();
        sorted.sort_by(|&a, &b| rows[a].time.partial_cmp(&rows[b].time).unwrap_or(std::cmp::Ordering::Equal));
        for i in 0..sorted.len() {
            let id_i = rows[sorted[i]].id;
            if to_delete.contains(&id_i) {
                continue;
            }
            for j in (i + 1)..sorted.len() {
                let id_j = rows[sorted[j]].id;
                if to_delete.contains(&id_j) {
                    continue;
                }
                let ti = rows[sorted[i]].time;
                let tj = rows[sorted[j]].time;
                if (ti - tj).abs() > window_sec {
                    break;
                }
                // Keep the richer one; delete the other.
                let loser = if richness(&rows[sorted[j]]) > richness(&rows[sorted[i]]) {
                    id_i
                } else {
                    id_j
                };
                if to_delete.insert(loser) {
                    order.push(loser);
                }
                if loser == id_i {
                    break;
                }
            }
        }
    }
    order
}

// ---------------------------------------------------------------------------
// Asset copying (copyAssets.ts)
// ---------------------------------------------------------------------------

fn copy_file_if_missing(source: &Path, dest: &Path) -> bool {
    if !source.exists() {
        return false;
    }
    if dest.exists() {
        return false;
    }
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::copy(source, dest).is_ok()
}

fn copy_dir_if_missing(source: &Path, dest: &Path) -> i64 {
    if !source.exists() {
        return 0;
    }
    if dest.exists() {
        return 0;
    }
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if copy_dir_recursive(source, dest).is_ok() {
        1
    } else {
        0
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ft = entry.file_type()?;
        let child_dst = dst.join(entry.file_name());
        if ft.is_dir() {
            copy_dir_recursive(&entry.path(), &child_dst)?;
        } else {
            std::fs::copy(entry.path(), &child_dst)?;
        }
    }
    Ok(())
}

fn copy_generated_media_assets(
    source_lib: &str,
    target_lib: &str,
    source_media_id: i64,
    target_media_id: i64,
) -> i64 {
    let mut copied = 0i64;
    for rel in [GMF_THUMBS, GMF_GRIDS, GMF_IMAGE_THUMBS, GMF_AUDIO_THUMBS] {
        let src = Path::new(source_lib).join(rel).join(format!("{source_media_id}.jpg"));
        let dst = Path::new(target_lib).join(rel).join(format!("{target_media_id}.jpg"));
        if copy_file_if_missing(&src, &dst) {
            copied += 1;
        }
    }
    for part in TIMELINE_PARTS {
        let src = Path::new(source_lib)
            .join("media/videos/timelines")
            .join(format!("{source_media_id}_{part}.jpg"));
        let dst = Path::new(target_lib)
            .join("media/videos/timelines")
            .join(format!("{target_media_id}_{part}.jpg"));
        if copy_file_if_missing(&src, &dst) {
            copied += 1;
        }
    }
    copied += copy_dir_if_missing(
        &Path::new(source_lib).join(GMF_FACES).join(source_media_id.to_string()),
        &Path::new(target_lib).join(GMF_FACES).join(target_media_id.to_string()),
    );
    copied
}

fn copy_mark_asset(
    source_lib: &str,
    target_lib: &str,
    source_mark_id: i64,
    target_mark_id: i64,
) -> bool {
    copy_file_if_missing(
        &Path::new(source_lib).join(GMF_MARKS).join(format!("{source_mark_id}.jpg")),
        &Path::new(target_lib).join(GMF_MARKS).join(format!("{target_mark_id}.jpg")),
    )
}

fn copy_tag_assets(
    source_lib: &str,
    target_lib: &str,
    source_meta_id: i64,
    target_meta_id: i64,
    source_tag_id: i64,
    target_tag_id: i64,
) -> i64 {
    let source_dir = Path::new(source_lib).join("meta").join(source_meta_id.to_string());
    let target_dir = Path::new(target_lib).join("meta").join(target_meta_id.to_string());
    if !source_dir.exists() {
        return 0;
    }
    let _ = std::fs::create_dir_all(&target_dir);
    let mut copied = 0i64;
    let prefix = format!("{source_tag_id}_");
    if let Ok(entries) = std::fs::read_dir(&source_dir) {
        for entry in entries.flatten() {
            let file = entry.file_name().to_string_lossy().to_string();
            if !file.starts_with(&prefix) {
                continue;
            }
            let lower = file.to_lowercase();
            if !(lower.ends_with(".jpg")
                || lower.ends_with(".jpeg")
                || lower.ends_with(".png")
                || lower.ends_with(".webp"))
            {
                continue;
            }
            let suffix = &file[prefix.len()..];
            let dest_name = format!("{target_tag_id}_{suffix}");
            if copy_file_if_missing(&source_dir.join(&file), &target_dir.join(&dest_name)) {
                copied += 1;
            }
        }
    }
    for suffix in TAG_IMAGE_SUFFIXES {
        let src = source_dir.join(format!("{source_tag_id}_{suffix}.jpg"));
        let dst = target_dir.join(format!("{target_tag_id}_{suffix}.jpg"));
        if copy_file_if_missing(&src, &dst) {
            copied += 1;
        }
    }
    copied
}
