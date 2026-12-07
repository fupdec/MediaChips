//! Port of `app/server/slowRequestLog.ts#createSlowRequestLogger`.
//!
//! Time is measured up to the response headers (the handler returning its
//! `Response`), so long downloads and video streams are not reported as slow.
//! Every measured response carries `Server-Timing: app;dur=<ms>`; responses at
//! or over the threshold are logged as
//! `[slow-request] METHOD /route/pattern -> status in N ms`, at most once a
//! second per route. The route pattern (axum `MatchedPath`) is logged, never
//! the URL, so query strings and file paths stay out of the log.
//!
//! `MEDIA_CHIPS_SLOW_REQUEST_MS` overrides the 150 ms threshold; 0 disables.
//! `startEventLoopLagMonitor` has no equivalent: the multi-threaded tokio
//! runtime has no single event loop that a slow handler freezes.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use axum::extract::{MatchedPath, Request};
use axum::http::HeaderValue;
use axum::middleware::Next;
use axum::response::Response;

pub const DEFAULT_SLOW_REQUEST_MS: f64 = 150.0;
const THROTTLE_MS: f64 = 1000.0;
const UNMATCHED_ROUTE: &str = "(unmatched)";

/// `parseThresholdMs(value, fallback)`: blank -> fallback; a finite number
/// `>= 0` -> it; anything else -> fallback.
pub fn parse_threshold_ms(value: Option<&str>, fallback: f64) -> f64 {
    let Some(v) = value else { return fallback };
    let t = v.trim();
    if t.is_empty() {
        return fallback;
    }
    let n = crate::services::filter_items::js_to_number(Some(&serde_json::Value::String(t.to_string())));
    if n.is_finite() && n >= 0.0 {
        n
    } else {
        fallback
    }
}

struct Last {
    at: f64,
    suppressed: u64,
}

/// Per-route throttle (`report`). Returns the line to log, if any.
pub struct Throttle {
    last: HashMap<String, Last>,
}

impl Throttle {
    pub fn new() -> Self {
        Self { last: HashMap::new() }
    }

    pub fn report(&mut self, route: &str, status: u16, elapsed_ms: f64, now_ms: f64) -> Option<String> {
        if let Some(prev) = self.last.get_mut(route) {
            if now_ms - prev.at < THROTTLE_MS {
                prev.suppressed += 1;
                return None;
            }
        }
        let extra = match self.last.get(route) {
            Some(p) if p.suppressed > 0 => format!(" (+{} similar since the last line)", p.suppressed),
            _ => String::new(),
        };
        self.last.insert(route.to_string(), Last { at: now_ms, suppressed: 0 });
        Some(format!("[slow-request] {route} -> {status} in {} ms{extra}", js_round(elapsed_ms)))
    }
}

impl Default for Throttle {
    fn default() -> Self {
        Self::new()
    }
}

/// `Math.round` (half rounds up).
fn js_round(v: f64) -> i64 {
    (v + 0.5).floor() as i64
}

/// `elapsed.toFixed(1)` for the non-negative durations measured here.
pub fn server_timing_value(elapsed_ms: f64) -> String {
    format!("app;dur={elapsed_ms:.1}")
}

fn threshold() -> f64 {
    static T: OnceLock<f64> = OnceLock::new();
    *T.get_or_init(|| {
        parse_threshold_ms(std::env::var("MEDIA_CHIPS_SLOW_REQUEST_MS").ok().as_deref(), DEFAULT_SLOW_REQUEST_MS)
    })
}

fn epoch() -> Instant {
    static E: OnceLock<Instant> = OnceLock::new();
    *E.get_or_init(Instant::now)
}

fn throttle() -> &'static Mutex<Throttle> {
    static T: OnceLock<Mutex<Throttle>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(Throttle::new()))
}

/// `slowRequestLogger` middleware.
pub async fn track(req: Request, next: Next) -> Response {
    let threshold_ms = threshold();
    if threshold_ms <= 0.0 {
        return next.run(req).await;
    }
    let started = Instant::now();
    let route = format!(
        "{} {}",
        req.method(),
        req.extensions().get::<MatchedPath>().map(MatchedPath::as_str).unwrap_or(UNMATCHED_ROUTE)
    );
    let mut res = next.run(req).await;
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    if let Ok(v) = HeaderValue::from_str(&server_timing_value(elapsed_ms)) {
        res.headers_mut().insert("server-timing", v);
    }
    if elapsed_ms >= threshold_ms {
        let now_ms = epoch().elapsed().as_secs_f64() * 1000.0;
        let line = throttle()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .report(&route, res.status().as_u16(), elapsed_ms, now_ms);
        if let Some(line) = line {
            eprintln!("{line}");
        }
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_threshold_follows_node() {
        assert_eq!(parse_threshold_ms(None, 150.0), 150.0);
        assert_eq!(parse_threshold_ms(Some("  "), 150.0), 150.0);
        assert_eq!(parse_threshold_ms(Some("0"), 150.0), 0.0);
        assert_eq!(parse_threshold_ms(Some("250.5"), 150.0), 250.5);
        assert_eq!(parse_threshold_ms(Some("-1"), 150.0), 150.0);
        assert_eq!(parse_threshold_ms(Some("abc"), 150.0), 150.0);
        assert_eq!(parse_threshold_ms(Some("Infinity"), 150.0), 150.0);
    }

    #[test]
    fn throttles_per_route_and_counts_suppressed() {
        let mut t = Throttle::new();
        assert_eq!(
            t.report("GET /api/Media/items", 200, 180.4, 0.0).as_deref(),
            Some("[slow-request] GET /api/Media/items -> 200 in 180 ms")
        );
        assert_eq!(t.report("GET /api/Media/items", 200, 300.0, 500.0), None);
        assert_eq!(t.report("GET /api/Media/items", 200, 300.0, 900.0), None);
        // Another route is not throttled by the first.
        assert!(t.report("POST /api/Tag/items", 500, 151.0, 900.0).is_some());
        assert_eq!(
            t.report("GET /api/Media/items", 404, 200.5, 1000.0).as_deref(),
            Some("[slow-request] GET /api/Media/items -> 404 in 201 ms (+2 similar since the last line)")
        );
    }

    #[test]
    fn server_timing_has_one_decimal() {
        assert_eq!(server_timing_value(12.345), "app;dur=12.3");
        assert_eq!(server_timing_value(0.0), "app;dur=0.0");
    }
}
