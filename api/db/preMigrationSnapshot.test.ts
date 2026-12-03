import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import Database from 'better-sqlite3'
import {afterEach, describe, expect, it} from 'vitest'
import {PRE_MIGRATION_DIR, prunePreMigrationSnapshots, snapshotBeforeMigrations} from './preMigrationSnapshot'

const roots: string[] = []
afterEach(() => { for (const root of roots.splice(0)) fs.rmSync(root, {recursive: true, force: true}) })

function library(stamp: number | null, withMedia = true) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-premigration-'))
  roots.push(root)
  const file = path.join(root, 'db.sqlite')
  const db = new Database(file)
  db.pragma('journal_mode = WAL')
  if (withMedia) db.exec("CREATE TABLE media (id INTEGER PRIMARY KEY, name TEXT); INSERT INTO media VALUES (1, 'kept')")
  if (stamp !== null) {
    db.exec('CREATE TABLE __drizzle_migrations (hash TEXT, created_at NUMERIC)')
    db.prepare('INSERT INTO __drizzle_migrations VALUES (?, ?)').run('h', stamp)
  }
  return {root, file, db, snapshots: () => {
    const dir = path.join(root, PRE_MIGRATION_DIR)
    return fs.existsSync(dir) ? fs.readdirSync(dir).sort() : []
  }}
}

const plenty = () => Number.MAX_SAFE_INTEGER
let clock = 0
const now = () => new Date(Date.UTC(2026, 11, 3, 10, 0, clock++))

describe('snapshot before migrations', () => {
  it('copies a library that is about to be migrated, including committed WAL pages', async () => {
    const lib = library(100)
    lib.db.prepare("INSERT INTO media VALUES (2, 'only in wal')").run()
    const result = snapshotBeforeMigrations(lib.file, {latestStamp: 200, now, freeBytes: plenty})
    lib.db.close()
    expect(result.status).toBe('created')
    const copy = new Database((result as {file: string}).file, {readonly: true})
    try {
      expect(copy.prepare('SELECT name FROM media ORDER BY id').all()).toEqual([{name: 'kept'}, {name: 'only in wal'}])
      expect(copy.pragma('integrity_check', {simple: true})).toBe('ok')
    } finally { copy.close() }
    expect(lib.snapshots().some(name => name.endsWith('.partial'))).toBe(false)
  })

  it('copies a pre-Drizzle library too', async () => {
    const lib = library(null)
    lib.db.close()
    expect((snapshotBeforeMigrations(lib.file, {latestStamp: 200, now, freeBytes: plenty})).status).toBe('created')
  })

  it('does nothing for an up-to-date, a newer or a brand-new library', async () => {
    for (const [stamp, withMedia, reason] of [[200, true, 'up-to-date'], [300, true, 'up-to-date'], [null, false, 'new-library']] as const) {
      const lib = library(stamp, withMedia)
      lib.db.close()
      expect(snapshotBeforeMigrations(lib.file, {latestStamp: 200, now, freeBytes: plenty})).toEqual({status: 'skipped', reason})
      expect(lib.snapshots()).toEqual([])
    }
    expect(snapshotBeforeMigrations(path.join(os.tmpdir(), 'mc-missing', 'db.sqlite'), {latestStamp: 200}))
      .toEqual({status: 'skipped', reason: 'new-library'})
  })

  it('skips the copy rather than filling the disk', async () => {
    const lib = library(100)
    lib.db.close()
    expect(snapshotBeforeMigrations(lib.file, {latestStamp: 200, now, freeBytes: () => 1024}))
      .toEqual({status: 'skipped', reason: 'low-disk-space'})
    expect(lib.snapshots()).toEqual([])
  })

  it('keeps only the two newest snapshots and leaves other files alone', async () => {
    const lib = library(100)
    lib.db.close()
    fs.mkdirSync(path.join(lib.root, PRE_MIGRATION_DIR), {recursive: true})
    fs.writeFileSync(path.join(lib.root, PRE_MIGRATION_DIR, 'my-own.sqlite'), 'x')
    for (let i = 0; i < 3; i += 1) snapshotBeforeMigrations(lib.file, {latestStamp: 200, now, freeBytes: plenty})
    const names = lib.snapshots()
    expect(names).toContain('my-own.sqlite')
    expect(names.filter(name => name.startsWith('pre-upgrade-'))).toHaveLength(2)
    expect(prunePreMigrationSnapshots(path.join(lib.root, 'missing'))).toEqual([])
  })
})
