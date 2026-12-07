//! Library backup archive engine — the ZIP create/restore half of
//! `api/controllers/tasks/TasksBackups.controller.ts` that the byte-for-byte
//! port in `controllers/tasks_backups.rs` left out (its bytes cannot be
//! compared against a Node oracle, so this is a *functional* port):
//!
//!   * [`create_library_backup`] — `createBackup`: zip `<db>/media`, `<db>/meta`
//!     and `<db>/db.sqlite` into `<db>/backups/<timestamp>.zip`, matching the
//!     Node `archiver('zip')` layout (`media/…`, `meta/…`, `db.sqlite`).
//!   * [`restore_library_backup`] — the non-LowDB branch of `restoreBackup`:
//!     delete the live `db.sqlite` (+ WAL/SHM), wipe `media/` and `meta/`, then
//!     extract the archive back into the library folder.
//!   * [`backup_timestamp_name`] — the `YYYY.MM.DD HH-MM-SS` local-time name.
//!   * [`zip_is_lowdb_backup`] — the `dbs.json`-entry probe used to recognise a
//!     legacy (v≤0.11.3) LowDB backup, whose migration is deferred (see the
//!     controller).
//!
//! Faithfulness: the Node restore closes a *global* database connection and
//! reloads it afterwards; the Rust backend opens a fresh connection per request
//! (see `db::open_rw`/`open_readonly`), so there is nothing to close or reload —
//! the next request simply opens the restored file.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::ZipArchive;

/// The library folder: the parent of the `?path=` `db.sqlite` file.
fn library_dir(db_sqlite_path: &str) -> PathBuf {
    Path::new(db_sqlite_path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(""))
}

/// Port of the Node `createBackup` timestamp name:
/// `YYYY.MM.DD HH-MM-SS` from local wall-clock time (`new Date()`), with every
/// field except the year zero-padded to two digits.
pub fn backup_timestamp_name() -> String {
    // `new Date()` reads the host's local time; fall back to UTC if the local
    // offset can't be resolved (e.g. a locked-down environment).
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    format!(
        "{}.{:02}.{:02} {:02}-{:02}-{:02}",
        now.year(),
        now.month() as u8,
        now.day(),
        now.hour(),
        now.minute(),
        now.second(),
    )
}

/// Normalise a zip entry name the way the Node `isLowDbSettingsEntry` does:
/// backslashes to `/`, strip a leading `./`.
fn normalize_entry_name(name: &str) -> String {
    let slashed = name.replace('\\', "/");
    let trimmed = slashed.trim_start_matches("./");
    // `replace(/^\.\/+/, '')` strips one or more leading `./` — `trim_start_matches`
    // removes repeats of the whole `./` token, matching `(\./)+`.
    trimmed.to_string()
}

/// `isLowDbSettingsEntry`: an entry named `dbs.json` (or `.../dbs.json`).
fn is_lowdb_settings_entry(name: &str) -> bool {
    let n = normalize_entry_name(name);
    n == "dbs.json" || n.ends_with("/dbs.json")
}

/// Probe an archive for a legacy LowDB settings file (`checkLowDbBackup`).
/// A read failure is surfaced so the caller can map it to a client error, as
/// the Node `checkLowDbBackup` promise rejection does.
pub fn zip_is_lowdb_backup(zip_path: &Path) -> io::Result<bool> {
    let file = File::open(zip_path)?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        if is_lowdb_settings_entry(entry.name()) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Add a directory tree to the writer under `prefix`, matching
/// `archive.directory(dir, prefix)`: every regular file below `dir` is stored
/// at `prefix/<relative path>` with `/` separators. A missing source directory
/// is a no-op (archiver silently skips it), so the archive always has the
/// top-level `prefix/` shape the restore expects.
fn add_directory<W: io::Write + io::Seek>(
    zip: &mut zip::ZipWriter<W>,
    dir: &Path,
    prefix: &str,
    options: SimpleFileOptions,
) -> io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    // Always record the top-level folder itself so an empty media/meta folder
    // still round-trips.
    zip.add_directory(format!("{prefix}/"), options)
        .map_err(zip_io)?;
    let mut stack: Vec<(PathBuf, String)> = vec![(dir.to_path_buf(), prefix.to_string())];
    while let Some((cur_dir, cur_prefix)) = stack.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&cur_dir)?.collect::<Result<_, _>>()?;
        // Stable, deterministic order (readdir order is OS-dependent; the bytes
        // are not oracle-compared, but a stable layout keeps restores sane).
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().to_string();
            let child_rel = format!("{cur_prefix}/{name}");
            let ft = entry.file_type()?;
            if ft.is_dir() {
                zip.add_directory(format!("{child_rel}/"), options)
                    .map_err(zip_io)?;
                stack.push((entry.path(), child_rel));
            } else if ft.is_file() {
                zip.start_file(child_rel, options).map_err(zip_io)?;
                let mut f = File::open(entry.path())?;
                io::copy(&mut f, zip)?;
            }
            // Symlinks / other special entries are skipped (archiver follows
            // files/dirs only in this controller's usage).
        }
    }
    Ok(())
}

fn zip_io(e: zip::result::ZipError) -> io::Error {
    io::Error::other(e)
}

/// Port of `createBackup`: build `<db>/backups/<name>.zip` containing
/// `media/…`, `meta/…` and `db.sqlite`. Returns the created archive's path.
pub fn create_library_backup(db_sqlite_path: &str) -> io::Result<PathBuf> {
    let lib = library_dir(db_sqlite_path);
    let backups = lib.join("backups");
    std::fs::create_dir_all(&backups)?;
    let name = backup_timestamp_name();
    let out_path = backups.join(format!("{name}.zip"));

    let file = File::create(&out_path)?;
    let mut zip = zip::ZipWriter::new(file);
    // archiver defaults to DEFLATE; node-stream-zip reads it back fine.
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(0o644);

    add_directory(&mut zip, &lib.join("media"), "media", options)?;
    add_directory(&mut zip, &lib.join("meta"), "meta", options)?;

    // `archive.file(dbFile, { name: 'db.sqlite' })`.
    let db_file = lib.join("db.sqlite");
    if db_file.is_file() {
        zip.start_file("db.sqlite", options).map_err(zip_io)?;
        let mut f = File::open(&db_file)?;
        io::copy(&mut f, &mut zip)?;
    }
    zip.finish().map_err(zip_io)?;
    Ok(out_path)
}

/// Port of the legacy (`TasksMigrateFromLowDb`) `createBackupLowDb`: zip the
/// pre-sqlite `userfiles` layout — `databases/…`, `media/…` and the top-level
/// `dbs.json` — into `<db>/backups/<name>.zip`, matching the Node
/// `archiver('zip')` calls `archive.directory(userfiles/databases,'databases')`,
/// `archive.directory(userfiles/media,'media')` and
/// `archive.file(userfiles/dbs.json,{name:'dbs.json'})`.
///
/// Node's `archiver` emits a non-fatal **warning** (not an `error`) for a missing
/// source, and only `archive.on('error')` is handled, so a missing
/// `databases/`, `media/` or `dbs.json` is silently skipped and the archive still
/// finalizes. [`add_directory`] already no-ops on a missing directory; the
/// `dbs.json` file is added only when present. Returns the backup name (without
/// the `.zip` suffix), which the controller echoes back as the response body.
pub fn create_lowdb_backup(userfiles_dir: &Path, db_sqlite_path: &str) -> io::Result<String> {
    let lib = library_dir(db_sqlite_path);
    let backups = lib.join("backups");
    std::fs::create_dir_all(&backups)?;
    let name = backup_timestamp_name();
    let out_path = backups.join(format!("{name}.zip"));

    let file = File::create(&out_path)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(0o644);

    add_directory(&mut zip, &userfiles_dir.join("databases"), "databases", options)?;
    add_directory(&mut zip, &userfiles_dir.join("media"), "media", options)?;

    let settings = userfiles_dir.join("dbs.json");
    if settings.is_file() {
        zip.start_file("dbs.json", options).map_err(zip_io)?;
        let mut f = File::open(&settings)?;
        io::copy(&mut f, &mut zip)?;
    }
    zip.finish().map_err(zip_io)?;
    Ok(name)
}

/// Remove the sqlite files for a library (`removeSqliteFiles(dbFile)`): the
/// database plus its WAL / SHM / rollback-journal sidecars. Missing files are
/// ignored.
fn remove_sqlite_files(db_file: &Path) {
    crate::db::close_idle_connections();
    let base = db_file.to_string_lossy().to_string();
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let p = format!("{base}{suffix}");
        let _ = std::fs::remove_file(&p);
    }
}

/// Port of the non-LowDB branch of `restoreBackup`: wipe the live database and
/// media/meta folders, then extract `backup_path` back into the library folder.
/// (The caller has already rejected LowDB archives via [`zip_is_lowdb_backup`].)
pub fn restore_library_backup(db_sqlite_path: &str, backup_path: &Path) -> io::Result<()> {
    let lib = library_dir(db_sqlite_path);
    let db_file = lib.join("db.sqlite");

    remove_sqlite_files(&db_file);
    // `rimraf(media)`, `rimraf(meta)` — remove the whole subtree, ignore absence.
    let _ = std::fs::remove_dir_all(lib.join("media"));
    let _ = std::fs::remove_dir_all(lib.join("meta"));

    let file = File::open(backup_path)?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    // `zip.extract(null, dbPath)` extracts every entry under the library folder.
    std::fs::create_dir_all(&lib)?;
    archive
        .extract(&lib)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(())
}
