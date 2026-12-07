//! `api/controllers/tasks/TasksBackups.controller.ts` — the library backup
//! bucket. Ported byte-for-byte: `getBackups` (a pure filesystem listing that
//! never opens the database, so no `confirm` gate) plus the three filesystem-
//! write endpoints `deleteBackup`, `importBackup` and `exportBackup` (each
//! `confirm=1`-gated).
//!
//! Ported *functionally* (bytes not oracle-compared — see
//! `services/backup_archive.rs`): `createBackup` (zip the library) and
//! `restoreBackup` (wipe + extract). The Node `restoreBackup` closes and reloads
//! a global database connection; the Rust backend opens a connection per request,
//! so there is nothing to close/reload.
//!
//! Deferred: the legacy (v≤0.11.3) **LowDB** migration that `restoreBackup`
//! triggers when the archive contains a `dbs.json` — it reads an entirely
//! separate `app_folder/userfiles` data layout (the pre-sqlite app), the same
//! Tauri/first-launch layer as the deferred `update-config`/`switch-database`.
//! Such an archive is detected and rejected here rather than silently extracted
//! as if it were a sqlite backup.

use crate::controllers::media::WriteQuery;
use crate::http;
use crate::paths::{normalize_user_path, win32_basename, win32_join};
use crate::services::backup_archive;
use crate::validation::{js_extname, js_to_fixed_2, type_name};
use axum::body::Bytes;
use axum::extract::Query;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::path::Path;

type Issues = Vec<(String, String)>;

#[derive(Deserialize)]
pub struct PathQuery {
    pub path: String,
}

/// `req.body` as a JSON value. `validateBody` feeds the schema `req.body ?? {}`,
/// and `express.json()` yields `{}` for an empty body; a JSON `null` body also
/// becomes `{}` (the `?? {}`), so an empty or null body validates as `{}`.
fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    match serde_json::from_slice::<Value>(bytes) {
        Ok(Value::Null) => Value::Object(Map::new()),
        Ok(v) => v,
        Err(_) => Value::Object(Map::new()),
    }
}

/// `db.path` (the library folder that holds `db.sqlite`) == the parent of the
/// sqlite file in `?path=`; `getBackupsPath()` == `path.join(db.path,'backups')`.
fn backups_path(q_path: &str) -> String {
    let lib_dir = Path::new(q_path).parent().unwrap_or_else(|| Path::new(""));
    let lib_dir_str = lib_dir.to_string_lossy();
    win32_join(&[&lib_dir_str, "backups"])
}

/// `BackupNameRequiredRequestSchema = z.object({ name: z.string().min(1)
/// }).passthrough()`. Returns the validated `name`.
fn validate_backup_name(body: Value) -> Result<String, Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".into(),
                format!("Expected object, received {}", type_name(&other)),
            )])
        }
    };
    match obj.get("name") {
        None => Err(vec![("name".into(), "Required".into())]),
        Some(Value::String(s)) if s.is_empty() => Err(vec![(
            "name".into(),
            "String must contain at least 1 character(s)".into(),
        )]),
        Some(Value::String(s)) => Ok(s.clone()),
        Some(other) => Err(vec![(
            "name".into(),
            format!("Expected string, received {}", type_name(other)),
        )]),
    }
}

/// `PathPayloadSchema = z.object({ path: z.string().min(1) })` (no passthrough).
/// Shared shape with `Task/*`; returns the raw `path`.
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

/// `BackupExportRequestSchema = z.object({ archive: z.string().min(1), path:
/// z.string().min(1) }).passthrough()`. Zod iterates the shape keys in order, so
/// an `archive` issue precedes a `path` issue. Returns `(archive, path)`.
fn validate_backup_export(body: Value) -> Result<(String, String), Issues> {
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
    let mut archive: Option<String> = None;
    let mut dest: Option<String> = None;
    for (key, slot) in [("archive", &mut archive), ("path", &mut dest)] {
        match obj.get(key) {
            None => issues.push((key.into(), "Required".into())),
            Some(Value::String(s)) if s.is_empty() => issues.push((
                key.into(),
                "String must contain at least 1 character(s)".into(),
            )),
            Some(Value::String(s)) => *slot = Some(s.clone()),
            Some(other) => issues.push((
                key.into(),
                format!("Expected string, received {}", type_name(other)),
            )),
        }
    }
    if issues.is_empty() {
        Ok((archive.unwrap(), dest.unwrap()))
    } else {
        Err(issues)
    }
}

/// `sendAsClientError` fallback for a non-`HttpError`: `err.message || fallback`.
fn client_error(message: String, fallback: &str) -> String {
    if message.is_empty() {
        fallback.to_string()
    } else {
        message
    }
}

/// GET /api/TasksBackups/getBackups — `getBackups`.
///
/// Lists `<db dir>/backups/*.zip` as `[{ date, size }]`, where the db dir is
/// `db.path` (the library folder that holds `db.sqlite`) = the parent of the
/// sqlite file in `?path=`. `date` is the filename without its `.zip` extension
/// (`path.parse(name).name`); `size` is `(bytes / 1024 / 1024).toFixed(2)` in
/// MiB. When the `backups` folder is absent it returns `[]`.
///
/// Faithfulness notes:
/// - `fs.readdirSync` yields the OS directory order, which `std::fs::read_dir`
///   reproduces on Windows (both go through FindFirstFile/FindNextFile).
/// - the only filter is `path.extname(name) === '.zip'` (case-sensitive) — there
///   is no `isFile` check, so a *directory* named `*.zip` is `stat`'d and
///   included (its size is `0`, as `statSync` reports for a directory).
/// - `statSync` follows symlinks; `std::fs::metadata` does too.
/// - `toFixed(2)` here rounds ties up to match V8 exactly (see `js_to_fixed_2`).
pub async fn get_backups(Query(q): Query<PathQuery>) -> Response {
    let lib_dir = Path::new(&q.path).parent().unwrap_or_else(|| Path::new(""));
    let backups_path = lib_dir.join("backups");

    let mut out: Vec<Value> = Vec::new();
    // `existsSync(backupsPath)` false -> `[]`; otherwise enumerate the folder.
    if let Ok(rd) = std::fs::read_dir(&backups_path) {
        for entry in rd.flatten() {
            let file_os = entry.file_name();
            let file = file_os.to_string_lossy();
            if js_extname(&file) != ".zip" {
                continue;
            }
            // `statSync` on every matched entry (no file-type filter). A race in
            // which the entry vanishes between readdir and stat would throw in
            // Node; that is non-deterministic, so skip such an entry here.
            let size = match std::fs::metadata(entry.path()) {
                Ok(m) => m.len(),
                Err(_) => continue,
            };
            // `path.parse(name).name` for a `.zip` file == the name minus its
            // 4-byte `.zip` suffix.
            let date = &file[..file.len() - 4];
            let size_mib = (size as f64 / 1024.0) / 1024.0;

            let mut info = Map::new();
            info.insert("date".to_string(), Value::String(date.to_string()));
            info.insert("size".to_string(), Value::String(js_to_fixed_2(size_mib)));
            out.push(Value::Object(info));
        }
    }
    http::send_ok(&Value::Array(out))
}

/// POST /api/TasksBackups/deleteBackup — `deleteBackup` (gated by `confirm=1`).
///
/// ```js
/// const backupPath = path.join(getBackupsPath(), String(req.body.name) + '.zip');
/// fs.unlink(backupPath, (err) => {
///   if (err) sendControllerError(res, err, 'Failed to delete backup');
///   else sendOk(res);
/// });
/// ```
///
/// Success → `sendOk(res)` with no body == Express `res.sendStatus(200)` → the
/// text body `"OK"`. On failure the thrown value is a plain `errno` error (no
/// `.status`), so `sendControllerError` maps it to **500** `{ message }`, and
/// that message is the platform-specific libuv string (e.g. `ENOENT: ... unlink
/// '<path>'`) — not byte-comparable, so parity is asserted by status only.
pub async fn delete_backup(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("delete a backup");
    }
    let name = match validate_backup_name(parse_body(&body)) {
        Ok(n) => n,
        Err(issues) => return http::send_validation_error(issues),
    };
    let backup_path = win32_join(&[&backups_path(&q.path), &format!("{name}.zip")]);
    match std::fs::remove_file(&backup_path) {
        Ok(_) => http::send_status_ok(),
        // `sendControllerError(res, errnoError, 'Failed to delete backup')` -> 500.
        Err(e) => http::send_server_error(client_error(e.to_string(), "Failed to delete backup")),
    }
}

/// POST /api/TasksBackups/importBackup — `importBackup` (gated by `confirm=1`).
///
/// ```js
/// const fromPath = normalizeUserPath(String(req.body.path ?? ''));
/// if (typeof fromPath !== 'string' || !fromPath || !fs.existsSync(fromPath))
///   throw new HttpError(400, 'File not found');
/// const archive = path.basename(fromPath);
/// const toPath = path.join(getBackupsPath(), archive);
/// fsExtra.copySync(fromPath, toPath, { overwrite: false });
/// sendOk(res);                                    // catch -> sendAsClientError(err,'Failed to import backup')
/// ```
///
/// `fs-extra.copySync` with `{ overwrite: false }` (and `errorOnExist`
/// defaulting to `false`) ensures the destination's parent directory, and for a
/// file destination that already exists it is a silent no-op (success, left
/// unchanged). A directory *source* (never a real backup, always a `.zip` file)
/// is out of scope — `std::fs::copy` would fail where fs-extra recurses.
pub async fn import_backup(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("import a backup");
    }
    let raw = match validate_path_payload(parse_body(&body)) {
        Ok(p) => p,
        Err(issues) => return http::send_validation_error(issues),
    };
    // `normalizeUserPath(String(body.path ?? ''))` — trim + unquote.
    let from_path = normalize_user_path(&raw);
    if from_path.is_empty() || !Path::new(&from_path).exists() {
        // `throw new HttpError(400, 'File not found')` -> `sendAsClientError`.
        return http::send_bad_request("File not found");
    }
    let archive = win32_basename(&from_path);
    let backups = backups_path(&q.path);
    let to_path = win32_join(&[&backups, &archive]);
    // `copySync` ensures `path.dirname(dest)` (the backups folder) exists.
    let _ = std::fs::create_dir_all(&backups);
    if Path::new(&to_path).exists() {
        // overwrite:false + errorOnExist:false -> skip silently (success).
        return http::send_status_ok();
    }
    match std::fs::copy(&from_path, &to_path) {
        Ok(_) => http::send_status_ok(),
        Err(e) => http::send_bad_request(client_error(e.to_string(), "Failed to import backup")),
    }
}

/// POST /api/TasksBackups/exportBackup — `exportBackup` (gated by `confirm=1`).
///
/// ```js
/// const archiveName = String(req.body.archive ?? '');
/// const destDir = String(req.body.path ?? '');
/// const fromPath = path.join(getBackupsPath(), archiveName + '.zip');
/// const toPath = path.join(destDir, archiveName + '.zip');
/// if (!fs.existsSync(fromPath)) throw new HttpError(400, `Backup not found: ${archiveName}`);
/// if (!fs.existsSync(destDir))  throw new HttpError(400, `Destination folder not found: ${destDir}`);
/// await fsExtra.copy(fromPath, toPath, { overwrite: true });
/// sendOk(res);                                   // catch -> sendAsClientError(err,'Failed to export backup')
/// ```
///
/// `fs-extra.copy` with `{ overwrite: true }` matches `std::fs::copy` (which
/// overwrites an existing destination file).
pub async fn export_backup(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("export a backup");
    }
    let (archive_name, dest_dir) = match validate_backup_export(parse_body(&body)) {
        Ok(v) => v,
        Err(issues) => return http::send_validation_error(issues),
    };
    let from_path = win32_join(&[&backups_path(&q.path), &format!("{archive_name}.zip")]);
    let to_path = win32_join(&[&dest_dir, &format!("{archive_name}.zip")]);
    if !Path::new(&from_path).exists() {
        return http::send_bad_request(format!("Backup not found: {archive_name}"));
    }
    if !Path::new(&dest_dir).exists() {
        return http::send_bad_request(format!("Destination folder not found: {dest_dir}"));
    }
    match std::fs::copy(&from_path, &to_path) {
        Ok(_) => http::send_status_ok(),
        Err(e) => http::send_bad_request(client_error(e.to_string(), "Failed to export backup")),
    }
}

/// GET /api/TasksBackups/createBackup — `createBackup`.
///
/// ```js
/// const backupName = `${YYYY}.${MM}.${DD} ${HH}-${mm}-${ss}`;   // local time
/// archive.directory(path.join(db.path,'media'), 'media');
/// archive.directory(path.join(db.path,'meta'),  'meta');
/// archive.file(path.join(db.path,'db.sqlite'), { name: 'db.sqlite' });
/// output.on('close', () => sendOk(res));   // archive.on('error') => res.sendStatus(500)
/// ```
///
/// Node streams the archive and never checks `confirm`; this is a filesystem
/// *write*, so — like its sibling write endpoints — it is `confirm=1`-gated
/// (the live app's `inject_library` always supplies it). Success →
/// `res.sendStatus(200)` (`"OK"`). An archiver error maps to **500**.
pub async fn create_backup(Query(q): Query<WriteQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a backup");
    }
    let root = library_root(&q.path);
    let Some(_running) = RunningBackup::begin(&root) else {
        return http::send_json(
            axum::http::StatusCode::CONFLICT,
            &serde_json::json!({ "message": "A backup of this library is already being created" }),
        );
    };
    let path = q.path.clone();
    match tokio::task::spawn_blocking(move || backup_archive::create_library_backup(&path)).await {
        Ok(Ok(_)) => http::send_status_ok(),
        // archive.on('error') -> res.sendStatus(500).
        Ok(Err(e)) => http::send_server_error(client_error(e.to_string(), "Failed to create backup")),
        Err(e) => http::send_server_error(client_error(e.to_string(), "Failed to create backup")),
    }
}

/// Library roots with a backup being written (`runningBackups`), in insertion
/// order like the Node `Set`; shown in every window's Tasks panel.
static RUNNING_BACKUPS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn library_root(db_path: &str) -> String {
    Path::new(db_path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Holds a root in `RUNNING_BACKUPS` until dropped.
struct RunningBackup(String);

impl RunningBackup {
    fn begin(root: &str) -> Option<Self> {
        let mut running = RUNNING_BACKUPS.lock().unwrap_or_else(|e| e.into_inner());
        if running.iter().any(|r| r == root) {
            return None;
        }
        running.push(root.to_string());
        Some(Self(root.to_string()))
    }
}

impl Drop for RunningBackup {
    fn drop(&mut self) {
        RUNNING_BACKUPS.lock().unwrap_or_else(|e| e.into_inner()).retain(|r| r != &self.0);
    }
}

/// The `libraryBackup` provider of the Tasks panel.
pub(crate) fn background_tasks() -> Vec<Value> {
    RUNNING_BACKUPS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|root| {
            serde_json::json!({
                "id": format!("libraryBackup:{}", win32_basename(root)),
                "kind": "libraryBackup",
                "processed": 0,
                "total": null,
                "unit": "items",
            })
        })
        .collect()
}

/// POST /api/TasksBackups/restoreBackup — `restoreBackup` (gated by `confirm=1`).
///
/// ```js
/// const backupPath = path.join(getBackupsPath(), String(req.body.name) + '.zip');
/// const is_low_db_backup = await checkLowDbBackup();   // scans for a dbs.json entry
/// if (is_low_db_backup) { ...migrateFromLowDb...; return sendOk(res); }
/// closeConnection(); removeSqliteFiles(dbFile); rimraf(media); rimraf(meta);
/// await zip.extract(null, dbPath);  await reloadCurrentDatabase();  sendOk(res);
/// // catch -> sendAsClientError(e, 'Failed to restore backup')  (status ||= 500)
/// ```
///
/// The LowDB branch is now ported: an archive carrying a `dbs.json` is migrated
/// via `low_db_import::migrate_from_low_db` (reset+migrate+import, then the meta/
/// thumb file renames) and answered **200**, exactly as Node's `sendOk(res)`
/// after `migrateFromLowDb`; a failure in it maps to **500** ("Failed to restore
/// backup"). There is no global connection to close/reload (per-request
/// connections). A missing/corrupt archive fails the LowDB probe and maps to
/// **500**, as the Node `await checkLowDbBackup()` rejection does.
pub async fn restore_backup(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("restore a backup");
    }
    let name = match validate_backup_name(parse_body(&body)) {
        Ok(n) => n,
        Err(issues) => return http::send_validation_error(issues),
    };
    let backup_path = win32_join(&[&backups_path(&q.path), &format!("{name}.zip")]);
    let backup = Path::new(&backup_path);

    // `withLibraryRestore(...)`: the library is held exclusively (other
    // requests get 409 `library_restoring`); already held / busy -> 409.
    let restored = crate::services::library_maintenance::with_exclusive_library_operation(
        crate::services::library_maintenance::ExclusiveKind::Restore,
        crate::services::library_maintenance::EXCLUSIVE_TIMEOUT,
        || restore_backup_locked(&q.path, backup),
    )
    .await;
    match restored {
        Ok(res) => res,
        Err(e) => e.into_response(),
    }
}

fn restore_backup_locked(library_path: &str, backup: &Path) -> Response {
    // `await checkLowDbBackup()` runs before the try/catch: a rejection (bad or
    // missing archive) becomes an unhandled 500.
    match backup_archive::zip_is_lowdb_backup(backup) {
        // LowDB archive: run the legacy JSON importer (reset+migrate+import),
        // then 200. A failure maps to the catch -> 500 ("Failed to restore
        // backup"), as `sendAsClientError` defaults an undefined status to 500.
        Ok(true) => match crate::services::low_db_import::migrate_from_low_db(library_path, backup) {
            Ok(()) => http::send_status_ok(),
            Err(e) => http::send_server_error(client_error(e, "Failed to restore backup")),
        },
        Ok(false) => match backup_archive::restore_library_backup(library_path, backup) {
            Ok(()) => http::send_status_ok(),
            Err(e) => {
                http::send_server_error(client_error(e.to_string(), "Failed to restore backup"))
            }
        },
        Err(e) => http::send_server_error(client_error(e.to_string(), "Failed to restore backup")),
    }
}
