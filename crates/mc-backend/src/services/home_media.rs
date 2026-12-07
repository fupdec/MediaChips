//! Port of `api/services/homeMedia.js` — the Home dashboard media rails
//! (`GET /api/home/media`). Pure SQL over `media` + `videoMetadata` +
//! `imageMetadata`, except the circular-sampling pivot for the favorites rail,
//! which Node derives from `Math.random()`; here it is drawn from SQLite
//! `random()` (the rail is non-deterministic in Node too).
//!
//! Each rail is clamped independently and skipped entirely when its limit is 0.
//! Rows are reshaped by `mapHomeItem` into the exact key order the Node service
//! emits, with empty `tags`/`values` arrays and a stringified `key`. Output is
//! byte-for-byte with the compiled Node (serde_json `preserve_order`;
//! integer-valued SQLite REALs print as JS integers via `js_number_from_f64`).

use rusqlite::params;
use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, Row};
use serde_json::{json, Map, Value};

use crate::services::media_items_loader::js_number_from_f64;

/// `MEDIA_NOT_IN_TRASH_SQL` from `shared/mediaTrash.js` =
/// `notInTrashSql('media')`. Shared with `home_tag_spotlight`.
pub(crate) const MEDIA_NOT_IN_TRASH_SQL: &str =
    "(media.deletedAt IS NULL OR media.deletedAt = '')";

/// `MEDIA_HOME_SELECT` from `homeMedia.js` and its spotlight twin.
/// `homeTagSpotlight`'s own `MEDIA_HOME_SELECT` (no `hasCopies`).
pub(crate) const MEDIA_SAMPLE_SELECT: &str = "SELECT media.id,\n  media.path,\n  media.name,\n  media.basename,\n  media.ext,\n  media.mediaTypeId,\n  media.filesize,\n  media.rating,\n  media.favorite,\n  media.views,\n  media.viewedAt,\n  media.createdAt,\n  videoMetadata.duration,\n  videoMetadata.time,\n  COALESCE(videoMetadata.width, imageMetadata.width) AS width,\n  COALESCE(videoMetadata.height, imageMetadata.height) AS height";
pub(crate) const MEDIA_HOME_SELECT: &str = "SELECT media.id,\n  EXISTS (SELECT 1 FROM verifiedMediaCopies mc WHERE mc.mediaId = media.id) AS hasCopies,\n  media.path,\n  media.name,\n  media.basename,\n  media.ext,\n  media.mediaTypeId,\n  media.filesize,\n  media.rating,\n  media.favorite,\n  media.views,\n  media.viewedAt,\n  media.createdAt,\n  videoMetadata.duration,\n  videoMetadata.time,\n  COALESCE(videoMetadata.width, imageMetadata.width) AS width,\n  COALESCE(videoMetadata.height, imageMetadata.height) AS height";

/// `MEDIA_HOME_FROM` from `homeMedia.js`. Shared with `home_tag_spotlight`.
pub(crate) const MEDIA_HOME_FROM: &str = "FROM media\nLEFT JOIN videoMetadata ON media.id = videoMetadata.mediaId\nLEFT JOIN imageMetadata ON media.id = imageMetadata.mediaId";

/// A single SQLite value rendered as `better-sqlite3` would hand it to
/// `JSON.stringify` (REAL/INTEGER → JS number; an integer-valued REAL loses its
/// `.0`). This projection never selects a BLOB column. Shared with
/// `home_tag_spotlight` for its pass-through row columns.
pub(crate) fn sql_to_json(v: SqlValue) -> Value {
    match v {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(n) => Value::from(n),
        SqlValue::Real(f) => js_number_from_f64(f),
        SqlValue::Text(s) => Value::String(s),
        SqlValue::Blob(_) => Value::Null,
    }
}

/// `mapHomeItem(row)` — reshape a `MEDIA_HOME_SELECT` row into the home card
/// shape, preserving key order and appending empty `tags`/`values` + `key`.
/// Also used by `home_tag_spotlight::load_sample_media` (Node's `mapSampleMedia`
/// produces the identical shape over the identical column projection).
pub(crate) fn map_home_item(row: &Row) -> rusqlite::Result<Value> {
    map_media_card(row, true)
}

/// `mapSampleMedia(row)` from `homeTagSpotlight` over `MEDIA_SAMPLE_SELECT`.
pub(crate) fn map_sample_media(row: &Row) -> rusqlite::Result<Value> {
    map_media_card(row, false)
}

/// `hasCopies` is column 1 and is emitted after `path` as a boolean.
fn map_media_card(row: &Row, with_copies: bool) -> rusqlite::Result<Value> {
    let o = usize::from(with_copies);
    let id: i64 = row.get(0)?;
    let mut m = Map::new();
    m.insert("id".into(), Value::from(id));
    m.insert("path".into(), sql_to_json(row.get::<_, SqlValue>(1 + o)?));
    if with_copies {
        m.insert("hasCopies".into(), Value::Bool(row.get::<_, i64>(1)? != 0));
    }
    m.insert("name".into(), sql_to_json(row.get::<_, SqlValue>(2 + o)?));
    m.insert("basename".into(), sql_to_json(row.get::<_, SqlValue>(3 + o)?));
    m.insert("ext".into(), sql_to_json(row.get::<_, SqlValue>(4 + o)?));
    m.insert("mediaTypeId".into(), sql_to_json(row.get::<_, SqlValue>(5 + o)?));
    m.insert("filesize".into(), sql_to_json(row.get::<_, SqlValue>(6 + o)?));
    m.insert("rating".into(), sql_to_json(row.get::<_, SqlValue>(7 + o)?));
    m.insert("favorite".into(), sql_to_json(row.get::<_, SqlValue>(8 + o)?));
    m.insert("views".into(), sql_to_json(row.get::<_, SqlValue>(9 + o)?));
    m.insert("viewedAt".into(), sql_to_json(row.get::<_, SqlValue>(10 + o)?));
    m.insert("createdAt".into(), sql_to_json(row.get::<_, SqlValue>(11 + o)?));
    m.insert("duration".into(), sql_to_json(row.get::<_, SqlValue>(12 + o)?));
    m.insert("time".into(), sql_to_json(row.get::<_, SqlValue>(13 + o)?));
    m.insert("width".into(), sql_to_json(row.get::<_, SqlValue>(14 + o)?));
    m.insert("height".into(), sql_to_json(row.get::<_, SqlValue>(15 + o)?));
    m.insert("tags".into(), Value::Array(Vec::new()));
    m.insert("values".into(), Value::Array(Vec::new()));
    m.insert("key".into(), Value::String(id.to_string()));
    Ok(Value::Object(m))
}

/// Run one single-`LIMIT` rail query and map every row.
fn fetch_rows(conn: &Connection, sql: &str, limit: i64) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt
        .query_map([limit], map_home_item)?
        .collect::<rusqlite::Result<Vec<Value>>>()?;
    Ok(rows)
}

/// `getContinueWatching(db, limit)`.
pub(crate) fn get_continue_watching(conn: &Connection, limit: i64) -> rusqlite::Result<Value> {
    let sql = format!(
        "{select}\n {from}\n WHERE videoMetadata.time > 0\n   AND media.viewedAt IS NOT NULL\n   AND {trash}\n   AND (\n     videoMetadata.duration IS NULL\n     OR videoMetadata.duration = 0\n     OR videoMetadata.time < videoMetadata.duration * 0.95\n   )\n ORDER BY media.viewedAt DESC\n LIMIT ?1",
        select = MEDIA_HOME_SELECT,
        from = MEDIA_HOME_FROM,
        trash = MEDIA_NOT_IN_TRASH_SQL,
    );
    Ok(Value::Array(fetch_rows(conn, &sql, limit)?))
}

/// `getTopViewedMedia(db, limit)`.
fn get_top_viewed_media(conn: &Connection, limit: i64) -> rusqlite::Result<Value> {
    let sql = format!(
        "{select}\n {from}\n WHERE media.views > 0\n   AND {trash}\n ORDER BY media.views DESC, media.viewedAt DESC\n LIMIT ?1",
        select = MEDIA_HOME_SELECT,
        from = MEDIA_HOME_FROM,
        trash = MEDIA_NOT_IN_TRASH_SQL,
    );
    Ok(Value::Array(fetch_rows(conn, &sql, limit)?))
}

/// `getInboxMedia(db, limit)` — recently added, untagged, unrated.
fn get_inbox_media(conn: &Connection, limit: i64) -> rusqlite::Result<Value> {
    let sql = format!(
        "{select}\n {from}\n WHERE COALESCE(media.rating, 0) <= 0\n   AND {trash}\n   AND NOT EXISTS (\n     SELECT 1 FROM tagsInMedia\n     WHERE tagsInMedia.mediaId = media.id\n   )\n ORDER BY media.createdAt DESC, media.id DESC\n LIMIT ?1",
        select = MEDIA_HOME_SELECT,
        from = MEDIA_HOME_FROM,
        trash = MEDIA_NOT_IN_TRASH_SQL,
    );
    Ok(Value::Array(fetch_rows(conn, &sql, limit)?))
}

/// `chooseFavoriteSamplePivot(minId, maxId, random = Math.random)` — pick an id
/// in `[minId, maxId]` for circular favorite sampling. Node uses `Math.random`;
/// here the uniform offset comes from SQLite `random()` (this rail is
/// non-deterministic in Node too).
fn choose_favorite_sample_pivot(
    conn: &Connection,
    min_id: i64,
    max_id: i64,
) -> rusqlite::Result<i64> {
    if max_id < min_id {
        return Ok(min_id);
    }
    let span = max_id - min_id + 1;
    let offset: i64 = conn.query_row("SELECT abs(random()) % ?1", [span], |r| r.get(0))?;
    Ok(min_id + offset)
}

/// `getFavoriteMedia(db, limit)` — circular window of favorites starting at a
/// random pivot id, wrapping to the front when the tail is short.
fn get_favorite_media(conn: &Connection, limit: i64) -> rusqlite::Result<Value> {
    let bounds_sql = format!(
        "SELECT\n      (SELECT id FROM media WHERE favorite = 1 AND {trash} ORDER BY id ASC LIMIT 1) AS minId,\n      (SELECT id FROM media WHERE favorite = 1 AND {trash} ORDER BY id DESC LIMIT 1) AS maxId",
        trash = MEDIA_NOT_IN_TRASH_SQL,
    );
    let (min_id, max_id): (Option<i64>, Option<i64>) =
        conn.query_row(&bounds_sql, [], |r| {
            Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<i64>>(1)?))
        })?;
    let (min_id, max_id) = match (min_id, max_id) {
        (Some(a), Some(b)) => (a, b),
        _ => return Ok(Value::Array(Vec::new())),
    };

    let pivot = choose_favorite_sample_pivot(conn, min_id, max_id)?;

    let first_sql = format!(
        "{select}\n {from}\n WHERE media.favorite = 1\n   AND {trash}\n   AND media.id >= ?1\n ORDER BY media.id ASC\n LIMIT ?2",
        select = MEDIA_HOME_SELECT,
        from = MEDIA_HOME_FROM,
        trash = MEDIA_NOT_IN_TRASH_SQL,
    );
    let mut first: Vec<Value> = {
        let mut stmt = conn.prepare(&first_sql)?;
        let rows = stmt
            .query_map(params![pivot, limit], map_home_item)?
            .collect::<rusqlite::Result<Vec<Value>>>()?;
        rows
    };

    if first.len() as i64 >= limit {
        return Ok(Value::Array(first));
    }

    let remaining = limit - first.len() as i64;
    let wrap_sql = format!(
        "{select}\n {from}\n WHERE media.favorite = 1\n   AND {trash}\n   AND media.id < ?1\n ORDER BY media.id ASC\n LIMIT ?2",
        select = MEDIA_HOME_SELECT,
        from = MEDIA_HOME_FROM,
        trash = MEDIA_NOT_IN_TRASH_SQL,
    );
    let wrap: Vec<Value> = {
        let mut stmt = conn.prepare(&wrap_sql)?;
        let rows = stmt
            .query_map(params![pivot, remaining], map_home_item)?
            .collect::<rusqlite::Result<Vec<Value>>>()?;
        rows
    };

    first.extend(wrap);
    Ok(Value::Array(first))
}

/// `clampHomeLimit(value, fallback, max)` from `homeMedia.js`:
/// `Number(value)`; non-finite or negative → `fallback`; `0` → `0`; otherwise
/// `Math.min(Math.max(Math.floor(n), 1), max)`.
fn clamp_home_limit(value: f64, fallback: f64, max: f64) -> f64 {
    if !value.is_finite() || value < 0.0 {
        return fallback;
    }
    if value == 0.0 {
        return 0.0;
    }
    value.floor().max(1.0).min(max)
}

/// `getHomeMedia(db, limits)` — the four rails. Each input is already the
/// controller-parsed section limit; `clampHomeLimit` re-clamps (idempotent for
/// in-range integers) and a rail with a final limit of 0 is skipped.
pub fn get_home_media(
    conn: &Connection,
    continue_limit: f64,
    favorites_limit: f64,
    top_views_limit: f64,
    inbox_limit: f64,
) -> rusqlite::Result<Value> {
    let continue_limit = clamp_home_limit(continue_limit, 12.0, 24.0);
    let favorites_limit = clamp_home_limit(favorites_limit, 12.0, 24.0);
    let top_views_limit = clamp_home_limit(top_views_limit, 12.0, 24.0);
    let inbox_limit = clamp_home_limit(inbox_limit, 0.0, 500.0);

    let continue_watching = if continue_limit > 0.0 {
        get_continue_watching(conn, continue_limit as i64)?
    } else {
        Value::Array(Vec::new())
    };
    let favorites = if favorites_limit > 0.0 {
        get_favorite_media(conn, favorites_limit as i64)?
    } else {
        Value::Array(Vec::new())
    };
    let top_views = if top_views_limit > 0.0 {
        get_top_viewed_media(conn, top_views_limit as i64)?
    } else {
        Value::Array(Vec::new())
    };
    let inbox = if inbox_limit > 0.0 {
        get_inbox_media(conn, inbox_limit as i64)?
    } else {
        Value::Array(Vec::new())
    };

    Ok(json!({
        "continueWatching": continue_watching,
        "favorites": favorites,
        "topViews": top_views,
        "inbox": inbox,
    }))
}
