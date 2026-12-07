//! Port of the v3.2 galleries: `shared/galleries.ts` (grouping by folder/zip),
//! `api/db/repositories/galleries.ts` and `api/services/galleries.ts`
//! (scan + performer detection + "tag the images").
//!
//! Folder and zip galleries are found by scanning the library's images; manual
//! ones are hand-picked. A hidden scanned gallery stays as a row so the next
//! scan does not bring it back.
//!
//! "Tag the images" runs as one change-history operation (`gallery-tags`).

use std::collections::{HashMap, HashSet};

use rusqlite::types::Value as SqlValue;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde_json::{json, Map, Value};

use crate::repositories::tags_in_media;
use crate::services::locale_collate::natural_compare;
use crate::timestamps::now_iso;

pub const GALLERY_MIN_IMAGES: usize = 2;
const GALLERY_PERFORMER_MIN_SHARE: f64 = 0.8;
const ZIP_SEP: &str = "!/";

// ---------------------------------------------------------------- shared

/// `galleryFolderChain(folderPath)`: the folder and every folder above it.
pub fn gallery_folder_chain(folder_path: &str) -> Vec<String> {
    let mut chain = Vec::new();
    let normalized = folder_path.replace('\\', "/");
    let mut current = normalized.trim_end_matches('/').to_string();
    while !current.is_empty() {
        chain.push(current.clone());
        match current.rfind('/') {
            Some(slash) if slash > 0 => current.truncate(slash),
            _ => break,
        }
    }
    chain
}

fn base_name(value: &str) -> String {
    value.replace('\\', "/").split('/').filter(|p| !p.is_empty()).last().unwrap_or("").to_string()
}

fn strip_extension(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

/// `galleryLocationOf(imagePath)` -> (path, kind).
pub fn gallery_location_of(image_path: &str) -> Option<(String, &'static str)> {
    let normalized = image_path.replace('\\', "/");
    if let Some(at) = normalized.find(ZIP_SEP) {
        if at > 0 {
            return Some((normalized[..at].to_string(), "zip"));
        }
    }
    match normalized.rfind('/') {
        Some(slash) if slash > 0 => Some((normalized[..slash].to_string(), "folder")),
        _ => None,
    }
}

fn gallery_title_of(path: &str, kind: &str) -> String {
    let name = base_name(path);
    let title = if kind == "zip" { strip_extension(&name).to_string() } else { name };
    if title.is_empty() { path.to_string() } else { title }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GalleryGroup {
    pub path: String,
    pub kind: &'static str,
    pub title: String,
    pub media_ids: Vec<i64>,
}

/// `groupImagesIntoGalleries(rows, minImages)`.
pub fn group_images_into_galleries(rows: &[(i64, String)], min_images: usize) -> Vec<GalleryGroup> {
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, (String, &'static str, Vec<(i64, String)>)> = HashMap::new();
    for (id, path) in rows {
        let Some((loc, kind)) = gallery_location_of(path) else { continue };
        let key = format!("{kind}:{loc}");
        match groups.get_mut(&key) {
            Some(g) => g.2.push((*id, path.clone())),
            None => {
                order.push(key.clone());
                groups.insert(key, (loc, kind, vec![(*id, path.clone())]));
            }
        }
    }
    let mut out: Vec<GalleryGroup> = order
        .into_iter()
        .filter_map(|k| groups.remove(&k))
        .filter(|g| g.2.len() >= min_images)
        .map(|(path, kind, mut items)| {
            items.sort_by(|a, b| natural_compare(&base_name(&a.1), &base_name(&b.1)).then(a.0.cmp(&b.0)));
            GalleryGroup {
                title: gallery_title_of(&path, kind),
                path,
                kind,
                media_ids: items.into_iter().map(|(id, _)| id).collect(),
            }
        })
        .collect();
    out.sort_by(|a, b| natural_compare(&a.path, &b.path));
    out
}

// ------------------------------------------------------------ repository

fn placeholders(n: usize) -> String {
    vec!["?"; n].join(",")
}

fn escape_like(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn sql_json(v: SqlValue) -> Value {
    match v {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(n) => Value::from(n),
        SqlValue::Real(f) => crate::services::media_items_loader::js_number_from_f64(f),
        SqlValue::Text(s) => Value::String(s),
        SqlValue::Blob(_) => Value::Null,
    }
}

const GALLERY_COLS: &str =
    "id, title, kind, path, coverMediaId, date, details, rating, favorite, hidden, createdAt, updatedAt";

#[derive(Debug, Clone)]
pub struct GalleryRow {
    pub id: i64,
    pub kind: String,
    pub path: Option<String>,
    pub cover_media_id: Option<i64>,
    pub hidden: bool,
    json: Map<String, Value>,
}

fn gallery_row(row: &Row) -> rusqlite::Result<GalleryRow> {
    let id: i64 = row.get(0)?;
    let kind: String = row.get(2)?;
    let path: Option<String> = row.get(3)?;
    let cover: Option<i64> = row.get(4)?;
    let favorite: i64 = row.get::<_, Option<i64>>(8)?.unwrap_or(0);
    let hidden: i64 = row.get::<_, Option<i64>>(9)?.unwrap_or(0);
    let mut m = Map::new();
    m.insert("id".into(), Value::from(id));
    m.insert("title".into(), sql_json(row.get(1)?));
    m.insert("kind".into(), Value::String(kind.clone()));
    m.insert("path".into(), path.clone().map(Value::String).unwrap_or(Value::Null));
    m.insert("coverMediaId".into(), cover.map(Value::from).unwrap_or(Value::Null));
    m.insert("date".into(), sql_json(row.get(5)?));
    m.insert("details".into(), sql_json(row.get(6)?));
    m.insert("rating".into(), sql_json(row.get(7)?));
    m.insert("favorite".into(), Value::Bool(favorite != 0));
    m.insert("hidden".into(), Value::Bool(hidden != 0));
    m.insert("createdAt".into(), sql_json(row.get(10)?));
    m.insert("updatedAt".into(), sql_json(row.get(11)?));
    Ok(GalleryRow { id, kind, path, cover_media_id: cover, hidden: hidden != 0, json: m })
}

pub fn find_by_id(conn: &Connection, id: i64) -> rusqlite::Result<Option<GalleryRow>> {
    conn.query_row(&format!("SELECT {GALLERY_COLS} FROM galleries WHERE id = ?1"), [id], gallery_row)
        .optional()
}

#[derive(Default, Debug, Clone)]
pub struct ListQuery {
    pub ids: Option<Vec<i64>>,
    pub tag_id: Option<i64>,
    pub q: Option<String>,
    pub include_hidden: bool,
    pub favorite: bool,
    pub kind: Option<String>,
    pub sort: Option<String>,
    pub limit: Option<f64>,
    pub offset: Option<f64>,
}

fn filters(query: &ListQuery, binds: &mut Vec<SqlValue>) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(ids) = &query.ids {
        parts.push(format!("galleries.id IN ({})", placeholders(ids.len().max(1))));
        if ids.is_empty() {
            binds.push(SqlValue::Null);
        }
        binds.extend(ids.iter().map(|i| SqlValue::Integer(*i)));
    }
    if !query.include_hidden {
        parts.push("galleries.hidden = 0".into());
    }
    if let Some(tag) = query.tag_id.filter(|t| *t != 0) {
        parts.push("galleries.id IN (SELECT galleryId FROM tagsInGalleries WHERE tagId = ?)".into());
        binds.push(SqlValue::Integer(tag));
    }
    if query.favorite {
        parts.push("galleries.favorite = 1".into());
    }
    if let Some(kind) = &query.kind {
        parts.push("galleries.kind = ?".into());
        binds.push(SqlValue::Text(kind.clone()));
    }
    if let Some(q) = query.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        parts.push("galleries.title LIKE ? ESCAPE '\\'".into());
        binds.push(SqlValue::Text(format!("%{}%", escape_like(q))));
    }
    if parts.is_empty() { String::new() } else { format!(" WHERE {}", parts.join(" AND ")) }
}

fn order_for(sort: Option<&str>) -> &'static str {
    match sort {
        Some("title") => "galleries.title COLLATE NOCASE ASC, galleries.id ASC",
        Some("rating") => "galleries.rating DESC, galleries.id DESC",
        Some("images") => {
            "(SELECT count(*) FROM galleryImages gi WHERE gi.galleryId = galleries.id) DESC, galleries.id DESC"
        }
        Some("date") => "galleries.date IS NULL, galleries.date DESC, galleries.id DESC",
        _ => "galleries.createdAt DESC, galleries.id DESC",
    }
}

fn clamp_trunc(v: Option<f64>, default: f64, min: f64, max: f64) -> i64 {
    let n = v.filter(|n| n.is_finite()).unwrap_or(default).trunc();
    n.max(min).min(max) as i64
}

pub fn count(conn: &Connection, query: &ListQuery) -> rusqlite::Result<i64> {
    let mut binds = Vec::new();
    let where_sql = filters(query, &mut binds);
    conn.query_row(&format!("SELECT count(*) FROM galleries{where_sql}"), params_from_iter(binds), |r| r.get(0))
}

fn id_list_query<T, F>(conn: &Connection, sql: &str, ids: &[i64], f: F) -> rusqlite::Result<Vec<T>>
where
    F: FnMut(&Row) -> rusqlite::Result<T>,
{
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params_from_iter(ids.iter()), f)?.collect::<rusqlite::Result<Vec<T>>>()?;
    Ok(rows)
}

/// `list(query)`: gallery rows plus `imageCount`, `coverPath` and `tagIds`.
pub fn list(conn: &Connection, query: &ListQuery) -> rusqlite::Result<Vec<Value>> {
    let limit = clamp_trunc(query.limit, 60.0, 1.0, 500.0);
    let offset = clamp_trunc(query.offset, 0.0, 0.0, f64::MAX);
    let mut binds = Vec::new();
    let where_sql = filters(query, &mut binds);
    binds.push(SqlValue::Integer(limit));
    binds.push(SqlValue::Integer(offset));
    let sql = format!(
        "SELECT {GALLERY_COLS} FROM galleries{where_sql} ORDER BY {} LIMIT ? OFFSET ?",
        order_for(query.sort.as_deref())
    );
    let rows: Vec<GalleryRow> = {
        let mut stmt = conn.prepare(&sql)?;
        let r = stmt.query_map(params_from_iter(binds), gallery_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        r
    };
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let marks = placeholders(ids.len());

    let counts: HashMap<i64, i64> = id_list_query(
        conn,
        &format!("SELECT galleryId, count(*) FROM galleryImages WHERE galleryId IN ({marks}) GROUP BY galleryId"),
        &ids,
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
    )?
    .into_iter()
    .collect();

    let without_cover: Vec<i64> = rows.iter().filter(|r| r.cover_media_id.is_none()).map(|r| r.id).collect();
    let mut first_image: HashMap<i64, i64> = HashMap::new();
    if !without_cover.is_empty() {
        let sql = format!(
            "SELECT galleryId, mediaId FROM (
            SELECT galleryId, mediaId,
              ROW_NUMBER() OVER (PARTITION BY galleryId ORDER BY sortOrder, mediaId) AS rn
            FROM galleryImages
            WHERE galleryId IN ({})
          ) WHERE rn = 1",
            placeholders(without_cover.len())
        );
        for (g, m) in id_list_query(conn, &sql, &without_cover, |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
            first_image.insert(g, m);
        }
    }
    let cover_of = |r: &GalleryRow| r.cover_media_id.or_else(|| first_image.get(&r.id).copied());
    let cover_ids: Vec<i64> = rows.iter().filter_map(cover_of).collect();
    let cover_paths: HashMap<i64, Value> = if cover_ids.is_empty() {
        HashMap::new()
    } else {
        id_list_query(
            conn,
            &format!("SELECT id, path FROM media WHERE id IN ({})", placeholders(cover_ids.len())),
            &cover_ids,
            |r| Ok((r.get::<_, i64>(0)?, sql_json(r.get(1)?))),
        )?
        .into_iter()
        .collect()
    };

    let mut tag_ids: HashMap<i64, Vec<i64>> = HashMap::new();
    for (g, t) in id_list_query(
        conn,
        &format!("SELECT galleryId, tagId FROM tagsInGalleries WHERE galleryId IN ({marks})"),
        &ids,
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
    )? {
        tag_ids.entry(g).or_default().push(t);
    }

    Ok(rows
        .iter()
        .map(|r| {
            let cover = cover_of(r);
            let mut m = r.json.clone();
            m.insert("coverMediaId".into(), cover.map(Value::from).unwrap_or(Value::Null));
            m.insert("imageCount".into(), Value::from(counts.get(&r.id).copied().unwrap_or(0)));
            m.insert(
                "coverPath".into(),
                cover.and_then(|c| cover_paths.get(&c).cloned()).unwrap_or(Value::Null),
            );
            m.insert("tagIds".into(), json!(tag_ids.get(&r.id).cloned().unwrap_or_default()));
            Value::Object(m)
        })
        .collect())
}

pub fn get_item(conn: &Connection, id: i64) -> rusqlite::Result<Value> {
    let q = ListQuery { ids: Some(vec![id]), include_hidden: true, limit: Some(1.0), ..Default::default() };
    Ok(list(conn, &q)?.into_iter().next().unwrap_or(Value::Null))
}

/// `listImageMedia(query)`: the image picker's source.
pub fn list_image_media(
    conn: &Connection,
    q: Option<&str>,
    tag_id: Option<i64>,
    limit: Option<f64>,
    offset: Option<f64>,
) -> rusqlite::Result<Value> {
    let mut parts = vec![
        "lower(mediaTypes.type) = 'image'".to_string(),
        "(media.deletedAt IS NULL OR media.deletedAt = '')".to_string(),
    ];
    let mut binds: Vec<SqlValue> = Vec::new();
    if let Some(q) = q.map(str::trim).filter(|q| !q.is_empty()) {
        parts.push("media.path LIKE ? ESCAPE '\\'".into());
        binds.push(SqlValue::Text(format!("%{}%", escape_like(q))));
    }
    let tag_id = tag_id.filter(|t| *t != 0);
    if let Some(t) = tag_id {
        parts.push("EXISTS (SELECT 1 FROM tagsInMedia WHERE tagsInMedia.mediaId = media.id AND tagsInMedia.tagId = ?)".into());
        binds.push(SqlValue::Integer(t));
    }
    let from = format!(
        "FROM media INNER JOIN mediaTypes ON mediaTypes.id = media.mediaTypeId WHERE {}",
        parts.join(" AND ")
    );
    let total: i64 = conn.query_row(&format!("SELECT count(*) {from}"), params_from_iter(binds.iter()), |r| r.get(0))?;
    let order = if tag_id.is_some() { "media.path ASC, media.id ASC" } else { "media.id DESC, media.id ASC" };
    binds.push(SqlValue::Integer(clamp_trunc(limit, 60.0, 1.0, 200.0)));
    binds.push(SqlValue::Integer(clamp_trunc(offset, 0.0, 0.0, f64::MAX)));
    let mut stmt = conn.prepare(&format!("SELECT media.id, media.path {from} ORDER BY {order} LIMIT ? OFFSET ?"))?;
    let items = stmt
        .query_map(params_from_iter(binds), |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "path": sql_json(r.get(1)?) })))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({ "items": items, "total": total }))
}

/// `listImageMediaIdsByTag(tagId)`: images carrying the tag, in path order.
pub fn list_image_media_ids_by_tag(conn: &Connection, tag_id: i64) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT media.id, media.path FROM tagsInMedia
         INNER JOIN media ON media.id = tagsInMedia.mediaId
         INNER JOIN mediaTypes ON mediaTypes.id = media.mediaTypeId
         WHERE tagsInMedia.tagId = ?1 AND lower(mediaTypes.type) = 'image'
           AND (media.deletedAt IS NULL OR media.deletedAt = '')
         ORDER BY media.path ASC, media.id ASC LIMIT 5000",
    )?;
    let ids = stmt.query_map([tag_id], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ids)
}

pub fn create(
    conn: &Connection,
    title: &str,
    kind: &str,
    path: Option<&str>,
    cover_media_id: Option<i64>,
) -> rusqlite::Result<i64> {
    let now = now_iso(conn)?;
    conn.execute(
        "INSERT INTO galleries (title, kind, path, coverMediaId, date, details, createdAt, updatedAt)
         VALUES (?1, ?2, ?3, ?4, NULL, NULL, ?5, ?5)",
        params![title, kind, path, cover_media_id, now],
    )?;
    Ok(conn.last_insert_rowid())
}

/// `update(id, patch)`: only the keys present in `patch` change; `updatedAt`
/// always does. Returns false when the gallery does not exist.
pub fn update(conn: &Connection, id: i64, patch: &Map<String, Value>) -> rusqlite::Result<bool> {
    let mut sets = vec!["updatedAt = ?".to_string()];
    let mut binds: Vec<SqlValue> = vec![SqlValue::Text(now_iso(conn)?)];
    for key in ["title", "coverMediaId", "date", "details", "rating", "favorite", "hidden"] {
        let Some(v) = patch.get(key) else { continue };
        sets.push(format!("{key} = ?"));
        binds.push(match v {
            Value::Null => SqlValue::Null,
            Value::Bool(b) => SqlValue::Integer(i64::from(*b)),
            Value::Number(n) => n.as_i64().map(SqlValue::Integer).unwrap_or(SqlValue::Real(n.as_f64().unwrap_or(0.0))),
            Value::String(s) => SqlValue::Text(s.clone()),
            other => SqlValue::Text(other.to_string()),
        });
    }
    binds.push(SqlValue::Integer(id));
    let changed = conn.execute(&format!("UPDATE galleries SET {} WHERE id = ?", sets.join(", ")), params_from_iter(binds))?;
    Ok(changed > 0)
}

pub fn delete(conn: &Connection, id: i64) -> rusqlite::Result<bool> {
    Ok(conn.execute("DELETE FROM galleries WHERE id = ?1", [id])? > 0)
}

pub fn count_images(conn: &Connection, gallery_id: i64) -> rusqlite::Result<i64> {
    conn.query_row("SELECT count(*) FROM galleryImages WHERE galleryId = ?1", [gallery_id], |r| r.get(0))
}

pub fn list_images(conn: &Connection, gallery_id: i64, limit: Option<f64>, offset: Option<f64>) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT galleryImages.mediaId, media.path, galleryImages.sortOrder FROM galleryImages
         INNER JOIN media ON media.id = galleryImages.mediaId
         WHERE galleryImages.galleryId = ?1
         ORDER BY galleryImages.sortOrder ASC, galleryImages.mediaId ASC LIMIT ?2 OFFSET ?3",
    )?;
    let rows = stmt
        .query_map(
            params![gallery_id, clamp_trunc(limit, 120.0, 1.0, 1000.0), clamp_trunc(offset, 0.0, 0.0, f64::MAX)],
            |r| Ok(json!({ "mediaId": r.get::<_, i64>(0)?, "path": sql_json(r.get(1)?), "sortOrder": r.get::<_, i64>(2)? })),
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn dedupe(ids: &[i64]) -> Vec<i64> {
    let mut seen = HashSet::new();
    ids.iter().copied().filter(|i| seen.insert(*i)).collect()
}

fn ordered_image_ids(conn: &Connection, gallery_id: i64) -> rusqlite::Result<Vec<i64>> {
    let mut stmt =
        conn.prepare("SELECT mediaId FROM galleryImages WHERE galleryId = ?1 ORDER BY sortOrder ASC, mediaId ASC")?;
    let ids = stmt.query_map([gallery_id], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ids)
}

/// `addImages`: appends new valid images; returns how many were added.
pub fn add_images(conn: &Connection, gallery_id: i64, media_ids: &[i64]) -> rusqlite::Result<usize> {
    let wanted = dedupe(media_ids);
    if wanted.is_empty() {
        return Ok(0);
    }
    let existing: HashSet<i64> = ordered_image_ids(conn, gallery_id)?.into_iter().collect();
    let valid: HashSet<i64> = id_list_query(
        conn,
        &format!("SELECT id FROM media WHERE id IN ({})", placeholders(wanted.len())),
        &wanted,
        |r| r.get::<_, i64>(0),
    )?
    .into_iter()
    .collect();
    let to_add: Vec<i64> = wanted.into_iter().filter(|id| valid.contains(id) && !existing.contains(id)).collect();
    if to_add.is_empty() {
        return Ok(0);
    }
    let last: Option<i64> =
        conn.query_row("SELECT max(sortOrder) FROM galleryImages WHERE galleryId = ?1", [gallery_id], |r| r.get(0))?;
    let mut next = last.map(|m| m + 1).unwrap_or(0);
    let tx = conn.unchecked_transaction()?;
    for media_id in &to_add {
        tx.execute(
            "INSERT INTO galleryImages (galleryId, mediaId, sortOrder) VALUES (?1, ?2, ?3)",
            params![gallery_id, media_id, next],
        )?;
        next += 1;
    }
    tx.commit()?;
    Ok(to_add.len())
}

pub fn remove_images(conn: &Connection, gallery_id: i64, media_ids: &[i64]) -> rusqlite::Result<usize> {
    if media_ids.is_empty() {
        return Ok(0);
    }
    let mut binds = vec![gallery_id];
    binds.extend_from_slice(media_ids);
    conn.execute(
        &format!("DELETE FROM galleryImages WHERE galleryId = ? AND mediaId IN ({})", placeholders(media_ids.len())),
        params_from_iter(binds),
    )
}

fn write_sort_orders(conn: &Connection, gallery_id: i64, ids: &[i64]) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    for (sort, media_id) in ids.iter().enumerate() {
        tx.execute(
            "UPDATE galleryImages SET sortOrder = ?1 WHERE galleryId = ?2 AND mediaId = ?3",
            params![sort as i64, gallery_id, media_id],
        )?;
    }
    tx.commit()
}

/// `reorderImages`: listed images first, the rest keep their relative order.
pub fn reorder_images(conn: &Connection, gallery_id: i64, ordered: &[i64]) -> rusqlite::Result<()> {
    let current = ordered_image_ids(conn, gallery_id)?;
    let known: HashSet<i64> = current.iter().copied().collect();
    let mut seen = HashSet::new();
    let mut ids: Vec<i64> = Vec::new();
    for id in ordered {
        if known.contains(id) && seen.insert(*id) {
            ids.push(*id);
        }
    }
    ids.extend(current.into_iter().filter(|id| !seen.contains(id)));
    write_sort_orders(conn, gallery_id, &ids)
}

/// `replaceImages`: the gallery holds exactly these images, in this order.
fn replace_images(conn: &Connection, gallery_id: i64, ordered: &[i64]) -> rusqlite::Result<()> {
    let ids = dedupe(ordered);
    if ids.is_empty() {
        conn.execute("DELETE FROM galleryImages WHERE galleryId = ?1", [gallery_id])?;
        return Ok(());
    }
    let mut binds = vec![gallery_id];
    binds.extend_from_slice(&ids);
    conn.execute(
        &format!("DELETE FROM galleryImages WHERE galleryId = ? AND mediaId NOT IN ({})", placeholders(ids.len())),
        params_from_iter(binds),
    )?;
    let have: HashSet<i64> = ordered_image_ids(conn, gallery_id)?.into_iter().collect();
    for (sort, media_id) in ids.iter().enumerate() {
        if have.contains(media_id) {
            conn.execute(
                "UPDATE galleryImages SET sortOrder = ?1 WHERE galleryId = ?2 AND mediaId = ?3",
                params![sort as i64, gallery_id, media_id],
            )?;
        } else {
            conn.execute(
                "INSERT INTO galleryImages (galleryId, mediaId, sortOrder) VALUES (?1, ?2, ?3)",
                params![gallery_id, media_id, sort as i64],
            )?;
        }
    }
    Ok(())
}

fn list_tag_links(conn: &Connection, gallery_id: i64) -> rusqlite::Result<Vec<(i64, i64)>> {
    let mut stmt = conn.prepare("SELECT tagId, metaId FROM tagsInGalleries WHERE galleryId = ?1")?;
    let rows = stmt.query_map([gallery_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn list_tag_ids(conn: &Connection, gallery_id: i64) -> rusqlite::Result<Vec<i64>> {
    Ok(list_tag_links(conn, gallery_id)?.into_iter().map(|(t, _)| t).collect())
}

/// `setTags`: replaces the gallery's tags; unknown tags are ignored.
pub fn set_tags(conn: &Connection, gallery_id: i64, tag_ids: &[i64]) -> rusqlite::Result<Vec<i64>> {
    let wanted = dedupe(tag_ids);
    let rows: Vec<(i64, Option<i64>)> = if wanted.is_empty() {
        Vec::new()
    } else {
        id_list_query(
            conn,
            &format!("SELECT id, metaId FROM tags WHERE id IN ({})", placeholders(wanted.len())),
            &wanted,
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?
    };
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM tagsInGalleries WHERE galleryId = ?1", [gallery_id])?;
    for (tag_id, meta_id) in rows {
        if let Some(meta_id) = meta_id {
            tx.execute(
                "INSERT INTO tagsInGalleries (galleryId, tagId, metaId) VALUES (?1, ?2, ?3)",
                params![gallery_id, tag_id, meta_id],
            )?;
        }
    }
    tx.commit()?;
    list_tag_ids(conn, gallery_id)
}

// --------------------------------------------------------------- service

/// `applyGalleryTagsToImages(db, galleryId, mediaIds?)` -> `{tagged}`.
pub fn apply_gallery_tags_to_images(
    conn: &Connection,
    gallery_id: i64,
    media_ids: Option<&[i64]>,
) -> rusqlite::Result<Value> {
    let links = list_tag_links(conn, gallery_id)?;
    if links.is_empty() {
        return Ok(json!({ "tagged": 0 }));
    }
    let in_gallery_list = ordered_image_ids_unsorted(conn, gallery_id)?;
    let in_gallery: HashSet<i64> = in_gallery_list.iter().copied().collect();
    let targets: Vec<i64> = match media_ids {
        Some(ids) => ids.iter().copied().filter(|id| in_gallery.contains(id)).collect(),
        None => in_gallery_list,
    };
    if targets.is_empty() {
        return Ok(json!({ "tagged": 0 }));
    }
    let items: Vec<(i64, i64, i64)> =
        targets.iter().flat_map(|m| links.iter().map(move |(t, meta)| (*m, *t, *meta))).collect();
    let inserted = crate::services::change_history::with_change_operation("gallery-tags", || -> rusqlite::Result<Value> {
        let tx = conn.unchecked_transaction()?;
        let inserted = tags_in_media::bulk_create(&tx, &items)?;
        tx.commit()?;
        Ok(inserted)
    })?;
    let tagged: HashSet<i64> = inserted
        .as_array()
        .map(|a| a.iter().filter_map(|r| r.get("mediaId").and_then(Value::as_i64)).collect())
        .unwrap_or_default();
    Ok(json!({ "tagged": tagged.len() }))
}

/// `listImageIds` (no ORDER BY in Node either).
fn ordered_image_ids_unsorted(conn: &Connection, gallery_id: i64) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare("SELECT mediaId FROM galleryImages WHERE galleryId = ?1")?;
    let ids = stmt.query_map([gallery_id], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ids)
}

/// `detectGalleryPerformers`: person tags on most images, plus person tags
/// set on the gallery folder or any folder above it. Insertion-ordered.
fn detect_gallery_performers(
    conn: &Connection,
    galleries: &[(i64, Option<String>, &'static str)],
) -> rusqlite::Result<Vec<(i64, Vec<i64>)>> {
    let mut found: Vec<(i64, Vec<i64>)> = Vec::new();
    let mut add = |gallery: i64, tag: i64| match found.iter_mut().find(|(g, _)| *g == gallery) {
        Some((_, list)) => {
            if !list.contains(&tag) {
                list.push(tag)
            }
        }
        None => found.push((gallery, vec![tag])),
    };
    if galleries.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<i64> = galleries.iter().map(|g| g.0).collect();
    let marks = placeholders(ids.len());
    let sizes: HashMap<i64, i64> = id_list_query(
        conn,
        &format!("SELECT galleryId, COUNT(*) FROM galleryImages WHERE galleryId IN ({marks}) GROUP BY galleryId"),
        &ids,
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?
    .into_iter()
    .collect();
    let on_images = id_list_query(
        conn,
        &format!(
            "SELECT gi.galleryId, tm.tagId, COUNT(DISTINCT gi.mediaId)
    FROM galleryImages gi
    JOIN tagsInMedia tm ON tm.mediaId = gi.mediaId
    JOIN tags t ON t.id = tm.tagId AND (t.deletedAt IS NULL OR t.deletedAt = '')
    JOIN meta m ON m.id = t.metaId AND m.categoryKind = 'person'
    WHERE gi.galleryId IN ({marks})
    GROUP BY gi.galleryId, tm.tagId"
        ),
        &ids,
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)),
    )?;
    for (g, t, n) in on_images {
        let size = sizes.get(&g).copied().unwrap_or(0);
        if size > 0 && n as f64 >= (size as f64 * GALLERY_PERFORMER_MIN_SHARE).ceil() {
            add(g, t);
        }
    }

    let folder_galleries: Vec<&(i64, Option<String>, &str)> =
        galleries.iter().filter(|g| g.2 == "folder" && g.1.as_deref().is_some_and(|p| !p.is_empty())).collect();
    if !folder_galleries.is_empty() {
        let mut tags_by_path: HashMap<String, Vec<i64>> = HashMap::new();
        let mut stmt = conn.prepare(
            "SELECT replace(fp.path, '\\', '/') AS path, tf.tagId
      FROM tagsInFolders tf
      JOIN folderPaths fp ON fp.id = tf.folderId
      JOIN tags t ON t.id = tf.tagId AND (t.deletedAt IS NULL OR t.deletedAt = '')
      JOIN meta m ON m.id = t.metaId AND m.categoryKind = 'person'",
        )?;
        for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
            let (path, tag) = row?;
            tags_by_path.entry(path).or_default().push(tag);
        }
        for (id, path, _) in folder_galleries {
            for folder in gallery_folder_chain(path.as_deref().unwrap_or("")) {
                for tag in tags_by_path.get(&folder).cloned().unwrap_or_default() {
                    add(*id, tag);
                }
            }
        }
    }
    Ok(found)
}

/// `syncGalleries(db, {detect})` -> `{created, updated, removed, linked}`.
pub fn sync_galleries(conn: &Connection, detect_untagged: bool) -> rusqlite::Result<Value> {
    let images: Vec<(i64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT m.id, m.path FROM media m
    JOIN mediaTypes t ON t.id = m.mediaTypeId
    WHERE lower(t.type) = 'image' AND (m.deletedAt IS NULL OR m.deletedAt = '')",
        )?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default())))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    let groups = group_images_into_galleries(&images, GALLERY_MIN_IMAGES);

    // listAutoPaths, in insertion (rowid) order.
    let mut existing: Vec<GalleryRow> = {
        let mut stmt = conn.prepare(&format!(
            "SELECT {GALLERY_COLS} FROM galleries WHERE kind <> 'manual' AND path IS NOT NULL"
        ))?;
        let rows = stmt.query_map([], gallery_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    // listAutoImageIds.
    let mut existing_images: HashMap<i64, Vec<i64>> = HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT gi.galleryId, gi.mediaId FROM galleryImages gi
             INNER JOIN galleries g ON g.id = gi.galleryId
             WHERE g.kind <> 'manual'
             ORDER BY gi.galleryId ASC, gi.sortOrder ASC, gi.mediaId ASC",
        )?;
        for row in stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
            let (g, m) = row?;
            existing_images.entry(g).or_default().push(m);
        }
    }

    let (mut created, mut updated, mut removed, mut linked) = (0i64, 0i64, 0i64, 0i64);
    let mut to_detect: Vec<(i64, Option<String>, &'static str)> = Vec::new();

    let tx = conn.unchecked_transaction()?;
    for group in &groups {
        let pos = existing.iter().position(|e| e.path.as_deref() == Some(group.path.as_str()));
        if let Some(pos) = pos {
            let e = existing.remove(pos);
            if e.hidden {
                continue;
            }
            if existing_images.get(&e.id) != Some(&group.media_ids) {
                replace_images(&tx, e.id, &group.media_ids)?;
                updated += 1;
            }
            if e.cover_media_id.is_none_or(|c| !group.media_ids.contains(&c)) {
                let mut patch = Map::new();
                patch.insert("coverMediaId".into(), Value::from(group.media_ids[0]));
                update(&tx, e.id, &patch)?;
            }
            if detect_untagged && list_tag_ids(&tx, e.id)?.is_empty() {
                to_detect.push((e.id, Some(group.path.clone()), group.kind));
            }
            continue;
        }
        let id = create(&tx, &group.title, group.kind, Some(&group.path), Some(group.media_ids[0]))?;
        replace_images(&tx, id, &group.media_ids)?;
        created += 1;
        to_detect.push((id, Some(group.path.clone()), group.kind));
    }
    for gone in existing {
        if gone.hidden {
            continue;
        }
        delete(&tx, gone.id)?;
        removed += 1;
    }
    tx.commit()?;

    for (gallery_id, tag_ids) in detect_gallery_performers(conn, &to_detect)? {
        if tag_ids.is_empty() {
            continue;
        }
        set_tags(conn, gallery_id, &tag_ids)?;
        linked += 1;
    }
    let _ = &mut linked;
    Ok(json!({ "created": created, "updated": updated, "removed": removed, "linked": linked }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locations_and_titles() {
        assert_eq!(gallery_location_of("C:\\pics\\a.jpg"), Some(("C:/pics".into(), "folder")));
        assert_eq!(gallery_location_of("/x/pics.zip!/001.jpg"), Some(("/x/pics.zip".into(), "zip")));
        assert_eq!(gallery_location_of("a.jpg"), None);
        assert_eq!(gallery_title_of("/x/pics.zip", "zip"), "pics");
        assert_eq!(gallery_folder_chain("C:\\a\\b\\"), vec!["C:/a/b", "C:/a", "C:"]);
    }

    #[test]
    fn groups_in_natural_order_and_drop_small() {
        let rows = vec![
            (1, "/p/b/img10.jpg".to_string()),
            (2, "/p/b/img2.jpg".to_string()),
            (3, "/p/a/one.jpg".to_string()),
            (4, "/p/b/IMG1.jpg".to_string()),
        ];
        let groups = group_images_into_galleries(&rows, 2);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].title, "b");
        assert_eq!(groups[0].media_ids, vec![4, 2, 1]);
    }
}
