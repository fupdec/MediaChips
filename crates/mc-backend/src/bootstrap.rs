//! Compose the ported pieces into one bootstrap flow, mirroring
//! `api/db/migrationRunner.ts` -> bootstrapDatabase:
//!
//!   bootstrapDatabase = runDrizzleMigrations + runPostMigrations
//!
//! runDrizzleMigrations is `migrations::apply` (pragmas, legacy baseline,
//! stamp-satisfied, migrate loop). runPostMigrations is reproduced here in the
//! same order as postMigrations.ts, including the demo starter content
//! (seedStarterMeta / seedStarterSavedFilters, in `seed.rs`).

use std::path::Path;

use rusqlite::Connection;
use serde::Serialize;

use crate::{legacy_upgrades, migrations, schema_repair, search_fts, seed};

const PRAGMAS: &str = "PRAGMA foreign_keys=ON;\nPRAGMA journal_mode=WAL;\nPRAGMA synchronous=NORMAL;\nPRAGMA temp_store=MEMORY;\nPRAGMA cache_size=-64000;";

#[derive(Debug, Serialize)]
pub struct BootstrapReport {
    pub migrate: migrations::ApplyReport,
    pub seed: seed::SeedReport,
    pub starter_meta_seeded: bool,
    pub repair: schema_repair::RepairReport,
    pub fts_installed: Vec<String>,
    pub legacy: legacy_upgrades::LegacyReport,
}

/// bootstrapDatabase: migrate, then the post-migration steps. `seed_demo`
/// mirrors runPostMigrations' option (default true in Node) controlling the
/// starter meta / saved-filter seeds.
pub fn bootstrap(
    db_path: &Path,
    migrations_dir: &Path,
    settings_path: &Path,
    seed_demo: bool,
) -> Result<BootstrapReport, String> {
    // 1. runDrizzleMigrations (opens and closes its own connection).
    let migrate = migrations::apply(db_path, migrations_dir)?;

    // 2. runPostMigrations, one connection, exact postMigrations.ts order:
    //    seedDefaults -> seedStarterMeta(demo) -> repairSchemaColumns ->
    //    seedStarterSavedFilters(demo && fresh) -> repairMissingTables ->
    //    repairMissingIndexes -> repairOrphanedWatchedFolderLinks ->
    //    ensureSearchFtsIndex -> runLegacyUpgrades.
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    conn.execute_batch(PRAGMAS).map_err(|e| e.to_string())?;

    let seed = seed::seed_defaults(&conn, settings_path)?;
    let starter_meta_seeded = if seed_demo {
        seed::seed_starter_meta(&conn)?
    } else {
        false
    };
    let columns = schema_repair::repair_schema_columns(&conn);
    if seed_demo && starter_meta_seeded {
        seed::seed_starter_saved_filters(&conn)?;
    }
    let tables = schema_repair::repair_missing_tables(&conn);
    let indexes = schema_repair::repair_missing_indexes(&conn);
    let orphaned_watched_folder_links = schema_repair::repair_orphaned_watched_folder_links(&conn);
    let repair = schema_repair::RepairReport {
        columns,
        tables,
        indexes,
        orphaned_watched_folder_links,
    };
    let fts_installed = search_fts::ensure_search_fts_index(&conn).map_err(|e| e.to_string())?;
    let legacy = legacy_upgrades::run_legacy_upgrades(&conn)?;

    Ok(BootstrapReport {
        migrate,
        seed,
        starter_meta_seeded,
        repair,
        fts_installed,
        legacy,
    })
}

/// `dropAllSqliteTables(sqlite)` (`api/db/drizzleMigrations.ts`): drop every
/// user table (`foreign_keys = OFF` around the loop).
pub fn drop_all_sqlite_tables(db_path: &Path) -> Result<(), String> {
    crate::db::close_idle_connections();
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    conn.execute_batch("PRAGMA foreign_keys = OFF;")
        .map_err(|e| e.to_string())?;
    let names: Vec<String> = {
        let mut stmt = conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.collect::<rusqlite::Result<_>>().map_err(|e| e.to_string())?
    };
    for name in names {
        conn.execute_batch(&format!("DROP TABLE IF EXISTS \"{name}\";"))
            .map_err(|e| e.to_string())?;
    }
    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// `resetDatabaseAndRunMigrations(dbPath, options)` (`api/db/migrationRunner.ts`):
/// `resetSqliteDatabase` (drop all tables) then `runDrizzleMigrations` +
/// `runPostMigrations` — i.e. the full `bootstrap` on an emptied schema.
pub fn reset_and_bootstrap(
    db_path: &Path,
    migrations_dir: &Path,
    settings_path: &Path,
    seed_demo: bool,
) -> Result<BootstrapReport, String> {
    drop_all_sqlite_tables(db_path)?;
    bootstrap(db_path, migrations_dir, settings_path, seed_demo)
}
