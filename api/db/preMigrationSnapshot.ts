import fs from 'node:fs'
import path from 'node:path'
import Database from 'better-sqlite3'

/**
 * Before a new version changes the schema of an existing library, keep a plain copy of the
 * database next to it. Migrations have no down steps and older builds cannot open a newer schema,
 * so this copy is the only way back if an upgrade goes wrong or the computer loses power mid-way.
 * Only the database is copied: media/meta files are not touched by migrations.
 */

export const PRE_MIGRATION_DIR = path.join('backups', 'auto')
export const PRE_MIGRATION_PREFIX = 'pre-upgrade-'
/** Two copies: the one before this upgrade and the one before the previous upgrade. */
export const KEPT_PRE_MIGRATION_SNAPSHOTS = 2
/** Space the disk keeps free after the copy, so the snapshot itself never fills it up. */
export const SNAPSHOT_FREE_SPACE_MARGIN = 2 * 1024 ** 3

export type SnapshotResult =
  | {status: 'created'; file: string}
  | {status: 'skipped'; reason: 'new-library' | 'up-to-date' | 'low-disk-space'}

function hasTable(sqlite: Database.Database, name: string): boolean {
  return Boolean(sqlite.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?").get(name))
}

/** Whether opening this library with the current build will change its schema. */
export function needsPreMigrationSnapshot(sqlite: Database.Database, latestStamp: number): 'new-library' | 'up-to-date' | null {
  if (!hasTable(sqlite, 'media')) return 'new-library'
  if (!hasTable(sqlite, '__drizzle_migrations')) return null
  const row = sqlite.prepare('SELECT MAX(created_at) AS stamp FROM __drizzle_migrations').get() as {stamp: number | null}
  return row.stamp !== null && Number(row.stamp) >= latestStamp ? 'up-to-date' : null
}

function timestamp(date: Date): string {
  return date.toISOString().replace(/[:.]/g, '-')
}

function fsyncFile(file: string) {
  const fd = fs.openSync(file, 'r+')
  try { fs.fsyncSync(fd) } finally { fs.closeSync(fd) }
}

function freeBytes(directory: string): number {
  const stats = fs.statfsSync(directory)
  return Number(stats.bavail) * Number(stats.bsize)
}

/** Keeps the newest snapshots; never touches files it did not write. */
export function prunePreMigrationSnapshots(directory: string, keep = KEPT_PRE_MIGRATION_SNAPSHOTS): string[] {
  if (!fs.existsSync(directory)) return []
  const snapshots = fs.readdirSync(directory)
    .filter(name => name.startsWith(PRE_MIGRATION_PREFIX) && name.endsWith('.sqlite'))
    .sort()
  const removed = snapshots.slice(0, Math.max(0, snapshots.length - keep))
  for (const name of removed) fs.rmSync(path.join(directory, name), {force: true})
  return removed
}

/**
 * Copies the database with `VACUUM INTO` (a consistent read that includes committed WAL pages)
 * when the current build is about to migrate it. Synchronous on purpose: the server must not serve
 * requests between opening the library and migrating it. The copy is written under a temporary
 * name and flushed to disk before it gets its final name, so a crash never leaves a half-written
 * file that looks complete.
 */
export function snapshotBeforeMigrations(dbPath: string, options: {
  latestStamp: number
  now?: () => Date
  freeBytes?: (directory: string) => number
  keep?: number
}): SnapshotResult {
  if (!fs.existsSync(dbPath)) return {status: 'skipped', reason: 'new-library'}
  const sqlite = new Database(dbPath, {readonly: true, fileMustExist: true})
  try {
    const skip = needsPreMigrationSnapshot(sqlite, options.latestStamp)
    if (skip) return {status: 'skipped', reason: skip}

    const directory = path.join(path.dirname(dbPath), PRE_MIGRATION_DIR)
    fs.mkdirSync(directory, {recursive: true})
    const size = ['', '-wal'].reduce((sum, suffix) => {
      try { return sum + fs.statSync(dbPath + suffix).size } catch { return sum }
    }, 0)
    if ((options.freeBytes ?? freeBytes)(directory) < size + SNAPSHOT_FREE_SPACE_MARGIN) {
      return {status: 'skipped', reason: 'low-disk-space'}
    }

    const file = path.join(directory, `${PRE_MIGRATION_PREFIX}${timestamp((options.now ?? (() => new Date()))())}.sqlite`)
    const partial = `${file}.partial`
    try {
      sqlite.prepare('VACUUM INTO ?').run(partial)
      fsyncFile(partial)
      fs.renameSync(partial, file)
    } finally {
      fs.rmSync(partial, {force: true})
    }
    prunePreMigrationSnapshots(directory, options.keep)
    return {status: 'created', file}
  } finally {
    sqlite.close()
  }
}
