//! Port of the TMDB plugin server — `packages/plugin-tmdb/src/server/tmdbApiKey.ts`
//! and `tmdbClient.ts`. These power the `/api/tmdb/*` proxy endpoints: resolve an
//! API key, fetch from `api.themoviedb.org`, and reshape the payloads into the
//! `title` / `person` extras the app consumes.
//!
//! Parity notes / known limits (best-effort port of deferred *network* endpoints,
//! byte-verified for the deterministic code paths only):
//!   * The success paths are byte-verified against the Node oracle by pointing
//!     both runtimes at a local mock HTTP server — Rust via the `TMDB_API_BASE`
//!     env seam, the Node oracle via a patched global `fetch`. The seam defaults
//!     to the real base URL, so production behaviour is unchanged.
//!   * `resolveTmdbApiKey`'s `globalThis.serverConfig.tmdbApiKey` branch has no
//!     standalone equivalent (the Electron-only in-memory config object, a
//!     documented no-op here, same as `services::config_file`); resolution is
//!     therefore db-setting (`tmdbApiKey`) -> `TMDB_API_KEY` env, matching the
//!     oracle whenever `serverConfig` is unset (always, in the standalone build).
//!   * Numbers reshaped out of the TMDB payload are emitted through ryu-js so the
//!     tokens match V8's `Number.prototype.toString`; a TMDB network *failure*
//!     (DNS/socket) yields a reqwest-vs-undici error string that is not compared,
//!     only the controlled non-2xx `TMDB HTTP <status>` branch is.

use rusqlite::Connection;
use serde::Serialize;
use serde_json::value::RawValue;
use serde_json::Value;

use crate::repositories::settings as settings_repo;

const DEFAULT_TMDB_API_BASE: &str = "https://api.themoviedb.org/3";
const TMDB_IMAGE_BASE: &str = "https://image.tmdb.org/t/p/original";

/// `TMDB_API_BASE` read fresh per call (test seam; defaults to the real base).
fn tmdb_api_base() -> String {
    match std::env::var("TMDB_API_BASE") {
        Ok(s) if !s.is_empty() => s,
        _ => DEFAULT_TMDB_API_BASE.to_string(),
    }
}

// ---------------------------------------------------------------------------
// API key resolution (tmdbApiKey.ts)
// ---------------------------------------------------------------------------

/// `resolveTmdbApiKey(db)` — config (no-op standalone) -> db setting -> env.
pub fn resolve_tmdb_api_key(conn: &Connection) -> String {
    // `globalThis.serverConfig?.tmdbApiKey`: always unset in the standalone
    // backend (documented no-op), so this branch contributes nothing.
    let from_db = settings_repo::find_by_option(conn, "tmdbApiKey")
        .ok()
        .and_then(|row| row.get("value").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    let from_db = from_db.trim();
    if !from_db.is_empty() {
        return from_db.to_string();
    }
    std::env::var("TMDB_API_KEY")
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// `isTmdbConfigured(db)`.
pub fn is_tmdb_configured(conn: &Connection) -> bool {
    !resolve_tmdb_api_key(conn).is_empty()
}

// ---------------------------------------------------------------------------
// Small JS-semantics helpers
// ---------------------------------------------------------------------------

/// ECMAScript `Number.prototype.toString` via ryu-js (integers drop the `.0`).
fn ecma_f64(x: f64) -> String {
    let mut buf = ryu_js::Buffer::new();
    buf.format_finite(x).to_string()
}

/// A JSON number token (ryu-js) wrapped as a `RawValue`, serialized verbatim.
fn raw_num(x: f64) -> Box<RawValue> {
    RawValue::from_string(ecma_f64(x)).expect("ryu-js produces a valid JSON number")
}

/// `field` as a number token, mirroring the places the client re-emits a TMDB
/// number directly. `None` when absent / not a number.
fn raw_num_of(v: Option<&Value>) -> Option<Box<RawValue>> {
    v.and_then(Value::as_f64).map(raw_num)
}

/// JS truthiness for a string field: a present, non-empty string (`x || y`).
fn truthy_str(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

/// First truthy string among the candidates, else `fallback`.
fn or_str(cands: &[Option<&Value>], fallback: String) -> String {
    for c in cands {
        if let Some(s) = truthy_str(*c) {
            return s;
        }
    }
    fallback
}

/// `imageUrl(path)`: `null` for a blank path, else `${IMAGE_BASE}${path}`.
fn image_url(v: Option<&Value>) -> Option<String> {
    match truthy_str(v) {
        Some(p) => Some(format!("{TMDB_IMAGE_BASE}{p}")),
        None => None,
    }
}

/// `(arr || []).map(x => x.NAME).filter(Boolean)` for a named sub-field.
fn names_from(arr: Option<&Value>, key: &str) -> Vec<String> {
    match arr {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|e| truthy_str(e.get(key)))
            .collect(),
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Output shapes (serde struct field order == JS object key order)
// ---------------------------------------------------------------------------

#[derive(Serialize)]
pub struct TitleOut {
    pub id: Box<RawValue>,
    #[serde(rename = "mediaType")]
    pub media_type: &'static str,
    pub title: String,
    #[serde(rename = "originalTitle")]
    pub original_title: Option<String>,
    pub overview: Option<String>,
    #[serde(rename = "releaseDate")]
    pub release_date: Option<String>,
    pub runtime: Option<Box<RawValue>>,
    #[serde(rename = "posterUrl")]
    pub poster_url: Option<String>,
    #[serde(rename = "backdropUrl")]
    pub backdrop_url: Option<String>,
    #[serde(rename = "imdbId")]
    pub imdb_id: Option<String>,
    pub studio: Option<String>,
    pub genres: Vec<String>,
    pub cast: Vec<String>,
    pub directors: Vec<String>,
    #[serde(rename = "seasonNumber", skip_serializing_if = "Option::is_none")]
    pub season_number: Option<i64>,
    #[serde(rename = "episodeNumber", skip_serializing_if = "Option::is_none")]
    pub episode_number: Option<i64>,
}

#[derive(Serialize)]
pub struct TitleExtras {
    pub title: String,
    pub release_date: Option<String>,
    pub details: Option<String>,
    pub studio: Option<String>,
    pub cast: Vec<String>,
    pub genres: Vec<String>,
    pub image: Option<String>,
    #[serde(rename = "tmdbId")]
    pub tmdb_id: Box<RawValue>,
    #[serde(rename = "imdbId")]
    pub imdb_id: Option<String>,
    pub directors: Vec<String>,
    #[serde(rename = "mediaType")]
    pub media_type: &'static str,
}

#[derive(Serialize)]
pub struct HitOut {
    pub id: Box<RawValue>,
    #[serde(rename = "mediaType")]
    pub media_type: &'static str,
    pub title: String,
    #[serde(rename = "originalTitle")]
    pub original_title: Option<String>,
    pub overview: Option<String>,
    #[serde(rename = "releaseDate")]
    pub release_date: Option<String>,
    #[serde(rename = "posterUrl")]
    pub poster_url: Option<String>,
    #[serde(rename = "voteAverage")]
    pub vote_average: Option<Box<RawValue>>,
    // Sort key (JS `b.voteAverage || 0`), not serialized.
    #[serde(skip)]
    pub sort_vote: f64,
}

#[derive(Serialize)]
pub struct PersonHitOut {
    pub id: Box<RawValue>,
    pub name: String,
    #[serde(rename = "originalName")]
    pub original_name: Option<String>,
    #[serde(rename = "knownForDepartment")]
    pub known_for_department: Option<String>,
    #[serde(rename = "profileUrl")]
    pub profile_url: Option<String>,
    pub popularity: Option<Box<RawValue>>,
}

#[derive(Serialize)]
pub struct PersonDetailsOut {
    pub id: Box<RawValue>,
    pub name: String,
    #[serde(rename = "alsoKnownAs")]
    pub also_known_as: Vec<String>,
    pub biography: Option<String>,
    pub birthday: Option<String>,
    pub deathday: Option<String>,
    #[serde(rename = "placeOfBirth")]
    pub place_of_birth: Option<String>,
    #[serde(rename = "knownForDepartment")]
    pub known_for_department: Option<String>,
    pub gender: Option<&'static str>,
    #[serde(rename = "profileUrl")]
    pub profile_url: Option<String>,
    #[serde(rename = "imdbId")]
    pub imdb_id: Option<String>,
    pub homepage: Option<String>,
}

#[derive(Serialize)]
pub struct PersonExtras {
    pub name: String,
    pub synonyms: Option<String>,
    pub bio: Option<String>,
    pub birthday: Option<String>,
    pub deathday: Option<String>,
    pub place_of_birth: Option<String>,
    pub known_for: Option<String>,
    pub gender: Option<&'static str>,
    pub image: Option<String>,
    #[serde(rename = "tmdbId")]
    pub tmdb_id: Box<RawValue>,
    #[serde(rename = "imdbId")]
    pub imdb_id: Option<String>,
}

// ---------------------------------------------------------------------------
// Fetch
// ---------------------------------------------------------------------------

/// `tmdbFetch(apiKey, path, params)`: GET `<base><path>?api_key=..&params`,
/// Accept: application/json. Non-2xx -> `Err("TMDB HTTP <status>[: <body 200>]")`.
async fn tmdb_fetch(
    api_key: &str,
    path: &str,
    params: &[(&str, Option<String>)],
) -> Result<Value, String> {
    let base = tmdb_api_base();
    let mut url =
        reqwest::Url::parse(&format!("{base}{path}")).map_err(|e| e.to_string())?;
    {
        let mut qp = url.query_pairs_mut();
        qp.append_pair("api_key", api_key);
        for (k, v) in params {
            // `if (value == null || value === '') continue;`
            match v {
                Some(s) if !s.is_empty() => {
                    qp.append_pair(k, s);
                }
                _ => {}
            }
        }
    }
    let client = reqwest::Client::new();
    let resp = client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        let slice: String = body.chars().take(200).collect();
        if slice.is_empty() {
            return Err(format!("TMDB HTTP {}", status.as_u16()));
        }
        return Err(format!("TMDB HTTP {}: {}", status.as_u16(), slice));
    }
    let text = resp.text().await.map_err(|e| e.to_string())?;
    serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Mapping
// ---------------------------------------------------------------------------

/// `mapCredits` -> (cast, directors).
fn map_credits(credits: Option<&Value>) -> (Vec<String>, Vec<String>) {
    let cast = match credits.and_then(|c| c.get("cast")) {
        Some(Value::Array(a)) => {
            let mut idx: Vec<&Value> = a.iter().collect();
            // `.sort((a,b) => (a.order ?? 999) - (b.order ?? 999))` — stable.
            idx.sort_by(|a, b| {
                let oa = a.get("order").and_then(Value::as_f64).unwrap_or(999.0);
                let ob = b.get("order").and_then(Value::as_f64).unwrap_or(999.0);
                oa.partial_cmp(&ob).unwrap_or(std::cmp::Ordering::Equal)
            });
            idx.iter()
                .filter_map(|p| truthy_str(p.get("name")))
                .take(20)
                .collect()
        }
        _ => Vec::new(),
    };
    let directors = match credits.and_then(|c| c.get("crew")) {
        Some(Value::Array(a)) => a
            .iter()
            .filter(|p| p.get("job").and_then(Value::as_str) == Some("Director"))
            .filter_map(|p| truthy_str(p.get("name")))
            .collect(),
        _ => Vec::new(),
    };
    (cast, directors)
}

/// `mapMovie(movie)`.
fn map_movie(movie: &Value) -> TitleOut {
    let (cast, directors) = map_credits(movie.get("credits"));
    let id = raw_num_of(movie.get("id")).unwrap_or_else(|| raw_num(0.0));
    let id_label = movie.get("id").and_then(Value::as_f64).map(ecma_f64).unwrap_or_default();
    TitleOut {
        id,
        media_type: "movie",
        title: or_str(
            &[movie.get("title"), movie.get("original_title")],
            format!("TMDB {id_label}"),
        ),
        original_title: truthy_str(movie.get("original_title")),
        overview: truthy_str(movie.get("overview")),
        release_date: truthy_str(movie.get("release_date")),
        // `movie.runtime ?? null` (nullish, keeps 0).
        runtime: match movie.get("runtime") {
            Some(v) if v.is_number() => raw_num_of(Some(v)),
            _ => None,
        },
        poster_url: image_url(movie.get("poster_path")),
        backdrop_url: image_url(movie.get("backdrop_path")),
        imdb_id: truthy_str(movie.get("imdb_id")),
        studio: movie
            .get("production_companies")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|c| truthy_str(c.get("name"))),
        genres: names_from(movie.get("genres"), "name"),
        cast,
        directors,
        season_number: None,
        episode_number: None,
    }
}

/// `mapTv(show)` (base; episode overlay applied by the caller).
fn map_tv(show: &Value) -> TitleOut {
    let (cast, directors) = map_credits(show.get("credits"));
    let id = raw_num_of(show.get("id")).unwrap_or_else(|| raw_num(0.0));
    let id_label = show.get("id").and_then(Value::as_f64).map(ecma_f64).unwrap_or_default();
    let studio = show
        .get("networks")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|c| truthy_str(c.get("name")))
        .or_else(|| {
            show.get("production_companies")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                .and_then(|c| truthy_str(c.get("name")))
        });
    TitleOut {
        id,
        media_type: "tv",
        title: or_str(
            &[show.get("name"), show.get("original_name")],
            format!("TMDB {id_label}"),
        ),
        original_title: truthy_str(show.get("original_name")),
        overview: truthy_str(show.get("overview")),
        release_date: truthy_str(show.get("first_air_date")),
        // `show.episode_run_time?.[0] ?? null`.
        runtime: match show
            .get("episode_run_time")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
        {
            Some(v) if v.is_number() => raw_num_of(Some(v)),
            _ => None,
        },
        poster_url: image_url(show.get("poster_path")),
        backdrop_url: image_url(show.get("backdrop_path")),
        imdb_id: show
            .get("external_ids")
            .and_then(|e| truthy_str(e.get("imdb_id"))),
        studio,
        genres: names_from(show.get("genres"), "name"),
        cast,
        directors,
        season_number: None,
        episode_number: None,
    }
}

/// `mapHit(item, mediaType)`.
fn map_hit(item: &Value, media_type: &'static str) -> HitOut {
    let id = raw_num_of(item.get("id")).unwrap_or_else(|| raw_num(0.0));
    let id_label = item.get("id").and_then(Value::as_f64).map(ecma_f64).unwrap_or_default();
    let vote = match item.get("vote_average") {
        Some(v) if v.is_number() => (raw_num_of(Some(v)), v.as_f64().unwrap_or(0.0)),
        _ => (None, 0.0),
    };
    HitOut {
        id,
        media_type,
        title: or_str(
            &[
                item.get("title"),
                item.get("name"),
                item.get("original_title"),
                item.get("original_name"),
            ],
            format!("TMDB {id_label}"),
        ),
        original_title: truthy_str(item.get("original_title"))
            .or_else(|| truthy_str(item.get("original_name"))),
        overview: truthy_str(item.get("overview")),
        release_date: truthy_str(item.get("release_date"))
            .or_else(|| truthy_str(item.get("first_air_date"))),
        poster_url: image_url(item.get("poster_path")),
        vote_average: vote.0,
        sort_vote: vote.1,
    }
}

/// `mapPersonHit(item)`.
fn map_person_hit(item: &Value) -> PersonHitOut {
    let id = raw_num_of(item.get("id")).unwrap_or_else(|| raw_num(0.0));
    let id_label = item.get("id").and_then(Value::as_f64).map(ecma_f64).unwrap_or_default();
    PersonHitOut {
        id,
        name: or_str(
            &[item.get("name"), item.get("original_name")],
            format!("Person {id_label}"),
        ),
        original_name: truthy_str(item.get("original_name")),
        known_for_department: truthy_str(item.get("known_for_department")),
        profile_url: image_url(item.get("profile_path")),
        // `item.popularity ?? null`.
        popularity: match item.get("popularity") {
            Some(v) if v.is_number() => raw_num_of(Some(v)),
            _ => None,
        },
    }
}

/// `TMDB_GENDER_LABEL` / `mapPersonGender`.
fn map_person_gender(v: Option<&Value>) -> Option<&'static str> {
    match v.and_then(Value::as_i64) {
        None | Some(0) => None,
        Some(1) => Some("Female"),
        Some(2) => Some("Male"),
        Some(3) => Some("Non-binary"),
        _ => None,
    }
}

/// `mapPersonDetails(person)`.
fn map_person_details(person: &Value) -> PersonDetailsOut {
    let id = raw_num_of(person.get("id")).unwrap_or_else(|| raw_num(0.0));
    let id_label = person.get("id").and_then(Value::as_f64).map(ecma_f64).unwrap_or_default();
    // `(also_known_as || []).map(x => String(x).trim()).filter(Boolean)`.
    let also_known_as = match person.get("also_known_as") {
        Some(Value::Array(a)) => a
            .iter()
            .map(js_string_trim)
            .filter(|s| !s.is_empty())
            .collect(),
        _ => Vec::new(),
    };
    PersonDetailsOut {
        id,
        name: or_str(&[person.get("name")], format!("Person {id_label}")),
        also_known_as,
        // `person.biography?.trim() || null`.
        biography: match person.get("biography") {
            Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
            _ => None,
        },
        birthday: truthy_str(person.get("birthday")),
        deathday: truthy_str(person.get("deathday")),
        place_of_birth: truthy_str(person.get("place_of_birth")),
        known_for_department: truthy_str(person.get("known_for_department")),
        gender: map_person_gender(person.get("gender")),
        profile_url: image_url(person.get("profile_path")),
        imdb_id: person
            .get("external_ids")
            .and_then(|e| truthy_str(e.get("imdb_id"))),
        homepage: truthy_str(person.get("homepage")),
    }
}

/// JS `String(x).trim()` for the `also_known_as` members (strings here).
fn js_string_trim(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".to_string(),
        other => other.to_string(),
    }
}

/// `titleToExtras(title)` from a built `TitleOut`.
pub fn title_to_extras(title: &TitleOut) -> TitleExtras {
    TitleExtras {
        title: title.title.clone(),
        release_date: title.release_date.clone(),
        details: title.overview.clone(),
        studio: title.studio.clone(),
        cast: title.cast.clone(),
        genres: title.genres.clone(),
        image: title.poster_url.clone(),
        tmdb_id: title.id.clone(),
        imdb_id: title.imdb_id.clone(),
        directors: title.directors.clone(),
        media_type: title.media_type,
    }
}

/// `personToExtras(person)` from a built `PersonDetailsOut`.
pub fn person_to_extras(person: &PersonDetailsOut) -> PersonExtras {
    // `person.alsoKnownAs.join(', ') || null`.
    let joined = person.also_known_as.join(", ");
    PersonExtras {
        name: person.name.clone(),
        synonyms: if joined.is_empty() { None } else { Some(joined) },
        bio: person.biography.clone(),
        birthday: person.birthday.clone(),
        deathday: person.deathday.clone(),
        place_of_birth: person.place_of_birth.clone(),
        known_for: person.known_for_department.clone(),
        gender: person.gender,
        image: person.profile_url.clone(),
        tmdb_id: person.id.clone(),
        imdb_id: person.imdb_id.clone(),
    }
}

// ---------------------------------------------------------------------------
// Client entry points (searchTitles / getMovie / getTv / findByImdbId / ...)
// ---------------------------------------------------------------------------

/// `searchTitles(apiKey, query, { year, limit })`.
pub async fn search_titles(
    api_key: &str,
    query: &str,
    year: Option<String>,
    limit: f64,
) -> Result<Vec<HitOut>, String> {
    // `Math.min(Math.max(Number(limit) || 20, 1), 40)`.
    let base = if limit == 0.0 || limit.is_nan() { 20.0 } else { limit };
    let lim = base.max(1.0).min(40.0) as usize;
    let movies = tmdb_fetch(
        api_key,
        "/search/movie",
        &[
            ("query", Some(query.to_string())),
            ("year", year.clone()),
            ("include_adult", Some("false".to_string())),
        ],
    )
    .await?;
    let shows = tmdb_fetch(
        api_key,
        "/search/tv",
        &[
            ("query", Some(query.to_string())),
            ("first_air_date_year", year),
            ("include_adult", Some("false".to_string())),
        ],
    )
    .await?;
    let mut hits: Vec<HitOut> = Vec::new();
    if let Some(Value::Array(a)) = movies.get("results") {
        for item in a {
            hits.push(map_hit(item, "movie"));
        }
    }
    if let Some(Value::Array(a)) = shows.get("results") {
        for item in a {
            hits.push(map_hit(item, "tv"));
        }
    }
    // `.sort((a,b) => (b.voteAverage || 0) - (a.voteAverage || 0))` — stable.
    hits.sort_by(|a, b| {
        b.sort_vote
            .partial_cmp(&a.sort_vote)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    hits.truncate(lim);
    Ok(hits)
}

/// `getMovie(apiKey, tmdbId)`.
pub async fn get_movie(api_key: &str, tmdb_id: &str) -> Result<TitleOut, String> {
    let movie = tmdb_fetch(
        api_key,
        &format!("/movie/{tmdb_id}"),
        &[("append_to_response", Some("credits".to_string()))],
    )
    .await?;
    Ok(map_movie(&movie))
}

/// `getTv(apiKey, tmdbId, { season, episode })`.
pub async fn get_tv(
    api_key: &str,
    tmdb_id: &str,
    season: Option<i64>,
    episode: Option<i64>,
) -> Result<TitleOut, String> {
    let show = tmdb_fetch(
        api_key,
        &format!("/tv/{tmdb_id}"),
        &[("append_to_response", Some("credits,external_ids".to_string()))],
    )
    .await?;
    let mut base = map_tv(&show);
    let (season, episode) = match (season, episode) {
        (Some(s), Some(e)) => (s, e),
        _ => return Ok(base),
    };
    let se = format!("S{:02}E{:02}", season, episode);
    match tmdb_fetch(
        api_key,
        &format!("/tv/{tmdb_id}/season/{season}/episode/{episode}"),
        &[],
    )
    .await
    {
        Ok(ep) => {
            let guest: Vec<String> = names_from(ep.get("guest_stars"), "name");
            let directors: Vec<String> = match ep.get("crew") {
                Some(Value::Array(a)) => a
                    .iter()
                    .filter(|p| p.get("job").and_then(Value::as_str) == Some("Director"))
                    .filter_map(|p| truthy_str(p.get("name")))
                    .collect(),
                _ => Vec::new(),
            };
            // `episode.name?.trim()`.
            let ep_title = match ep.get("name") {
                Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
                _ => None,
            };
            base.title = match ep_title {
                Some(t) => format!("{} {} — {}", base.title, se, t),
                None => format!("{} {}", base.title, se),
            };
            // `episode.overview || base.overview`.
            if let Some(o) = truthy_str(ep.get("overview")) {
                base.overview = Some(o);
            }
            // `episode.air_date || base.releaseDate`.
            if let Some(d) = truthy_str(ep.get("air_date")) {
                base.release_date = Some(d);
            }
            // `episode.runtime ?? base.runtime`.
            if let Some(v) = ep.get("runtime") {
                if v.is_number() {
                    base.runtime = raw_num_of(Some(v));
                }
            }
            // `imageUrl(episode.still_path) || base.posterUrl`.
            if let Some(p) = image_url(ep.get("still_path")) {
                base.poster_url = Some(p);
            }
            if !guest.is_empty() {
                let mut merged = guest;
                merged.extend(base.cast.iter().cloned());
                merged.truncate(20);
                base.cast = merged;
            }
            if !directors.is_empty() {
                base.directors = directors;
            }
            base.season_number = Some(season);
            base.episode_number = Some(episode);
            Ok(base)
        }
        Err(_) => {
            base.title = format!("{} {}", base.title, se);
            base.season_number = Some(season);
            base.episode_number = Some(episode);
            Ok(base)
        }
    }
}

/// `findByImdbId(apiKey, imdbId)` -> Some(title) | None.
pub async fn find_by_imdb_id(api_key: &str, imdb_id: &str) -> Result<Option<TitleOut>, String> {
    let trimmed = imdb_id.trim();
    let normalized = if trimmed.starts_with("tt") {
        trimmed.to_string()
    } else {
        format!("tt{trimmed}")
    };
    // `encodeURIComponent(normalized)` in the path; reqwest encodes the segment.
    let data = tmdb_fetch(
        api_key,
        &format!("/find/{}", encode_path_segment(&normalized)),
        &[("external_source", Some("imdb_id".to_string()))],
    )
    .await?;
    // `const movieId = data.movie_results?.[0]?.id; if (movieId) ...` — a 0 id is
    // falsy, so it is skipped (unreachable for a real TMDB id).
    if let Some(id) = data
        .get("movie_results")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|m| m.get("id"))
        .and_then(Value::as_f64)
        .filter(|v| *v != 0.0)
    {
        return Ok(Some(get_movie(api_key, &ecma_f64(id)).await?));
    }
    if let Some(id) = data
        .get("tv_results")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|m| m.get("id"))
        .and_then(Value::as_f64)
        .filter(|v| *v != 0.0)
    {
        return Ok(Some(get_tv(api_key, &ecma_f64(id), None, None).await?));
    }
    Ok(None)
}

/// `searchPeople(apiKey, query, { limit })`.
pub async fn search_people(
    api_key: &str,
    query: &str,
    limit: f64,
) -> Result<Vec<PersonHitOut>, String> {
    let data = tmdb_fetch(
        api_key,
        "/search/person",
        &[("query", Some(query.to_string()))],
    )
    .await?;
    // `(results || []).slice(0, limit).map(mapPersonHit)` — JS slice tolerates a
    // float/NaN limit (NaN -> 0). `Number(limit) || 20` upstream removes NaN/0.
    let lim = if limit.is_finite() && limit > 0.0 {
        limit as usize
    } else {
        0
    };
    let out = match data.get("results") {
        Some(Value::Array(a)) => a.iter().take(lim).map(map_person_hit).collect(),
        _ => Vec::new(),
    };
    Ok(out)
}

/// `getPerson(apiKey, id)`.
pub async fn get_person(api_key: &str, id: &str) -> Result<PersonDetailsOut, String> {
    let person = tmdb_fetch(
        api_key,
        &format!("/person/{id}"),
        &[("append_to_response", Some("external_ids".to_string()))],
    )
    .await?;
    Ok(map_person_details(&person))
}

/// `parseSeasonEpisode(text)` -> Some((season, episode)).
pub fn parse_season_episode(text: &str) -> Option<(i64, i64)> {
    // /[Ss](\d{1,2})[Ee](\d{1,3})/
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'S' || bytes[i] == b's' {
            let mut j = i + 1;
            let ds = j;
            while j < bytes.len() && j < ds + 2 && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > ds && j < bytes.len() && (bytes[j] == b'E' || bytes[j] == b'e') {
                let es = j + 1;
                let mut k = es;
                while k < bytes.len() && k < es + 3 && bytes[k].is_ascii_digit() {
                    k += 1;
                }
                if k > es {
                    let season = text[ds..j].parse::<i64>().ok()?;
                    let episode = text[es..k].parse::<i64>().ok()?;
                    return Some((season, episode));
                }
            }
        }
        i += 1;
    }
    None
}

/// Percent-encode one path segment like `encodeURIComponent` for the chars that
/// matter in a TMDB imdb id (alphanumerics pass through unchanged).
fn encode_path_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~'
            | b'*' | b'\'' | b'(' | b')' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
