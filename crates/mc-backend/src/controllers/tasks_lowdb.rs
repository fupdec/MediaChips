//! `api/controllers/tasks/TasksMigrateFromLowDb.controller.ts` — the legacy
//! (v≤0.11.3) **LowDB**→sqlite migration bucket. Three of its four handlers are
//! ordinary Express `(req,res)` handlers and are ported here *functionally*
//! (filesystem bytes are not oracle-compared):
//!
//!   * `checkDataForMigrateFromLowDb` — does `<userfiles>/dbs.json` exist?
//!     200 `"OK"` when it does, `res.sendStatus(400)` (`"Bad Request"`) when not.
//!     Read-only (`existsSync`), so — like `getBackups` — no `confirm` gate.
//!   * `cleanDataLowDb` — `rimraf(<userfiles>)`; 200 `"deleted"` on success,
//!     400 `{message}` on failure. A filesystem write → `confirm=1`-gated.
//!   * `createBackupLowDb` — zip the legacy `userfiles` layout into
//!     `<db>/backups/<timestamp>.zip`, optionally copying `<userfiles>/backups`
//!     into `<db>/backups` first (`is_copy_backups`); 200 `<backupName>` on
//!     success. A filesystem write → `confirm=1`-gated.
//!
//! The fourth handler, `migrateFromLowDb`, is declared as
//! `async function(backupPath: string)` yet wired as an Express handler
//! (`lazyMigrate('migrateFromLowDb')`), so it receives `req` as `backupPath`:
//! it resets `<db>/temp` and then throws in `path.extname(req)`. Express 5's
//! final handler answers 500 with its generic HTML page. That observable
//! contract is what `migrate_from_lowdb_route` reproduces; the real import is
//! reached through `restoreBackup` (`services::low_db_import`).
//!
//! `pathUserData` mirrors Node's `process.app_folder ? join(app_folder,
//! 'userfiles') : projectPath('userfiles')`. The app-folder source is the
//! `MC_APP_FOLDER` env var (the same stand-in `services::config_file` uses for
//! `process.app_folder`); with it unset the project root is used, matching the
//! Node fallback. On a fresh install with no legacy data, `checkData` simply
//! reports 400 — the correct "nothing to migrate" answer.

use crate::controllers::media::WriteQuery;
use crate::http;
use crate::services::backup_archive;
use axum::body::Bytes;
use axum::extract::Query;
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// `process.app_folder ? path.join(app_folder, 'userfiles') :
/// projectPath('userfiles')`. The app folder is taken from `MC_APP_FOLDER`;
/// when unset, the project root (the current working directory of the backend)
/// stands in for `projectPath(...)`.
pub fn legacy_userfiles_dir() -> PathBuf {
    match std::env::var("MC_APP_FOLDER") {
        Ok(s) if !s.is_empty() => Path::new(&s).join("userfiles"),
        _ => std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("userfiles"),
    }
}

/// `db.path` — the library folder that holds `db.sqlite` = the parent of the
/// sqlite file in `?path=`.
fn library_dir(q_path: &str) -> PathBuf {
    Path::new(q_path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(""))
}

/// `req.body` as a JSON object (empty / null / unparseable → `{}`), matching
/// `express.json()` + the controller's plain `req.body.*` reads.
fn parse_body_obj(bytes: &Bytes) -> Map<String, Value> {
    if bytes.is_empty() {
        return Map::new();
    }
    match serde_json::from_slice::<Value>(bytes) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

/// JS truthiness for `if (req.body.is_copy_backups)`: everything is truthy
/// except `undefined`/absent, `null`, `false`, `0`/`-0`/`NaN`, and `""`.
fn js_truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true, // objects and arrays are truthy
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

/// `rimraf(folder)` — recursively remove a path, treating a missing path as
/// success (the `rimraf` package never errors on `ENOENT`).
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

/// `fse.copySync(src, dst, { overwrite: false })`: recursively copy `src` into
/// `dst`, creating `dst` and its tree; an existing destination *file* is left
/// unchanged (overwrite:false, errorOnExist:false → silent skip). A missing
/// source is an error (`ENOENT`), as fs-extra throws.
fn copy_dir_no_overwrite(src: &Path, dst: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(src)?; // ENOENT -> Err, like copySync
    if meta.is_file() {
        if !dst.exists() {
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(src, dst)?;
        }
        return Ok(());
    }
    if !meta.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let child_src = entry.path();
        let child_dst = dst.join(entry.file_name());
        let ft = entry.file_type()?;
        if ft.is_dir() {
            copy_dir_no_overwrite(&child_src, &child_dst)?;
        } else if ft.is_file() {
            if !child_dst.exists() {
                std::fs::copy(&child_src, &child_dst)?;
            }
        }
    }
    Ok(())
}

/// POST /api/Task/checkDataForMigrateFromLowDb — `checkDataForMigrateFromLowDb`.
///
/// `fs.existsSync(path.join(pathUserData,'dbs.json'))` → `sendOk(res)` (200
/// `"OK"`) when present, `res.sendStatus(400)` (`"Bad Request"`) when absent.
/// Read-only, so no `confirm` gate and no body/query use.
pub async fn check_data_for_migrate_from_lowdb() -> Response {
    let settings = legacy_userfiles_dir().join("dbs.json");
    if settings.exists() {
        http::send_status_ok()
    } else {
        http::send_status_bad_request()
    }
}

/// POST /api/Task/cleanLowDb — `cleanDataLowDb` (gated by `confirm=1`).
///
/// `await rimraf(pathUserData)` → `sendOk(res, 'deleted')` (200 text `"deleted"`)
/// on success; a failure → `sendAsClientError(err, 'Failed to clear legacy LowDB
/// data')` (400 `{message}`). `rimraf` on a missing folder succeeds.
pub async fn clean_data_lowdb(Query(q): Query<WriteQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("clear legacy LowDB data");
    }
    match rimraf(&legacy_userfiles_dir()) {
        Ok(()) => http::send_text_html("deleted"),
        Err(e) => {
            http::send_bad_request(client_error(e.to_string(), "Failed to clear legacy LowDB data"))
        }
    }
}

/// POST /api/Task/createBackupLowDb — `createBackupLowDb` (gated by `confirm=1`).
///
/// Zips the legacy `userfiles` layout (`databases/`, `media/`, `dbs.json`) into
/// `<db>/backups/<timestamp>.zip`. When `req.body.is_copy_backups` is truthy and
/// `<userfiles>` exists, `<userfiles>/backups` is copied into `<db>/backups`
/// first (`fse.copySync(..., { overwrite:false })`); a copy failure →
/// `sendAsClientError(err, 'Failed to copy legacy backups')` (400) with no
/// backup name. On success → `sendOk(res, backupName)` (200 text `<name>`); an
/// archive failure → `sendAsClientError(err, 'Failed to create LowDB backup
/// archive')` (400).
pub async fn create_backup_lowdb(Query(q): Query<WriteQuery>, body: Bytes) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("create a legacy LowDB backup");
    }
    let userfiles = legacy_userfiles_dir();

    // `archive.on('error')` → the archive build maps to a 400 client error.
    let name = match backup_archive::create_lowdb_backup(&userfiles, &q.path) {
        Ok(n) => n,
        Err(e) => {
            return http::send_bad_request(client_error(
                e.to_string(),
                "Failed to create LowDB backup archive",
            ))
        }
    };

    // `output.on('close')`: optionally copy the legacy backups, then respond.
    let body_obj = parse_body_obj(&body);
    if js_truthy(body_obj.get("is_copy_backups")) && userfiles.exists() {
        let from = userfiles.join("backups");
        let to = library_dir(&q.path).join("backups");
        if let Err(e) = copy_dir_no_overwrite(&from, &to) {
            return http::send_bad_request(client_error(
                e.to_string(),
                "Failed to copy legacy backups",
            ));
        }
    }
    http::send_text_html(name)
}

/// Express 5 `finalhandler` body for an unhandled error in production.
const EXPRESS_500_HTML: &str = "<!DOCTYPE html>
<html lang=\"en\">
<head>
<meta charset=\"utf-8\">
<title>Error</title>
</head>
<body>
<pre>Internal Server Error</pre>
</body>
</html>
";

/// POST /api/Task/migrateFromLowDb — the route as Node actually serves it:
/// `<db>/temp` is emptied (rmrf + mkdir, or created), then the handler throws
/// (`path.extname` on the request object) → 500 generic HTML.
pub async fn migrate_from_lowdb_route(Query(q): Query<WriteQuery>) -> Response {
    if q.confirm.as_deref() != Some("1") {
        return http::send_confirm_required("migrate from LowDB");
    }
    let temp = library_dir(&q.path).join("temp");
    let _ = rimraf(&temp).and_then(|_| std::fs::create_dir(&temp));
    (
        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
        EXPRESS_500_HTML,
    )
        .into_response()
}
