import type Database from 'better-sqlite3'

/** 256 MiB of the library file mapped into memory for reads. */
export const SQLITE_MMAP_SIZE = 256 * 1024 * 1024

/** Rows sampled per index by ANALYZE inside PRAGMA optimize; bounds its cost on huge libraries. */
export const SQLITE_ANALYSIS_LIMIT = 400

export function applySqlitePragmas(sqlite: Database.Database) {
  sqlite.pragma('foreign_keys = ON')
  sqlite.pragma('journal_mode = WAL')
  sqlite.pragma('synchronous = NORMAL')
  sqlite.pragma('temp_store = MEMORY')
  sqlite.pragma('cache_size = -64000')
}

/**
 * Memory-mapped reads only for the desktop app (server child of Electron), whose
 * library lives on a local disk. Docker/NAS builds often keep the library on
 * network or FUSE volumes, where mmap is unreliable, so they keep plain reads.
 */
export function shouldUseSqliteMmap(versions: NodeJS.ProcessVersions = process.versions): boolean {
  return Boolean(versions.electron)
}

export function applySqliteMmap(sqlite: Database.Database, enabled = shouldUseSqliteMmap()) {
  if (!enabled) return
  try {
    sqlite.pragma(`mmap_size = ${SQLITE_MMAP_SIZE}`)
  } catch {
    // mmap is an optimisation only; plain reads keep working
  }
}

/**
 * Refresh planner statistics (sqlite_stat1) so filters over tags/meta pick the
 * right indexes. 0x10002 is SQLite's recommended mask for a freshly opened
 * long-lived connection: it also analyzes tables that were never analyzed.
 * analysis_limit keeps it to milliseconds even on very large libraries.
 */
export function optimizeSqliteOnOpen(sqlite: Database.Database) {
  runOptimize(sqlite, 'optimize = 0x10002')
}

/** Cheap incremental statistics refresh recommended right before closing a connection. */
export function optimizeSqliteOnClose(sqlite: Database.Database) {
  runOptimize(sqlite, 'optimize')
}

function runOptimize(sqlite: Database.Database, pragma: string) {
  if (!sqlite.open || sqlite.readonly) return
  try {
    sqlite.pragma(`analysis_limit = ${SQLITE_ANALYSIS_LIMIT}`)
    sqlite.pragma(pragma)
  } catch {
    // statistics are advisory; a busy or locked library must still open/close
  }
}
