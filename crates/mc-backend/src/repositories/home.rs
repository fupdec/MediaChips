//! Home aggregation services ported from the pure-SQL subset of
//! `api/services/homeExtendedStats.ts`, `api/services/homeCreatedCalendar.ts`
//! and `api/services/homeChartStats.ts`. Each reproduces the Node service's
//! SQL, numeric coercion and response shape against an already-open rusqlite
//! `Connection`.
//!
//! JS-number fidelity: every numeric value the Node services return passes
//! through better-sqlite3 (a JS `number`) and `JSON.stringify`, which drops the
//! fractional part of an integral float (`4.0` -> `4`). `js_num` reproduces
//! that: an integral, in-range `f64` serializes as an integer, a true fraction
//! keeps its shortest round-trip form, and NaN/Infinity become `null` (as
//! `JSON.stringify` yields). `generic_value` applies it to each column SQLite
//! hands back.
//!
//! Time-dependence: `date('now')`, `datetime('now', ...)` and `strftime(...,
//! 'localtime')` read the live clock / OS timezone. The Node and Rust backends
//! run on the same machine at (effectively) the same instant, so the results
//! agree; a wall-clock day/month boundary crossing between the two reads is the
//! only divergence window and is negligible.
//!
//! Deferred (not pure SQL): health / health-lite (filesystem), tag-spotlight
//! (`Math.random`), media / markers / similar (media services) and the global
//! search endpoints (FTS + services).

use std::collections::HashMap;

use rusqlite::types::Value as SqlValue;
use rusqlite::{named_params, Connection, OptionalExtension};
use serde_json::{json, Map, Value};

// ---------------------------------------------------------------------------
// shared numeric helpers
// ---------------------------------------------------------------------------

/// `JSON.stringify` of a JS `number`: an integral value in the safe-integer
/// range serializes without a fractional part; a real fraction keeps its
/// shortest round-trip form; NaN/Infinity serialize as `null`.
fn js_num(f: f64) -> Value {
    if !f.is_finite() {
        return Value::Null;
    }
    const MAX_SAFE: f64 = 9.007_199_254_740_992e15;
    if f.fract() == 0.0 && (-MAX_SAFE..=MAX_SAFE).contains(&f) {
        Value::from(f as i64)
    } else {
        serde_json::Number::from_f64(f)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

/// Map a raw SQLite value to the JSON better-sqlite3 + `JSON.stringify` would
/// produce for it: integers stay integers, reals collapse to integers when
/// integral, text stays text, NULL stays null.
fn generic_value(v: SqlValue) -> Value {
    match v {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(n) => Value::from(n),
        SqlValue::Real(f) => js_num(f),
        SqlValue::Text(s) => Value::String(s),
        SqlValue::Blob(_) => Value::Null,
    }
}

fn count_scalar(conn: &Connection, sql: &str) -> rusqlite::Result<i64> {
    conn.query_row(sql, [], |r| r.get::<_, i64>(0))
}

// ---------------------------------------------------------------------------
// extended-stats  (api/services/homeExtendedStats.ts)
// ---------------------------------------------------------------------------

/// `getHomeExtendedStats(db)`: library totals, per-type breakdown, rating /
/// tag / favorite counts, recent-add counts and the five largest files.
/// `countAll()` is `COUNT(*) FROM media` (trashed rows included); when it is 0
/// the Node service short-circuits to an all-zero object.
pub fn extended_stats(conn: &Connection) -> rusqlite::Result<Value> {
    let total = count_scalar(conn, "SELECT COUNT(*) AS count FROM media")?;

    if total == 0 {
        return Ok(json!({
            "total": 0,
            "byType": [],
            "averageRating": 0,
            "withTags": 0,
            "rated": 0,
            "favorites": 0,
            "addedLast7Days": 0,
            "addedLast30Days": 0,
            "largestFiles": [],
        }));
    }

    let by_type: Vec<Value> = {
        let mut stmt = conn.prepare(
            "SELECT \
               media.mediaTypeId, \
               mediaTypes.name, \
               mediaTypes.icon, \
               mediaTypes.type, \
               COUNT(*) AS count, \
               COALESCE(SUM(media.filesize), 0) AS filesize \
             FROM media \
             INNER JOIN mediaTypes ON media.mediaTypeId = mediaTypes.id \
             GROUP BY media.mediaTypeId, mediaTypes.name, mediaTypes.icon, mediaTypes.type \
             ORDER BY count DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let mut obj = Map::new();
            obj.insert("mediaTypeId".into(), generic_value(row.get::<_, SqlValue>(0)?));
            obj.insert("name".into(), generic_value(row.get::<_, SqlValue>(1)?));
            obj.insert("icon".into(), generic_value(row.get::<_, SqlValue>(2)?));
            obj.insert("type".into(), generic_value(row.get::<_, SqlValue>(3)?));
            obj.insert("count".into(), generic_value(row.get::<_, SqlValue>(4)?));
            obj.insert("filesize".into(), generic_value(row.get::<_, SqlValue>(5)?));
            Ok(Value::Object(obj))
        })?;
        let mut v = Vec::new();
        for r in rows {
            v.push(r?);
        }
        v
    };

    // `Number(ratingRow?.avg || 0)`: AVG(rating) is REAL or NULL; a null/0
    // average collapses to 0, otherwise the average is kept.
    let average_rating = {
        let sv = conn.query_row(
            "SELECT AVG(rating) AS avg FROM media WHERE rating > 0",
            [],
            |r| r.get::<_, SqlValue>(0),
        )?;
        let v = match sv {
            SqlValue::Real(f) => {
                if f == 0.0 {
                    0.0
                } else {
                    f
                }
            }
            SqlValue::Integer(n) => n as f64,
            _ => 0.0,
        };
        js_num(v)
    };

    let with_tags = count_scalar(
        conn,
        "SELECT COUNT(DISTINCT mediaId) AS count FROM tagsInMedia",
    )?;
    let rated = count_scalar(conn, "SELECT COUNT(*) AS count FROM media WHERE rating > 0")?;
    let favorites = count_scalar(conn, "SELECT COUNT(*) AS count FROM media WHERE favorite = 1")?;
    let week = count_scalar(
        conn,
        "SELECT COUNT(*) AS count FROM media WHERE createdAt >= datetime('now', '-7 days')",
    )?;
    let month = count_scalar(
        conn,
        "SELECT COUNT(*) AS count FROM media WHERE createdAt >= datetime('now', '-30 days')",
    )?;

    let largest_files: Vec<Value> = {
        let mut stmt = conn.prepare(
            "SELECT id, name, basename, filesize, mediaTypeId \
             FROM media \
             WHERE filesize > 0 \
             ORDER BY filesize DESC \
             LIMIT 5",
        )?;
        let rows = stmt.query_map([], |row| {
            let mut obj = Map::new();
            obj.insert("id".into(), generic_value(row.get::<_, SqlValue>(0)?));
            obj.insert("name".into(), generic_value(row.get::<_, SqlValue>(1)?));
            obj.insert("basename".into(), generic_value(row.get::<_, SqlValue>(2)?));
            obj.insert("filesize".into(), generic_value(row.get::<_, SqlValue>(3)?));
            obj.insert("mediaTypeId".into(), generic_value(row.get::<_, SqlValue>(4)?));
            Ok(Value::Object(obj))
        })?;
        let mut v = Vec::new();
        for r in rows {
            v.push(r?);
        }
        v
    };

    Ok(json!({
        "total": total,
        "byType": by_type,
        "averageRating": average_rating,
        "withTags": with_tags,
        "rated": rated,
        "favorites": favorites,
        "addedLast7Days": week,
        "addedLast30Days": month,
        "largestFiles": largest_files,
    }))
}

// ---------------------------------------------------------------------------
// created-calendar  (api/services/homeCreatedCalendar.ts + shared/calendarMonth)
// ---------------------------------------------------------------------------

/// `(media.deletedAt IS NULL OR media.deletedAt = '')` — `MEDIA_NOT_IN_TRASH_SQL`.
const MEDIA_NOT_IN_TRASH: &str = "(media.deletedAt IS NULL OR media.deletedAt = '')";
/// `HAS_ADDED_DATE_SQL`.
const HAS_ADDED_DATE: &str = "media.createdAt IS NOT NULL AND TRIM(media.createdAt) != '' AND julianday(media.createdAt) IS NOT NULL";
/// `LOCAL_DAY_SQL`.
const LOCAL_DAY: &str = "strftime('%Y-%m-%d', media.createdAt, 'localtime')";
/// `LOCAL_MONTH_SQL`.
const LOCAL_MONTH: &str = "strftime('%Y-%m', media.createdAt, 'localtime')";

fn trunc_i64(f: f64) -> i64 {
    // Rust saturates out-of-range float -> int casts, which is fine: the year
    // is clamped to [1970, 2100] afterwards.
    f.trunc() as i64
}

/// `clampCalendarMonth`. Inputs reaching here are always finite (the controller
/// substitutes the local "now" for an absent year/month before calling), but
/// the non-finite fallbacks are kept for faithfulness.
fn clamp_calendar_month(year: f64, month: f64, now_y: i64, now_m: i64) -> (i64, i64) {
    let mut y = if year.is_finite() {
        trunc_i64(year)
    } else {
        now_y
    };
    let mut m = if month.is_finite() {
        trunc_i64(month)
    } else {
        now_m
    };
    if m < 1 {
        y -= 1;
        m = 12;
    } else if m > 12 {
        y += 1;
        m = 1;
    }
    if y < 1970 {
        y = 1970;
    }
    if y > 2100 {
        y = 2100;
    }
    (y, m)
}

/// `monthBounds` — inclusive start / exclusive end `YYYY-MM-01` for `(y, m)`
/// (already clamped).
fn month_bounds(y: i64, m: i64) -> (String, String) {
    let start = format!("{}-{:02}-01", y, m);
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    let end = format!("{}-{:02}-01", ny, nm);
    (start, end)
}

fn local_now_ym(conn: &Connection) -> rusqlite::Result<(i64, i64)> {
    conn.query_row(
        "SELECT CAST(strftime('%Y', 'now', 'localtime') AS INTEGER), \
                CAST(strftime('%m', 'now', 'localtime') AS INTEGER)",
        [],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
    )
}

fn is_ymd(s: &str) -> bool {
    let b = s.as_bytes();
    s.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b[0..4].iter().all(u8::is_ascii_digit)
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[8..10].iter().all(u8::is_ascii_digit)
}

fn is_ym(s: &str) -> bool {
    let b = s.as_bytes();
    s.len() == 7
        && b[4] == b'-'
        && b[0..4].iter().all(u8::is_ascii_digit)
        && b[5..7].iter().all(u8::is_ascii_digit)
}

/// `getCreatedCalendarMonth(db, year, month)`. `year_in` / `month_in` are the
/// controller's coerced query values (`None` = absent, filled with local now).
pub fn created_calendar(
    conn: &Connection,
    year_in: Option<f64>,
    month_in: Option<f64>,
) -> rusqlite::Result<Value> {
    let (now_y, now_m) = local_now_ym(conn)?;
    let year = year_in.unwrap_or(now_y as f64);
    let month = month_in.unwrap_or(now_m as f64);
    let (y, m) = clamp_calendar_month(year, month, now_y, now_m);
    let (start, end) = month_bounds(y, m);

    let day_sql = format!(
        "SELECT {LOCAL_DAY} AS day, COUNT(*) AS count \
         FROM media \
         WHERE {MEDIA_NOT_IN_TRASH} \
           AND {HAS_ADDED_DATE} \
           AND {LOCAL_DAY} >= :start \
           AND {LOCAL_DAY} < :end \
         GROUP BY day \
         ORDER BY day ASC"
    );

    let mut days: Vec<Value> = Vec::new();
    let mut total_in_month: i64 = 0;
    {
        let mut stmt = conn.prepare(&day_sql)?;
        let rows = stmt.query_map(named_params! { ":start": start, ":end": end }, |row| {
            let day: Option<String> = row.get(0)?;
            let count: i64 = row.get(1)?;
            Ok((day.unwrap_or_default(), count))
        })?;
        for r in rows {
            let (day, count) = r?;
            if is_ymd(&day) && count > 0 {
                total_in_month += count;
                let mut o = Map::new();
                o.insert("day".into(), Value::String(day));
                o.insert("count".into(), Value::from(count));
                days.push(Value::Object(o));
            }
        }
    }

    let totals_sql = format!(
        "SELECT \
           SUM(CASE WHEN {HAS_ADDED_DATE} THEN 1 ELSE 0 END) AS withDate, \
           SUM(CASE WHEN NOT ({HAS_ADDED_DATE}) THEN 1 ELSE 0 END) AS missingDate \
         FROM media \
         WHERE {MEDIA_NOT_IN_TRASH}"
    );
    let (with_date, missing_date): (i64, i64) = conn.query_row(&totals_sql, [], |r| {
        Ok((
            r.get::<_, Option<i64>>(0)?.unwrap_or(0),
            r.get::<_, Option<i64>>(1)?.unwrap_or(0),
        ))
    })?;

    let latest_sql = format!(
        "SELECT {LOCAL_MONTH} AS ym \
         FROM media \
         WHERE {MEDIA_NOT_IN_TRASH} \
           AND {HAS_ADDED_DATE} \
         ORDER BY {LOCAL_MONTH} DESC \
         LIMIT 1"
    );
    let latest: Option<String> = conn
        .query_row(&latest_sql, [], |r| r.get::<_, Option<String>>(0))
        .optional()?
        .flatten();
    let latest_key = match latest {
        Some(ym) if is_ym(&ym) => Value::String(ym),
        _ => Value::Null,
    };

    Ok(json!({
        "year": y,
        "month": m,
        "days": days,
        "totalInMonth": total_in_month,
        "totalWithDate": with_date,
        "totalMissingDate": missing_date,
        "latestMonthKey": latest_key,
    }))
}

// ---------------------------------------------------------------------------
// chart-stats  (api/services/homeChartStats.ts)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Gran {
    Day,
    Week,
    Month,
}

impl Gran {
    fn as_str(self) -> &'static str {
        match self {
            Gran::Day => "day",
            Gran::Week => "week",
            Gran::Month => "month",
        }
    }
}

fn granularity_for_span_days(span: i64) -> Gran {
    if span <= 30 {
        Gran::Day
    } else if span <= 90 {
        Gran::Week
    } else {
        Gran::Month
    }
}

fn granularity_for_period(period: i64, span: Option<i64>) -> Gran {
    if period == 0 {
        granularity_for_span_days(span.unwrap_or(365))
    } else if period <= 30 {
        Gran::Day
    } else if period == 90 {
        Gran::Week
    } else {
        Gran::Month
    }
}

// --- UTC civil-date arithmetic (Howard Hinnant's algorithms) ---

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn parse_ymd(s: &str) -> Option<(i64, i64, i64)> {
    if !is_ymd(s) {
        return None;
    }
    let y = s.get(0..4)?.parse::<i64>().ok()?;
    let m = s.get(5..7)?.parse::<i64>().ok()?;
    let d = s.get(8..10)?.parse::<i64>().ok()?;
    Some((y, m, d))
}

fn format_ymd(y: i64, m: i64, d: i64) -> String {
    format!("{:04}-{:02}-{:02}", y, m, d)
}

/// `shiftDate` — UTC day arithmetic on an ISO day string.
fn shift_date(iso: &str, delta: i64) -> String {
    match parse_ymd(iso) {
        Some((y, m, d)) => {
            let (ny, nm, nd) = civil_from_days(days_from_civil(y, m, d) + delta);
            format_ymd(ny, nm, nd)
        }
        None => iso.to_string(),
    }
}

/// `daysBetween` — inclusive day span; 1 when unparseable or inverted.
fn days_between(start: &str, end: &str) -> i64 {
    match (parse_ymd(start), parse_ymd(end)) {
        (Some((ay, am, ad)), Some((by, bm, bd))) => {
            let a = days_from_civil(ay, am, ad);
            let b = days_from_civil(by, bm, bd);
            if b < a {
                1
            } else {
                (b - a) + 1
            }
        }
        _ => 1,
    }
}

/// `weekStartUtc` — Monday of the ISO day's week (JS `getUTCDay`: Sun=0..Sat=6).
///
/// Node builds `new Date(`${isoDay}T00:00:00.000Z`)` and calls `toISOString()`
/// on it. When `isoDay` is not a valid date string that `Date` is invalid and
/// `toISOString()` throws `RangeError: Invalid time value`. We reproduce that by
/// returning `None` for an unparseable day; `bucket_key` turns it into the same
/// error (see `fill_bucket_series`).
fn week_start_utc(iso: &str) -> Option<String> {
    let (y, m, d) = parse_ymd(iso)?;
    let days = days_from_civil(y, m, d);
    // 1970-01-01 (day 0) is a Thursday (getUTCDay == 4).
    let weekday = (days + 4).rem_euclid(7);
    let diff = if weekday == 0 { -6 } else { 1 - weekday };
    let (ny, nm, nd) = civil_from_days(days + diff);
    Some(format_ymd(ny, nm, nd))
}

/// `monthStart` — `isoDay.slice(0, 7) + '-01'`. JS `slice` on a shorter string
/// returns the whole string, so e.g. the sentinel `"null"` becomes `"null-01"`,
/// matching Node (a NULL `date(...)` reaches here as the string `"null"`).
fn month_start(iso: &str) -> String {
    let head = &iso[..iso.len().min(7)];
    format!("{head}-01")
}

/// The `RangeError: Invalid time value` Node throws from `toISOString()` on an
/// invalid `Date`. `sendControllerError` sends it as `500 { message }`, so the
/// error's `Display` must be exactly the JS message. `ToSqlConversionFailure`
/// wraps an arbitrary boxed error and displays it verbatim (it is not behind a
/// cargo feature, unlike `ModuleError`), giving `e.to_string()` the exact text.
fn invalid_time_value() -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure("Invalid time value".into())
}

/// `bucketKey`. The `week` arm throws in Node on an unparseable day; we surface
/// that as the same `Invalid time value` error the controller turns into a 500.
fn bucket_key(day: &str, g: Gran) -> rusqlite::Result<String> {
    match g {
        Gran::Week => week_start_utc(day).ok_or_else(invalid_time_value),
        Gran::Month => Ok(month_start(day)),
        Gran::Day => Ok(day.to_string()),
    }
}

fn next_bucket(current: &str, g: Gran) -> String {
    match g {
        Gran::Day => shift_date(current, 1),
        Gran::Week => shift_date(current, 7),
        Gran::Month => {
            let (y, m, _) = parse_ymd(current).unwrap_or((1970, 1, 1));
            let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
            format_ymd(ny, nm, 1)
        }
    }
}

fn build_bucket_axis(
    start: &str,
    end: &str,
    g: Gran,
) -> rusqlite::Result<(Vec<String>, HashMap<String, usize>)> {
    let mut labels: Vec<String> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    // `start` / `end` are always `date('now')`-derived valid days here, so these
    // never error; the fallible signature matches `fill_bucket_series`.
    let mut cursor = bucket_key(start, g)?;
    let last = bucket_key(end, g)?;
    let mut guard = 0;
    while cursor.as_str() <= last.as_str() {
        index.insert(cursor.clone(), labels.len());
        labels.push(cursor.clone());
        cursor = next_bucket(&cursor, g);
        guard += 1;
        if guard > 200_000 {
            break;
        }
    }
    Ok((labels, index))
}

fn fill_bucket_series(
    labels: &[String],
    index: &HashMap<String, usize>,
    rows: Vec<(String, i64)>,
    g: Gran,
) -> rusqlite::Result<Vec<i64>> {
    let mut series = vec![0i64; labels.len()];
    for (day, count) in rows {
        // Node computes `bucketKey(String(row.day), ...)` for every row before
        // the index lookup, so a NULL `date(...)` (the string `"null"` here)
        // throws under `week` granularity even though it indexes to nothing.
        let key = bucket_key(&day, g)?;
        if let Some(&i) = index.get(&key) {
            series[i] += count;
        }
    }
    Ok(series)
}

fn count_by_day(
    conn: &Connection,
    table: &str,
    column: &str,
    since: &str,
    require_non_empty: bool,
) -> rusqlite::Result<Vec<(String, i64)>> {
    let non_empty = if require_non_empty {
        format!("AND {column} IS NOT NULL AND TRIM({column}) != ''")
    } else {
        String::new()
    };
    let sql = format!(
        "SELECT date({column}) AS day, COUNT(*) AS count \
         FROM {table} \
         WHERE {column} >= datetime(?1) \
           {non_empty} \
         GROUP BY date({column})"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([since], |row| {
        let day: Option<String> = row.get(0)?;
        let count: i64 = row.get(1)?;
        // Node reads each row as `String(row.day)`; a SQL NULL `date(...)`
        // becomes the literal `"null"`, which matters under week/month bucketing.
        Ok((day.unwrap_or_else(|| "null".to_string()), count))
    })?;
    let mut v = Vec::new();
    for r in rows {
        v.push(r?);
    }
    Ok(v)
}

fn count_edited_by_day(
    conn: &Connection,
    table: &str,
    since: &str,
) -> rusqlite::Result<Vec<(String, i64)>> {
    let sql = format!(
        "SELECT date(updatedAt) AS day, COUNT(*) AS count \
         FROM {table} \
         WHERE updatedAt >= datetime(?1) \
           AND datetime(updatedAt) > datetime(createdAt) \
         GROUP BY date(updatedAt)"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([since], |row| {
        let day: Option<String> = row.get(0)?;
        let count: i64 = row.get(1)?;
        Ok((day.unwrap_or_else(|| "null".to_string()), count))
    })?;
    let mut v = Vec::new();
    for r in rows {
        v.push(r?);
    }
    Ok(v)
}

fn activity_start(conn: &Connection) -> rusqlite::Result<Option<String>> {
    let day: Option<String> = conn
        .query_row(
            "SELECT MIN(day) AS day FROM ( \
               SELECT date(MIN(createdAt)) AS day \
               FROM media \
               WHERE createdAt IS NOT NULL AND TRIM(createdAt) != '' \
               UNION ALL \
               SELECT date(MIN(createdAt)) AS day \
               FROM tags \
               WHERE createdAt IS NOT NULL AND TRIM(createdAt) != '' \
             )",
            [],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten();
    // `row?.day ? String(row.day) : null` — an empty string is falsy.
    Ok(day.filter(|s| !s.is_empty()))
}

/// `getHomeChartStats(db, periodInput)`. `period` is the already-resolved
/// `ChartPeriod` (one of 7, 30, 90, 365, 0) the controller computed.
///
/// Faithfully-ported Node bug: under `week` granularity a row whose
/// `date(column)` is SQL NULL (e.g. a non-ISO `createdAt`) that still sorts
/// `>= rangeStart` as text reaches `weekStartUtc` and throws
/// `Invalid time value`, so the request returns `500 { message }`. Real data
/// (NOT NULL ISO timestamps) never triggers it; see `bucket_key` /
/// `fill_bucket_series`.
pub fn chart_stats(conn: &Connection, period: i64) -> rusqlite::Result<Value> {
    let media_total = count_scalar(conn, "SELECT COUNT(*) AS count FROM media")?;
    let tags_total = count_scalar(conn, "SELECT COUNT(*) AS count FROM tags")?;

    if media_total == 0 && tags_total == 0 {
        let gran = if period == 0 {
            "month"
        } else {
            granularity_for_period(period, None).as_str()
        };
        return Ok(json!({
            "days": [],
            "period": period,
            "granularity": gran,
            "mediaTotal": media_total,
            "tagsTotal": tags_total,
            "media": { "added": [], "viewed": [], "edited": [] },
            "tags": { "added": [], "viewed": [], "edited": [] },
        }));
    }

    let today: String = conn
        .query_row("SELECT date('now') AS day", [], |r| {
            r.get::<_, Option<String>>(0)
        })?
        .unwrap_or_default();

    let range_start = if period == 0 {
        activity_start(conn)?.unwrap_or_else(|| today.clone())
    } else {
        shift_date(&today, -(period - 1))
    };

    let span_days = days_between(&range_start, &today);
    let gran = granularity_for_period(period, Some(span_days));
    let (labels, index) = build_bucket_axis(&range_start, &today, gran)?;

    // Node fills these in order (media.added first); an `Invalid time value`
    // throw in any of them aborts the whole request. `?` keeps that ordering.
    let media_added =
        fill_bucket_series(&labels, &index, count_by_day(conn, "media", "createdAt", &range_start, false)?, gran)?;
    let media_viewed =
        fill_bucket_series(&labels, &index, count_by_day(conn, "media", "viewedAt", &range_start, true)?, gran)?;
    let media_edited =
        fill_bucket_series(&labels, &index, count_edited_by_day(conn, "media", &range_start)?, gran)?;
    let media = json!({ "added": media_added, "viewed": media_viewed, "edited": media_edited });

    let tags_added =
        fill_bucket_series(&labels, &index, count_by_day(conn, "tags", "createdAt", &range_start, false)?, gran)?;
    let tags_viewed =
        fill_bucket_series(&labels, &index, count_by_day(conn, "tags", "viewedAt", &range_start, true)?, gran)?;
    let tags_edited =
        fill_bucket_series(&labels, &index, count_edited_by_day(conn, "tags", &range_start)?, gran)?;
    let tags = json!({ "added": tags_added, "viewed": tags_viewed, "edited": tags_edited });

    Ok(json!({
        "days": labels,
        "period": period,
        "granularity": gran.as_str(),
        "mediaTotal": media_total,
        "tagsTotal": tags_total,
        "media": media,
        "tags": tags,
    }))
}
