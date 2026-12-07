//! TagsInFilterRow controller — a faithful port of
//! `api/controllers/TagsInFilterRow.controller.ts`, and its single route:
//!
//!   GET /api/TagsInFilterRow   findAll (?rowId) -> rows
//!
//! Validation reproduces TagsInFilterRowQuerySchema ({ rowId: coercedId }).
//! Handler takes `?path=`; read-only, so no `confirm=1` gate.

use axum::extract::Query;
use axum::response::Response;
use serde::Deserialize;
use serde_json::Value;

use crate::controllers::join_common::num_to_i64;
use crate::db;
use crate::http;
use crate::repositories::tags_in_filter_rows as repo;
use crate::validation::coerce_number;

#[derive(Deserialize)]
pub struct FindQuery {
    pub path: String,
    #[serde(rename = "rowId")]
    pub row_id: Option<String>,
}

/// GET /api/TagsInFilterRow (TagsInFilterRowQuerySchema: rowId)
pub async fn find_all(Query(q): Query<FindQuery>) -> Response {
    // Required coerced id: absent (undefined -> NaN) or non-coercible both reject;
    // a present empty string coerces to 0 (JS Number("")), which is valid.
    let row_id = match q
        .row_id
        .as_deref()
        .and_then(|s| coerce_number(&Value::String(s.to_string())))
    {
        Some(n) => num_to_i64(&n),
        None => {
            return http::send_query_validation_error(vec![(
                "rowId".into(),
                "Expected number, received nan".into(),
            )])
        }
    };
    match db::open_rw(&q.path) {
        Ok(conn) => match repo::find_by_row_id(&conn, row_id) {
            Ok(rows) => http::send_ok(&rows),
            Err(e) => http::send_server_error(e.to_string()),
        },
        Err(e) => http::send_server_error(e.to_string()),
    }
}
