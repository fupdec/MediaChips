//! Port of the v3.2 Home widgets:
//!
//! - `api/services/homeDiscovery.ts`  → `getRediscoverMedia` ("forgotten treasures")
//! - `api/services/homeYearRecap.ts`  → `getYearRecap`
//! - `api/services/homeNavCounts.ts`  → `getHomeNavCounts` (20 s cache)
//! - `getHomeMediaByIds` from `api/services/homeMedia.ts`
//!
//! The recap groups by local time like Node (`'localtime'` in SQLite), and the
//! current year also comes from SQLite's local clock.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rusqlite::types::Value as SqlValue;
use rusqlite::{params_from_iter, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::services::home_media::{
    map_home_item, sql_to_json, MEDIA_HOME_FROM, MEDIA_HOME_SELECT, MEDIA_NOT_IN_TRASH_SQL,
};
use crate::services::mark_items_loader::count_marks_by_types;

const REDISCOVER_MIN_AGE_DAYS: i64 = 30;
const REDISCOVER_IDLE_DAYS: i64 = 90;
const REDISCOVER_MIN_RATING: i64 = 4;
const MONTHS: usize = 12;
const TOP_MEDIA_LIMIT: i64 = 12;
const NAV_COUNTS_TTL: Duration = Duration::from_secs(20);

/// `getHomeMediaByIds(db, ids)`: home cards in the given order, missing ids dropped.
pub(crate) fn get_home_media_by_ids(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<Value>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = vec!["?"; ids.len()].join(",");
    let sql = format!("{MEDIA_HOME_SELECT}\n     {MEDIA_HOME_FROM}\n     WHERE media.id IN ({placeholders})");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params_from_iter(ids.iter()), |row| Ok((row.get::<_, i64>(0)?, map_home_item(row)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let by_id: HashMap<i64, Value> = rows.into_iter().collect();
    Ok(ids.iter().filter_map(|id| by_id.get(id).cloned()).collect())
}

fn query_ids(conn: &Connection, sql: &str, params: &[&dyn rusqlite::ToSql]) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare(sql)?;
    let ids = stmt.query_map(params, |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ids)
}

/// `getRediscoverMedia(db, limit)`.
pub fn get_rediscover_media(conn: &Connection, limit: f64) -> rusqlite::Result<Vec<Value>> {
    let base = if limit.is_nan() || limit == 0.0 { 12.0 } else { limit };
    let safe = base.floor().max(1.0).min(24.0) as i64;
    let sql = format!(
        "SELECT media.id AS id
    FROM media
    WHERE {MEDIA_NOT_IN_TRASH_SQL}
      AND (media.favorite = 1 OR COALESCE(media.rating, 0) >= ?1)
      AND datetime(media.createdAt) < datetime('now', ?2)
      AND (
        media.viewedAt IS NULL
        OR datetime(media.viewedAt) < datetime('now', ?3)
      )
    ORDER BY RANDOM()
    LIMIT ?4"
    );
    let min_age = format!("-{REDISCOVER_MIN_AGE_DAYS} days");
    let idle = format!("-{REDISCOVER_IDLE_DAYS} days");
    let ids = query_ids(conn, &sql, &[&REDISCOVER_MIN_RATING, &min_age, &idle, &safe])?;
    get_home_media_by_ids(conn, &ids)
}

/// JS `Number(value) || 0` over a SQLite scalar.
fn number_or_zero(v: SqlValue) -> Value {
    match v {
        SqlValue::Integer(n) => Value::from(n),
        SqlValue::Real(f) if f.is_finite() && f != 0.0 => sql_to_json(SqlValue::Real(f)),
        SqlValue::Text(s) => match s.trim().parse::<f64>() {
            Ok(f) if f.is_finite() && f != 0.0 => sql_to_json(SqlValue::Real(f)),
            _ => Value::from(0),
        },
        _ => Value::from(0),
    }
}

fn current_local_year(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("SELECT CAST(strftime('%Y', 'now', 'localtime') AS INTEGER)", [], |r| r.get(0))
}

/// `resolveRecapYear(raw)`: a year in [1990, current], else the current year.
pub fn resolve_recap_year(raw: Option<f64>, current: i64) -> i64 {
    let value = raw.unwrap_or(f64::NAN).floor();
    if value.is_finite() && value >= 1990.0 && value <= current as f64 {
        value as i64
    } else {
        current
    }
}

/// `busiestIndex(values)`: index of the first maximum, or None when all are 0.
fn busiest_index(values: &[i64]) -> Option<usize> {
    let mut best = None;
    let mut max = 0;
    for (i, v) in values.iter().enumerate() {
        if *v > max {
            max = *v;
            best = Some(i);
        }
    }
    best
}

fn monthly_counts(conn: &Connection, column: &str, year: &str) -> rusqlite::Result<Vec<i64>> {
    let sql = format!(
        "SELECT strftime('%m', media.{column}, 'localtime') AS month,
      COUNT(*) AS count
    FROM media
    WHERE {MEDIA_NOT_IN_TRASH_SQL}
      AND media.{column} IS NOT NULL
      AND strftime('%Y', media.{column}, 'localtime') = ?1
    GROUP BY month"
    );
    let mut out = vec![0i64; MONTHS];
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([year], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, i64>(1)?)))?;
    for row in rows {
        let (month, count) = row?;
        if let Some(idx) = month.and_then(|m| m.parse::<usize>().ok()).and_then(|m| m.checked_sub(1)) {
            if idx < MONTHS {
                out[idx] = count;
            }
        }
    }
    Ok(out)
}

/// `getYearRecap(db, yearInput)`.
pub fn get_year_recap(conn: &Connection, year_input: Option<f64>) -> rusqlite::Result<Value> {
    let year = resolve_recap_year(year_input, current_local_year(conn)?);
    let year_text = year.to_string();
    let y = year_text.as_str();

    let years_sql = format!(
        "SELECT DISTINCT strftime('%Y', media.createdAt, 'localtime') AS year
    FROM media WHERE {MEDIA_NOT_IN_TRASH_SQL} AND media.createdAt IS NOT NULL
    UNION
    SELECT DISTINCT strftime('%Y', media.viewedAt, 'localtime') AS year
    FROM media WHERE {MEDIA_NOT_IN_TRASH_SQL} AND media.viewedAt IS NOT NULL"
    );
    let mut years: Vec<i64> = {
        let mut stmt = conn.prepare(&years_sql)?;
        let raw = stmt.query_map([], |r| r.get::<_, Option<String>>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        raw.into_iter().flatten().filter_map(|s| s.parse::<i64>().ok()).filter(|y| *y > 1990).collect()
    };
    years.sort_unstable_by(|a, b| b.cmp(a));
    years.dedup();

    let added_by_month = monthly_counts(conn, "createdAt", y)?;
    let opened_by_month = monthly_counts(conn, "viewedAt", y)?;

    let added_bytes: SqlValue = conn.query_row(
        &format!(
            "SELECT COALESCE(SUM(media.filesize), 0) AS bytes
    FROM media
    WHERE {MEDIA_NOT_IN_TRASH_SQL}
      AND strftime('%Y', media.createdAt, 'localtime') = ?1"
        ),
        [y],
        |r| r.get(0),
    )?;
    let opened_seconds: SqlValue = conn.query_row(
        &format!(
            "SELECT COALESCE(SUM(videoMetadata.duration), 0) AS seconds
    FROM media
    JOIN videoMetadata ON videoMetadata.mediaId = media.id
    WHERE {MEDIA_NOT_IN_TRASH_SQL}
      AND strftime('%Y', media.viewedAt, 'localtime') = ?1"
        ),
        [y],
        |r| r.get(0),
    )?;
    let new_tags: i64 = conn.query_row(
        "SELECT COUNT(*) AS count FROM tags
    WHERE (tags.deletedAt IS NULL OR tags.deletedAt = '')
      AND strftime('%Y', tags.createdAt, 'localtime') = ?1",
        [y],
        |r| r.get(0),
    )?;
    let busiest_day: Option<(Option<String>, i64)> = conn
        .query_row(
            &format!(
                "SELECT strftime('%Y-%m-%d', media.viewedAt, 'localtime') AS day,
      COUNT(*) AS count
    FROM media
    WHERE {MEDIA_NOT_IN_TRASH_SQL}
      AND strftime('%Y', media.viewedAt, 'localtime') = ?1
    GROUP BY day
    ORDER BY count DESC, day ASC
    LIMIT 1"
            ),
            [y],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;

    let top_tags: Vec<Value> = {
        let sql = format!(
            "SELECT tags.id AS id, tags.name AS name, tags.color AS color, tags.metaId AS metaId,
      COUNT(DISTINCT media.id) AS count
    FROM media
    JOIN tagsInMedia ON tagsInMedia.mediaId = media.id
    JOIN tags ON tags.id = tagsInMedia.tagId
    WHERE {MEDIA_NOT_IN_TRASH_SQL}
      AND (tags.deletedAt IS NULL OR tags.deletedAt = '')
      AND strftime('%Y', media.viewedAt, 'localtime') = ?1
    GROUP BY tags.id
    ORDER BY count DESC, tags.name ASC
    LIMIT 10"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([y], |r| {
            Ok(json!({
                "id": sql_to_json(r.get::<_, SqlValue>(0)?),
                "name": sql_to_json(r.get::<_, SqlValue>(1)?),
                "color": sql_to_json(r.get::<_, SqlValue>(2)?),
                "metaId": sql_to_json(r.get::<_, SqlValue>(3)?),
                "count": r.get::<_, i64>(4)?,
            }))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    let top_media_ids = query_ids(
        conn,
        &format!(
            "SELECT media.id AS id FROM media
    WHERE {MEDIA_NOT_IN_TRASH_SQL}
      AND strftime('%Y', media.viewedAt, 'localtime') = ?1
    ORDER BY COALESCE(media.views, 0) DESC, COALESCE(media.rating, 0) DESC, media.viewedAt DESC
    LIMIT ?2"
        ),
        &[&y, &TOP_MEDIA_LIMIT],
    )?;
    let top_media = get_home_media_by_ids(conn, &top_media_ids)?;

    let busiest_month = busiest_index(&opened_by_month).map(|i| Value::from(i as i64 + 1)).unwrap_or(Value::Null);
    let busiest_day = match busiest_day {
        Some((day, count)) if count > 0 => json!({ "day": day, "count": count }),
        _ => Value::Null,
    };

    Ok(json!({
        "year": year,
        "years": years,
        "added": added_by_month.iter().sum::<i64>(),
        "addedBytes": number_or_zero(added_bytes),
        "newTags": new_tags,
        "opened": opened_by_month.iter().sum::<i64>(),
        "openedSeconds": number_or_zero(opened_seconds),
        "openedByMonth": opened_by_month,
        "addedByMonth": added_by_month,
        "busiestMonth": busiest_month,
        "busiestDay": busiest_day,
        "topTags": top_tags,
        "topMedia": top_media,
    }))
}

struct NavCache {
    db: String,
    expires: Instant,
    value: Value,
}

static NAV_CACHE: Mutex<Option<NavCache>> = Mutex::new(None);

/// `clearHomeNavCountsCache()`.
pub(crate) fn clear_home_nav_counts_cache() {
    *NAV_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn load_nav_counts(conn: &Connection) -> rusqlite::Result<Value> {
    let by_type: Vec<Value> = {
        let sql = format!(
            "SELECT
      media.mediaTypeId AS mediaTypeId,
      COUNT(*) AS count
    FROM media
    WHERE {MEDIA_NOT_IN_TRASH_SQL}
      AND media.mediaTypeId IS NOT NULL
    GROUP BY media.mediaTypeId"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, SqlValue>(0)?, r.get::<_, i64>(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (type_id, count) = row?;
            let id = match type_id {
                SqlValue::Integer(n) => Some(Value::from(n)),
                SqlValue::Real(f) if f.is_finite() => Some(sql_to_json(SqlValue::Real(f))),
                _ => None,
            };
            if let Some(id) = id {
                out.push(json!({ "mediaTypeId": id, "count": count }));
            }
        }
        out
    };

    let markers = count_marks_by_types(conn, &["favorite", "bookmark"])?;

    let static_playlists: i64 = conn.query_row(
        "SELECT COUNT(*) AS count
    FROM playlists
    WHERE (playlists.deletedAt IS NULL OR playlists.deletedAt = '')",
        [],
        |r| r.get(0),
    )?;

    let video_type_id: Option<i64> = conn
        .query_row("SELECT id FROM mediaTypes WHERE type = 'video' ORDER BY id LIMIT 1", [], |r| r.get(0))
        .optional()?
        .filter(|id: &i64| *id > 0);
    let dynamic_playlists: i64 = match video_type_id {
        Some(id) => conn.query_row(
            "SELECT COUNT(*) AS count
      FROM savedFilters
      WHERE (savedFilters.deletedAt IS NULL OR savedFilters.deletedAt = '')
        AND name IS NOT NULL
        AND mediaTypeId = ?1",
            [id],
            |r| r.get(0),
        )?,
        None => 0,
    };

    Ok(json!({
        "byType": by_type,
        "markers": markers,
        "playlists": static_playlists + dynamic_playlists,
    }))
}

/// `getHomeNavCounts(db)` with the 20 s cache (keyed by library path so a
/// library switch never serves the previous library's counts).
pub fn get_home_nav_counts(conn: &Connection, db_path: &str) -> rusqlite::Result<Value> {
    {
        let guard = NAV_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = guard.as_ref() {
            if c.db == db_path && c.expires > Instant::now() {
                return Ok(c.value.clone());
            }
        }
    }
    let value = load_nav_counts(conn)?;
    let mut guard = NAV_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(NavCache { db: db_path.to_string(), expires: Instant::now() + NAV_COUNTS_TTL, value: value.clone() });
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recap_year_is_clamped_to_known_range() {
        assert_eq!(resolve_recap_year(Some(2024.7), 2026), 2024);
        assert_eq!(resolve_recap_year(Some(1989.0), 2026), 2026);
        assert_eq!(resolve_recap_year(Some(2030.0), 2026), 2026);
        assert_eq!(resolve_recap_year(None, 2026), 2026);
        assert_eq!(resolve_recap_year(Some(f64::NAN), 2026), 2026);
    }

    #[test]
    fn busiest_index_picks_first_max() {
        assert_eq!(busiest_index(&[0, 0, 0]), None);
        assert_eq!(busiest_index(&[1, 3, 3, 2]), Some(1));
    }

    #[test]
    fn number_or_zero_matches_js() {
        assert_eq!(number_or_zero(SqlValue::Integer(5)), json!(5));
        assert_eq!(number_or_zero(SqlValue::Real(12.0)), json!(12));
        assert_eq!(number_or_zero(SqlValue::Real(1.5)), json!(1.5));
        assert_eq!(number_or_zero(SqlValue::Null), json!(0));
    }
}
