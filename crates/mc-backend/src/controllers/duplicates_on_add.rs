//! Port of `api/routes/DuplicatesOnAdd.routes.ts`: background duplicate check
//! for newly added cards; the UI polls its events and controls the run.

use axum::extract::Query;
use axum::http::{header, HeaderValue};
use axum::response::Response;
use serde::Deserialize;
use serde_json::Value;

use crate::db;
use crate::http;
use crate::services::duplicates_on_add as worker;

#[derive(Deserialize)]
pub struct EventsQuery {
    pub path: String,
    pub after: Option<String>,
}

#[derive(Deserialize)]
pub struct PathQuery {
    pub path: String,
}

fn no_store(mut res: Response) -> Response {
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

fn with_conn(path: &str, f: impl FnOnce(&rusqlite::Connection) -> Value) -> Response {
    no_store(match db::open_rw(path) {
        Ok(conn) => http::send_ok(&f(&conn)),
        Err(e) => http::send_server_error(e.to_string()),
    })
}

/// `z.coerce.number().int().min(0).catch(0)`.
fn parse_after(raw: Option<&str>) -> i64 {
    let Some(raw) = raw else { return 0 };
    let t = raw.trim();
    let n = if t.is_empty() { 0.0 } else { t.parse::<f64>().unwrap_or(f64::NAN) };
    if n.is_finite() && n.fract() == 0.0 && n >= 0.0 {
        n as i64
    } else {
        0
    }
}

/// GET /api/duplicates-on-add/events
pub async fn events(Query(q): Query<EventsQuery>) -> Response {
    let after = parse_after(q.after.as_deref());
    with_conn(&q.path, |c| worker::events(c, &q.path, after))
}

/// POST /api/duplicates-on-add/pause
pub async fn pause(Query(q): Query<PathQuery>) -> Response {
    with_conn(&q.path, |c| worker::pause(c, &q.path))
}

/// POST /api/duplicates-on-add/resume
pub async fn resume(Query(q): Query<PathQuery>) -> Response {
    with_conn(&q.path, |c| worker::resume(c, &q.path))
}

/// POST /api/duplicates-on-add/skip
pub async fn skip(Query(q): Query<PathQuery>) -> Response {
    with_conn(&q.path, |c| worker::skip(c, &q.path))
}

#[cfg(test)]
mod tests {
    use super::parse_after;

    #[test]
    fn after_falls_back_to_zero() {
        assert_eq!(parse_after(None), 0);
        assert_eq!(parse_after(Some("12")), 12);
        assert_eq!(parse_after(Some("1.5")), 0);
        assert_eq!(parse_after(Some("-3")), 0);
        assert_eq!(parse_after(Some("abc")), 0);
    }
}
