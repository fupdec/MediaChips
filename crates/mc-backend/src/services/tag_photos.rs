//! Port of the v3.2 tag photos: `api/db/repositories/tagPhotos.ts`,
//! `api/services/tagPhotos.ts` and the helpers of `shared/tagPhotos.ts`.
//!
//! A tag (typically a performer) holds an ordered list of extra photos stored
//! as `<library>/media/tag-photos/<photoId>.jpg`. Adding one downscales it to a
//! 1600px longest edge, stores a 64-bit average hash and refuses a picture that
//! is already one of the tag's photos.
//!
//! Not ported here: turning the old alt/extra slot files into photos on first
//! look (`migrateTagSlotsToPhotos`), the image slots and the Openverse import.

use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::{json, Map, Value};

use crate::repositories::tags;
use crate::services::image_create::{decode_base64_forgiving, download_remote_image, process_and_save_image};
use crate::services::image_dims::metadata_from_bytes;
use crate::services::visual_hash::hamming_distance_hex;
use crate::services::visual_hash_compute::compute_ahash_hex;
use crate::timestamps::now_iso;

const MAX_UPLOAD_BYTES: usize = 25 * 1024 * 1024;
const TAG_PHOTO_MAX_EDGE: f64 = 1600.0;
const TAG_PHOTO_DUPLICATE_MAX_DISTANCE: u32 = 2;
pub const TAG_PHOTOS_MAX_PER_TAG: i64 = 200;
const TAG_PHOTO_CAPTION_MAX: usize = 300;
const TAG_PHOTO_MIN_YEAR: i64 = 1900;

/// `TagPhotoError` (and any other failure) as the controller sends it:
/// status + `{message, code?, duplicateOfPhotoId?}`.
#[derive(Debug)]
pub struct PhotoError {
    pub status: u16,
    pub message: String,
    pub code: Option<&'static str>,
    pub duplicate_of: Option<i64>,
}

impl PhotoError {
    pub(crate) fn new(message: impl Into<String>, status: u16) -> Self {
        PhotoError { status, message: message.into(), code: None, duplicate_of: None }
    }
    pub fn body(&self) -> Value {
        let mut m = Map::new();
        m.insert("message".into(), Value::String(self.message.clone()));
        if let Some(code) = self.code {
            m.insert("code".into(), Value::String(code.into()));
        }
        if let Some(id) = self.duplicate_of {
            m.insert("duplicateOfPhotoId".into(), Value::from(id));
        }
        Value::Object(m)
    }
}

impl From<rusqlite::Error> for PhotoError {
    fn from(e: rusqlite::Error) -> Self {
        PhotoError::new(e.to_string(), 500)
    }
}

// ------------------------------------------------------------ shared helpers

/// `fitTagPhotoSize(width, height)`: fit the longest edge, never enlarge.
pub fn fit_tag_photo_size(width: f64, height: f64) -> (i64, i64) {
    if !(width > 0.0) || !(height > 0.0) {
        return (0, 0);
    }
    let longest = width.max(height);
    if longest <= TAG_PHOTO_MAX_EDGE {
        return (js_round(width), js_round(height));
    }
    let scale = TAG_PHOTO_MAX_EDGE / longest;
    (js_round(width * scale).max(1), js_round(height * scale).max(1))
}

fn js_round(v: f64) -> i64 {
    (v + 0.5).floor() as i64
}

/// `normalizeTagPhotoCaption`: trimmed, cut at 300 UTF-16 units, empty -> null.
pub fn normalize_caption(value: Option<&Value>) -> Value {
    let Some(Value::String(s)) = value else { return Value::Null };
    let units: Vec<u16> = s.trim().encode_utf16().take(TAG_PHOTO_CAPTION_MAX).collect();
    let text = String::from_utf16_lossy(&units);
    if text.is_empty() { Value::Null } else { Value::String(text) }
}

pub(crate) fn current_year() -> i64 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // Civil year from days since epoch (UTC; Node uses local time, a few hours of difference at New Year).
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    yoe + era * 400 + i64::from(month <= 2)
}

/// `normalizeTagPhotoYear`: a plausible integer year, else null.
pub fn normalize_year(value: Option<&Value>) -> Value {
    let n = match value {
        None | Some(Value::Null) => return Value::Null,
        Some(Value::String(s)) if s.is_empty() => return Value::Null,
        Some(v) => crate::validation::js_to_number(v),
    };
    if !n.is_finite() || n.fract() != 0.0 {
        return Value::Null;
    }
    let year = n as i64;
    if year >= TAG_PHOTO_MIN_YEAR && year <= current_year() + 1 { Value::from(year) } else { Value::Null }
}

/// `tagPhotoFilePath(dbPath, photoId)`: built from the numeric id only.
pub fn tag_photo_file_path(db_path: &str, photo_id: i64) -> PathBuf {
    Path::new(db_path).join("media").join("tag-photos").join(format!("{photo_id}.jpg"))
}

pub(crate) fn hash_quietly(path: &Path) -> Option<String> {
    compute_ahash_hex(path).ok()
}

pub(crate) fn unlink_quietly(path: &Path) {
    let _ = std::fs::remove_file(path);
}

// ---------------------------------------------------------------- repository

const COLS: &str =
    "id, tagId, sortOrder, source, width, height, favorite, caption, year, sourceMediaId, phash, attribution, createdAt";

fn row_json(row: &Row) -> rusqlite::Result<Value> {
    let attribution: Option<String> = row.get(11)?;
    Ok(json!({
        "id": row.get::<_, i64>(0)?,
        "tagId": row.get::<_, i64>(1)?,
        "sortOrder": row.get::<_, i64>(2)?,
        "source": row.get::<_, String>(3)?,
        "width": row.get::<_, i64>(4)?,
        "height": row.get::<_, i64>(5)?,
        "favorite": row.get::<_, i64>(6)? != 0,
        "caption": row.get::<_, Option<String>>(7)?,
        "year": row.get::<_, Option<i64>>(8)?,
        "sourceMediaId": row.get::<_, Option<i64>>(9)?,
        "phash": row.get::<_, Option<String>>(10)?,
        "attribution": attribution.and_then(|a| serde_json::from_str::<Value>(&a).ok()).unwrap_or(Value::Null),
        "createdAt": row.get::<_, String>(12)?,
    }))
}

pub fn list_by_tag_id(conn: &Connection, tag_id: i64) -> rusqlite::Result<Vec<Value>> {
    let mut stmt =
        conn.prepare(&format!("SELECT {COLS} FROM tagPhotos WHERE tagId = ?1 ORDER BY sortOrder ASC, id ASC"))?;
    let rows = stmt.query_map([tag_id], row_json)?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(crate) fn find_by_id(conn: &Connection, tag_id: i64, photo_id: i64) -> rusqlite::Result<Option<Value>> {
    conn.query_row(
        &format!("SELECT {COLS} FROM tagPhotos WHERE tagId = ?1 AND id = ?2"),
        [tag_id, photo_id],
        row_json,
    )
    .optional()
}

fn count_by_tag_id(conn: &Connection, tag_id: i64) -> rusqlite::Result<i64> {
    conn.query_row("SELECT count(*) FROM tagPhotos WHERE tagId = ?1", [tag_id], |r| r.get(0))
}

pub(crate) struct Insert<'a> {
    pub tag_id: i64,
    pub source: &'a str,
    pub width: i64,
    pub height: i64,
    pub favorite: bool,
    pub caption: Value,
    pub year: Value,
    pub source_media_id: Option<i64>,
    pub attribution: Option<String>,
}

pub(crate) fn insert(conn: &Connection, input: &Insert) -> rusqlite::Result<Value> {
    let last: Option<i64> =
        conn.query_row("SELECT max(sortOrder) FROM tagPhotos WHERE tagId = ?1", [input.tag_id], |r| r.get(0))?;
    let sort = last.map(|m| m + 1).unwrap_or(0);
    let created = now_iso(conn)?;
    conn.execute(
        "INSERT INTO tagPhotos (tagId, sortOrder, source, width, height, favorite, caption, year, sourceMediaId, phash, attribution, createdAt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, ?10, ?11)",
        params![
            input.tag_id,
            sort,
            input.source,
            input.width,
            input.height,
            input.favorite,
            input.caption.as_str(),
            input.year.as_i64(),
            input.source_media_id,
            input.attribution,
            created
        ],
    )?;
    let id = conn.last_insert_rowid();
    Ok(find_by_id(conn, input.tag_id, id)?.unwrap_or(Value::Null))
}

pub(crate) fn delete_row(conn: &Connection, tag_id: i64, photo_id: i64) -> rusqlite::Result<bool> {
    Ok(conn.execute("DELETE FROM tagPhotos WHERE tagId = ?1 AND id = ?2", [tag_id, photo_id])? > 0)
}

pub(crate) fn set_phash(conn: &Connection, photo_id: i64, phash: &str) -> rusqlite::Result<()> {
    conn.execute("UPDATE tagPhotos SET phash = ?1 WHERE id = ?2", params![phash, photo_id])?;
    Ok(())
}

/// `reorder(tagId, orderedIds)`: listed first, the rest keep their order.
pub fn reorder(conn: &Connection, tag_id: i64, ordered: &[i64]) -> rusqlite::Result<()> {
    let current: Vec<i64> = list_by_tag_id(conn, tag_id)?.iter().filter_map(|r| r["id"].as_i64()).collect();
    let mut seen = std::collections::HashSet::new();
    let mut ids: Vec<i64> = ordered.iter().copied().filter(|id| current.contains(id) && seen.insert(*id)).collect();
    ids.extend(current.into_iter().filter(|id| !seen.contains(id)));
    let tx = conn.unchecked_transaction()?;
    for (sort, id) in ids.iter().enumerate() {
        tx.execute(
            "UPDATE tagPhotos SET sortOrder = ?1 WHERE tagId = ?2 AND id = ?3",
            params![sort as i64, tag_id, id],
        )?;
    }
    tx.commit()
}

// ------------------------------------------------------------------- service

/// The other photo of the tag that looks like the same picture; older photos
/// are hashed on first use.
pub(crate) fn find_duplicate_photo(conn: &Connection, db_path: &str, tag_id: i64, photo_id: i64, hash: &str) -> rusqlite::Result<Option<i64>> {
    for other in list_by_tag_id(conn, tag_id)? {
        let id = other["id"].as_i64().unwrap_or(0);
        if id == photo_id {
            continue;
        }
        let mut other_hash = other["phash"].as_str().filter(|h| !h.is_empty()).map(str::to_string);
        if other_hash.is_none() {
            other_hash = hash_quietly(&tag_photo_file_path(db_path, id));
            if let Some(h) = &other_hash {
                set_phash(conn, id, h)?;
            }
        }
        if other_hash.is_some_and(|h| hamming_distance_hex(hash, &h) <= TAG_PHOTO_DUPLICATE_MAX_DISTANCE) {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// The image bytes of an add request (`url` wins over `image`).
pub enum PhotoSource {
    Url(String),
    Bytes(Vec<u8>),
    Missing,
}

pub fn source_of(body: &Map<String, Value>) -> PhotoSource {
    let url = body.get("url").and_then(Value::as_str).map(str::trim).unwrap_or("");
    if !url.is_empty() {
        return PhotoSource::Url(url.to_string());
    }
    match body.get("image").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        Some(s) => {
            let payload = strip_data_prefix(s);
            PhotoSource::Bytes(decode_base64_forgiving(payload.trim()))
        }
        None => PhotoSource::Missing,
    }
}

/// `value.replace(/^data:[^;,]*;base64,/i, '')`.
fn strip_data_prefix(s: &str) -> &str {
    let lower = s.get(..5).map(|p| p.eq_ignore_ascii_case("data:")).unwrap_or(false);
    if !lower {
        return s;
    }
    let rest = &s[5..];
    let Some(end) = rest.find([';', ',']) else { return s };
    let tail = &rest[end..];
    if tail.len() >= 8 && tail[..8].eq_ignore_ascii_case(";base64,") { &tail[8..] } else { s }
}

pub struct AddInput {
    pub source: Option<String>,
    pub is_url: bool,
    pub caption: Value,
    pub year: Value,
    pub favorite: bool,
    pub source_media_id: Option<i64>,
    pub attribution: Option<String>,
}

/// Reads the bytes for `addTagPhoto` (downloads a URL).
pub async fn read_source(src: PhotoSource) -> Result<Vec<u8>, PhotoError> {
    let buffer = match src {
        PhotoSource::Url(url) => download_remote_image(&url).await.map_err(|e| PhotoError::new(e, 500))?,
        PhotoSource::Bytes(b) => {
            if b.is_empty() {
                return Err(PhotoError::new("The image is empty.", 400));
            }
            b
        }
        PhotoSource::Missing => return Err(PhotoError::new("Provide an image or a URL.", 400)),
    };
    if buffer.len() > MAX_UPLOAD_BYTES {
        return Err(PhotoError::new("The image is too large.", 413));
    }
    Ok(buffer)
}

/// Checks `addTagPhoto` makes before reading the source: tag exists, limit.
pub fn check_can_add(conn: &Connection, tag_id: i64) -> Result<(), PhotoError> {
    if tags::find_by_id(conn, tag_id)?.is_none() {
        return Err(PhotoError::new("Tag not found.", 404));
    }
    if count_by_tag_id(conn, tag_id)? >= TAG_PHOTOS_MAX_PER_TAG {
        let mut e = PhotoError::new(format!("A tag can hold at most {TAG_PHOTOS_MAX_PER_TAG} photos."), 409);
        e.code = Some("limit");
        return Err(e);
    }
    Ok(())
}

/// The rest of `addTagPhoto` once the bytes are in hand.
pub fn add_tag_photo(conn: &Connection, db_path: &str, tag_id: i64, buffer: &[u8], input: &AddInput) -> Result<Value, PhotoError> {
    let (width, height) = metadata_from_bytes(buffer)
        .map(|m| fit_tag_photo_size(m.width as f64, m.height as f64))
        .unwrap_or((0, 0));
    if width == 0 || height == 0 {
        return Err(PhotoError::new("The file is not a readable image.", 400));
    }
    let source = input.source.clone().unwrap_or_else(|| if input.is_url { "url".into() } else { "upload".into() });
    let row = insert(
        conn,
        &Insert {
            tag_id,
            source: &source,
            width,
            height,
            favorite: input.favorite,
            caption: input.caption.clone(),
            year: input.year.clone(),
            source_media_id: input.source_media_id,
            attribution: input.attribution.clone(),
        },
    )?;
    let id = row["id"].as_i64().unwrap_or(0);
    let file = tag_photo_file_path(db_path, id);
    let sizes = json!({ "width": width, "height": height });
    if let Err(e) = process_and_save_image(buffer, &file.to_string_lossy(), Some(&sizes)) {
        delete_row(conn, tag_id, id)?;
        return Err(PhotoError::new(e, 500));
    }
    let Some(hash) = hash_quietly(&file) else { return Ok(row) };
    if let Some(dup) = find_duplicate_photo(conn, db_path, tag_id, id, &hash)? {
        delete_row(conn, tag_id, id)?;
        unlink_quietly(&file);
        let mut e = PhotoError::new("This picture is already one of the photos.", 422);
        e.code = Some("duplicate");
        e.duplicate_of = Some(dup);
        return Err(e);
    }
    set_phash(conn, id, &hash)?;
    let mut row = row;
    row["phash"] = Value::String(hash);
    Ok(row)
}

/// `addTagPhotosFromLibrary(db, tagId, mediaIds)`.
pub fn add_from_library(conn: &Connection, db_path: &str, tag_id: i64, media_ids: &[i64]) -> Result<Value, PhotoError> {
    if tags::find_by_id(conn, tag_id)?.is_none() {
        return Err(PhotoError::new("Tag not found.", 404));
    }
    let mut known: std::collections::HashSet<i64> = {
        let mut stmt = conn.prepare("SELECT sourceMediaId FROM tagPhotos WHERE tagId = ?1 AND sourceMediaId IS NOT NULL")?;
        let ids = stmt.query_map([tag_id], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<_>>()?;
        ids
    };
    let (mut added, mut duplicates, mut skipped, mut limit_reached) = (Vec::new(), 0i64, 0i64, false);
    let mut seen = std::collections::HashSet::new();
    for media_id in media_ids.iter().copied().filter(|id| seen.insert(*id)) {
        if known.contains(&media_id) {
            duplicates += 1;
            continue;
        }
        if count_by_tag_id(conn, tag_id)? >= TAG_PHOTOS_MAX_PER_TAG {
            limit_reached = true;
            break;
        }
        let path: Option<String> = conn
            .query_row(
                "SELECT m.path FROM media m JOIN mediaTypes mt ON mt.id = m.mediaTypeId
                 WHERE m.id = ?1 AND (m.deletedAt IS NULL OR m.deletedAt = '') AND lower(mt.type) = 'image'",
                [media_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten();
        let Some(path) = path.filter(|p| !p.is_empty() && !p.contains("://")) else {
            skipped += 1;
            continue;
        };
        let readable = std::fs::metadata(&path).ok().filter(|m| m.is_file() && m.len() as usize <= MAX_UPLOAD_BYTES);
        let Some(bytes) = readable.and_then(|_| std::fs::read(&path).ok()) else {
            skipped += 1;
            continue;
        };
        let input = AddInput {
            source: Some("library".into()),
            is_url: false,
            caption: Value::Null,
            year: Value::Null,
            favorite: false,
            source_media_id: Some(media_id),
            attribution: None,
        };
        let result = if bytes.is_empty() {
            Err(PhotoError::new("The image is empty.", 400))
        } else {
            check_can_add(conn, tag_id).and_then(|_| add_tag_photo(conn, db_path, tag_id, &bytes, &input))
        };
        match result {
            Ok(photo) => {
                known.insert(media_id);
                added.push(photo);
            }
            Err(e) if e.code == Some("duplicate") => duplicates += 1,
            Err(_) => skipped += 1,
        }
    }
    Ok(json!({ "added": added, "duplicates": duplicates, "skipped": skipped, "limitReached": limit_reached }))
}

/// `updateTagPhoto`: `None` when it is not a photo of this tag.
pub fn update_tag_photo(conn: &Connection, tag_id: i64, photo_id: i64, body: &Map<String, Value>) -> rusqlite::Result<Option<Value>> {
    let mut sets: Vec<&str> = Vec::new();
    let mut binds: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(v) = body.get("favorite") {
        sets.push("favorite = ?");
        binds.push(rusqlite::types::Value::Integer(i64::from(v == &Value::Bool(true))));
    }
    if body.contains_key("caption") {
        sets.push("caption = ?");
        binds.push(match normalize_caption(body.get("caption")) {
            Value::String(s) => rusqlite::types::Value::Text(s),
            _ => rusqlite::types::Value::Null,
        });
    }
    if body.contains_key("year") {
        sets.push("year = ?");
        binds.push(match normalize_year(body.get("year")).as_i64() {
            Some(y) => rusqlite::types::Value::Integer(y),
            None => rusqlite::types::Value::Null,
        });
    }
    if !sets.is_empty() {
        binds.push(rusqlite::types::Value::Integer(tag_id));
        binds.push(rusqlite::types::Value::Integer(photo_id));
        conn.execute(
            &format!("UPDATE tagPhotos SET {} WHERE tagId = ? AND id = ?", sets.join(", ")),
            rusqlite::params_from_iter(binds),
        )?;
    }
    find_by_id(conn, tag_id, photo_id)
}

/// `deleteTagPhoto`: the row, then the file.
pub fn delete_tag_photo(conn: &Connection, db_path: &str, tag_id: i64, photo_id: i64) -> rusqlite::Result<bool> {
    if !delete_row(conn, tag_id, photo_id)? {
        return Ok(false);
    }
    unlink_quietly(&tag_photo_file_path(db_path, photo_id));
    Ok(true)
}

/// `removeTagPhotoFiles(db, tagId)`: unlinks every photo file of a tag. Call
/// before the tag row is removed (the rows cascade).
pub fn remove_tag_photo_files(conn: &Connection, db_path: &str, tag_id: i64) -> usize {
    let Ok(rows) = list_by_tag_id(conn, tag_id) else { return 0 };
    for row in &rows {
        unlink_quietly(&tag_photo_file_path(db_path, row["id"].as_i64().unwrap_or(0)));
    }
    rows.len()
}

/// `copyTagPhotos(db, fromTagId, toTagId)`: rows and files, keeping their
/// order; the copy's image slots point at the copied photos.
pub fn copy_tag_photos(conn: &Connection, db_path: &str, from_tag_id: i64, to_tag_id: i64) -> rusqlite::Result<i64> {
    let mut copied = 0;
    let mut id_map = std::collections::HashMap::new();
    for photo in list_by_tag_id(conn, from_tag_id)? {
        let old_id = photo["id"].as_i64().unwrap_or(0);
        let source = tag_photo_file_path(db_path, old_id);
        if !source.exists() {
            continue;
        }
        let last: Option<i64> =
            conn.query_row("SELECT max(sortOrder) FROM tagPhotos WHERE tagId = ?1", [to_tag_id], |r| r.get(0))?;
        let attribution = match &photo["attribution"] {
            Value::Null => None,
            v => Some(v.to_string()),
        };
        conn.execute(
            "INSERT INTO tagPhotos (tagId, sortOrder, source, width, height, favorite, caption, year, sourceMediaId, phash, attribution, createdAt)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                to_tag_id,
                last.map(|m| m + 1).unwrap_or(0),
                photo["source"].as_str(),
                photo["width"].as_i64(),
                photo["height"].as_i64(),
                photo["favorite"] == Value::Bool(true),
                photo["caption"].as_str(),
                photo["year"].as_i64(),
                photo["sourceMediaId"].as_i64(),
                photo["phash"].as_str(),
                attribution,
                photo["createdAt"].as_str(),
            ],
        )?;
        let new_id = conn.last_insert_rowid();
        if std::fs::copy(&source, tag_photo_file_path(db_path, new_id)).is_ok() {
            id_map.insert(old_id, new_id);
            copied += 1;
        } else {
            delete_row(conn, to_tag_id, new_id)?;
        }
    }
    for info in crate::services::tag_covers::list_slots(conn, from_tag_id)? {
        let photo_id = info.photo_id.and_then(|id| id_map.get(&id).copied());
        crate::services::tag_covers::upsert_slot(conn, to_tag_id, &info.slot, photo_id, info.crop.as_ref())?;
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_and_normalizes() {
        assert_eq!(fit_tag_photo_size(3200.0, 1600.0), (1600, 800));
        assert_eq!(fit_tag_photo_size(800.0, 600.0), (800, 600));
        assert_eq!(fit_tag_photo_size(0.0, 600.0), (0, 0));
        assert_eq!(normalize_caption(Some(&json!("  hi "))), json!("hi"));
        assert_eq!(normalize_caption(Some(&json!("   "))), Value::Null);
        assert_eq!(normalize_year(Some(&json!(1899))), Value::Null);
        assert_eq!(normalize_year(Some(&json!("2019"))), json!(2019));
        assert_eq!(normalize_year(Some(&json!(2019.5))), Value::Null);
        assert_eq!(strip_data_prefix("data:image/png;base64,QUJD"), "QUJD");
        assert_eq!(strip_data_prefix("QUJD"), "QUJD");
    }
}
