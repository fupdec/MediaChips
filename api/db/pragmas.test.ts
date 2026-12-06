import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import Database from 'better-sqlite3'
import {afterEach, describe, expect, it} from 'vitest'
import {closeDrizzleClient, createDrizzleClient} from './client'
import {
  SQLITE_MMAP_SIZE,
  applySqliteMmap,
  optimizeSqliteOnClose,
  optimizeSqliteOnOpen,
  shouldUseSqliteMmap,
} from './pragmas'

const dirs: string[] = []

function tempDbPath() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-pragmas-'))
  dirs.push(dir)
  return path.join(dir, 'library.db')
}

function seedIndexedTable(dbPath: string) {
  const sqlite = new Database(dbPath)
  sqlite.exec('CREATE TABLE items (id INTEGER PRIMARY KEY, kind INTEGER NOT NULL)')
  sqlite.exec('CREATE INDEX items_kind ON items(kind)')
  const insert = sqlite.prepare('INSERT INTO items (kind) VALUES (?)')
  sqlite.transaction(() => { for (let i = 0; i < 500; i++) insert.run(i % 7) })()
  sqlite.close()
}

function hasStats(sqlite: Database.Database) {
  return Boolean(sqlite.prepare("SELECT 1 FROM sqlite_master WHERE type='table' AND name='sqlite_stat1'").get())
}

afterEach(() => {
  for (const dir of dirs.splice(0)) fs.rmSync(dir, {recursive: true, force: true})
})

describe('sqlite mmap gating', () => {
  it('enables mmap only inside the Electron-spawned server', () => {
    expect(shouldUseSqliteMmap({electron: '38.0.0'} as unknown as NodeJS.ProcessVersions)).toBe(true)
    expect(shouldUseSqliteMmap({node: '22.0.0'} as unknown as NodeJS.ProcessVersions)).toBe(false)
  })

  it('sets mmap_size when enabled and leaves it alone otherwise', () => {
    const dbPath = tempDbPath()
    const on = new Database(dbPath)
    applySqliteMmap(on, true)
    expect(on.pragma('mmap_size', {simple: true})).toBe(SQLITE_MMAP_SIZE)
    on.close()

    const off = new Database(dbPath)
    applySqliteMmap(off, false)
    expect(off.pragma('mmap_size', {simple: true})).toBe(0)
    off.close()
  })
})

describe('sqlite optimize', () => {
  it('collects planner statistics for never-analyzed indexes on open', () => {
    const dbPath = tempDbPath()
    seedIndexedTable(dbPath)
    const sqlite = new Database(dbPath)
    expect(hasStats(sqlite)).toBe(false)
    optimizeSqliteOnOpen(sqlite)
    expect(hasStats(sqlite)).toBe(true)
    sqlite.close()
  })

  it('skips readonly and closed connections without throwing', () => {
    const dbPath = tempDbPath()
    seedIndexedTable(dbPath)
    const readonly = new Database(dbPath, {readonly: true})
    expect(() => optimizeSqliteOnOpen(readonly)).not.toThrow()
    expect(hasStats(readonly)).toBe(false)
    readonly.close()

    const closed = new Database(dbPath)
    closed.close()
    expect(() => optimizeSqliteOnClose(closed)).not.toThrow()
  })

  it('runs through the drizzle client lifecycle', () => {
    const dbPath = tempDbPath()
    seedIndexedTable(dbPath)
    const connection = createDrizzleClient(dbPath)
    expect(hasStats(connection.sqlite)).toBe(true)
    expect(() => closeDrizzleClient(connection)).not.toThrow()

    const readonly = createDrizzleClient(dbPath, {readonly: true})
    expect(readonly.sqlite.readonly).toBe(true)
    closeDrizzleClient(readonly)
  })
})
