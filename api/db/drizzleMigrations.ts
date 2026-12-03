import {migrateMediaLocations} from './migrateMediaLocations'
import fs from 'fs'
import {projectPath} from '../../shared/projectRoot'
import path from 'path'
import crypto from 'crypto'
import Database from 'better-sqlite3'
import { drizzle } from 'drizzle-orm/better-sqlite3'
import { migrate } from 'drizzle-orm/better-sqlite3/migrator'
import { applySqlitePragmas } from './pragmas'
import { renameDuplicateTagNames } from './ensureGlobalUniqueTagNames'

const MIGRATIONS_FOLDER = projectPath('api', 'db', 'migrations-drizzle')
const JOURNAL_PATH = path.join(MIGRATIONS_FOLDER, 'meta/_journal.json')

type JournalEntry = {
  idx: number
  when: number
  tag: string
}

type DrizzleJournal = {
  entries: JournalEntry[]
}

function readJournal(): DrizzleJournal {
  return JSON.parse(fs.readFileSync(JOURNAL_PATH, 'utf8')) as DrizzleJournal
}

/** Timestamp of the newest migration this build ships. */
export function latestMigrationStamp(): number {
  return Math.max(...readJournal().entries.map(entry => entry.when))
}

function migrationSqlPath(tag: string): string {
  return path.join(MIGRATIONS_FOLDER, `${tag}.sql`)
}

function hashMigrationSql(sql: string): string {
  return crypto.createHash('sha256').update(sql).digest('hex')
}

function hasTable(sqlite: Database.Database, tableName: string): boolean {
  const row = sqlite.prepare(
    `SELECT name FROM sqlite_master WHERE type = 'table' AND name = ? LIMIT 1`,
  ).get(tableName) as {name: string} | undefined

  return Boolean(row)
}

function hasColumn(sqlite: Database.Database, tableName: string, columnName: string): boolean {
  if (!hasTable(sqlite, tableName)) {
    return false
  }

  const columns = sqlite.pragma(`table_info(${tableName})`) as Array<{name: string}>
  return columns.some((column) => column.name === columnName)
}

function ensureDrizzleMigrationsTable(sqlite: Database.Database) {
  sqlite.exec(`
    CREATE TABLE IF NOT EXISTS "__drizzle_migrations" (
      id SERIAL PRIMARY KEY,
      hash text NOT NULL,
      created_at numeric
    )
  `)
}

function stampMigrationIfMissing(sqlite: Database.Database, entry: JournalEntry) {
  const sql = fs.readFileSync(migrationSqlPath(entry.tag), 'utf8')
  const hash = hashMigrationSql(sql)
  const exists = sqlite.prepare(
    'SELECT 1 FROM __drizzle_migrations WHERE hash = ? LIMIT 1',
  ).get(hash)

  if (!exists) {
    sqlite.prepare(
      'INSERT INTO __drizzle_migrations (hash, created_at) VALUES (?, ?)',
    ).run(hash, entry.when)
  }
}

function addColumnCaptureRegex(): RegExp {
  return /ALTER\s+TABLE\s+[`"]?(\w+)[`"]?\s+ADD(?:\s+COLUMN)?\s+[`"]?(\w+)[`"]?/gi
}

function addColumnStatementRegex(): RegExp {
  return /ALTER\s+TABLE\s+[`"]?\w+[`"]?\s+ADD(?:\s+COLUMN)?\s+[^;]+;?/gi
}

function createIndexCaptureRegex(): RegExp {
  return /CREATE\s+(?:UNIQUE\s+)?INDEX\s+(?:IF\s+NOT\s+EXISTS\s+)?[`"]?(\w+)[`"]?/gi
}

function createIndexStatementRegex(): RegExp {
  return /CREATE\s+(?:UNIQUE\s+)?INDEX\s+(?:IF\s+NOT\s+EXISTS\s+)?[^;]+;?/gi
}

function createTableCaptureRegex(): RegExp {
  return /CREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?[`"]?(\w+)[`"]?/gi
}

function createTableStatementRegex(): RegExp {
  return /CREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?[^;]+;?/gi
}

function hasIndex(sqlite: Database.Database, indexName: string): boolean {
  const row = sqlite.prepare(
    `SELECT name FROM sqlite_master WHERE type = 'index' AND name = ? LIMIT 1`,
  ).get(indexName) as {name: string} | undefined

  return Boolean(row)
}

function isMigrationSatisfied(sqlite: Database.Database, sql: string): boolean {
  const withoutBreakpoints = sql.replace(/-->\s*statement-breakpoint/g, '')

  const columnMatches = [...sql.matchAll(addColumnCaptureRegex())]
  if (columnMatches.length > 0) {
    const withoutAddColumns = withoutBreakpoints.replace(addColumnStatementRegex(), '').trim()
    if (withoutAddColumns.length > 0) {
      return false
    }

    return columnMatches.every((match) => {
      const table = match[1]
      const column = match[2]
      return Boolean(table && column && hasColumn(sqlite, table, column))
    })
  }

  const indexMatches = [...sql.matchAll(createIndexCaptureRegex())]
  const tableMatches = [...sql.matchAll(createTableCaptureRegex())]
  // A migration may create tables and their indexes together (media sources).
  // Recognize the whole satisfied migration before stamping later ADD COLUMNs.
  if (indexMatches.length && tableMatches.length) {
    const remaining = withoutBreakpoints.replace(createTableStatementRegex(), '').replace(createIndexStatementRegex(), '').trim()
    return !remaining && indexMatches.every(match => hasIndex(sqlite, match[1]))
      && tableMatches.every(match => hasTable(sqlite, match[1]))
  }
  if (indexMatches.length > 0) {
    // Some idempotent index migrations first remove an older definition.
    // That DROP is part of the migration's normal replay-safe procedure and
    // should not prevent recognizing the resulting indexes as satisfied.
    const withoutIndexes = withoutBreakpoints
      .replace(createIndexStatementRegex(), '')
      .replace(/DROP\s+INDEX\s+(?:IF\s+EXISTS\s+)?[`"]?\w+[`"]?\s*;?/gi, '')
      .trim()
    if (withoutIndexes.length > 0) {
      return false
    }

    return indexMatches.every((match) => Boolean(match[1] && hasIndex(sqlite, match[1])))
  }

  if (tableMatches.length > 0) {
    const withoutTables = withoutBreakpoints.replace(createTableStatementRegex(), '').trim()
    if (withoutTables.length > 0) {
      return false
    }

    return tableMatches.every((match) => Boolean(match[1] && hasTable(sqlite, match[1])))
  }

  return false
}

/**
 * schemaRepair may have added some columns of a later migration before an
 * earlier, still-unrecorded migration (e.g. a CREATE TABLE) ran. Such pure
 * ADD COLUMN / CREATE ... IF NOT EXISTS migrations can be applied here
 * safely, skipping columns that already exist, so stamping can continue in
 * journal order instead of stopping and letting migrate() re-add a column.
 */
function applyReplaySafeMigration(sqlite: Database.Database, sql: string): boolean {
  const statements = sql.split(/-->\s*statement-breakpoint/).map(part => part.trim()).filter(Boolean)
  if (statements.length === 0) return false
  const createIfNotExists = /^CREATE\s+(?:UNIQUE\s+)?(?:TABLE|INDEX)\s+IF\s+NOT\s+EXISTS\s/i
  const addColumn = /^ALTER\s+TABLE\s+[`"]?(\w+)[`"]?\s+ADD(?:\s+COLUMN)?\s+[`"]?(\w+)[`"]?/i
  if (!statements.every(statement => createIfNotExists.test(statement) || addColumn.test(statement))) return false

  try {
    sqlite.transaction(() => {
      for (const statement of statements) {
        const match = statement.match(addColumn)
        if (match && hasColumn(sqlite, match[1] as string, match[2] as string)) continue
        sqlite.exec(statement)
      }
    })()
    return true
  } catch {
    return false
  }
}

/**
 * When schemaRepair (or a prior partial boot) already added columns/indexes/tables,
 * stamp the matching pure ADD COLUMN / CREATE INDEX / CREATE TABLE drizzle migrations
 * so migrate() does not fail by trying to re-apply them.
 */
export function stampSatisfiedAddColumnMigrations(sqlite: Database.Database): string[] {
  if (!hasTable(sqlite, '__drizzle_migrations')) {
    return []
  }

  const stamped: string[] = []
  const journal = readJournal()

  for (const entry of journal.entries) {
    const sql = fs.readFileSync(migrationSqlPath(entry.tag), 'utf8')
    const hash = hashMigrationSql(sql)
    const exists = sqlite.prepare(
      'SELECT 1 FROM __drizzle_migrations WHERE hash = ? LIMIT 1',
    ).get(hash)
    if (exists) {
      continue
    }

    // drizzle's migrator only compares against the single latest recorded
    // created_at (see SQLiteSyncDialect.migrate), so stamping a later
    // migration while an earlier one stays unrecorded would permanently
    // hide that earlier migration from migrate(). Stop at the first entry
    // we can't verify so stamping never skips ahead out of order.
    if (!isMigrationSatisfied(sqlite, sql) && !applyReplaySafeMigration(sqlite, sql)) {
      break
    }

    stampMigrationIfMissing(sqlite, entry)
    stamped.push(entry.tag)
  }

  return stamped
}

/**
 * Libraries that were upgraded by older builds (or by schemaRepair) can already
 * contain columns that a still-unrecorded migration wants to ADD. Stamping stops
 * at the first migration it cannot verify (e.g. one that creates a missing
 * table), so drizzle's migrate() would later hit "duplicate column name" and
 * the whole upgrade would fail. In that situation apply the pending migrations
 * here, in journal order and in one transaction, skipping only ADD COLUMN
 * statements whose column already exists. Anything else still fails loudly and
 * rolls back, exactly like migrate().
 */
export function applyPendingMigrationsSkippingExistingColumns(sqlite: Database.Database): string[] {
  if (!hasTable(sqlite, '__drizzle_migrations')) {
    return []
  }

  const latest = sqlite.prepare('SELECT MAX(created_at) AS stamp FROM __drizzle_migrations').get() as {stamp: number | null}
  const latestStamp = latest.stamp === null ? null : Number(latest.stamp)
  const addColumn = /^ALTER\s+TABLE\s+[`"]?(\w+)[`"]?\s+ADD(?:\s+COLUMN)?\s+[`"]?(\w+)[`"]?/i

  const pending = readJournal().entries
    .filter(entry => latestStamp === null || entry.when > latestStamp)
    .map(entry => {
      const sql = fs.readFileSync(migrationSqlPath(entry.tag), 'utf8')
      const statements = sql.split(/-->\s*statement-breakpoint/).map(part => part.trim()).filter(Boolean)
      return {entry, hash: hashMigrationSql(sql), statements}
    })
    .filter(item => !sqlite.prepare('SELECT 1 FROM __drizzle_migrations WHERE hash = ? LIMIT 1').get(item.hash))

  const hasConflict = pending.some(item => item.statements.some((statement) => {
    const match = statement.match(addColumn)
    return Boolean(match && hasColumn(sqlite, match[1] as string, match[2] as string))
  }))
  if (!hasConflict) {
    return []
  }

  sqlite.transaction(() => {
    for (const item of pending) {
      for (const statement of item.statements) {
        const match = statement.match(addColumn)
        if (match && hasColumn(sqlite, match[1] as string, match[2] as string)) continue
        sqlite.exec(statement)
      }
      sqlite.prepare('INSERT INTO __drizzle_migrations (hash, created_at) VALUES (?, ?)')
        .run(item.hash, item.entry.when)
    }
  })()

  return pending.map(item => item.entry.tag)
}

export function ensureLegacyDrizzleBaseline(sqlite: Database.Database) {
  if (!hasTable(sqlite, 'media')) {
    return
  }

  ensureDrizzleMigrationsTable(sqlite)
  const journal = readJournal()

  const appliedCount = sqlite.prepare(
    'SELECT COUNT(*) as count FROM __drizzle_migrations',
  ).get() as {count: number}

  // Already tracked by drizzle — never stamp newer journal entries here.
  // Stamping on every boot caused new migrations (e.g. watchedFolders.icon)
  // to be marked applied without running their SQL on Sequelize-era DBs.
  if (Number(appliedCount.count) > 0) {
    return
  }

  if (hasTable(sqlite, 'SequelizeMeta')) {
    const umzugCount = sqlite.prepare(
      'SELECT COUNT(*) as count FROM SequelizeMeta',
    ).get() as {count: number}

    if (Number(umzugCount.count) > 0) {
      for (const entry of journal.entries) {
        stampMigrationIfMissing(sqlite, entry)
      }
      return
    }
  }

  const initialEntry = journal.entries[0]
  if (!initialEntry) {
    return
  }

  stampMigrationIfMissing(sqlite, initialEntry)
}

export function dropAllSqliteTables(sqlite: Database.Database) {
  sqlite.pragma('foreign_keys = OFF')

  const tables = sqlite.prepare(
    `SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'`,
  ).all() as Array<{name: string}>

  for (const {name} of tables) {
    sqlite.exec(`DROP TABLE IF EXISTS "${name}"`)
  }

  sqlite.pragma('foreign_keys = ON')
}

export function runDrizzleMigrations(dbPath: string) {
  const sqlite = new Database(dbPath)

  try {
    // Refuse schemas written by a newer build before applying pragmas or repairs.
    // Older released binaries have no such guard: rollback still requires a pre-upgrade copy.
    if (hasTable(sqlite, '__drizzle_migrations')) {
      const latest = sqlite.prepare('SELECT MAX(created_at) AS stamp FROM __drizzle_migrations').get() as {stamp: number | null}
      const supported = latestMigrationStamp()
      if (latest.stamp !== null && Number(latest.stamp) > supported) {
        throw new Error('Library schema is newer than this application. Open it with a newer version or restore a compatible backup.')
      }
    }
    applySqlitePragmas(sqlite)
    ensureLegacyDrizzleBaseline(sqlite)
    // Must run before unique index migration so CREATE UNIQUE INDEX succeeds.
    const renamed = renameDuplicateTagNames(sqlite)
    if (renamed > 0) {
      console.log('\x1b[33m%s\x1b[0m', `⚙️ Renamed ${renamed} duplicate tag name(s) for global uniqueness`)
    }

    const stamped = stampSatisfiedAddColumnMigrations(sqlite)
    if (stamped.length > 0) {
      console.log(
        '\x1b[33m%s\x1b[0m',
        `⚙️ Stamped already-applied column migrations: ${stamped.join(', ')}`,
      )
    }

    const replayed = applyPendingMigrationsSkippingExistingColumns(sqlite)
    if (replayed.length > 0) {
      console.log(
        '\x1b[33m%s\x1b[0m',
        `⚙️ Applied migrations around already-existing columns: ${replayed.join(', ')}`,
      )
    }

    const db = drizzle(sqlite)
    migrate(db, {migrationsFolder: MIGRATIONS_FOLDER})
    migrateMediaLocations(sqlite)
  } finally {
    sqlite.close()
  }
}

export function resetSqliteDatabase(dbPath: string) {
  const sqlite = new Database(dbPath)

  try {
    dropAllSqliteTables(sqlite)
  } finally {
    sqlite.close()
  }
}

