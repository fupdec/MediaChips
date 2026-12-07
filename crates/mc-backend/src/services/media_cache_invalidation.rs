//! Port of `api/services/mediaCacheInvalidation.ts`.
//!
//! The Node build keeps several media-derived caches (list totals, grouping,
//! dynamic playlist summaries, inherited folder tags, home similar, db TTL
//! caches, the filter-items worker). The Rust backend recomputes most of those
//! per request; the ones it keeps are the 20 s home nav counts cache and the
//! media list totals cache, so those are what an invalidation clears.

use axum::extract::Request;
use axum::http::Method;
use axum::middleware::Next;
use axum::response::Response;

/// `invalidateMediaDerivedCaches()`.
pub(crate) fn invalidate_media_derived_caches() {
    crate::services::home_recap::clear_home_nav_counts_cache();
    crate::services::media_list_totals_cache::clear_media_list_totals_cache();
}

/// POST endpoints that only read (list, search and lookup bodies too large
/// for a query string). They must not clear the caches, or every page of a
/// library list would throw away the totals it just cached. Lowercase, since
/// routing is case-insensitive.
const READ_ONLY_POSTS: [&str; 14] = [
    "/api/media/items",
    "/api/media/ids",
    "/api/media/basics",
    "/api/media/selection-stats",
    "/api/media/similarbyvisual",
    "/api/tag/items",
    "/api/tag/sortedids",
    "/api/mark/items",
    "/api/home/search",
    "/api/home/search/media",
    "/api/home/search/tags",
    "/api/task/checkfileexists",
    "/api/task/checkfilesexists",
    "/api/task/searchmediabypath",
];

/// Whether a finished request may have changed media-derived data: any
/// successful write under `/api/` that is not a read-only POST. Node
/// invalidates at each mutation site; a spare recount is cheap, a stale count
/// after an edit is what this prevents.
fn invalidates(method: &Method, path: &str, status: u16) -> bool {
    if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
        || !path.starts_with("/api/")
        || !(200..300).contains(&status)
    {
        return false;
    }
    let lower = path.trim_end_matches('/').to_ascii_lowercase();
    !(*method == Method::POST && READ_ONLY_POSTS.contains(&lower.as_str()))
}

/// Middleware: clears the media-derived caches after a successful write.
pub async fn after_write(req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let res = next.run(req).await;
    if invalidates(&method, &path, res.status().as_u16()) {
        invalidate_media_derived_caches();
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_successful_api_writes_invalidate() {
        assert!(invalidates(&Method::POST, "/api/Media/updateRating", 200));
        assert!(invalidates(&Method::DELETE, "/api/Media/5", 204));
        assert!(!invalidates(&Method::GET, "/api/Media", 200));
        assert!(!invalidates(&Method::POST, "/api/Media/x", 400));
        assert!(!invalidates(&Method::POST, "/assets/x", 200));
        assert!(!invalidates(&Method::POST, "/api/Media/items", 200));
        assert!(!invalidates(&Method::POST, "/api/media/IDS/", 200));
        assert!(invalidates(&Method::PUT, "/api/Media/items", 200));
    }
}
