//! Port of `api/routes/ChangeHistory.routes.ts` (`/api/change-history`).

use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::{json, Value};

use crate::controllers::gallery::{coerce_int, db_path, parse_body, Issues, Params};
use crate::db;
use crate::http;
use crate::services::change_history::{self as svc, HistoryError};
use crate::validation::type_name;

/// `limit: z.coerce.number().int().min(1).max(200).default(50)`,
/// `offset: z.coerce.number().int().min(0).default(0)`.
fn page(p: &Params, issues: &mut Issues) -> (i64, i64) {
    let mut limit = 50;
    if let Some(s) = p.get("limit") {
        let before = issues.len();
        if let Some(n) = coerce_int(&Value::String(s.clone()), "limit", false, false, Some(200), issues) {
            if n < 1 {
                issues.push(("limit".into(), "Number must be greater than or equal to 1".into()));
            } else {
                limit = n;
            }
        } else if issues.len() == before {
            issues.push(("limit".into(), "Invalid input".into()));
        }
    }
    let offset = p
        .get("offset")
        .and_then(|s| coerce_int(&Value::String(s.clone()), "offset", false, true, None, issues))
        .unwrap_or(0);
    (limit, offset)
}

fn server_error(e: impl std::fmt::Display) -> Response {
    eprintln!("[history] {e}");
    http::send_server_error(e.to_string())
}

pub async fn list(Query(p): Query<Params>) -> Response {
    let mut issues = Issues::new();
    let (limit, offset) = page(&p, &mut issues);
    let entity_type = p.get("entityType").and_then(|v| {
        if ["media", "tag", "mark"].contains(&v.as_str()) {
            Some(v.clone())
        } else {
            issues.push((
                "entityType".into(),
                format!("Invalid enum value. Expected 'media' | 'tag' | 'mark', received '{v}'"),
            ));
            None
        }
    });
    let entity_id =
        p.get("entityId").and_then(|s| coerce_int(&Value::String(s.clone()), "entityId", true, false, None, &mut issues));
    if !issues.is_empty() {
        return http::send_query_validation_error(issues);
    }
    let conn = match db::open_rw(db_path(&p)) {
        Ok(c) => c,
        Err(e) => return server_error(e),
    };
    let entity = match (&entity_type, entity_id) {
        (Some(t), Some(id)) => Some((t.as_str(), id)),
        _ => None,
    };
    match svc::list_history(&conn, limit, offset, entity) {
        Ok(v) => http::send_json(StatusCode::OK, &v),
        Err(e) => server_error(e),
    }
}

pub async fn details(Path(operation_id): Path<String>, Query(p): Query<Params>) -> Response {
    let mut issues = Issues::new();
    let (limit, offset) = page(&p, &mut issues);
    if !issues.is_empty() {
        return http::send_query_validation_error(issues);
    }
    let conn = match db::open_rw(db_path(&p)) {
        Ok(c) => c,
        Err(e) => return server_error(e),
    };
    match svc::history_details(&conn, &operation_id, limit, offset) {
        Ok(v) => http::send_json(StatusCode::OK, &v),
        Err(e) => server_error(e),
    }
}

/// `GET /api/change-history/storage` → `{ rows, bytes, maxRows }`.
pub async fn storage(Query(p): Query<Params>) -> Response {
    let conn = match db::open_rw(db_path(&p)) {
        Ok(c) => c,
        Err(e) => return server_error(e),
    };
    match crate::services::change_history_retention::history_storage(&conn) {
        Ok(v) => http::send_json(StatusCode::OK, &v),
        Err(e) => server_error(e),
    }
}

/// `POST /api/change-history/clear` → `{ removed }`.
pub async fn clear(Query(p): Query<Params>) -> Response {
    let path = db_path(&p).to_string();
    let removed = match tokio::task::spawn_blocking(move || {
        let conn = db::open_rw(&path)?;
        crate::services::change_history_retention::clear_change_history(&conn, 20_000)
    })
    .await
    {
        Ok(Ok(n)) => n,
        Ok(Err(e)) => return server_error(e),
        Err(e) => return server_error(e),
    };
    http::send_json(StatusCode::OK, &json!({ "removed": removed }))
}

pub async fn restore(Path(operation_id): Path<String>, Query(p): Query<Params>, body: Bytes) -> Response {
    // `z.object({fieldId: z.number().int().positive().optional()})`
    let b = parse_body(&body);
    let mut issues = Issues::new();
    let field_id = match b.get("fieldId") {
        None => None,
        Some(Value::Number(n)) => {
            let f = n.as_f64().unwrap_or(f64::NAN);
            if f.fract() != 0.0 {
                issues.push(("fieldId".into(), "Expected integer, received float".into()));
            }
            if f <= 0.0 {
                issues.push(("fieldId".into(), "Number must be greater than 0".into()));
            }
            Some(f as i64)
        }
        Some(other) => {
            issues.push(("fieldId".into(), format!("Expected number, received {}", type_name(other))));
            None
        }
    };
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let conn = match db::open_rw(db_path(&p)) {
        Ok(c) => c,
        Err(e) => return server_error(e),
    };
    match svc::restore_history(&conn, &operation_id, field_id) {
        Ok(result) => {
            if let Some(lib) = std::path::Path::new(&db_path(&p)).parent() {
                for id in result["markIds"].as_array().into_iter().flatten().filter_map(Value::as_i64) {
                    crate::services::local_asset_cleanup::delete_mark_generated_asset(lib, id);
                }
            }
            http::send_json(StatusCode::OK, &result)
        }
        Err(HistoryError::Conflict(message)) => http::send_json(StatusCode::CONFLICT, &json!({ "message": message })),
        Err(HistoryError::Db(e)) => server_error(e),
    }
}
