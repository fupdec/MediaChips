//! Home controller — the pure-SQL (aggregation) subset of
//! `api/controllers/Home.controller.ts` and its routes:
//!
//!   GET /api/home/extended-stats    getExtendedStats   -> library totals
//!   GET /api/home/chart-stats       getChartStats      -> activity time series
//!   GET /api/home/created-calendar  getCreatedCalendar -> per-day add counts
//!   GET /api/home/markers           getMarkers         -> random markers
//!   GET /api/home/media             getMedia           -> dashboard media rails
//!   GET /api/home/tag-spotlight     getTagSpotlight    -> attention-worthy tag
//!   POST /api/home/search           searchGlobalHandler-> { media, tags }
//!   POST /api/home/search/media     searchMedia        -> { items }
//!   POST /api/home/search/tags      searchTags         -> { items }
//!
//!   GET /api/home/health-lite       getHealthLite      -> backfill + upscale hint
//!   GET /api/home/health            getHealth          -> full health dashboard
//!
//! The remaining Home endpoint not ported is similar (media services / CLIP
//! vectors). Every ported endpoint is a pure read, so there is no
//! `confirm=1` write gate. Tag spotlight
//! picks a tag by weighted random; the uniform draw comes from SQLite `random()`
//! (non-deterministic in Node too). The three search endpoints are POST and go
//! through `validateBody(GlobalSearchRequestSchema)` before the service.

use std::collections::HashMap;

use axum::body::Bytes;
use axum::extract::Query;
use axum::response::Response;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::db;
use crate::http;
use crate::repositories::home as repo;
use crate::repositories::marks;
use crate::services::global_search;
use crate::services::home_media;
use crate::services::home_recap;
use crate::services::home_tag_spotlight;
use crate::validation::{coerce_number, js_string_to_number};

#[derive(Deserialize)]
pub struct PathQuery {
    pub path: String,
}

/// GET /api/home/extended-stats
pub async fn extended_stats(Query(q): Query<PathQuery>) -> Response {
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::extended_stats(&conn) {
            Ok(v) => http::send_ok(&v),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/home/health-lite
///
/// `getHealthLite` → `getHomeHealthLite(db)`, a pure read: four COUNT backfill
/// statuses plus the tag-image AI-upscale lite hint (settings flag + a shallow
/// `meta/` scan).
pub async fn health_lite(Query(q): Query<PathQuery>) -> Response {
    match db::open_rw(&q.path) {
        Ok(conn) => match crate::services::home_health::get_home_health_lite(&conn, &q.path) {
            Ok(v) => http::send_ok(&v),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/home/health
///
/// `getHealth` → `getHomeHealth(db)`: duplicate counts, backfill statuses,
/// generated-image / image-thumb inventories, active database size, tag-image
/// AI-upscale status, CLIP backfill status and face detection status, plus the
/// derived `score` and `queue`. Errors → 500 with the controller message.
pub async fn health(Query(q): Query<PathQuery>) -> Response {
    const MSG: &str = "Some error occurred while retrieving home health.";
    match db::open_rw(&q.path) {
        Ok(conn) => match crate::services::home_health::get_home_health(&conn, &q.path) {
            Ok(v) => http::send_ok(&v),
            Err(_) => http::send_server_error(MSG),
        },
        Err(_) => http::send_server_error(MSG),
    }
}

#[derive(Deserialize)]
pub struct ChartQuery {
    pub path: String,
    pub period: Option<String>,
}

/// GET /api/home/chart-stats
///
/// `validateQuery(HomeChartStatsQuerySchema)` =
/// `z.object({ period: z.preprocess(v => v==='all'||v==='ALL' ? 0 : v,
/// z.coerce.number().optional()) }).passthrough()`. So the string `all`/`ALL`
/// becomes `0`, any other value is `Number()`-coerced (`''` → 0, non-numeric →
/// 400), and an absent `period` stays `undefined`. The controller then hands
/// that to `getHomeChartStats(db, periodInput = 30)`, whose `resolveChartPeriod`
/// keeps the value when it is one of {7, 30, 90, 365, 0} and otherwise falls
/// back to 30 (an absent value takes the default-parameter 30).
pub async fn chart_stats(Query(q): Query<ChartQuery>) -> Response {
    let period_input: Option<f64> = match q.period.as_deref() {
        None => None,
        Some("all") | Some("ALL") => Some(0.0),
        Some(s) => match coerce_number(&Value::String(s.to_string())) {
            Some(n) => Some(n.as_f64().unwrap_or(f64::NAN)),
            None => {
                return http::send_query_validation_error(vec![(
                    "period".into(),
                    "Expected number, received nan".into(),
                )])
            }
        },
    };

    // resolveChartPeriod over the default-parameter 30.
    let candidate = period_input.unwrap_or(30.0);
    const CHART_PERIODS: [f64; 5] = [7.0, 30.0, 90.0, 365.0, 0.0];
    let period: i64 = if CHART_PERIODS.contains(&candidate) {
        candidate as i64
    } else {
        30
    };

    match db::open_rw(&q.path) {
        Ok(conn) => match repo::chart_stats(&conn, period) {
            Ok(v) => http::send_ok(&v),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

#[derive(Deserialize)]
pub struct CalendarQuery {
    pub path: String,
    pub year: Option<String>,
    pub month: Option<String>,
}

/// GET /api/home/created-calendar
///
/// `validateQuery(HomeCreatedCalendarQuerySchema)` =
/// `z.object({ year: optionalCoercedNumber, month: optionalCoercedNumber })
/// .passthrough()`, where `optionalCoercedNumber = z.coerce.number().optional()`
/// — issues are collected in declaration order (year, then month). After
/// validation each value is a number or `undefined`; the controller substitutes
/// the local "now" year/month only when the value is absent. An empty-string
/// value is already coerced to `0` here (not absent), so it flows to
/// `clampCalendarMonth` and clamps to 1970 — matching the Node controller.
pub async fn created_calendar(Query(q): Query<CalendarQuery>) -> Response {
    let mut issues: Vec<(String, String)> = Vec::new();
    let year = coerce_opt(q.year.as_deref(), "year", &mut issues);
    let month = coerce_opt(q.month.as_deref(), "month", &mut issues);
    if !issues.is_empty() {
        return http::send_query_validation_error(issues);
    }

    match db::open_rw(&q.path) {
        Ok(conn) => match repo::created_calendar(&conn, year, month) {
            Ok(v) => http::send_ok(&v),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

#[derive(Deserialize)]
pub struct MarkersQuery {
    pub path: String,
    pub limit: Option<String>,
}

/// GET /api/home/markers
///
/// `validateQuery(HomeMarkersQuerySchema)` =
/// `z.object({ limit: z.coerce.number().optional() }).passthrough()`. The
/// controller then runs `parseClampedLimit(req.query.limit, 8, 16)` =
/// `Math.min(Math.max(Number(limit) || 8, 1), 16)` and hands the result to
/// `getRandomMarks(db, limit)`, whose own clamp is
/// `Math.min(Math.max(Number(limit) || 8, 1), 16, total)`. Response: `{ marks }`.
pub async fn markers(Query(q): Query<MarkersQuery>) -> Response {
    let mut issues: Vec<(String, String)> = Vec::new();
    let limit_input = coerce_opt(q.limit.as_deref(), "limit", &mut issues);
    if !issues.is_empty() {
        return http::send_query_validation_error(issues);
    }

    // parseClampedLimit(limit, 8, 16).
    let clamped = parse_clamped_limit(limit_input, 8.0, 16.0);

    match db::open_rw(&q.path) {
        Ok(conn) => match get_random_marks(&conn, clamped) {
            Ok(marks) => http::send_ok(&json!({ "marks": marks })),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// GET /api/home/rediscover — `validateQuery(HomeMarkersQuerySchema)`, then
/// `parseClampedLimit(limit, 12, 24)` -> `getRediscoverMedia` -> `{items}`.
pub async fn rediscover(Query(q): Query<MarkersQuery>) -> Response {
    const MSG: &str = "Some error occurred while retrieving forgotten treasures.";
    let mut issues: Vec<(String, String)> = Vec::new();
    let limit_input = coerce_opt(q.limit.as_deref(), "limit", &mut issues);
    if !issues.is_empty() {
        return http::send_query_validation_error(issues);
    }
    let limit = parse_clamped_limit(limit_input, 12.0, 24.0);
    match db::open_rw(&q.path).and_then(|conn| home_recap::get_rediscover_media(&conn, limit).map_err(Into::into)) {
        Ok(items) => http::send_ok(&json!({ "items": items })),
        Err(e) => {
            eprintln!("{MSG} {e}");
            http::send_server_error(MSG.to_string())
        }
    }
}

#[derive(Deserialize)]
pub struct YearRecapQuery {
    pub path: String,
    pub year: Option<String>,
}

/// GET /api/home/year-recap — `validateQuery(HomeYearRecapQuerySchema)` -> `getYearRecap`.
pub async fn year_recap(Query(q): Query<YearRecapQuery>) -> Response {
    const MSG: &str = "Some error occurred while building the year recap.";
    let mut issues: Vec<(String, String)> = Vec::new();
    let year = coerce_opt(q.year.as_deref(), "year", &mut issues);
    if !issues.is_empty() {
        return http::send_query_validation_error(issues);
    }
    match db::open_rw(&q.path).and_then(|conn| home_recap::get_year_recap(&conn, year).map_err(Into::into)) {
        Ok(v) => http::send_ok(&v),
        Err(e) => {
            eprintln!("{MSG} {e}");
            http::send_server_error(MSG.to_string())
        }
    }
}

/// GET /api/home/nav-counts — `getHomeNavCounts` (20 s cache).
pub async fn nav_counts(Query(q): Query<PathQuery>) -> Response {
    const MSG: &str = "Some error occurred while retrieving nav counts.";
    match db::open_rw(&q.path).and_then(|conn| home_recap::get_home_nav_counts(&conn, &q.path).map_err(Into::into)) {
        Ok(v) => http::send_ok(&v),
        Err(e) => {
            eprintln!("{MSG} {e}");
            http::send_server_error(MSG.to_string())
        }
    }
}

#[derive(Deserialize)]
pub struct SimilarQuery {
    pub path: String,
    pub limit: Option<String>,
    #[serde(rename = "excludeSeedId")]
    pub exclude_seed_id: Option<String>,
}

/// GET /api/home/similar — `validateQuery(HomeMarkersQuerySchema)` (coerced
/// `limit`), then `parseClampedLimit(limit, 12)` (max 24) and
/// `parseOptionalInt(excludeSeedId)` -> `getHomeSimilar`.
pub async fn similar(Query(q): Query<SimilarQuery>) -> Response {
    const MSG: &str = "Some error occurred while retrieving home similar media.";
    let mut issues: Vec<(String, String)> = Vec::new();
    let limit_input = coerce_opt(q.limit.as_deref(), "limit", &mut issues);
    if !issues.is_empty() {
        return http::send_query_validation_error(issues);
    }
    let limit = parse_clamped_limit(limit_input, 12.0, 24.0);
    let exclude = match q.exclude_seed_id.as_deref() {
        None | Some("") => None,
        Some(s) => js_string_to_number(s).filter(|n| n.is_finite()),
    }
    .filter(|n| *n > 0.0);
    let path = q.path.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<String, String> {
        let conn = db::open_rw(&path).map_err(|e| e.to_string())?;
        crate::services::media_hybrid_similarity::get_home_similar(&conn, limit, exclude)
            .map_err(|e| e.to_string())
    })
    .await;
    match res {
        Ok(Ok(raw)) => http::send_ok_raw(raw),
        _ => http::send_server_error(MSG),
    }
}

/// GET /api/home/media
///
/// `validateQuery(HomeMediaQuerySchema)` =
/// `z.object({ continueLimit, favoritesLimit, topViewsLimit, limit:
/// optionalCoercedNumber }).passthrough()`, so those four fields are
/// `Number()`-coerced (issues collected in declaration order) while `inboxLimit`
/// passes through un-coerced. The controller then resolves each rail limit: for
/// the three sections, `req.query.<section>Limit ?? req.query.limit` fed to
/// `parseHomeSectionLimit(., 12)`; for inbox, `parseHomeMediaLimit(inboxLimit,
/// 0, 500)` over the raw string. `getHomeMedia` re-clamps and skips 0-limit
/// rails. Response: `{ continueWatching, favorites, topViews, inbox }`.
pub async fn media(Query(q): Query<HashMap<String, String>>) -> Response {
    let mut issues: Vec<(String, String)> = Vec::new();
    let continue_c = coerce_query_field(&q, "continueLimit", &mut issues);
    let favorites_c = coerce_query_field(&q, "favoritesLimit", &mut issues);
    let top_views_c = coerce_query_field(&q, "topViewsLimit", &mut issues);
    let limit_c = coerce_query_field(&q, "limit", &mut issues);
    if !issues.is_empty() {
        return http::send_query_validation_error(issues);
    }

    // `?? sharedFallback` where sharedFallback = coerced `limit`.
    let continue_input = continue_c.or(limit_c);
    let favorites_input = favorites_c.or(limit_c);
    let top_views_input = top_views_c.or(limit_c);

    let continue_limit = parse_home_section_limit(continue_input, 12.0);
    let favorites_limit = parse_home_section_limit(favorites_input, 12.0);
    let top_views_limit = parse_home_section_limit(top_views_input, 12.0);
    let inbox_limit =
        parse_home_media_limit(q.get("inboxLimit").map(|s| s.as_str()), 0.0, 500.0);

    let path = q.get("path").cloned().unwrap_or_default();
    match db::open_rw(&path) {
        Ok(conn) => match home_media::get_home_media(
            &conn,
            continue_limit,
            favorites_limit,
            top_views_limit,
            inbox_limit,
        ) {
            Ok(v) => http::send_ok(&v),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

#[derive(Deserialize)]
pub struct TagSpotlightQuery {
    pub path: String,
    #[serde(rename = "excludeTagId")]
    pub exclude_tag_id: Option<String>,
}

/// GET /api/home/tag-spotlight
///
/// `validateQuery(HomeTagSpotlightQuerySchema)` =
/// `z.object({ excludeTagId: optionalCoercedNumber }).passthrough()`, so the
/// field is `Number()`-coerced (`''` → `0`, a non-numeric value → 400, absent →
/// `undefined`). The controller then keeps it only when finite and `> 0`, else
/// `null`: an empty string (coerced `0`) and any `<= 0` value mean "no
/// exclusion". The resolved value is a JS number (possibly fractional) bound to
/// the candidate query as a REAL, exactly as Node does.
pub async fn tag_spotlight(Query(q): Query<TagSpotlightQuery>) -> Response {
    let mut issues: Vec<(String, String)> = Vec::new();
    let coerced = coerce_opt(q.exclude_tag_id.as_deref(), "excludeTagId", &mut issues);
    if !issues.is_empty() {
        return http::send_query_validation_error(issues);
    }
    // Number.isFinite(excludeTagId) && excludeTagId > 0 ? excludeTagId : null
    let exclude = coerced.filter(|n| n.is_finite() && *n > 0.0);

    match db::open_rw(&q.path) {
        Ok(conn) => match home_tag_spotlight::get_home_tag_spotlight(&conn, exclude) {
            Ok(v) => http::send_ok(&v),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// One `optionalCoercedNumber` query field read from the raw map: absent → None;
/// a coerced number otherwise; a non-numeric value appends a validation issue
/// (in call order) and yields None.
fn coerce_query_field(
    q: &HashMap<String, String>,
    field: &str,
    issues: &mut Vec<(String, String)>,
) -> Option<f64> {
    match q.get(field) {
        None => None,
        Some(s) => match coerce_number(&Value::String(s.clone())) {
            Some(n) => Some(n.as_f64().unwrap_or(f64::NAN)),
            None => {
                issues.push((field.into(), "Expected number, received nan".into()));
                None
            }
        },
    }
}

/// `parseHomeSectionLimit(value, fallback)` — `value` is the coerced number (or
/// None when both the section field and the shared `limit` are absent): None or
/// a non-finite/negative value → `fallback`; `0` → `0` (rail skipped); otherwise
/// `Math.min(Math.max(Math.floor(n), 1), 24)`.
fn parse_home_section_limit(value: Option<f64>, fallback: f64) -> f64 {
    let n = match value {
        None => return fallback,
        Some(n) => n,
    };
    if !n.is_finite() || n < 0.0 {
        return fallback;
    }
    if n == 0.0 {
        return 0.0;
    }
    n.floor().max(1.0).min(24.0)
}

/// `parseHomeMediaLimit(value, fallbackWhenMissing, max)` over the raw
/// (un-coerced) `inboxLimit`: absent/empty → `fallbackWhenMissing`;
/// `parseOptionalInt` then `<= 0` → `0`; otherwise
/// `Math.min(Math.max(Math.round(parsed), 1), max)`.
fn parse_home_media_limit(raw: Option<&str>, fallback_when_missing: f64, max: f64) -> f64 {
    let s = match raw {
        None => return fallback_when_missing,
        Some(s) if s.is_empty() => return fallback_when_missing,
        Some(s) => s,
    };
    // parseOptionalInt: Number(value); finite ? value : undefined.
    let parsed = js_string_to_number(s).filter(|v| v.is_finite());
    match parsed {
        Some(v) if v > 0.0 => v.round().max(1.0).min(max),
        _ => 0.0,
    }
}

/// `parseClampedLimit(value, fallback, max)` =
/// `Math.min(Math.max(Number(value) || fallback, 1), max)`. `value` is the
/// zod-coerced query number (or `None` when absent → `Number(undefined)` = NaN).
/// JS `|| fallback` replaces a falsy result (0, -0, NaN) with `fallback`.
fn parse_clamped_limit(value: Option<f64>, fallback: f64, max: f64) -> f64 {
    let n = value.unwrap_or(f64::NAN);
    let base = if n == 0.0 || n.is_nan() { fallback } else { n };
    base.max(1.0).min(max)
}

/// `getRandomMarks(db, limit)`: `total = marksRepo.countAll()`; if `!total`
/// return `[]`; `safeLimit = Math.min(Math.max(Number(limit) || 8, 1), 16,
/// total)`; then `marksRepo.findRandomWithRelations(safeLimit)` mapped so each
/// mark with a non-null `media` also gets a `medium` alias
/// (`if (json.media && !json.medium) json.medium = json.media`).
fn get_random_marks(conn: &Connection, limit: f64) -> rusqlite::Result<Value> {
    let total = marks::count_all(conn)?;
    if total == 0 {
        return Ok(Value::Array(Vec::new()));
    }

    // Math.min(Math.max(Number(limit) || 8, 1), 16, total).
    let base = if limit == 0.0 || limit.is_nan() { 8.0 } else { limit };
    let safe = base.max(1.0).min(16.0).min(total as f64);
    // Node hands this value straight to drizzle's `.limit()` → better-sqlite3,
    // which rejects a non-integer LIMIT and bubbles up as a 500. A fractional
    // value is only reachable because the zod schema is `z.coerce.number()`
    // (no integer constraint). Match the status; the driver error string is
    // runtime-specific and not reproduced here.
    if safe.fract() != 0.0 {
        return Err(rusqlite::Error::InvalidParameterName(format!(
            "non-integer LIMIT {safe}"
        )));
    }
    let safe_limit = safe as i64;

    let rows = marks::find_random_with_relations(conn, safe_limit)?;
    let arr = rows.as_array().cloned().unwrap_or_default();
    let out: Vec<Value> = arr
        .into_iter()
        .map(|mark| {
            let mut obj = mark.as_object().cloned().unwrap_or_default();
            // if (json.media && !json.medium) json.medium = json.media
            let media_truthy = obj
                .get("media")
                .map(|m| !m.is_null())
                .unwrap_or(false);
            let medium_falsy = obj
                .get("medium")
                .map(|m| m.is_null())
                .unwrap_or(true);
            if media_truthy && medium_falsy {
                let media_val = obj.get("media").cloned().unwrap_or(Value::Null);
                obj.insert("medium".into(), media_val);
            }
            Value::Object(obj)
        })
        .collect();

    Ok(Value::Array(out))
}

/// `validateBody(schema)` does `schema.safeParse(req.body ?? {})` where
/// `express.json()` yields `{}` for an empty/whitespace body. So an empty body
/// and an explicit JSON `null` both become `{}`; any other JSON value is passed
/// through unchanged (a non-object then fails the schema's root type check).
fn parse_body(body: &Bytes) -> Value {
    if body.is_empty() {
        return Value::Object(Map::new());
    }
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Null) => Value::Object(Map::new()),
        Ok(v) => v,
        Err(_) => Value::Object(Map::new()),
    }
}

/// POST /api/home/search — `searchGlobalHandler` → `{ media, tags }`.
pub async fn search_global(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let parsed = parse_body(&body);
    let validated = match global_search::validate_global_search(&parsed) {
        Ok(obj) => obj,
        Err(issues) => return http::send_validation_error(issues),
    };
    let query = global_search::body_query_string(&validated);
    let deep = matches!(validated.get("deep"), Some(Value::Bool(true)));
    match db::open_rw(&q.path) {
        Ok(conn) => match global_search::search_global(
            &conn,
            &query,
            validated.get("limit"),
            validated.get("tagIds"),
            deep,
        ) {
            Ok(data) => http::send_ok(&data),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/home/search/media — `searchMedia` → `{ items }`.
pub async fn search_media(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let parsed = parse_body(&body);
    let validated = match global_search::validate_global_search(&parsed) {
        Ok(obj) => obj,
        Err(issues) => return http::send_validation_error(issues),
    };
    let query = global_search::body_query_string(&validated);
    match db::open_rw(&q.path) {
        Ok(conn) => match global_search::search_media_items(&conn, &query, validated.get("limit")) {
            Ok(items) => http::send_ok(&json!({ "items": items })),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// POST /api/home/search/tags — `searchTags` → `{ items }`.
pub async fn search_tags(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let parsed = parse_body(&body);
    let validated = match global_search::validate_global_search(&parsed) {
        Ok(obj) => obj,
        Err(issues) => return http::send_validation_error(issues),
    };
    let query = global_search::body_query_string(&validated);
    let meta_id = global_search::resolve_search_tags_metaid(validated.get("metaId"));
    match db::open_rw(&q.path) {
        Ok(conn) => {
            match global_search::search_tags_items(&conn, &query, validated.get("limit"), meta_id) {
                Ok(items) => http::send_ok(&json!({ "items": items })),
                Err(e) => http::send_server_error(e.to_string()),
            }
        }
        Err(e) => http::send_server_error(e.to_string()),
    }
}

/// Reproduce one `optionalCoercedNumber` field: `None` for an absent value, a
/// coerced number otherwise; a non-numeric value appends a validation issue and
/// yields `None` (validation fails before the repo runs).
fn coerce_opt(raw: Option<&str>, field: &str, issues: &mut Vec<(String, String)>) -> Option<f64> {
    match raw {
        None => None,
        Some(s) => match coerce_number(&Value::String(s.to_string())) {
            Some(n) => Some(n.as_f64().unwrap_or(f64::NAN)),
            None => {
                issues.push((field.into(), "Expected number, received nan".into()));
                None
            }
        },
    }
}
