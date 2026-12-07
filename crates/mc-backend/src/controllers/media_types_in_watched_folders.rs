//! MediaTypesInWatchedFolders controller — a faithful port of
//! `api/controllers/MediaTypesInWatchedFolders.controller.ts` and its one route:
//!
//!   GET /api/MediaTypesInWatchedFolders  findAll -> link[] (with relations)
//!
//! Read-only; no validation or write gate.

use axum::extract::Query;
use axum::response::Response;
use serde::Deserialize;

use crate::db;
use crate::http;
use crate::repositories::media_types_in_watched_folders as repo;

#[derive(Deserialize)]
pub struct PathQuery {
    pub path: String,
}

/// GET /api/MediaTypesInWatchedFolders
pub async fn find_all(Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match repo::find_all_with_relations(&conn) {
        Ok(data) => http::send_ok(&data),
        Err(e) => http::send_server_error(e.to_string()),
    }
}
