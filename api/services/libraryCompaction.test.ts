// @vitest-environment node
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import Database from 'better-sqlite3'
import {afterEach, expect, it} from 'vitest'
import {
  AUTO_COMPACT_MIN_FREE_BYTES,
  compactDatabaseFile,
  compactDatabaseInWorker,
  compactOnOpen,
  hasRoomToCompact,
  measureDatabase,
  worthCompactingOnOpen,
} from './libraryCompaction'

const MB = 1024 * 1024
const dirs: string[] = []
afterEach(() => { for (const dir of dirs.splice(0)) fs.rmSync(dir, {recursive: true, force: true}) })

/** A WAL library that held ~8 MB of history, most of it deleted again. */
function bloatedLibrary() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-compact-'))
  dirs.push(dir)
  const file = path.join(dir, 'db.sqlite')
  const sqlite = new Database(file)
  sqlite.pragma('journal_mode = WAL')
  sqlite.exec('CREATE TABLE media (id INTEGER PRIMARY KEY, name TEXT); CREATE TABLE history (id INTEGER PRIMARY KEY, data BLOB)')
  const media = sqlite.prepare('INSERT INTO media (name) VALUES (?)')
  for (let i = 0; i < 50; i++) media.run(`video ${i}`)
  const history = sqlite.prepare('INSERT INTO history (data) VALUES (?)')
  sqlite.transaction(() => { for (let i = 0; i < 2000; i++) history.run(Buffer.alloc(4096, i % 256)) })()
  sqlite.exec('DELETE FROM history WHERE id > 100')
  sqlite.pragma('wal_checkpoint(TRUNCATE)')
  return {file, sqlite}
}

it('gives back the space of deleted rows and keeps every row, with the app connection open', () => {
  const {file, sqlite} = bloatedLibrary()
  try {
    const before = measureDatabase(file)!
    expect(before.freeBytes).toBeGreaterThan(6 * MB)
    const result = compactDatabaseFile(file)
    expect(result.before).toEqual(before)
    expect(result.after.freeBytes).toBe(0)
    expect(result.after.bytes).toBeLessThan(before.bytes / 4)
    expect(fs.statSync(file).size).toBe(result.after.bytes)
    // The connection that stayed open sees the same data and can keep writing.
    expect(sqlite.prepare('SELECT COUNT(*) AS n FROM media').get()).toEqual({n: 50})
    expect(sqlite.prepare('SELECT COUNT(*) AS n FROM history').get()).toEqual({n: 100})
    sqlite.prepare('INSERT INTO media (name) VALUES (?)').run('after')
    expect(sqlite.pragma('integrity_check', {simple: true})).toBe('ok')
  } finally { sqlite.close() }
})

it('compacts through the worker entry point too', async () => {
  const {file, sqlite} = bloatedLibrary()
  sqlite.close()
  const result = await compactDatabaseInWorker(file)
  expect(result.after.freeBytes).toBe(0)
  expect(result.after.bytes).toBeLessThan(result.before.bytes)
})

it('compacts on open only when a lot of a not too large file is unused', () => {
  const GB = 1024 * MB
  expect(worthCompactingOnOpen({bytes: 1500 * MB, freeBytes: 1300 * MB})).toBe(true)
  expect(worthCompactingOnOpen({bytes: 300 * MB, freeBytes: AUTO_COMPACT_MIN_FREE_BYTES - 1})).toBe(false)
  expect(worthCompactingOnOpen({bytes: 4 * GB, freeBytes: 600 * MB})).toBe(false)
  expect(worthCompactingOnOpen({bytes: 3 * GB, freeBytes: 1.5 * GB})).toBe(false)
  const {file, sqlite} = bloatedLibrary()
  sqlite.close()
  expect(compactOnOpen(file)).toEqual({status: 'skipped', reason: 'not-worth-it'})
  expect(compactOnOpen(path.join(path.dirname(file), 'missing.sqlite'))).toEqual({status: 'skipped', reason: 'missing'})
})

it('needs room for the live data next to the library and in the temporary folder', () => {
  const space = {bytes: 1000 * MB, freeBytes: 900 * MB}
  expect(hasRoomToCompact('/lib/db.sqlite', space, () => 10_000 * MB)).toBe(true)
  expect(hasRoomToCompact('/lib/db.sqlite', space, dir => dir === '/lib' ? 10_000 * MB : 200 * MB)).toBe(false)
  expect(hasRoomToCompact('/lib/db.sqlite', space, () => { throw new Error('statfs unsupported') })).toBe(true)
})
