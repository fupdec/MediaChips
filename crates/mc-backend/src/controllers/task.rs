//! Port of the filesystem-existence routes in
//! `api/controllers/tasks/TasksFile.controller.js`:
//!
//!   POST /api/Task/checkFileExists   (PathPayloadSchema)       -> { exists: bool }
//!   POST /api/Task/checkFilesExists  (CheckFilesPayloadSchema) -> { results: {…} }
//!   POST /api/Task/deleteFile        (PathPayloadSchema)       -> { message }
//!
//! The two existence checks are read-only; `deleteFile` is a filesystem write, so
//! it takes the migration `confirm=1` gate.

use axum::body::Bytes;
use axum::extract::Query;
use axum::response::Response;
use serde::Serialize;
use serde_json::value::RawValue;
use serde_json::{json, Map, Value};

use crate::controllers::mark;
use crate::controllers::media::{PathQuery, WriteQuery};
use crate::db;
use crate::http;
use crate::paths::{normalize_media_path, win32_basename, win32_dirname};
use crate::repositories::marks as marks_repo;
use crate::repositories::media as media_repo;
use crate::repositories::settings as settings_repo;
use crate::services::check_files_exist;
use crate::services::external_player::{self, Chapter, LaunchError};
use crate::services::move_file;
use crate::services::path_tokenizer;
use crate::validation::{
    coerce_number, js_string_non_null, js_string_to_number, js_to_number, type_name,
};

type Issues = Vec<(String, String)>;

/// `req.body` as a JSON value (`express.json()` yields `{}` for an empty body).
fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// `PathPayloadSchema = z.object({ path: z.string().min(1) })` (unknown keys
/// stripped, not an error). Returns the raw path on success.
fn validate_path_payload(body: Value) -> Result<String, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    match obj.get("path") {
        None => Err(vec![("path".into(), "Required".into())]),
        Some(Value::String(s)) if s.is_empty() => Err(vec![(
            "path".into(),
            "String must contain at least 1 character(s)".into(),
        )]),
        Some(Value::String(s)) => Ok(s.clone()),
        Some(other) => Err(vec![(
            "path".into(),
            format!("Expected string, received {}", type_name(other)),
        )]),
    }
}

/// `CheckFilesPayloadSchema = z.object({ paths: z.array(z.string().min(1)).min(1)
/// .max(100) })`. Issue order mirrors zod: root, then `paths` type/length, then
/// each element (length issues before element issues, elements in index order).
fn validate_check_files_payload(body: Value) -> Result<Vec<String>, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let paths = match obj.get("paths") {
        None => return Err(vec![("paths".into(), "Required".into())]),
        Some(Value::Array(a)) => a,
        Some(other) => {
            return Err(vec![(
                "paths".into(),
                format!("Expected array, received {}", type_name(other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    // `.min(1)` then `.max(100)` on the array itself (zod order).
    if paths.is_empty() {
        issues.push((
            "paths".into(),
            "Array must contain at least 1 element(s)".into(),
        ));
    }
    if paths.len() > 100 {
        issues.push((
            "paths".into(),
            "Array must contain at most 100 element(s)".into(),
        ));
    }
    // Then each element: `z.string().min(1)`.
    let mut out: Vec<String> = Vec::with_capacity(paths.len());
    for (i, el) in paths.iter().enumerate() {
        match el {
            Value::String(s) if s.is_empty() => issues.push((
                format!("paths.{i}"),
                "String must contain at least 1 character(s)".into(),
            )),
            Value::String(s) => out.push(s.clone()),
            other => issues.push((
                format!("paths.{i}"),
                format!("Expected string, received {}", type_name(other)),
            )),
        }
    }
    if issues.is_empty() {
        Ok(out)
    } else {
        Err(issues)
    }
}

/// `SearchMediaByPathRequestSchema = z.object({ query: z.string().optional(),
/// path: z.string().optional(), mediaTypeId: z.coerce.number().optional() })
/// .passthrough()`. zod validates the declared keys in order and collects every
/// issue; `.optional()` admits an absent key but not an explicit `null` for the
/// two string fields, while `z.coerce.number()` runs `Number(value)` first, so a
/// `null` `mediaTypeId` coerces to `0` (valid) and only a non-numeric value
/// fails. On success the controller uses just `String(req.body.query || '')`.
fn validate_search_media_by_path(body: Value) -> Result<String, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    // query: z.string().optional()
    match obj.get("query") {
        None => {}
        Some(Value::String(_)) => {}
        Some(other) => issues.push((
            "query".into(),
            format!("Expected string, received {}", type_name(other)),
        )),
    }
    // path: z.string().optional()
    match obj.get("path") {
        None => {}
        Some(Value::String(_)) => {}
        Some(other) => issues.push((
            "path".into(),
            format!("Expected string, received {}", type_name(other)),
        )),
    }
    // mediaTypeId: z.coerce.number().optional() (absent skips; `null`/number/
    // string/bool coerce via `Number(...)`, NaN rejected).
    if let Some(v) = obj.get("mediaTypeId") {
        if coerce_number(v).is_none() {
            issues.push(("mediaTypeId".into(), "Expected number, received nan".into()));
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    // `String(req.body.query || '')`: an empty string stays empty, so the
    // validated string is used verbatim (absent -> "").
    let query = match obj.get("query") {
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    };
    Ok(query)
}

/// `POST /api/Task/searchMediaByPath` → `sendOk(res, data)` where `data` is the
/// array of full media rows whose `path` matches `LIKE '%query%'` (no `ESCAPE`,
/// SQLite ASCII-case-insensitive). The seed DB comes from `?path=`.
pub async fn search_media_by_path(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let query = match validate_search_media_by_path(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    match media_repo::search_by_path_like(&conn, &query) {
        Ok(rows) => http::send_ok(&Value::Array(rows)),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

// ---- POST /api/Task/getMostPopularWordsFromMedia (read) ---------------------
//
// Port of `getMostPopularWordsFromMedia` in TasksMedia.controller.ts: for every
// media `path`, run the tag-suggestion tokenizer and return
//   { folders: string[], file: string, tokens: {token,source,segment,weight}[] }
// per path. BD-pure — `getParserSettings()` reads `pathParser.folderWeight` from
// the `settings` table, `mediaRepo.findPaths()` reads the paths, and the
// tokenizer is pure string processing. `sendOk(res, parsed)` = 200 JSON array.

#[derive(Serialize)]
struct PopularTokenOut {
    token: String,
    source: &'static str,
    segment: String,
    /// Number token (ryu-js / JSON.stringify semantics), serialized verbatim.
    weight: Box<RawValue>,
}

#[derive(Serialize)]
struct PopularPathOut {
    folders: Vec<String>,
    file: String,
    tokens: Vec<PopularTokenOut>,
}

/// `JSON.stringify(number)` as a raw token: finite values via ryu-js (ECMAScript
/// `Number::toString`), and `Infinity` / `-Infinity` / `NaN` as `null` (what
/// `JSON.stringify` emits for them).
fn number_raw(f: f64) -> Box<RawValue> {
    let s = if f.is_finite() {
        let mut buf = ryu_js::Buffer::new();
        buf.format_finite(f).to_string()
    } else {
        "null".to_string()
    };
    RawValue::from_string(s).expect("ryu-js / null is a valid JSON number token")
}

pub async fn get_most_popular_words_from_media(Query(q): Query<PathQuery>) -> Response {
    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    // getParserSettings().folderWeight — the only parser setting this route uses.
    // `settings['pathParser.folderWeight']` defaults to the number 1.5 and, when a
    // settings row exists, is overwritten with `Number(row.value)` (null -> 0).
    let fw_setting = match settings_repo::find_by_option(&conn, "pathParser.folderWeight") {
        Ok(Value::Null) => 1.5,
        Ok(row) => {
            let value = row.get("value").cloned().unwrap_or(Value::Null);
            js_to_number(&value)
        }
        Err(e) => return http::send_server_error(e.to_string()),
    };
    // tokenizeFilePath does `Number(options.folderWeight || 1.5)`: 0 / -0 / NaN
    // fall back to 1.5; any truthy value (Infinity included) is used as-is.
    let folder_weight = if fw_setting == 0.0 || fw_setting.is_nan() {
        1.5
    } else {
        fw_setting
    };
    // `Number(options.fileWeight || 1)` with no override.
    let file_weight = 1.0;

    let paths = match media_repo::find_paths(&conn) {
        Ok(p) => p,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    let parsed: Vec<PopularPathOut> = paths
        .iter()
        .map(|path| {
            let tokens = path_tokenizer::tokenize_file_path(path, folder_weight, file_weight);
            let folders: Vec<String> = tokens
                .iter()
                .filter(|t| t.source == "folder")
                .map(|t| t.token.clone())
                .collect();
            let file = tokens
                .iter()
                .filter(|t| t.source == "file")
                .map(|t| t.token.clone())
                .collect::<Vec<_>>()
                .join(" ");
            let tokens = tokens
                .into_iter()
                .map(|t| PopularTokenOut {
                    token: t.token,
                    source: t.source,
                    segment: t.segment,
                    weight: number_raw(t.weight),
                })
                .collect();
            PopularPathOut {
                folders,
                file,
                tokens,
            }
        })
        .collect();

    match serde_json::to_string(&parsed) {
        Ok(body) => http::send_ok_raw(body),
        Err(e) => http::send_server_error(e.to_string()),
    }
}

// ---- POST /api/Task/updateMediaMultiple (bulk path write) -------------------

/// `UpdateMediaMultipleRequestSchema = z.object({ mediaFiles: z.array(z.object({
/// id: z.union([z.number(), z.string()]) }).passthrough()).min(1) }).passthrough()`.
/// Returns the validated `mediaFiles` elements (passthrough keeps every key). Issue
/// order mirrors zod: a non-object root first; then `mediaFiles` type/`Required`/min
/// (the min check precedes element parsing, but an empty array has no elements to
/// parse); then each element in index order, where a non-object element reports
/// `Expected object, received X` and otherwise a missing/typed `id` reports the
/// union's `Invalid input` (a union never emits zod's `Required`, even for an
/// absent key).
fn validate_update_media_multiple(body: Value) -> Result<Vec<Value>, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let arr = match obj.get("mediaFiles") {
        None => return Err(vec![("mediaFiles".into(), "Required".into())]),
        Some(Value::Array(a)) => a,
        Some(other) => {
            return Err(vec![(
                "mediaFiles".into(),
                format!("Expected array, received {}", type_name(other)),
            )])
        }
    };
    if arr.is_empty() {
        return Err(vec![(
            "mediaFiles".into(),
            "Array must contain at least 1 element(s)".into(),
        )]);
    }
    let mut issues: Issues = Vec::new();
    for (i, el) in arr.iter().enumerate() {
        match el {
            Value::Object(m) => match m.get("id") {
                Some(Value::Number(_)) | Some(Value::String(_)) => {}
                _ => issues.push((format!("mediaFiles.{i}.id"), "Invalid input".into())),
            },
            other => issues.push((
                format!("mediaFiles.{i}"),
                format!("Expected object, received {}", type_name(other)),
            )),
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(arr.clone())
}

struct ParsedMediaPath {
    basename: String,
    name: String,
    ext: String,
}

/// `parseMediaFilePath(filePath)` (shared/mediaPath.ts). `filePath` is already the
/// `String(... ?? '')` normalized value. The separator is the last `/` or `\`; the
/// basename is the tail. `hasExt = lastIndexOf('.') > 0`, so a leading-dot name
/// (".zip") has no extension; the extension KEEPS its dot. The separators and `.`
/// are ASCII, so byte offsets coincide with JS's UTF-16 indices at those points.
fn parse_media_file_path(file_path: &str) -> ParsedMediaPath {
    let sep = match (file_path.rfind('/'), file_path.rfind('\\')) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    let basename = match sep {
        Some(i) => &file_path[i + 1..],
        None => file_path,
    };
    let last_dot = basename.rfind('.');
    match last_dot {
        Some(d) if d > 0 => ParsedMediaPath {
            basename: basename.to_string(),
            name: basename[..d].to_string(),
            ext: basename[d..].to_string(),
        },
        _ => ParsedMediaPath {
            basename: basename.to_string(),
            name: basename.to_string(),
            ext: String::new(),
        },
    }
}

/// `mediaNameLooksLikePath(name)`: a stored name that contains a path separator.
fn media_name_looks_like_path(name: &str) -> bool {
    name.contains('/') || name.contains('\\')
}

/// JS `Number(id)` for a validated `id` (a number or a string) restricted to a
/// finite integer in `i64` range. `None` means "no integer row can match" — a
/// non-integral/`NaN`/infinite id, which SQLite's integer-affinity `id` column
/// never equals (so the lookup and the update are both no-ops, as in Node).
fn integral_i64(f: f64) -> Option<i64> {
    if f.is_finite() && f.fract() == 0.0 && f >= i64::MIN as f64 && f <= i64::MAX as f64 {
        Some(f as i64)
    } else {
        None
    }
}

/// `POST /api/Task/updateMediaMultiple` (gated by `confirm=1`). Controller:
///
/// ```js
/// const mediaFiles = Array.isArray(req.body.mediaFiles) ? req.body.mediaFiles : [];
/// const updates = normalizeBulkPathUpdateInputs(mediaFiles);
/// if (!updates.length) { sendOk(res); return; }
/// const existingById = new Map(findByIds(updates.map(i => i.id)).map(r => [r.id, r]));
/// const patches = updates.map(i => buildBulkPathUpdatePatch(i, existingById.get(i.id)));
/// db.sqlite.transaction(() => { for (patch) updateById(patch.id, {path,basename,name,ext}); })();
/// invalidateMediaDerivedCaches(); sendOk(res);
/// // catch -> sendControllerError(err, 'Some error occurred while updating media paths.')
/// ```
///
/// `normalizeBulkPathUpdateInputs` drops any item whose `Number(id)` is falsy
/// (`0`/`NaN`) or whose `String(path ?? '')` is empty. `buildBulkPathUpdatePatch`
/// keeps a human title when only the directory changed: when the old path's stem
/// equals the new one and the existing `name` is a non-empty, non-path-looking
/// string, that `name` is preserved; otherwise the parsed stem is used. Existing
/// rows are snapshotted BEFORE any write (like `findByIds`), so a duplicated id
/// sees its pre-update row. `sendOk(res)` with no body is `res.sendStatus(200)`
/// (text/plain "OK"), both for the empty-updates short-circuit and on success.
pub async fn update_media_multiple(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("update media paths");
    }
    let media_files = match validate_update_media_multiple(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };

    // normalizeBulkPathUpdateInputs: id = Number(item.id); path = String(item.path ?? '').
    let mut updates: Vec<(f64, String)> = Vec::new();
    for item in &media_files {
        let m = match item {
            Value::Object(m) => m,
            _ => continue, // validated: every element is an object
        };
        let id = match m.get("id") {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
            Some(Value::String(s)) => js_string_to_number(s).unwrap_or(f64::NAN),
            _ => f64::NAN,
        };
        let path = match m.get("path") {
            None | Some(Value::Null) => String::new(),
            Some(v) => js_string_non_null(v),
        };
        if id == 0.0 || id.is_nan() || path.is_empty() {
            continue; // `if (!id || !filePath) continue;`
        }
        updates.push((id, path));
    }
    if updates.is_empty() {
        return http::send_status_ok();
    }

    let mut conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    // findByIds: snapshot existing rows BEFORE the transaction. Only integral ids
    // can match the integer `id` column; others map to "no existing row".
    let mut existing: std::collections::HashMap<i64, Value> = std::collections::HashMap::new();
    for (id, _) in &updates {
        if let Some(iid) = integral_i64(*id) {
            if !existing.contains_key(&iid) {
                match media_repo::find_by_id(&conn, iid) {
                    Ok(Some(row)) => {
                        existing.insert(iid, row);
                    }
                    Ok(None) => {}
                    Err(e) => return http::send_server_error(e.to_string()),
                }
            }
        }
    }

    struct Patch {
        id: f64,
        path: String,
        basename: String,
        name: String,
        ext: String,
    }
    let string_col = |row: &Value, col: &str| -> Option<String> {
        match row.get(col) {
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Null) | None => None,
            Some(other) => Some(js_string_non_null(other)),
        }
    };

    let mut patches: Vec<Patch> = Vec::with_capacity(updates.len());
    for (id, path) in &updates {
        let existing_row = integral_i64(*id).and_then(|iid| existing.get(&iid));
        let parsed = parse_media_file_path(path);
        // oldStem = existing?.path ? parseMediaFilePath(existing.path).name : ''
        let old_stem = existing_row
            .and_then(|r| string_col(r, "path"))
            .filter(|p| !p.is_empty())
            .map(|p| parse_media_file_path(&p).name)
            .unwrap_or_default();
        let stem_unchanged = !old_stem.is_empty() && old_stem == parsed.name;
        // existingName = existing?.name != null ? String(existing.name) : ''
        let existing_name = existing_row
            .and_then(|r| string_col(r, "name"))
            .unwrap_or_default();
        let name = if stem_unchanged
            && !existing_name.is_empty()
            && !media_name_looks_like_path(&existing_name)
        {
            existing_name
        } else {
            parsed.name.clone()
        };
        patches.push(Patch {
            id: *id,
            path: path.clone(),
            basename: parsed.basename,
            name,
            ext: parsed.ext,
        });
    }

    let tx = match conn.transaction() {
        Ok(t) => t,
        Err(e) => return http::send_server_error(e.to_string()),
    };
    for patch in &patches {
        if let Some(iid) = integral_i64(patch.id) {
            let mut data = Map::new();
            data.insert("path".into(), Value::String(patch.path.clone()));
            data.insert("basename".into(), Value::String(patch.basename.clone()));
            data.insert("name".into(), Value::String(patch.name.clone()));
            data.insert("ext".into(), Value::String(patch.ext.clone()));
            if let Err(_e) = media_repo::update_by_id(&tx, iid, &data, false) {
                // Unreachable with valid string values; mirrors the controller's
                // catch -> sendControllerError(500, fallback).
                return http::send_server_error("Some error occurred while updating media paths.");
            }
        }
        // A non-integral id updates no row in Node either (integer-affinity column).
    }
    if let Err(e) = tx.commit() {
        return http::send_server_error(e.to_string());
    }
    http::send_status_ok()
}

/// `POST /api/Task/checkFileExists` → `sendOk({ exists })`.
pub async fn check_file_exists(body: Bytes) -> Response {
    let path = match validate_path_payload(parse_body(&body)) {
        Ok(p) => p,
        Err(issues) => return http::send_validation_error(issues),
    };
    let exists = check_files_exist::check_file_exists(&path);
    http::send_ok(&json!({ "exists": exists }))
}

/// `POST /api/Task/checkFilesExists` → `sendOk({ results })`.
pub async fn check_files_exists(body: Bytes) -> Response {
    let paths = match validate_check_files_payload(parse_body(&body)) {
        Ok(p) => p,
        Err(issues) => return http::send_validation_error(issues),
    };
    let results = check_files_exist::check_files_exist(&paths);
    http::send_ok(&json!({ "results": Value::Object(results) }))
}

/// `POST /api/Task/deleteFile` (gated by `confirm=1`). Controller:
///
/// ```js
/// if (isVirtualZipPath(String(req.body.path || '')))
///     return sendBadRequest(res, 'Files inside ZIP archives are read-only');
/// const deleted = await unlinkResolvedPath(req.body.path);
/// if (!deleted) return sendNotFound(res, 'File not found.');
/// sendOk(res, { message: 'successfully deleted local file' });
/// // catch -> sendAsClientError(err, 'Failed to delete file')
/// ```
///
/// The zip check and `unlinkResolvedPath` both receive the RAW (un-normalized)
/// `req.body.path`.
pub async fn delete_file(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete a file");
    }
    let path = match validate_path_payload(parse_body(&body)) {
        Ok(p) => p,
        Err(issues) => return http::send_validation_error(issues),
    };
    if check_files_exist::is_virtual_zip_path_raw(&path) {
        return http::send_bad_request("Files inside ZIP archives are read-only");
    }
    match check_files_exist::unlink_resolved_path(&path) {
        check_files_exist::UnlinkOutcome::Deleted => {
            http::send_ok(&json!({ "message": "successfully deleted local file" }))
        }
        check_files_exist::UnlinkOutcome::NotFound => http::send_not_found("File not found."),
        check_files_exist::UnlinkOutcome::Error(msg) => {
            // `sendAsClientError(err, 'Failed to delete file')`: a non-HttpError
            // becomes `HttpError(400, err.message || fallback)`.
            http::send_bad_request(client_error(msg, "Failed to delete file"))
        }
    }
}

/// `sendAsClientError` fallback: `err.message || fallback`.
fn client_error(message: String, fallback: &str) -> String {
    if message.is_empty() {
        fallback.to_string()
    } else {
        message
    }
}

/// `z.string().min(1)` on `obj[key]`, pushing the zod issue on failure and
/// returning the string (or `""` when it failed).
fn string_min1_field(obj: &Map<String, Value>, key: &str, issues: &mut Issues) -> String {
    match obj.get(key) {
        None => {
            issues.push((key.into(), "Required".into()));
            String::new()
        }
        Some(Value::String(s)) if s.is_empty() => {
            issues.push((
                key.into(),
                "String must contain at least 1 character(s)".into(),
            ));
            String::new()
        }
        Some(Value::String(s)) => s.clone(),
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(other)),
            ));
            String::new()
        }
    }
}

/// `RenameFileRequestSchema = z.object({ old_path: z.string().min(1), new_path:
/// z.string().min(1) })` (unknown keys stripped). Declared-key order, every issue
/// collected.
fn validate_rename_file(body: Value) -> Result<(String, String), Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    let old_path = string_min1_field(&obj, "old_path", &mut issues);
    let new_path = string_min1_field(&obj, "new_path", &mut issues);
    if issues.is_empty() {
        Ok((old_path, new_path))
    } else {
        Err(issues)
    }
}

/// `sendBadRequest(res, message, body)` → `HttpError(400, message, body)` →
/// `{ message, ...body }` (message first, then body fields in insertion order;
/// `undefined`/absent fields are dropped, which here means they are never
/// inserted).
fn bad_request_with_body(message: &str, body: Value) -> Response {
    let mut map = Map::new();
    map.insert("message".into(), Value::String(message.to_string()));
    if let Value::Object(b) = body {
        for (k, v) in b {
            map.insert(k, v);
        }
    }
    http::send_json(axum::http::StatusCode::BAD_REQUEST, &Value::Object(map))
}

/// Port of `renameFile` in `TasksFile.controller.ts`.
///
/// ```js
/// const { old_path, new_path } = req.body            // RenameFileRequestSchema
/// // zip guard (both sides) -> sendBadRequest('Files inside ZIP archives are read-only',
/// //   { code:'ZIP_READONLY', fileName: basename(old||new), folder: dirname(old||new) })
/// const prepared = await prepareRename(old_path, new_path)
/// if (prepared.error) -> sendBadRequest(String(error.code||'Rename failed'),
/// //   { code, fileName, folder })
/// if (prepared.skip)  -> sendOk(res)                 // "OK"
/// const diskSpaceError = await checkRenameDiskSpace(prepared)
/// if (diskSpaceError) -> sendBadRequest('NO_SPACE',
/// //   { code:'NO_SPACE', required, available, fileName, folder })
/// await moveFile(old_path, new_path); sendOk(res)    // "OK"
/// // catch -> HttpError(400, message||'Failed to rename file',
/// //   { code: code||'UNKNOWN', required, available, fileName: basename(new), folder: dirname(new) })
/// ```
///
/// Filesystem write, so it takes the migration `confirm=1` gate (Node has none,
/// but the live app always injects `confirm=1`).
pub async fn rename_file(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("rename a file");
    }
    let (old_path, new_path) = match validate_rename_file(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };

    // `isVirtualZipPath(String(old_path||'')) || isVirtualZipPath(String(new_path||''))`.
    if check_files_exist::is_virtual_zip_path_raw(&old_path)
        || check_files_exist::is_virtual_zip_path_raw(&new_path)
    {
        // `path.basename/dirname(String(old_path || new_path || ''))`.
        let src = if !old_path.is_empty() { &old_path } else { &new_path };
        return bad_request_with_body(
            "Files inside ZIP archives are read-only",
            json!({
                "code": "ZIP_READONLY",
                "fileName": win32_basename(src),
                "folder": win32_dirname(src),
            }),
        );
    }

    let prepared = move_file::prepare_rename(&old_path, &new_path);

    if let Some(code) = prepared.error_code.as_deref() {
        // `message = String(prepared.error.code || 'Rename failed')` — the code is
        // always a non-empty ERROR_CODES string here.
        return bad_request_with_body(
            code,
            json!({
                "code": code,
                "fileName": prepared.file_name,
                "folder": prepared.folder,
            }),
        );
    }

    if prepared.skip {
        return http::send_status_ok();
    }

    if let Some(disk) = move_file::check_rename_disk_space(&prepared) {
        return bad_request_with_body(
            "NO_SPACE",
            json!({
                "code": "NO_SPACE",
                "required": disk.required,
                "available": disk.available,
                "fileName": prepared.file_name,
                "folder": prepared.folder,
            }),
        );
    }

    match move_file::move_file(&old_path, &new_path) {
        Ok(()) => http::send_status_ok(),
        Err(err) => {
            // `catch` → `HttpError(400, apiErr.message || 'Failed to rename file',
            // { code: apiErr.code || 'UNKNOWN', required, available,
            //   fileName: basename(new_path), folder: dirname(new_path) })`.
            let mut map = Map::new();
            let message = if err.message.is_empty() {
                "Failed to rename file".to_string()
            } else {
                err.message
            };
            map.insert("message".into(), Value::String(message));
            map.insert(
                "code".into(),
                Value::String(if err.code.is_empty() {
                    "UNKNOWN".into()
                } else {
                    err.code
                }),
            );
            if let Some(req) = err.required {
                map.insert("required".into(), json!(req));
            }
            if let Some(av) = err.available {
                map.insert("available".into(), json!(av));
            }
            map.insert("fileName".into(), Value::String(win32_basename(&new_path)));
            map.insert("folder".into(), Value::String(win32_dirname(&new_path)));
            http::send_json(axum::http::StatusCode::BAD_REQUEST, &Value::Object(map))
        }
    }
}

// ---- POST /api/Task/openInExternalPlayer (read + launch) --------------------
//
// Port of `openInExternalPlayer` in `TasksFile.controller.ts`: resolve the
// media's chapters (from its marks) and spawn mpv/iina with an FFMETADATA
// chapters file. It only reads the library DB and launches a viewer — no
// library-data mutation — so, like `Mark/by-path`, it takes no `confirm=1` gate.

/// `OpenInExternalPlayerRequestSchema = z.object({ path: z.string().min(1),
/// player: z.enum(['mpv','iina']), mediaId: z.union([z.number(), z.string()])
/// .optional() })`. Returns `(path, player, mediaId)` where `mediaId` is `None`
/// when the key is absent.
fn validate_open_in_external_player(body: Value) -> Result<(String, String, Option<Value>), Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();

    // path: z.string().min(1)
    let path = string_min1_field(&obj, "path", &mut issues);

    // player: z.enum(['mpv', 'iina'])
    let player = match obj.get("player") {
        None => {
            issues.push(("player".into(), "Required".into()));
            String::new()
        }
        Some(Value::String(s)) if s == "mpv" || s == "iina" => s.clone(),
        Some(Value::String(s)) => {
            issues.push((
                "player".into(),
                format!("Invalid enum value. Expected 'mpv' | 'iina', received '{}'", s),
            ));
            String::new()
        }
        Some(other) => {
            issues.push((
                "player".into(),
                format!("Expected 'mpv' | 'iina', received {}", type_name(other)),
            ));
            String::new()
        }
    };

    // mediaId: z.union([z.number(), z.string()]).optional() — `.optional()`
    // admits only `undefined` (absent); an explicit `null` fails the union.
    let media_id: Option<Value> = match obj.get("mediaId") {
        None => None,
        Some(v @ Value::Number(_)) | Some(v @ Value::String(_)) => Some(v.clone()),
        Some(_) => {
            issues.push(("mediaId".into(), "Invalid input".into()));
            None
        }
    };

    if issues.is_empty() {
        Ok((path, player, media_id))
    } else {
        Err(issues)
    }
}

/// Project a `marksToChapters`/`resolveMarkChaptersForPath` chapter array
/// (`[{ title, time }]`) into the launcher's `Chapter` list.
fn chapters_from_value(chapters: &Value) -> Vec<Chapter> {
    chapters
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|c| {
                    let o = c.as_object()?;
                    let title = o
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let time = o.get("time").map(js_to_number).unwrap_or(f64::NAN);
                    Some(Chapter { title, time })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Port of `openInExternalPlayer` in `TasksFile.controller.ts`.
///
/// ```js
/// const player = String(req.body?.player || '')
/// const mediaPath = normalizeMediaPath(req.body?.path)
/// const mediaIdRaw = req.body?.mediaId
/// const mediaId = mediaIdRaw == null || mediaIdRaw === '' ? null : Number(mediaIdRaw)
/// if (player !== 'mpv' && player !== 'iina') -> sendBadRequest('player must be mpv or iina')
/// if (!mediaPath) -> sendBadRequest('path is required')
/// let chapters = (Number.isFinite(mediaId) && mediaId != null && mediaId > 0)
///   ? marksToChapters(marksRepo.findAllForVideo(mediaId))
///   : resolveMarkChaptersForPath(db, mediaPath).chapters
/// const result = await launchExternalPlayer({ player, mediaPath, chapters })
/// sendOk(res, result)                               // { player, chapters: N }
/// // catch ExternalPlayerError -> sendBadRequest(err.message, { code: err.code })
/// // catch other              -> sendAsClientError(err, 'Failed to open in external player')
/// ```
pub async fn open_in_external_player(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let (raw_path, player, media_id) =
        match validate_open_in_external_player(parse_body(&body)) {
            Ok(v) => v,
            Err(issues) => return http::send_validation_error(issues),
        };

    let media_path = normalize_media_path(&raw_path);

    // Defensive post-schema checks (the schema already enforces both).
    if player != "mpv" && player != "iina" {
        return http::send_bad_request("player must be mpv or iina");
    }
    if media_path.is_empty() {
        return http::send_bad_request("path is required");
    }

    // `mediaIdRaw == null || mediaIdRaw === '' ? null : Number(mediaIdRaw)`.
    let media_id_num: Option<f64> = match &media_id {
        None => None,
        Some(Value::String(s)) if s.is_empty() => None,
        Some(v) => Some(js_to_number(v)),
    };
    // `Number.isFinite(mediaId) && mediaId != null && mediaId > 0`.
    let use_marks = media_id_num.map(|n| n.is_finite() && n > 0.0).unwrap_or(false);

    let conn = match db::open_rw(&q.path) {
        Ok(c) => c,
        Err(e) => return http::send_server_error(e.to_string()),
    };

    let chapters_value = if use_marks {
        let n = media_id_num.unwrap();
        // `marksRepo.findAllForVideo(mediaId)` binds the raw number; the `mediaId`
        // column is INTEGER, so a non-integer id matches no rows (→ no marks).
        let marks = if n.fract() == 0.0 {
            match marks_repo::find_all_for_video(&conn, n as i64) {
                Ok(v) => v,
                Err(e) => return http::send_server_error(e.to_string()),
            }
        } else {
            Value::Array(Vec::new())
        };
        let marks_arr = marks.as_array().cloned().unwrap_or_default();
        mark::marks_to_chapters(&marks_arr)
    } else {
        match mark::resolve_mark_chapters_for_path(&conn, &media_path) {
            Ok(v) => v.get("chapters").cloned().unwrap_or(Value::Array(Vec::new())),
            Err(e) => return http::send_server_error(e.to_string()),
        }
    };
    drop(conn);

    let chapters = chapters_from_value(&chapters_value);

    match external_player::launch_external_player(&player, &media_path, &chapters) {
        Ok(result) => http::send_ok(&json!({
            "player": result.player,
            "chapters": result.chapters,
        })),
        Err(LaunchError::Player { code, message }) => {
            bad_request_with_body(&message, json!({ "code": code }))
        }
        Err(LaunchError::Other(msg)) => {
            http::send_bad_request(&client_error(msg, "Failed to open in external player"))
        }
    }
}
