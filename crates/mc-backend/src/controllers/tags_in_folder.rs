//! TagsInFolder controller — a faithful port of
//! `api/controllers/TagsInFolder.controller.ts` and its routes:
//!
//!   POST   /api/TagsInFolder                       bulkCreate -> inserted rows (201)
//!   POST   /api/TagsInFolder/createOne             create (findOrCreate) -> [row, created] (201)
//!   GET    /api/TagsInFolder                       findAll (folder path) -> rows + tag
//!   GET    /api/TagsInFolder/list                  listAll -> [{ id, path, tags }] (read)
//!   POST   /api/TagsInFolder/byPaths               findByPaths -> { path: rows } (read)
//!   POST   /api/TagsInFolder/clearAll              clearAll -> { cleared }
//!   POST   /api/TagsInFolder/deleteFromFolder      deleteFromFolder -> "OK"
//!   POST   /api/TagsInFolder/deleteAllTagsByMetaId deleteAllTagsByMetaId -> "OK"
//!   POST   /api/TagsInFolder/replaceForMeta        replaceForMeta -> inserted rows
//!   POST   /api/TagsInFolder/remapPaths            remapPaths -> { changed }
//!
//! `GET /list` (listAll -> findAllWithTags) is ported, including its
//! `path.localeCompare(...)` ICU sort (see the repo note).
//!
//! Wire notes for the stateless sidecar:
//!  * Every handler takes `?path=<db.sqlite>` to locate the database. In Node
//!    the DB is implicit, and `findAll` reads the FOLDER path from
//!    `req.query.path`; here that would collide with the DB locator, so the
//!    folder path is carried in a distinct `?folderPath=` query key. The folder
//!    path for every other route travels in the request body, as in Node, so
//!    there is no collision there. TagsInFolderPathQuerySchema only guards that
//!    the (optional) folder path is a string — always true for a query value —
//!    so it never rejects; the Express array-coercion edge is not reproduced
//!    (consistent with the other ported query endpoints).
//!  * Mutating handlers keep the `confirm=1` safety gate. `findAll` and
//!    `findByPaths` are pure reads and are ungated.
//!  * `invalidateMediaDerivedCaches()` is an in-process Node cache with no
//!    cross-process equivalent in the sidecar, so it is a no-op here.

use axum::body::Bytes;
use axum::extract::Query;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::controllers::join_common::{num_to_i64, Issues};
use crate::db;
use crate::http;
use crate::repositories::folder_paths::{self as folders, FolderError};
use crate::repositories::tags_in_folders as repo;
use crate::validation::{coerce_number, js_string_to_number, type_name};

#[derive(Deserialize)]
pub struct WriteQuery {
    pub path: String,
    pub confirm: Option<String>,
}

#[derive(Deserialize)]
pub struct ReadQuery {
    pub path: String,
}

#[derive(Deserialize)]
pub struct FindQuery {
    pub path: String,
    #[serde(rename = "folderPath")]
    pub folder_path: Option<String>,
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

fn issue_path(key: &str, prefix: &str) -> String {
    if prefix.is_empty() {
        key.to_string()
    } else {
        format!("{prefix}{key}")
    }
}

/// `z.string().min(1)`: absent -> "Required"; empty -> the min message;
/// null / non-string -> "Expected string, received X"; else the string.
fn v_required_string_min1(
    obj: &Map<String, Value>,
    key: &str,
    prefix: &str,
    issues: &mut Issues,
) -> Option<String> {
    let path = issue_path(key, prefix);
    match obj.get(key) {
        None => {
            issues.push((path, "Required".into()));
            None
        }
        Some(Value::String(s)) => {
            if s.is_empty() {
                issues.push((path, "String must contain at least 1 character(s)".into()));
                None
            } else {
                Some(s.clone())
            }
        }
        Some(other) => {
            issues.push((path, format!("Expected string, received {}", type_name(other))));
            None
        }
    }
}

/// `z.string()` (required, no min): absent -> "Required"; non-string ->
/// "Expected string, received X"; any string (incl. empty) -> the string.
fn v_required_string(
    obj: &Map<String, Value>,
    key: &str,
    prefix: &str,
    issues: &mut Issues,
) -> Option<String> {
    let path = issue_path(key, prefix);
    match obj.get(key) {
        None => {
            issues.push((path, "Required".into()));
            None
        }
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => {
            issues.push((path, format!("Expected string, received {}", type_name(other))));
            None
        }
    }
}

/// `coercedId` = `z.coerce.number()` (required): absent / non-coercible -> NaN
/// rejected ("Expected number, received nan"); null -> 0.
fn v_coerced_id(
    obj: &Map<String, Value>,
    key: &str,
    prefix: &str,
    issues: &mut Issues,
) -> Option<i64> {
    let path = issue_path(key, prefix);
    match obj.get(key) {
        None => {
            issues.push((path, "Expected number, received nan".into()));
            None
        }
        Some(v) => match coerce_number(v) {
            Some(n) => Some(num_to_i64(&n)),
            None => {
                issues.push((path, "Expected number, received nan".into()));
                None
            }
        },
    }
}

/// Map a repo `FolderError` onto the response `sendControllerError` would send:
/// a plain `Error` (no `.status`) -> 500 `{ message: err.message }`.
fn folder_err_response(e: FolderError) -> Response {
    http::send_server_error(e.message())
}

/// POST /api/TagsInFolder (TagsInFolderBulkCreateRequestSchema: array of links).
pub async fn bulk_create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("link tags to folders");
    }
    let arr = match parse_body(&body) {
        Value::Array(a) => a,
        other => {
            return http::send_validation_error(vec![(
                "(root)".into(),
                format!("Expected array, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let mut items: Vec<(String, i64, i64)> = Vec::new();
    for (i, el) in arr.into_iter().enumerate() {
        match el {
            Value::Object(m) => {
                let prefix = format!("{i}.");
                let path = v_required_string_min1(&m, "path", &prefix, &mut issues);
                let tag_id = v_coerced_id(&m, "tagId", &prefix, &mut issues);
                let meta_id = v_coerced_id(&m, "metaId", &prefix, &mut issues);
                if let (Some(p), Some(t), Some(mt)) = (path, tag_id, meta_id) {
                    items.push((p, t, mt));
                }
            }
            other => issues.push((
                format!("{i}"),
                format!("Expected object, received {}", type_name(&other)),
            )),
        }
    }
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match repo::bulk_create(&conn, &items) {
        Ok(rows) => http::send_created(&rows),
        Err(e) => folder_err_response(e),
    }
}

/// POST /api/TagsInFolder/createOne (TagsInFolderLinkSchema).
pub async fn create(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("link a tag to a folder");
    }
    let obj = match parse_body(&body) {
        Value::Object(m) => m,
        other => {
            return http::send_validation_error(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let path = v_required_string_min1(&obj, "path", "", &mut issues);
    let tag_id = v_coerced_id(&obj, "tagId", "", &mut issues);
    let meta_id = v_coerced_id(&obj, "metaId", "", &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match repo::find_or_create(&conn, &path.unwrap(), tag_id.unwrap(), meta_id.unwrap()) {
        Ok((row, created)) => http::send_created(&json!([row, created])),
        Err(e) => folder_err_response(e),
    }
}

/// GET /api/TagsInFolder (folder path via `?folderPath=`; see wire notes).
pub async fn find_all(Query(q): Query<FindQuery>) -> Response {
    let folder_path = q.folder_path.unwrap_or_default();
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match repo::find_all_by_path(&conn, &folder_path) {
        Ok(data) => http::send_ok(&data),
        Err(e) => folder_err_response(e),
    }
}

/// GET /api/TagsInFolder/list (listAll -> findAllWithTags; read, no body).
pub async fn list_all(Query(q): Query<ReadQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match repo::find_all_with_tags(&conn) {
        Ok(data) => http::send_ok(&data),
        Err(e) => folder_err_response(e),
    }
}

/// POST /api/TagsInFolder/byPaths (TagsInFolderByPathsRequestSchema; read).
pub async fn find_by_paths(Query(q): Query<ReadQuery>, body: Bytes) -> Response {
    let obj = match parse_body(&body) {
        Value::Object(m) => m,
        other => {
            return http::send_validation_error(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let paths: Vec<String> = match obj.get("paths") {
        None => Vec::new(), // optional().default([])
        Some(Value::Array(a)) => {
            let mut out = Vec::new();
            for (i, el) in a.iter().enumerate() {
                match el {
                    Value::String(s) => out.push(s.clone()),
                    other => issues.push((
                        format!("paths.{i}"),
                        format!("Expected string, received {}", type_name(other)),
                    )),
                }
            }
            out
        }
        Some(other) => {
            issues.push((
                "paths".into(),
                format!("Expected array, received {}", type_name(other)),
            ));
            Vec::new()
        }
    };
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match repo::find_all_by_paths(&conn, &paths) {
        Ok(data) => http::send_ok(&data),
        Err(e) => folder_err_response(e),
    }
}

/// POST /api/TagsInFolder/clearAll (TagsInFolderPathRequestSchema).
pub async fn clear_all(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("clear folder tags");
    }
    let obj = match parse_body(&body) {
        Value::Object(m) => m,
        other => {
            return http::send_validation_error(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let path = v_required_string_min1(&obj, "path", "", &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match repo::clear_all_by_path(&conn, &path.unwrap()) {
        Ok(cleared) => http::send_ok(&json!({ "cleared": cleared })),
        Err(e) => folder_err_response(e),
    }
}

/// POST /api/TagsInFolder/deleteFromFolder (TagsInFolderDeleteFromFolderRequestSchema).
pub async fn delete_from_folder(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("unlink a tag from a folder");
    }
    let obj = match parse_body(&body) {
        Value::Object(m) => m,
        other => {
            return http::send_validation_error(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let path = v_required_string_min1(&obj, "path", "", &mut issues);
    let tag_id = v_coerced_id(&obj, "tagId", "", &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match repo::delete_one(&conn, &path.unwrap(), tag_id.unwrap()) {
        Ok(()) => http::send_status_ok(),
        Err(e) => folder_err_response(e),
    }
}

/// POST /api/TagsInFolder/deleteAllTagsByMetaId (TagsInFolderDeleteByMetaRequestSchema).
pub async fn delete_all_tags_by_meta_id(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete folder tag links by meta");
    }
    let obj = match parse_body(&body) {
        Value::Object(m) => m,
        other => {
            return http::send_validation_error(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let path = v_required_string_min1(&obj, "path", "", &mut issues);
    let meta_id = v_coerced_id(&obj, "metaId", "", &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match repo::delete_by_path_and_meta(&conn, &path.unwrap(), meta_id.unwrap()) {
        Ok(()) => http::send_status_ok(),
        Err(e) => folder_err_response(e),
    }
}

/// POST /api/TagsInFolder/replaceForMeta (TagsInFolderReplaceForMetaRequestSchema).
pub async fn replace_for_meta(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("replace folder tags for a meta");
    }
    let obj = match parse_body(&body) {
        Value::Object(m) => m,
        other => {
            return http::send_validation_error(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let path = v_required_string_min1(&obj, "path", "", &mut issues);
    let meta_id = v_coerced_id(&obj, "metaId", "", &mut issues);
    // tagIds: z.array(z.union([z.number(), z.string()])).optional().default([]).
    // The controller then does `tagIds.map(Number)`; carry those Number() values
    // as f64 (NaN for a non-numeric string) for the repo's `filter(Boolean)`.
    let tag_ids: Vec<f64> = match obj.get("tagIds") {
        None => Vec::new(),
        Some(Value::Array(a)) => {
            let mut out = Vec::new();
            for (i, el) in a.iter().enumerate() {
                match el {
                    Value::Number(n) => out.push(n.as_f64().unwrap_or(f64::NAN)),
                    Value::String(s) => out.push(js_string_to_number(s).unwrap_or(f64::NAN)),
                    _ => issues.push((format!("tagIds.{i}"), "Invalid input".into())),
                }
            }
            out
        }
        Some(other) => {
            issues.push((
                "tagIds".into(),
                format!("Expected array, received {}", type_name(other)),
            ));
            Vec::new()
        }
    };
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match repo::replace_for_path_and_meta(&conn, &path.unwrap(), meta_id.unwrap(), &tag_ids) {
        Ok(data) => http::send_ok(&data),
        Err(e) => folder_err_response(e),
    }
}

/// POST /api/TagsInFolder/remapPaths (TagsInFolderRemapPathsRequestSchema).
pub async fn remap_paths(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("remap folder paths");
    }
    let obj = match parse_body(&body) {
        Value::Object(m) => m,
        other => {
            return http::send_validation_error(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let find = v_required_string_min1(&obj, "find", "", &mut issues);
    let replace = v_required_string(&obj, "replace", "", &mut issues);
    if !issues.is_empty() {
        return http::send_validation_error(issues);
    }
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match folders::remap_path_fragment(&conn, &find.unwrap(), &replace.unwrap()) {
        Ok(changed) => http::send_ok(&json!({ "changed": changed })),
        Err(e) => folder_err_response(e),
    }
}
