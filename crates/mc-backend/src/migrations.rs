//! Read-only inspection of Drizzle migration state.
//!
//! This does NOT apply migrations. It reads the Drizzle journal + migration
//! SQL files and the `__drizzle_migrations` table (if present) to report which
//! migrations an existing database already has. It is the foundation for a
//! future Rust migrator that must stay byte-for-byte compatible with the Node
//! one in `api/db/drizzleMigrations.ts`.
//!
//! Compatibility contract (mirrors Drizzle's better-sqlite3 migrator):
//!   - Each migration's identity is the SHA-256 of the RAW bytes of its
//!     `<tag>.sql` file (hex, lowercase).
//!   - Applied migrations are rows in `__drizzle_migrations(hash, created_at)`,
//!     where `created_at` equals the journal entry's `when`.
//!   - Drizzle applies an entry only when its `when` is greater than the
//!     highest `created_at` already recorded.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::db;

/// One entry from `meta/_journal.json`.
#[derive(Debug, serde::Deserialize)]
struct JournalEntry {
    idx: u32,
    when: i64,
    tag: String,
}

#[derive(Debug, serde::Deserialize)]
struct Journal {
    entries: Vec<JournalEntry>,
}

/// Status of a single migration against a database.
#[derive(Debug, Serialize)]
pub struct MigrationState {
    pub idx: u32,
    pub tag: String,
    pub when: i64,
    pub hash: String,
    /// Its hash is present in `__drizzle_migrations`.
    pub applied: bool,
}

/// Overall migration status of a database.
#[derive(Debug, Serialize)]
pub struct MigrationStatus {
    pub migrations_dir: String,
    pub db_path: String,
    /// True when the DB has a `__drizzle_migrations` table.
    pub tracked: bool,
    pub total: usize,
    pub applied_count: usize,
    /// Highest `created_at` recorded (what Drizzle compares `when` against).
    pub max_created_at: Option<i64>,
    pub entries: Vec<MigrationState>,
    /// Tags that would still need to run (not yet recorded).
    pub pending: Vec<String>,
    pub up_to_date: bool,
}

fn journal_path(migrations_dir: &Path) -> PathBuf {
    migrations_dir.join("meta").join("_journal.json")
}

fn migration_sql_path(migrations_dir: &Path, tag: &str) -> PathBuf {
    migrations_dir.join(format!("{tag}.sql"))
}

fn load_journal(migrations_dir: &Path) -> std::io::Result<Vec<JournalEntry>> {
    let raw = std::fs::read_to_string(journal_path(migrations_dir))?;
    let journal: Journal = serde_json::from_str(&raw)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let mut entries = journal.entries;
    entries.sort_by_key(|e| e.idx);
    Ok(entries)
}

/// SHA-256 (lowercase hex) of a migration file's raw bytes — the exact value
/// Drizzle stores in `__drizzle_migrations.hash`.
pub fn hash_migration_file(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    Ok(hex)
}

/// `[{idx, tag, when, hash}]` for every journal entry — no database needed.
/// Used to prove hash parity with the Node/Drizzle side.
pub fn compute_hashes(migrations_dir: &Path) -> std::io::Result<Vec<MigrationState>> {
    let entries = load_journal(migrations_dir)?;
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let hash = hash_migration_file(&migration_sql_path(migrations_dir, &entry.tag))?;
        out.push(MigrationState {
            idx: entry.idx,
            tag: entry.tag,
            when: entry.when,
            hash,
            applied: false,
        });
    }
    Ok(out)
}

/// Read the applied hashes from `__drizzle_migrations` (read-only). Returns an
/// empty set and `max_created_at = None` when the table is absent.
fn read_applied(db_path: &Path) -> rusqlite::Result<(Vec<String>, Option<i64>, bool)> {
    let conn = rusqlite::Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )?;

    let tracked = db::list_tables(&conn)?
        .iter()
        .any(|t| t == "__drizzle_migrations");
    if !tracked {
        return Ok((Vec::new(), None, false));
    }

    let mut stmt = conn.prepare("SELECT hash, created_at FROM __drizzle_migrations")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, Option<i64>>(1)?))
    })?;

    let mut hashes = Vec::new();
    let mut max_created_at: Option<i64> = None;
    for row in rows {
        let (hash, created_at) = row?;
        hashes.push(hash);
        if let Some(ts) = created_at {
            max_created_at = Some(max_created_at.map_or(ts, |m| m.max(ts)));
        }
    }
    Ok((hashes, max_created_at, true))
}

/// Compare an existing database against the migration set, read-only.
pub fn status(db_path: &Path, migrations_dir: &Path) -> Result<MigrationStatus, String> {
    let mut entries = compute_hashes(migrations_dir).map_err(|e| e.to_string())?;
    let (applied_hashes, max_created_at, tracked) =
        read_applied(db_path).map_err(|e| e.to_string())?;

    let mut applied_count = 0usize;
    let mut pending = Vec::new();
    for entry in &mut entries {
        entry.applied = applied_hashes.iter().any(|h| h == &entry.hash);
        if entry.applied {
            applied_count += 1;
        } else {
            pending.push(entry.tag.clone());
        }
    }

    let total = entries.len();
    Ok(MigrationStatus {
        migrations_dir: migrations_dir.to_string_lossy().to_string(),
        db_path: db_path.to_string_lossy().to_string(),
        tracked,
        total,
        applied_count,
        max_created_at,
        entries,
        up_to_date: pending.is_empty(),
        pending,
    })
}

// ---------------------------------------------------------------------------
// Migration applier (WRITE path).
//
// Faithful port of Drizzle's better-sqlite3 migrator (see the loop in
// `api/db/drizzleMigrations.ts` -> `migrate(...)`), so a database migrated by
// either the Node or the Rust side is interchangeable:
//   1. apply the same SQLite pragmas (api/db/pragmas.ts),
//   2. ensure `__drizzle_migrations` with Drizzle's exact DDL,
//   3. read the single highest `created_at` already recorded,
//   4. for each journal entry whose `when` is greater, run its statements
//      (split on `--> statement-breakpoint`) in one transaction and insert a
//      `(hash, when)` row.
//
// NOT part of the normal boot yet, and not wired to real data. The HTTP
// endpoint requires an explicit confirm flag. The legacy-baseline and
// stamp-satisfied pre-steps (Sequelize-era DBs, schemaRepair interop) are a
// separate follow-up; the fresh-apply and up-to-date paths are covered here.
// ---------------------------------------------------------------------------

/// Exact DDL Drizzle uses for its bookkeeping table.
const MIGRATIONS_TABLE_DDL: &str = "CREATE TABLE IF NOT EXISTS \"__drizzle_migrations\" (\n\tid SERIAL PRIMARY KEY,\n\thash text NOT NULL,\n\tcreated_at numeric\n)";

/// Pragmas mirroring `applySqlitePragmas` (api/db/pragmas.ts).
const PRAGMAS: &str = "PRAGMA foreign_keys=ON;\nPRAGMA journal_mode=WAL;\nPRAGMA synchronous=NORMAL;\nPRAGMA temp_store=MEMORY;\nPRAGMA cache_size=-64000;";

#[derive(Debug, Serialize)]
pub struct ApplyReport {
    pub db_path: String,
    pub migrations_dir: String,
    pub total: usize,
    /// Pre-stamped migrations (legacy baseline / schemaRepair-satisfied), marked
    /// applied without running their SQL — mirrors the Node pre-steps.
    pub stamped: Vec<String>,
    pub applied: Vec<String>,
    pub skipped: usize,
}

/// Apply all pending Drizzle migrations to `db_path`, Drizzle-compatibly.
pub fn apply(db_path: &Path, migrations_dir: &Path) -> Result<ApplyReport, String> {
    let entries = load_journal(migrations_dir).map_err(|e| e.to_string())?;
    let mut conn = rusqlite::Connection::open(db_path).map_err(|e| e.to_string())?;

    // Refuse schemas written by a newer build before applying pragmas or repairs
    // (runDrizzleMigrations -> LibrarySchemaNewerError).
    if has_table(&conn, "__drizzle_migrations") {
        let latest: Option<f64> = conn
            .query_row("SELECT MAX(created_at) FROM __drizzle_migrations", [], |row| {
                row.get::<_, Option<f64>>(0)
            })
            .map_err(|e| e.to_string())?;
        let supported = entries.iter().map(|e| e.when).max().unwrap_or(0);
        if let Some(stamp) = latest {
            if stamp > supported as f64 {
                return Err(crate::services::library_compat::LIBRARY_SCHEMA_NEWER_MESSAGE.to_string());
            }
        }
    }

    conn.execute_batch(PRAGMAS).map_err(|e| e.to_string())?;

    // Pre-steps, in the same order as runDrizzleMigrations (Node):
    //   1. baseline legacy / Sequelize-era DBs,
    //   2. stamp migrations schemaRepair already satisfied,
    // both BEFORE the migrate loop so it never tries to re-apply them.
    let mut stamped =
        ensure_legacy_baseline(&conn, migrations_dir, &entries).map_err(|e| e.to_string())?;
    stamped.extend(stamp_satisfied(&conn, migrations_dir, &entries).map_err(|e| e.to_string())?);

    conn.execute_batch(MIGRATIONS_TABLE_DDL)
        .map_err(|e| e.to_string())?;

    // Drizzle compares every candidate against the SINGLE latest recorded
    // created_at, read once before the loop.
    let last: Option<i64> = conn
        .query_row(
            "SELECT created_at FROM \"__drizzle_migrations\" ORDER BY created_at DESC LIMIT 1",
            [],
            |row| row.get::<_, Option<i64>>(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .flatten();

    let total = entries.len();
    let mut applied = Vec::new();

    for entry in &entries {
        let should_apply = last.map_or(true, |l| l < entry.when);
        if !should_apply {
            continue;
        }

        let sql_path = migration_sql_path(migrations_dir, &entry.tag);
        let hash = hash_migration_file(&sql_path).map_err(|e| e.to_string())?;
        let content = std::fs::read_to_string(&sql_path).map_err(|e| e.to_string())?;

        let tx = conn.transaction().map_err(|e| e.to_string())?;
        for statement in content.split("--> statement-breakpoint") {
            let trimmed = statement.trim();
            if trimmed.is_empty() {
                continue;
            }
            tx.execute_batch(trimmed)
                .map_err(|e| format!("{}: {e}", entry.tag))?;
        }
        tx.execute(
            "INSERT INTO \"__drizzle_migrations\" (hash, created_at) VALUES (?1, ?2)",
            params![hash, entry.when],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;

        applied.push(entry.tag.clone());
    }

    let skipped = total - applied.len();
    Ok(ApplyReport {
        db_path: db_path.to_string_lossy().to_string(),
        migrations_dir: migrations_dir.to_string_lossy().to_string(),
        total,
        stamped,
        applied,
        skipped,
    })
}

// ---------------------------------------------------------------------------
// Legacy pre-steps (run before the migrate loop).
//
// Faithful port of ensureLegacyDrizzleBaseline + stampSatisfiedAddColumnMigrations
// from api/db/drizzleMigrations.ts. They let the migrator cope with databases
// that predate Drizzle (Sequelize-era, table `SequelizeMeta`) and with columns/
// indexes/tables that schemaRepair already created, by stamping the matching
// migrations as applied (recording their hash) instead of re-running their SQL.
// ---------------------------------------------------------------------------

static ADD_COL_CAPTURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)ALTER\s+TABLE\s+[`"]?(\w+)[`"]?\s+ADD(?:\s+COLUMN)?\s+[`"]?(\w+)[`"]?"#).unwrap()
});
static ADD_COL_STMT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)ALTER\s+TABLE\s+[`"]?\w+[`"]?\s+ADD(?:\s+COLUMN)?\s+[^;]+;?"#).unwrap()
});
static CREATE_IDX_CAPTURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)CREATE\s+(?:UNIQUE\s+)?INDEX\s+(?:IF\s+NOT\s+EXISTS\s+)?[`"]?(\w+)[`"]?"#).unwrap()
});
static CREATE_IDX_STMT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)CREATE\s+(?:UNIQUE\s+)?INDEX\s+(?:IF\s+NOT\s+EXISTS\s+)?[^;]+;?"#).unwrap()
});
static DROP_IDX_STMT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)DROP\s+INDEX\s+(?:IF\s+EXISTS\s+)?[`"]?\w+[`"]?\s*;?"#).unwrap()
});
static CREATE_TBL_CAPTURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)CREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?[`"]?(\w+)[`"]?"#).unwrap()
});
static CREATE_TBL_STMT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)CREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?[^;]+;?"#).unwrap()
});
static BREAKPOINT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"-->\s*statement-breakpoint"#).unwrap());

fn has_table(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1 LIMIT 1",
        [name],
        |_| Ok(()),
    )
    .optional()
    .ok()
    .flatten()
    .is_some()
}

fn has_index(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type='index' AND name=?1 LIMIT 1",
        [name],
        |_| Ok(()),
    )
    .optional()
    .ok()
    .flatten()
    .is_some()
}

fn has_column(conn: &Connection, table: &str, column: &str) -> bool {
    if !has_table(conn, table) {
        return false;
    }
    // `table` originates from \w+ regex captures, so it is a bare identifier.
    let Ok(mut stmt) = conn.prepare(&format!("PRAGMA table_info(\"{table}\")")) else {
        return false;
    };
    let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(1)) else {
        return false;
    };
    let found = rows.flatten().any(|name| name == column);
    found
}

fn ensure_migrations_table(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(MIGRATIONS_TABLE_DDL)
}

fn stamp_if_missing(
    conn: &Connection,
    migrations_dir: &Path,
    tag: &str,
    when: i64,
) -> rusqlite::Result<bool> {
    let hash = hash_migration_file(&migration_sql_path(migrations_dir, tag))
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    let exists: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM __drizzle_migrations WHERE hash=?1 LIMIT 1",
            [&hash],
            |r| r.get(0),
        )
        .optional()?;
    if exists.is_none() {
        conn.execute(
            "INSERT INTO __drizzle_migrations (hash, created_at) VALUES (?1, ?2)",
            params![hash, when],
        )?;
        return Ok(true);
    }
    Ok(false)
}

/// Mirror ensureLegacyDrizzleBaseline.
fn ensure_legacy_baseline(
    conn: &Connection,
    migrations_dir: &Path,
    entries: &[JournalEntry],
) -> rusqlite::Result<Vec<String>> {
    let mut stamped = Vec::new();
    if !has_table(conn, "media") {
        return Ok(stamped);
    }
    ensure_migrations_table(conn)?;

    let applied_count: i64 =
        conn.query_row("SELECT COUNT(*) FROM __drizzle_migrations", [], |r| r.get(0))?;
    if applied_count > 0 {
        // Already tracked by drizzle — never stamp newer entries here.
        return Ok(stamped);
    }

    if has_table(conn, "SequelizeMeta") {
        let umzug_count: i64 =
            conn.query_row("SELECT COUNT(*) FROM SequelizeMeta", [], |r| r.get(0))?;
        if umzug_count > 0 {
            for entry in entries {
                if stamp_if_missing(conn, migrations_dir, &entry.tag, entry.when)? {
                    stamped.push(entry.tag.clone());
                }
            }
            return Ok(stamped);
        }
    }

    if let Some(initial) = entries.first() {
        if stamp_if_missing(conn, migrations_dir, &initial.tag, initial.when)? {
            stamped.push(initial.tag.clone());
        }
    }
    Ok(stamped)
}

/// Mirror isMigrationSatisfied: is this migration's effect already present?
fn is_migration_satisfied(conn: &Connection, sql: &str) -> bool {
    let without_breakpoints = BREAKPOINT.replace_all(sql, "");

    let col_caps: Vec<_> = ADD_COL_CAPTURE.captures_iter(sql).collect();
    if !col_caps.is_empty() {
        let remainder = ADD_COL_STMT.replace_all(&without_breakpoints, "");
        if !remainder.trim().is_empty() {
            return false;
        }
        return col_caps
            .iter()
            .all(|c| has_column(conn, &c[1], &c[2]));
    }

    let idx_caps: Vec<_> = CREATE_IDX_CAPTURE.captures_iter(sql).collect();
    if !idx_caps.is_empty() {
        let remainder = CREATE_IDX_STMT.replace_all(&without_breakpoints, "");
        let remainder = DROP_IDX_STMT.replace_all(&remainder, "");
        if !remainder.trim().is_empty() {
            return false;
        }
        return idx_caps.iter().all(|c| has_index(conn, &c[1]));
    }

    let tbl_caps: Vec<_> = CREATE_TBL_CAPTURE.captures_iter(sql).collect();
    if !tbl_caps.is_empty() {
        let remainder = CREATE_TBL_STMT.replace_all(&without_breakpoints, "");
        if !remainder.trim().is_empty() {
            return false;
        }
        return tbl_caps.iter().all(|c| has_table(conn, &c[1]));
    }

    false
}

/// Mirror stampSatisfiedAddColumnMigrations. Stops at the first unverifiable
/// entry so stamping never skips ahead out of order.
fn stamp_satisfied(
    conn: &Connection,
    migrations_dir: &Path,
    entries: &[JournalEntry],
) -> rusqlite::Result<Vec<String>> {
    if !has_table(conn, "__drizzle_migrations") {
        return Ok(Vec::new());
    }

    let mut stamped = Vec::new();
    for entry in entries {
        let sql_path = migration_sql_path(migrations_dir, &entry.tag);
        let hash = hash_migration_file(&sql_path)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        let exists: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM __drizzle_migrations WHERE hash=?1 LIMIT 1",
                [&hash],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_some() {
            continue;
        }

        let content = std::fs::read_to_string(&sql_path)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        if !is_migration_satisfied(conn, &content) {
            break;
        }

        if stamp_if_missing(conn, migrations_dir, &entry.tag, entry.when)? {
            stamped.push(entry.tag.clone());
        }
    }
    Ok(stamped)
}
