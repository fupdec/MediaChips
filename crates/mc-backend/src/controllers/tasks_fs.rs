//! Filesystem task endpoints — a port of the pure-FS handlers in
//! `api/controllers/tasks/TasksDatabase.controller.ts`:
//!
//!   POST /api/Task/getFolderSize     (FolderSizeRequestSchema)    -> { size }
//!   POST /api/Task/getDatabaseSizes  (DatabaseSizesRequestSchema) -> { sizes, backupCounts }
//!
//! Both only read the filesystem (never the database), so — like `/api/Media/thumbs`
//! — they take no `confirm` gate and derive their roots from the active library on
//! disk. The library folder is the parent of the `?path=` sqlite file (Node's
//! `db.path`); the databases root is that folder's parent (Node's
//! `db.path_databases`).

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::Bytes;
use axum::extract::Query;
use axum::response::Response;
use serde_json::{json, Map, Value};

use regex::Regex;

use crate::controllers::media::{PathQuery, WriteQuery};
use crate::db;
use crate::http;
use crate::paths::{normalize_media_path, win32_dirname, win32_join, win32_normalize};
use crate::services::check_files_exist::is_virtual_zip_path_raw;
use crate::services::config_file;
use crate::services::directory_size::get_directory_size;
use crate::services::directory_size_cache;
use crate::services::library_compaction;
use crate::services::library_merge::{self, MergeParams};
use crate::services::open_path::open_path_in_file_manager;
use crate::services::zip_gallery::{collect_files_with_zip_galleries, CollectError};
use crate::validation::{js_extname, js_id_string, order_like_js_object, type_name};

type Issues = Vec<(String, String)>;

/// `GENERATED_MEDIA_FOLDERS` from `shared/generatedMediaFolders.ts`: the folder
/// key accepted by `getFolderSize`/`clearData` and its path relative to the
/// library folder.
fn generated_media_folder(key: &str) -> Option<&'static str> {
    match key {
        "thumbs" => Some("media/videos/thumbs"),
        "grids" => Some("media/videos/grids"),
        "marks" => Some("media/videos/marks"),
        "faces" => Some("media/videos/faces"),
        "image-thumbs" => Some("media/images/thumbs"),
        "audio-thumbs" => Some("media/audios/thumbs"),
        _ => None,
    }
}

/// `req.body` as a JSON value (`express.json()` yields `{}` for an empty body).
fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

/// `FolderSizeRequestSchema = z.object({ folder: z.string().min(1) })`. Returns
/// the folder key on success.
fn validate_folder_size(body: Value) -> Result<String, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    match obj.get("folder") {
        None => Err(vec![("folder".into(), "Required".into())]),
        Some(Value::String(s)) if s.is_empty() => Err(vec![(
            "folder".into(),
            "String must contain at least 1 character(s)".into(),
        )]),
        Some(Value::String(s)) => Ok(s.clone()),
        Some(other) => Err(vec![(
            "folder".into(),
            format!("Expected string, received {}", type_name(other)),
        )]),
    }
}

/// `DatabaseSizesRequestSchema = z.object({ ids: z.array(z.union([z.string(),
/// z.number()])).min(1) })`. zod validates every element (`invalid_union` →
/// "Invalid input") before the `.min(1)` length check, so element issues precede
/// the length issue (and an empty array yields only the length issue). Returns the
/// surviving id values on success.
fn validate_database_sizes(body: Value) -> Result<Vec<Value>, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    let items = match obj.get("ids") {
        None => return Err(vec![("ids".into(), "Required".into())]),
        Some(Value::Array(a)) => a,
        Some(other) => {
            return Err(vec![(
                "ids".into(),
                format!("Expected array, received {}", type_name(other)),
            )])
        }
    };
    let mut issues: Issues = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if !matches!(item, Value::Number(_) | Value::String(_)) {
            issues.push((format!("ids.{i}"), "Invalid input".into()));
        }
    }
    if items.is_empty() {
        issues.push((
            "ids".into(),
            "Array must contain at least 1 element(s)".into(),
        ));
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(items.clone())
}

/// `countBackupArchives(dbDir)`: files directly under `<dbDir>/backups` whose
/// `path.extname` is exactly `.zip` (case-sensitive). A missing or unreadable
/// folder counts as `0`.
fn count_backup_archives(db_dir: &Path) -> u64 {
    let backups = db_dir.join("backups");
    if !backups.exists() {
        return 0;
    }
    match std::fs::read_dir(&backups) {
        Ok(entries) => entries
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_str()
                    .map(|n| js_extname(n) == ".zip")
                    .unwrap_or(false)
            })
            .count() as u64,
        Err(_) => 0,
    }
}

/// `POST /api/Task/getFolderSize` → `{ size }` (or 400 `Unknown folder type`).
pub async fn get_folder_size(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let folder = match validate_folder_size(parse_body(&body)) {
        Ok(f) => f,
        Err(issues) => return http::send_validation_error(issues),
    };
    // `resolveGeneratedFolderPath(folder)` → `path.join(<library folder>, rel)`.
    let rel = match generated_media_folder(&folder) {
        Some(r) => r,
        None => return http::send_bad_request("Unknown folder type"),
    };
    let lib_dir = Path::new(&q.path)
        .parent()
        .and_then(|p| p.to_str())
        .unwrap_or("");
    let dir = win32_join(&[lib_dir, rel]);
    let size = get_directory_size(Path::new(&dir));
    http::send_ok(&json!({ "size": size }))
}

/// `resolveDatabaseDir(id)`: `<databases root>/<id>` when `id` is a plain
/// folder name (`path.basename(key) === key`, not `.` / `..`), else `None`.
fn resolve_database_dir(databases_root: &str, key: &str) -> Option<String> {
    let b = key.as_bytes();
    let has_drive = b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
    if databases_root.is_empty()
        || key.is_empty()
        || key == "."
        || key == ".."
        || key.contains(['/', '\\'])
        || has_drive
    {
        return None;
    }
    Some(win32_join(&[databases_root, key]))
}

/// `POST /api/Task/getDatabaseSizes` → `{ sizes, backupCounts, reclaimable }`. Each id's folder
/// is `<databases root>/<String(id)>`; `sizes[key]` is its recursive byte size and
/// `backupCounts[key]` its `.zip` backup count. Both objects are emitted in JS
/// object key order (numeric-string keys ascending, then the rest as inserted).
///
/// Folder walks go through the process-wide size cache (TTL + concurrency 2) so the
/// settings page can ask for every library at once without flooding the disk.
pub async fn get_database_sizes(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    let ids = match validate_database_sizes(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    // `db.path_databases` = the folder holding every library folder = the parent of
    // the active library folder (which is the parent of the sqlite file).
    let databases_root = Path::new(&q.path)
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.to_str())
        .unwrap_or("")
        .to_string();

    // Measure libraries in parallel; the cache caps concurrent walks at 2.
    // Preserve request id order when building the response maps (Promise.all order).
    let mut handles = Vec::with_capacity(ids.len());
    for (index, id) in ids.iter().enumerate() {
        let key = js_id_string(id);
        let databases_root = databases_root.clone();
        handles.push(std::thread::spawn(move || {
            let Some(db_dir) = resolve_database_dir(&databases_root, &key) else {
                return (index, key, 0u64, 0u64, 0u64);
            };
            let file = win32_join(&[db_dir.as_str(), "db.sqlite"]);
            let size = directory_size_cache::library_sizes()
                .get(Path::new(&db_dir))
                .unwrap_or(0);
            let backups = count_backup_archives(Path::new(&db_dir));
            let reclaimable = library_compaction::reclaimable_bytes(Path::new(&file));
            (index, key, size, backups, reclaimable)
        }));
    }

    let mut ordered: Vec<Option<(String, u64, u64, u64)>> = vec![None; ids.len()];
    for handle in handles {
        if let Ok((index, key, size, backups, reclaim)) = handle.join() {
            if let Some(slot) = ordered.get_mut(index) {
                *slot = Some((key, size, backups, reclaim));
            }
        }
    }

    let mut sizes = Map::new();
    let mut backup_counts = Map::new();
    let mut reclaimable = Map::new();
    for entry in ordered.into_iter().flatten() {
        let (key, size, backups, reclaim) = entry;
        sizes.insert(key.clone(), json!(size));
        backup_counts.insert(key.clone(), json!(backups));
        reclaimable.insert(key, json!(reclaim));
    }
    http::send_ok(&json!({
        "sizes": Value::Object(order_like_js_object(sizes)),
        "backupCounts": Value::Object(order_like_js_object(backup_counts)),
        "reclaimable": Value::Object(order_like_js_object(reclaimable)),
    }))
}

/// `POST /api/Task/compactDatabase` → `{before, after}` byte sizes. The active
/// library is held exclusively meanwhile (other requests get 409); an inactive
/// one is not open anywhere.
pub async fn compact_database(Query(q): Query<PathQuery>, body: Bytes) -> Response {
    // `CompactDatabaseRequestSchema = z.object({ id: z.string().min(1) })`.
    let id = match validate_delete_db(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let Some(db_dir) = resolve_database_dir(&databases_root_of(&q.path), &id) else {
        return http::send_bad_request("Invalid database id");
    };
    let file = win32_join(&[db_dir.as_str(), "db.sqlite"]);
    let file = Path::new(&file).to_path_buf();
    if !file.exists() {
        return http::send_bad_request("Invalid database id");
    }
    let space = match library_compaction::measure_database(&file) {
        Ok(Some(s)) => s,
        Ok(None) => return http::send_not_found("Database not found"),
        Err(e) => return http::send_bad_request(client_error(e, "Failed to compact the library")),
    };
    let free = |d: &Path| crate::services::move_file::get_free_disk_space(&d.to_string_lossy());
    if !library_compaction::has_room_to_compact(&file, space, free) {
        return http::send_json(
            axum::http::StatusCode::CONFLICT,
            &json!({ "message": "Not enough free disk space to compact the library", "code": "not_enough_space" }),
        );
    }
    let same = |a: &str| win32_normalize(a).trim_end_matches(['/', '\\']).to_string();
    let lib_dir = library_dir_of(&q.path);
    let is_active = !lib_dir.is_empty() && same(&lib_dir) == same(&db_dir);
    // VACUUM takes seconds on a large library; keep the runtime responsive.
    let run = || tokio::task::block_in_place(|| library_compaction::compact_database_file(&file));
    let result = if is_active {
        match crate::services::library_maintenance::with_exclusive_library_operation(
            crate::services::library_maintenance::ExclusiveKind::Compact,
            crate::services::library_maintenance::EXCLUSIVE_TIMEOUT,
            run,
        )
        .await
        {
            Ok(r) => r,
            Err(e) => return e.into_response(),
        }
    } else {
        run()
    };
    match result {
        Ok(r) => {
            directory_size_cache::library_sizes().invalidate(Some(Path::new(&db_dir)));
            http::send_ok(&r.to_json())
        }
        Err(e) => http::send_bad_request(client_error(e, "Failed to compact the library")),
    }
}

// ---------------------------------------------------------------------------
// POST /api/Task/getFileList (GetFileListRequestSchema) -> { files, skippedZips }
// ---------------------------------------------------------------------------

struct GetFileListInput {
    path: String,
    filter: String,
    excluded: Vec<String>,
    expand_zips: bool,
    extensions: Vec<String>,
}

/// `z.string().min(1)` on `obj[key]`: pushes the matching zod issue on failure.
fn string_min1(obj: &Map<String, Value>, key: &str, issues: &mut Issues) -> Option<String> {
    match obj.get(key) {
        None => {
            issues.push((key.into(), "Required".into()));
            None
        }
        Some(Value::String(s)) if s.is_empty() => {
            issues.push((
                key.into(),
                "String must contain at least 1 character(s)".into(),
            ));
            None
        }
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(other)),
            ));
            None
        }
    }
}

/// `z.array(z.string()).optional()` on `obj[key]`. Absent → `None` (undefined);
/// an explicit `null` or non-array value is an error, as is any non-string
/// element (reported at `key.{i}`).
fn opt_string_array(obj: &Map<String, Value>, key: &str, issues: &mut Issues) -> Option<Vec<String>> {
    match obj.get(key) {
        None => None,
        Some(Value::Array(items)) => {
            let mut out: Vec<String> = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                match item {
                    Value::String(s) => out.push(s.clone()),
                    other => issues.push((
                        format!("{key}.{i}"),
                        format!("Expected string, received {}", type_name(other)),
                    )),
                }
            }
            Some(out)
        }
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected array, received {}", type_name(other)),
            ));
            None
        }
    }
}

/// `z.boolean().optional()` on `obj[key]`.
fn opt_bool(obj: &Map<String, Value>, key: &str, issues: &mut Issues) -> Option<bool> {
    match obj.get(key) {
        None => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected boolean, received {}", type_name(other)),
            ));
            None
        }
    }
}

/// `GetFileListRequestSchema = z.object({ path: string.min(1), filter:
/// string.min(1), excluded: array(string).optional, expandZips: boolean.optional,
/// extensions: array(string).optional })`. Issues follow field declaration order.
fn validate_get_file_list(body: Value) -> Result<GetFileListInput, Issues> {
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

    let path = string_min1(&obj, "path", &mut issues);
    let filter = string_min1(&obj, "filter", &mut issues);
    let excluded = opt_string_array(&obj, "excluded", &mut issues);
    let expand_zips = opt_bool(&obj, "expandZips", &mut issues);
    let extensions = opt_string_array(&obj, "extensions", &mut issues);

    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(GetFileListInput {
        path: path.unwrap(),
        filter: filter.unwrap(),
        excluded: excluded.unwrap_or_default(),
        expand_zips: expand_zips.unwrap_or(false),
        extensions: extensions.unwrap_or_default(),
    })
}

/// `new RegExp(regexObj)`: the pattern source `JSON.parse(filter)` yields. The
/// real client sends a JSON-encoded string; other JSON scalars follow JS
/// `String(...)` coercion, and an object/array falls back to its JS form.
fn regex_source(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".to_string(),
        Value::Array(items) => items
            .iter()
            .map(|v| match v {
                Value::Null => String::new(),
                other => regex_source(other),
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

/// `POST /api/Task/getFileList` → `{ files, skippedZips }`. Lists loose media
/// files matching `filter` under `path`, optionally expanding `.zip` galleries
/// into virtual image paths.
pub async fn get_file_list(body: Bytes) -> Response {
    let input = match validate_get_file_list(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };

    let entry_path = normalize_media_path(&input.path);

    // `JSON.parse(req.body.filter)` then `new RegExp(...)` both run before the
    // controller's try/catch, so either failing is an unhandled throw → 500.
    let filter_value: Value = match serde_json::from_str(&input.filter) {
        Ok(v) => v,
        Err(_) => return http::send_server_error("Internal Server Error"),
    };
    let regex = match Regex::new(&regex_source(&filter_value)) {
        Ok(r) => r,
        Err(_) => return http::send_server_error("Internal Server Error"),
    };

    // `extensions.map(ext => String(ext||'').trim().toLowerCase().replace(/^\./,''))
    //   .filter(Boolean)`.
    let extensions: Vec<String> = input
        .extensions
        .iter()
        .filter_map(|ext| {
            let cleaned = ext.trim().to_lowercase();
            let cleaned = cleaned.strip_prefix('.').unwrap_or(&cleaned).to_string();
            if cleaned.is_empty() {
                None
            } else {
                Some(cleaned)
            }
        })
        .collect();

    let expand_zips = input.expand_zips && !extensions.is_empty();

    match collect_files_with_zip_galleries(
        &entry_path,
        &regex,
        &input.excluded,
        &extensions,
        expand_zips,
    ) {
        Ok(result) => {
            let files: Vec<Value> = result.files.into_iter().map(Value::String).collect();
            http::send_ok(&json!({ "files": files, "skippedZips": result.skipped }))
        }
        // `message === 'not directory'` → 400 'not directory'.
        Err(CollectError::NotDirectory) => http::send_bad_request("not directory"),
        // Any other error → `sendAsClientError(error, 'Failed to list files')` = 400.
        Err(CollectError::Lstat(msg)) => http::send_bad_request(msg),
    }
}

/// `OpenPathRequestSchema = z.object({ path: z.string().min(1), isDir:
/// z.boolean().optional() })`. Issues follow field declaration order.
struct OpenPathInput {
    path: String,
    is_dir: bool,
}

fn validate_open_path(body: Value) -> Result<OpenPathInput, Issues> {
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
    let path = string_min1(&obj, "path", &mut issues);
    let is_dir = opt_bool(&obj, "isDir", &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(OpenPathInput {
        path: path.unwrap(),
        is_dir: is_dir.unwrap_or(false),
    })
}

/// `POST /api/Task/openPath` → reveal/open a path in the OS file manager.
///
/// ```js
/// const rawPath = path.normalize(req.body.path)
/// if (isVirtualZipPath(String(req.body.path||'')) || isVirtualZipPath(rawPath))
///   return sendBadRequest(res, 'Cannot open files inside ZIP archives in the system file manager')
/// const revealInFolder = Boolean(req.body.isDir)
/// const entryPath = revealInFolder ? path.dirname(rawPath) : rawPath
/// // shouldUseOsOpenCommands() is always true here (no Electron):
/// await openPathInFileManager(revealInFolder ? rawPath : entryPath, {revealInFolder})
/// return sendOk(res)              // catch -> fail(message || 'Failed to open path')
/// ```
pub async fn open_path(body: Bytes) -> Response {
    let input = match validate_open_path(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };

    // `path.normalize(req.body.path)`.
    let raw_path = win32_normalize(&input.path);

    // The zip guard receives both the raw body value and the normalized path.
    if is_virtual_zip_path_raw(&input.path) || is_virtual_zip_path_raw(&raw_path) {
        return http::send_bad_request(
            "Cannot open files inside ZIP archives in the system file manager",
        );
    }

    // Programs, scripts and app bundles are shown in their folder, never launched
    // (the Tauri shell opens paths through this route).
    let reveal_in_folder = input.is_dir || crate::services::open_path::is_launchable_path(&raw_path);
    let entry_path = if reveal_in_folder {
        win32_dirname(&raw_path)
    } else {
        raw_path.clone()
    };

    // `openPathInFileManager(revealInFolder ? rawPath : entryPath, {revealInFolder})`.
    let open_target: &str = if reveal_in_folder {
        &raw_path
    } else {
        &entry_path
    };
    match open_path_in_file_manager(open_target, reveal_in_folder) {
        Ok(()) => http::send_status_ok(),
        Err(msg) => {
            // `fail(apiErrorMessage(err) || 'Failed to open path')`.
            let message = if msg.is_empty() {
                "Failed to open path".to_string()
            } else {
                msg
            };
            http::send_bad_request(message)
        }
    }
}

// ---------------------------------------------------------------------------
// POST /api/Task/deleteDb     (DeleteDbRequestSchema)    -> text "successfully deleted"
// POST /api/Task/duplicateDb  (DuplicateDbRequestSchema) -> { database }
// POST /api/Task/clearData    (ClearDataRequestSchema)   -> "OK"
//
// All three mutate the filesystem (and `clearData` also the DB), so they take the
// migration `confirm=1` write-gate. Node has no such gate; in the live app the
// `inject_library` middleware always supplies `confirm=1`.
// ---------------------------------------------------------------------------

/// `db.path_databases`: the folder holding every library folder = the parent of
/// the active library folder (itself the parent of the `?path=` sqlite file).
fn databases_root_of(path: &str) -> String {
    Path::new(path)
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.to_str())
        .unwrap_or("")
        .to_string()
}

/// `db.path`: the active library folder = the parent of the `?path=` sqlite file.
fn library_dir_of(path: &str) -> String {
    Path::new(path)
        .parent()
        .and_then(|p| p.to_str())
        .unwrap_or("")
        .to_string()
}

/// `apiErrorMessage(err) || fallback`.
fn client_error(message: String, fallback: &str) -> String {
    if message.is_empty() {
        fallback.to_string()
    } else {
        message
    }
}

/// Current wall-clock time in milliseconds (`Date.now()`).
fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// `rimraf(target)`: recursively remove a file or directory. A missing path
/// resolves successfully (rimraf never errors on ENOENT).
fn rimraf(target: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(target) {
        Ok(meta) => {
            if meta.is_dir() {
                std::fs::remove_dir_all(target)
            } else {
                std::fs::remove_file(target)
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// `z.string().min(1).optional()` on `obj[key]`. Absent → `None` (undefined); an
/// explicit `null` or non-string value is an error; an empty string fails
/// `.min(1)`.
fn opt_string_min1(obj: &Map<String, Value>, key: &str, issues: &mut Issues) -> Option<String> {
    match obj.get(key) {
        None => None,
        Some(Value::String(s)) if s.is_empty() => {
            issues.push((
                key.into(),
                "String must contain at least 1 character(s)".into(),
            ));
            None
        }
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => {
            issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(other)),
            ));
            None
        }
    }
}

/// `DeleteDbRequestSchema = z.object({ id: z.string().min(1) })`.
fn validate_delete_db(body: Value) -> Result<String, Issues> {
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
    let id = string_min1(&obj, "id", &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(id.unwrap())
}

/// `POST /api/Task/deleteDb` → text `"successfully deleted"`.
pub async fn delete_db(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    let id = match validate_delete_db(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete a database");
    }

    // `dbDir = path.join(db.path_databases, String(req.body.id))`.
    let db_dir = win32_join(&[databases_root_of(&q.path).as_str(), id.as_str()]);
    match rimraf(Path::new(&db_dir)) {
        Ok(()) => {
            directory_size_cache::library_sizes().invalidate(Some(Path::new(&db_dir)));
            http::send_text_html("successfully deleted")
        }
        Err(e) => http::send_bad_request(client_error(e.to_string(), "Request failed")),
    }
}

/// `ClearDataRequestSchema = z.object({ imageType: z.string().min(1) })`.
fn validate_clear_data(body: Value) -> Result<String, Issues> {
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
    let image_type = string_min1(&obj, "imageType", &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(image_type.unwrap())
}

/// `POST /api/Task/clearData`: wipe a generated-media folder (and, for `faces`,
/// the `faces` table). → `"OK"` (or 400 `Unknown folder type` / failure message).
pub async fn clear_data(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    let image_type = match validate_clear_data(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("clear generated data");
    }

    // `resolveGeneratedFolderPath(imageType)` → `path.join(<library folder>, rel)`.
    let rel = match generated_media_folder(&image_type) {
        Some(r) => r,
        None => return http::send_bad_request("Unknown folder type"),
    };
    let del_path = win32_join(&[library_dir_of(&q.path).as_str(), rel]);
    let del_path = Path::new(&del_path);

    // `await rmrf(delPath)` then recreate the (now-missing) folder.
    if let Err(e) = rimraf(del_path) {
        return http::send_bad_request(client_error(e.to_string(), "Request failed"));
    }
    if !del_path.exists() {
        if let Err(e) = std::fs::create_dir_all(del_path) {
            return http::send_bad_request(client_error(e.to_string(), "Request failed"));
        }
    }

    // `if (imageType === 'faces' && db.sqlite) db.sqlite.prepare('DELETE FROM faces').run()`.
    if image_type == "faces" {
        match db::open_rw(&q.path) {
            Ok(conn) => {
                if let Err(e) = conn.execute("DELETE FROM faces", []) {
                    return http::send_bad_request(client_error(e.to_string(), "Request failed"));
                }
            }
            Err(e) => {
                return http::send_bad_request(client_error(e.to_string(), "Request failed"))
            }
        }
    }

    directory_size_cache::library_sizes().invalidate(None);
    http::send_status_ok()
}

/// Validated `DuplicateDbRequestSchema` body.
struct DuplicateDbInput {
    id: String,
    name: Option<String>,
    icon: Option<String>,
    include_generated_cache: Option<bool>,
}

/// `DuplicateDbRequestSchema = z.object({ id: string.min(1), name?: string.min(1),
/// icon?: string.min(1), includeGeneratedCache?: boolean })`. Issues follow field
/// declaration order.
fn validate_duplicate_db(body: Value) -> Result<DuplicateDbInput, Issues> {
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
    let id = string_min1(&obj, "id", &mut issues);
    let name = opt_string_min1(&obj, "name", &mut issues);
    let icon = opt_string_min1(&obj, "icon", &mut issues);
    let include_generated_cache = opt_bool(&obj, "includeGeneratedCache", &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(DuplicateDbInput {
        id: id.unwrap(),
        name,
        icon,
        include_generated_cache,
    })
}

/// `SQLITE_SIDE_FILES` + `ALWAYS_SKIP_TOP_DIRS` + the generated-cache skip set from
/// `duplicateDatabase.ts`'s `shouldCopyDatabasePath`.
fn should_copy_database_path(relative: &str, include_generated_cache: bool) -> bool {
    if relative.is_empty() || relative == "." {
        return true;
    }
    let normalized: Vec<&str> = relative.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
    let base_name = normalized.last().copied().unwrap_or("");

    if base_name == "db.sqlite-wal" || base_name == "db.sqlite-shm" {
        return false;
    }
    if normalized.first() == Some(&"backups") {
        return false;
    }

    if !include_generated_cache {
        let joined = normalized.join("/");
        // `getGeneratedCacheSkipPaths()` = ['transcode_cache', ...GENERATED_MEDIA_FOLDERS].
        let skips = [
            "transcode_cache",
            "media/videos/thumbs",
            "media/videos/grids",
            "media/videos/marks",
            "media/videos/faces",
            "media/images/thumbs",
            "media/audios/thumbs",
        ];
        for skip in skips {
            let skip_norm: String = skip
                .split(['/', '\\'])
                .collect::<Vec<_>>()
                .join("/");
            if joined == skip_norm || joined.starts_with(&format!("{skip_norm}/")) {
                return false;
            }
        }
    }

    true
}

/// `copyDatabaseDirectory({ sourceDir, destDir, includeGeneratedCache })`. Mirrors
/// `fse.copy` with `overwrite:false, errorOnExist:true` and the filter above; on
/// any failure the partially-written `destDir` is removed and the error returned.
fn copy_database_directory(
    source_dir: &Path,
    dest_dir: &Path,
    include_generated_cache: bool,
) -> Result<(), String> {
    if !source_dir.exists() {
        return Err("Source database folder not found".into());
    }
    if dest_dir.exists() {
        return Err("Destination database folder already exists".into());
    }
    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;

    let result = copy_filtered(source_dir, dest_dir, &mut Vec::new(), include_generated_cache);
    if let Err(e) = result {
        let _ = rimraf(dest_dir);
        return Err(e);
    }
    Ok(())
}

/// Recursive worker: copy the contents of `src` into `dst`, consulting
/// `should_copy_database_path` for the relative path (components joined with `/`)
/// of each entry. `errorOnExist` is satisfied because `copy_database_directory`
/// guarantees `dst` did not previously exist.
fn copy_filtered(
    src: &Path,
    dst: &Path,
    rel: &mut Vec<String>,
    include_generated_cache: bool,
) -> Result<(), String> {
    let entries = std::fs::read_dir(src).map_err(|e| e.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let name = name.to_string_lossy().to_string();
        rel.push(name.clone());
        let relative = rel.join("/");
        let keep = should_copy_database_path(&relative, include_generated_cache);
        if keep {
            let child_src = entry.path();
            let child_dst = dst.join(&name);
            let file_type = entry.file_type().map_err(|e| e.to_string())?;
            if file_type.is_dir() {
                std::fs::create_dir_all(&child_dst).map_err(|e| e.to_string())?;
                copy_filtered(&child_src, &child_dst, rel, include_generated_cache)?;
            } else {
                std::fs::copy(&child_src, &child_dst).map_err(|e| e.to_string())?;
            }
        }
        rel.pop();
    }
    Ok(())
}

/// `POST /api/Task/duplicateDb` → `{ database }` (the new library's config entry).
pub async fn duplicate_db(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    let input = match validate_duplicate_db(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("duplicate a database");
    }

    let source_id = input.id;
    let databases_path = databases_root_of(&q.path);

    // `if (!sourceId || !databasesPath)` — sourceId is min(1), databasesPath is the
    // active library's parent; both are present in practice.
    if source_id.is_empty() || databases_path.is_empty() {
        return http::send_bad_request("Database id required");
    }

    let source_dir = win32_join(&[databases_path.as_str(), source_id.as_str()]);
    if !Path::new(&source_dir).exists() {
        return http::send_bad_request("Source database folder not found");
    }

    // `config = loadConfigFile(getAppConfigPath()).config || createDefaultConfig()`.
    // `createDefaultConfig()`'s single entry has a fresh non-matching id, so when
    // the config is absent/invalid the lookup below simply fails to find `sourceId`.
    let config = config_file::load_config_file(&config_file::get_app_config_path());
    let databases: Vec<Value> = config
        .as_ref()
        .and_then(|c| c.get("databases"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let source_entry = databases
        .iter()
        .find(|e| e.get("id").and_then(Value::as_str) == Some(source_id.as_str()));
    let source_entry = match source_entry {
        Some(e) => e,
        None => return http::send_bad_request("Source database not found in config"),
    };

    let include_generated_cache = input.include_generated_cache != Some(false);

    // `requestedName || `${sourceEntry.name} (copy)``.
    let source_name = source_entry
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("");
    let name = match input.name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(n) => n.to_string(),
        None => format!("{source_name} (copy)"),
    };

    // `icon = requestedIcon.trim() || sourceEntry.icon`.
    let source_icon = source_entry
        .get("icon")
        .and_then(Value::as_str)
        .map(|s| s.to_string());
    let icon = match input.icon.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(ic) => Some(ic.to_string()),
        None => source_icon,
    };

    let new_id = format!("{:x}", now_millis());
    let dest_dir = win32_join(&[databases_path.as_str(), new_id.as_str()]);

    // `isActiveSource` → best-effort WAL checkpoint of the source before copying so
    // the copy captures committed data. The active library is the one `?path=`
    // points at; the config entry's `active` flag is the other signal Node uses.
    let source_db_file = win32_join(&[source_dir.as_str(), "db.sqlite"]);
    let is_active_by_path = win32_normalize(&source_db_file) == win32_normalize(&q.path);
    let is_active_by_flag = source_entry.get("active") == Some(&Value::Bool(true));
    if (is_active_by_path || is_active_by_flag) && Path::new(&source_db_file).exists() {
        if let Ok(conn) = db::open_rw(&source_db_file) {
            // Best-effort, like Node's try/catch around `pragma('wal_checkpoint(TRUNCATE)')`.
            let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        }
    }

    if let Err(e) = copy_database_directory(
        Path::new(&source_dir),
        Path::new(&dest_dir),
        include_generated_cache,
    ) {
        return http::send_bad_request(client_error(e, "Failed to duplicate database"));
    }

    // `{ id, name, active: false, createdAt, ...(icon ? {icon} : {}) }`.
    let mut database = Map::new();
    database.insert("id".into(), Value::String(new_id));
    database.insert("name".into(), Value::String(name));
    database.insert("active".into(), Value::Bool(false));
    database.insert("createdAt".into(), json!(now_millis() as i64));
    if let Some(ic) = icon {
        database.insert("icon".into(), Value::String(ic));
    }

    http::send_ok(&json!({ "database": Value::Object(database) }))
}

/// Validated `MergeLibraryRequestSchema` body.
struct MergeLibraryInput {
    source_database_id: String,
    copy_generated_assets: Option<bool>,
}

/// `MergeLibraryRequestSchema = z.object({ sourceDatabaseId: z.string().min(1),
/// copyGeneratedAssets: z.boolean().optional() })`.
fn validate_merge_library(body: Value) -> Result<MergeLibraryInput, Issues> {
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
    let source_database_id = string_min1(&obj, "sourceDatabaseId", &mut issues);
    let copy_generated_assets = opt_bool(&obj, "copyGeneratedAssets", &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    Ok(MergeLibraryInput {
        source_database_id: source_database_id.unwrap(),
        copy_generated_assets,
    })
}

/// A single `{type:'error', message}` NDJSON body (status 200), matching the
/// controller's streamed error events.
fn ndjson_error(message: &str) -> Response {
    http::send_ndjson(&[json!({ "type": "error", "message": message })])
}

/// `POST /api/Task/streamMergeLibrary`: fold a source library into the active
/// library. A port of `TasksDatabase.controller.ts#streamMergeLibrary`: validate
/// (400 JSON) → confirm gate → stream NDJSON progress and a final
/// `{type:'complete', ...counts}` (or `{type:'error', message}`).
pub async fn stream_merge_library(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    let input = match validate_merge_library(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("merge a library");
    }

    // `sourceDatabaseId = String(body.sourceDatabaseId ?? '').trim()`.
    let source_id = input.source_database_id.trim().to_string();
    // `databasesPath = db.path_databases ?? ''`.
    let databases_path = databases_root_of(&q.path);
    if source_id.is_empty() || databases_path.is_empty() {
        return ndjson_error("Source database id required");
    }

    // `db.config?.id` — the active library id is the name of its own folder.
    let target_library_path = library_dir_of(&q.path);
    let active_id = Path::new(&target_library_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    if active_id == source_id {
        return ndjson_error("Cannot import a library into itself");
    }

    // `loadConfigFile(getAppConfigPath())` → find the source entry.
    let config = config_file::load_config_file(&config_file::get_app_config_path());
    let databases: Vec<Value> = config
        .as_ref()
        .and_then(|c| c.get("databases"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let found = databases
        .iter()
        .any(|e| e.get("id").and_then(Value::as_str) == Some(source_id.as_str()));
    if !found {
        return ndjson_error("Source database not found in config");
    }

    // `sourceDbFile = join(databasesPath, id, 'db.sqlite')`.
    let source_library_path = win32_join(&[databases_path.as_str(), source_id.as_str()]);
    let source_db_file = win32_join(&[source_library_path.as_str(), "db.sqlite"]);
    if !Path::new(&source_db_file).exists() {
        return ndjson_error("Source database file not found");
    }

    // `copyGeneratedAssets = body.copyGeneratedAssets !== false` (the `!== 0` /
    // `!== '0'` arms are unreachable after the boolean schema).
    let copy_assets = input.copy_generated_assets != Some(false);

    let mut events: Vec<Value> = Vec::new();
    events.push(json!({
        "type": "progress",
        "phase": "starting",
        "processed": 0,
        "total": 0,
    }));

    let params = MergeParams {
        source_db_path: &source_db_file,
        source_library_path: &source_library_path,
        target_library_path: &target_library_path,
        copy_assets,
    };

    // `importLibraryIntoActive` runs inside `withExclusiveLibraryOperation('import')`:
    // other requests get 409 while it runs; already held / busy -> error event.
    let merged = crate::services::library_maintenance::with_exclusive_library_operation(
        crate::services::library_maintenance::ExclusiveKind::Import,
        crate::services::library_maintenance::EXCLUSIVE_TIMEOUT,
        || {
            let target = db::open_rw(&q.path).map_err(|e| e.to_string())?;
            library_merge::run_merge(&target, params, &mut events)
        },
    )
    .await
    .unwrap_or_else(|e| Err(e.message.to_string()));

    match merged {
        Ok(result) => {
            directory_size_cache::library_sizes().invalidate(None);
            let mut complete = Map::new();
            complete.insert("type".into(), Value::String("complete".into()));
            if let Value::Object(counts) = result {
                for (k, v) in counts {
                    complete.insert(k, v);
                }
            }
            events.push(Value::Object(complete));
        }
        Err(msg) => {
            events.push(json!({
                "type": "error",
                "message": client_error(msg, "Library merge failed"),
            }));
        }
    }

    http::send_ndjson(&events)
}
