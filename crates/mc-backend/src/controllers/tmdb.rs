//! TMDB controller — a faithful port of `packages/plugin-tmdb/src/server/
//! Tmdb.controller.ts` and `api/routes/Tmdb.routes.ts`:
//!
//!   GET  /api/tmdb/status                     -> { configured }
//!   POST /api/tmdb/search        (validated)  -> { results } | 400
//!   GET  /api/tmdb/movie/{id}                 -> { movie, extras } | 400
//!   GET  /api/tmdb/title/{mediaType}/{id}     -> { movie, extras } | 400
//!   GET  /api/tmdb/find/imdb/{imdbId}         -> { movie, extras } | 404 | 400
//!   POST /api/tmdb/person/search (validated)  -> { results } | 400
//!   GET  /api/tmdb/person/{id}                -> { person, extras } | 400
//!
//! These routes are auth-gated (they carry `?path=`); the controller re-opens the
//! same library to resolve the API key (db setting `tmdbApiKey` -> env
//! `TMDB_API_KEY`). The outward TMDB calls live in `services::tmdb`, which the
//! parity harness makes deterministic through the `TMDB_API_BASE` seam. Error
//! envelopes use `{ error }` (not `{ message }`), matching the Node controller.

use axum::body::Bytes;
use axum::extract::{Path as AxPath, Query};
use axum::http::StatusCode;
use axum::response::Response;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::db;
use crate::http;
use crate::services::tmdb;
use crate::validation::{self, type_name};

#[derive(Deserialize)]
pub struct ReadQuery {
    pub path: String,
    // Accepted like the Node route, which ignores it too.
    #[allow(dead_code)]
    #[serde(rename = "token")]
    pub _token: Option<String>,
}

#[derive(Deserialize)]
pub struct TitleQuery {
    pub path: String,
    // Accepted like the Node route, which ignores it too.
    #[allow(dead_code)]
    #[serde(rename = "token")]
    pub _token: Option<String>,
    pub season: Option<String>,
    pub episode: Option<String>,
    pub hint: Option<String>,
}

type Issues = Vec<(String, String)>;

/// `res.status(code).json({ error })`.
fn send_error(status: StatusCode, msg: &str) -> Response {
    http::send_json(status, &json!({ "error": msg }))
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// Open the library named by `?path=` and resolve the API key (db setting -> env).
/// An empty key yields the "not configured" 400 the controller sends first.
fn resolve_api_key(path: &str) -> Result<String, Response> {
    let conn = db::open_rw(path).map_err(|e| http::send_server_error(e.to_string()))?;
    let key = tmdb::resolve_tmdb_api_key(&conn);
    if key.is_empty() {
        return Err(send_error(
            StatusCode::BAD_REQUEST,
            "TMDB API key is not configured",
        ));
    }
    Ok(key)
}

/// JS truthiness of a JSON value.
fn value_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `String(value)` for the scalar kinds these fields hold.
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => validation::js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        other => other.to_string(),
    }
}

/// `String(x || '')` — the empty string unless `x` is truthy.
fn js_string_or_empty(v: Option<&Value>) -> String {
    match v {
        Some(x) if value_truthy(x) => js_string(x),
        _ => String::new(),
    }
}

/// `Number(value) || 20` for the request `limit` (string/number/absent).
fn limit_or_default(v: Option<&Value>) -> f64 {
    let n = match v {
        None => f64::NAN,
        Some(Value::Number(num)) => num.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => validation::js_string_to_number(s).unwrap_or(f64::NAN),
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Some(_) => f64::NAN,
    };
    if n.is_nan() || n == 0.0 {
        20.0
    } else {
        n
    }
}

/// `options.year ?? undefined`, then `String(value)` inside `tmdbFetch`
/// (empty-string / null skipped by the fetcher / here). Returns the URL value.
fn year_param(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(validation::js_number_to_string(n.as_f64()?)),
        _ => None,
    }
}

/// `TmdbSearchRequestSchema = z.object({ query: z.string().min(1), year:
/// z.union([string,number]).optional(), limit: z.union([string,number])
/// .optional() }).passthrough()`. Collects zod issues in field order.
fn validate_search(body: &Value) -> Result<(), Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    match obj.get("query") {
        None => issues.push(("query".into(), "Required".into())),
        Some(Value::String(s)) => {
            if s.is_empty() {
                issues.push((
                    "query".into(),
                    "String must contain at least 1 character(s)".into(),
                ));
            }
        }
        Some(other) => issues.push((
            "query".into(),
            format!("Expected string, received {}", type_name(other)),
        )),
    }
    // year / limit: `.optional()` admits only absence; a present value must be a
    // string or number, else an invalid_union issue ("Invalid input").
    for key in ["year", "limit"] {
        if let Some(v) = obj.get(key) {
            if !(v.is_string() || v.is_number()) {
                issues.push((key.into(), "Invalid input".into()));
            }
        }
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

/// `req.query?.season ? Number(req.query.season) : null` — a non-empty query
/// string is coerced, anything else is null.
fn query_number(v: &Option<String>) -> Option<f64> {
    match v.as_deref() {
        Some(s) if !s.is_empty() => Some(validation::js_string_to_number(s).unwrap_or(f64::NAN)),
        _ => None,
    }
}

/// JS `a || b` for the season/episode numbers (a truthy number wins).
fn js_or_num(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match a {
        Some(x) if x != 0.0 && !x.is_nan() => Some(x),
        _ => b,
    }
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// GET /api/tmdb/status
pub async fn status(Query(q): Query<ReadQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    let configured = tmdb::is_tmdb_configured(&conn);
    http::send_json(StatusCode::OK, &json!({ "configured": configured }))
}

/// POST /api/tmdb/search
pub async fn search(Query(q): Query<ReadQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    if let Err(issues) = validate_search(&body) {
        return http::send_validation_error(issues);
    }
    let api_key = match resolve_api_key(&q.path) {
        Ok(k) => k,
        Err(r) => return r,
    };
    let query = js_string_or_empty(body.get("query"));
    let query = query.trim();
    if query.is_empty() {
        return send_error(StatusCode::BAD_REQUEST, "query is required");
    }
    let year = year_param(body.get("year"));
    let limit = limit_or_default(body.get("limit"));
    match tmdb::search_titles(&api_key, query, year, limit).await {
        Ok(results) => {
            #[derive(Serialize)]
            struct R {
                results: Vec<tmdb::HitOut>,
            }
            http::send_ok_raw(serde_json::to_string(&R { results }).unwrap_or_default())
        }
        Err(msg) => send_error(StatusCode::BAD_REQUEST, &msg),
    }
}

/// GET /api/tmdb/movie/{id}
pub async fn movie(Query(q): Query<ReadQuery>, AxPath(id): AxPath<String>) -> Response {
    let api_key = match resolve_api_key(&q.path) {
        Ok(k) => k,
        Err(r) => return r,
    };
    let id = id.trim();
    if id.is_empty() {
        return send_error(StatusCode::BAD_REQUEST, "id is required");
    }
    match tmdb::get_movie(&api_key, id).await {
        Ok(movie) => title_response(movie),
        Err(msg) => send_error(StatusCode::BAD_REQUEST, &msg),
    }
}

/// GET /api/tmdb/title/{mediaType}/{id}
pub async fn title(
    Query(q): Query<TitleQuery>,
    AxPath((media_type, id)): AxPath<(String, String)>,
) -> Response {
    let api_key = match resolve_api_key(&q.path) {
        Ok(k) => k,
        Err(r) => return r,
    };
    let media_type = media_type.trim();
    let id = id.trim();
    if id.is_empty() || (media_type != "movie" && media_type != "tv") {
        return send_error(StatusCode::BAD_REQUEST, "mediaType and id are required");
    }
    if media_type == "movie" {
        return match tmdb::get_movie(&api_key, id).await {
            Ok(movie) => title_response(movie),
            Err(msg) => send_error(StatusCode::BAD_REQUEST, &msg),
        };
    }
    // tv
    let fq_season = query_number(&q.season);
    let fq_episode = query_number(&q.episode);
    let parsed = tmdb::parse_season_episode(q.hint.as_deref().unwrap_or(""));
    let season = js_or_num(fq_season, parsed.map(|(s, _)| s as f64));
    let episode = js_or_num(fq_episode, parsed.map(|(_, e)| e as f64));
    match tmdb::get_tv(
        &api_key,
        id,
        season.map(|f| f as i64),
        episode.map(|f| f as i64),
    )
    .await
    {
        Ok(show) => title_response(show),
        Err(msg) => send_error(StatusCode::BAD_REQUEST, &msg),
    }
}

/// GET /api/tmdb/find/imdb/{imdbId}
pub async fn find_imdb(Query(q): Query<ReadQuery>, AxPath(imdb_id): AxPath<String>) -> Response {
    let api_key = match resolve_api_key(&q.path) {
        Ok(k) => k,
        Err(r) => return r,
    };
    let imdb_id = imdb_id.trim();
    if imdb_id.is_empty() {
        return send_error(StatusCode::BAD_REQUEST, "imdbId is required");
    }
    match tmdb::find_by_imdb_id(&api_key, imdb_id).await {
        Ok(Some(title)) => title_response(title),
        Ok(None) => send_error(
            StatusCode::NOT_FOUND,
            "No TMDB title found for that IMDb id",
        ),
        Err(msg) => send_error(StatusCode::BAD_REQUEST, &msg),
    }
}

/// POST /api/tmdb/person/search
pub async fn search_people(Query(q): Query<ReadQuery>, body: Bytes) -> Response {
    let body = parse_body(&body);
    if let Err(issues) = validate_search(&body) {
        return http::send_validation_error(issues);
    }
    let api_key = match resolve_api_key(&q.path) {
        Ok(k) => k,
        Err(r) => return r,
    };
    let query = js_string_or_empty(body.get("query"));
    let query = query.trim();
    if query.is_empty() {
        return send_error(StatusCode::BAD_REQUEST, "query is required");
    }
    let limit = limit_or_default(body.get("limit"));
    match tmdb::search_people(&api_key, query, limit).await {
        Ok(results) => {
            #[derive(Serialize)]
            struct R {
                results: Vec<tmdb::PersonHitOut>,
            }
            http::send_ok_raw(serde_json::to_string(&R { results }).unwrap_or_default())
        }
        Err(msg) => send_error(StatusCode::BAD_REQUEST, &msg),
    }
}

/// GET /api/tmdb/person/{id}
pub async fn person(Query(q): Query<ReadQuery>, AxPath(id): AxPath<String>) -> Response {
    let api_key = match resolve_api_key(&q.path) {
        Ok(k) => k,
        Err(r) => return r,
    };
    let id = id.trim();
    if id.is_empty() {
        return send_error(StatusCode::BAD_REQUEST, "id is required");
    }
    match tmdb::get_person(&api_key, id).await {
        Ok(person) => {
            let extras = tmdb::person_to_extras(&person);
            #[derive(Serialize)]
            struct R {
                person: tmdb::PersonDetailsOut,
                extras: tmdb::PersonExtras,
            }
            http::send_ok_raw(serde_json::to_string(&R { person, extras }).unwrap_or_default())
        }
        Err(msg) => send_error(StatusCode::BAD_REQUEST, &msg),
    }
}

/// `res.json({ movie, extras: titleToExtras(movie) })`.
fn title_response(movie: tmdb::TitleOut) -> Response {
    let extras = tmdb::title_to_extras(&movie);
    #[derive(Serialize)]
    struct R {
        movie: tmdb::TitleOut,
        extras: tmdb::TitleExtras,
    }
    http::send_ok_raw(serde_json::to_string(&R { movie, extras }).unwrap_or_default())
}
