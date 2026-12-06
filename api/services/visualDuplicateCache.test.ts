/** @vitest-environment node */
import {afterEach, describe, expect, it, vi} from 'vitest'
import Database from 'better-sqlite3'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import type {ApiDb} from '../types/db'
import {getActiveConnection, getSqliteProxy, setActiveConnection, closeActiveConnection} from '../db/connectionHolder'
import type {VisualDuplicateWorkerRequest} from '../types/visualDuplicateWorker'
import {createVisualDuplicateCache} from './visualDuplicateCache'
import {clusterVisualMatches, type VisualHashRow} from './visualHashSimilarity'

const connections: Database.Database[] = []
const roots: string[] = []
afterEach(() => {
  for (const connection of connections.splice(0)) if (connection.open) connection.close()
  for (const root of roots.splice(0)) fs.rmSync(root, {recursive: true, force: true})
})
function fixture(file = ':memory:') {
  const sqlite = new Database(file)
  connections.push(sqlite)
  sqlite.pragma('journal_mode = WAL')
  sqlite.exec(`CREATE TABLE mediaTypes (id INTEGER PRIMARY KEY, type TEXT);
    INSERT INTO mediaTypes VALUES (1, 'video');
    CREATE TABLE media (id INTEGER PRIMARY KEY, visualHash TEXT, visualHashTiles TEXT, visualHashThumbnail TEXT, mediaTypeId INTEGER, deletedAt TEXT);
    INSERT INTO media(id, visualHash, mediaTypeId) VALUES (1, 'ffffffffffffffff', 1), (2, 'fffffffffffffffe', 1)`)
  const db = {sqlite, path: file} as ApiDb
  const load = vi.fn(() => sqlite.prepare('SELECT id, visualHash, visualHashTiles, visualHashThumbnail FROM media WHERE deletedAt IS NULL AND mediaTypeId = 1 ORDER BY id').all() as VisualHashRow[])
  return {db, load}
}
const compute = (request: VisualDuplicateWorkerRequest) => Promise.resolve(clusterVisualMatches(request.rows, request.options))

describe('visual duplicate cache', () => {
  it('deduplicates concurrent jobs and protects results from caller mutations', async () => {
    const {db, load} = fixture()
    const run = vi.fn(compute)
    const cache = createVisualDuplicateCache(run)
    const [first, second] = await Promise.all([cache.get(db, 'all', {}, load), cache.get(db, 'all', {}, load)])
    expect(first).toEqual(second)
    first[0].ids.length = 0
    expect((await cache.get(db, 'all', {}, load))[0].ids).toEqual([1, 2])
    expect(run).toHaveBeenCalledTimes(1)
    expect(load).toHaveBeenCalledTimes(1)
  })

  it('separates libraries, scopes and similarity thresholds', async () => {
    const a = fixture(), b = fixture()
    const run = vi.fn(compute), cache = createVisualDuplicateCache(run)
    await cache.get(a.db, 'all', {}, a.load)
    await cache.get(b.db, 'all', {}, b.load)
    await cache.get(a.db, 'selected', {}, a.load)
    expect(await cache.get(a.db, 'all', {maxGridDistance: 0}, a.load)).toEqual([])
    expect(run).toHaveBeenCalledTimes(4)
  })

  it('keys stable application proxies by the actual connection, including reopening the same path', async () => {
    const a = fixture(), b = fixture(), run = vi.fn(compute), cache = createVisualDuplicateCache(run)
    const proxyDb = {...a.db, sqlite: getSqliteProxy()}
    const previous = getActiveConnection()
    try {
      setActiveConnection({sqlite: a.db.sqlite, drizzle: a.db.drizzle})
      await cache.get(proxyDb, 'all', {}, a.load)
      setActiveConnection({sqlite: b.db.sqlite, drizzle: b.db.drizzle})
      await cache.get(proxyDb, 'all', {}, b.load)
      expect(run).toHaveBeenCalledTimes(2)
    } finally {
      if (previous) setActiveConnection(previous)
      else closeActiveConnection()
    }
  })

  it('invalidates direct SQL inserts, fingerprint edits, type/trash changes and deletion', async () => {
    const {db, load} = fixture()
    const run = vi.fn(compute), isolated = createVisualDuplicateCache(run)
    const read = () => isolated.get(db, 'all', {}, load)
    expect(await read()).toHaveLength(1)
    for (const sql of [
      "UPDATE media SET visualHash = '0000000000000000' WHERE id = 2",
      "UPDATE media SET visualHash = 'ffffffffffffffff' WHERE id = 2",
      'UPDATE media SET mediaTypeId = 2 WHERE id = 2',
      'UPDATE media SET mediaTypeId = 1 WHERE id = 2',
      "UPDATE media SET deletedAt = 'now' WHERE id = 2",
      'UPDATE media SET deletedAt = NULL WHERE id = 2',
      'UPDATE media SET id = 20 WHERE id = 2',
      'DELETE FROM media WHERE id = 20',
      "INSERT INTO media(id, visualHash, mediaTypeId) VALUES (3, 'ffffffffffffffff', 1)",
    ]) {
      const before = load.mock.calls.length
      db.sqlite.exec(sql)
      await read()
      expect(load.mock.calls.length).toBe(before + 1)
    }
  })

  it('ignores unrelated edits and invalidates media type changes', async () => {
    const {db, load} = fixture(), run = vi.fn(compute), cache = createVisualDuplicateCache(run)
    await cache.get(db, 'all', {}, load)
    db.sqlite.exec("CREATE TABLE settings (value TEXT); INSERT INTO settings VALUES ('one')")
    // A schema change is deliberately conservative; ordinary setting writes must stay warm.
    await cache.get(db, 'all', {}, load)
    const calls = run.mock.calls.length
    db.sqlite.exec("UPDATE settings SET value = 'two'; UPDATE media SET visualHash = visualHash")
    await cache.get(db, 'all', {}, load)
    expect(run).toHaveBeenCalledTimes(calls)
    db.sqlite.exec("UPDATE mediaTypes SET type = 'image' WHERE id = 1")
    await cache.get(db, 'all', {}, load)
    expect(run).toHaveBeenCalledTimes(calls + 1)
  })

  it('observes commits from another SQLite connection', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-visual-cache-'))
    roots.push(root)
    const {db, load} = fixture(path.join(root, 'db.sqlite'))
    const other = new Database(db.path!)
    connections.push(other)
    const cache = createVisualDuplicateCache(vi.fn(compute))
    expect(await cache.get(db, 'all', {}, load)).toHaveLength(1)
    other.exec("UPDATE media SET visualHash = '0000000000000000' WHERE id = 2")
    expect(await cache.get(db, 'all', {}, load)).toEqual([])
  })

  it('does not retain transaction snapshots across rollback', async () => {
    const {db, load} = fixture(), run = vi.fn(compute), cache = createVisualDuplicateCache(run)
    await cache.get(db, 'all', {}, load)
    db.sqlite.exec("BEGIN; UPDATE media SET visualHash = '0000000000000000' WHERE id = 2")
    expect(await cache.get(db, 'all', {}, load)).toEqual([])
    db.sqlite.exec('ROLLBACK')
    expect(await cache.get(db, 'all', {}, load)).toHaveLength(1)
    expect(run).toHaveBeenCalledTimes(2)
  })

  it('reattaches revision triggers after a schema rebuild leaves the old table in place', async () => {
    const {db, load} = fixture(), cache = createVisualDuplicateCache(vi.fn(compute))
    expect(await cache.get(db, 'all', {}, load)).toHaveLength(1)
    db.sqlite.exec('ALTER TABLE media RENAME TO previous_media; CREATE TABLE media AS SELECT * FROM previous_media')
    expect(await cache.get(db, 'all', {}, load)).toHaveLength(1)
    db.sqlite.exec("UPDATE media SET visualHash = '0000000000000000' WHERE id = 2")
    expect(await cache.get(db, 'all', {}, load)).toEqual([])
  })

  it('can first search inside a transaction without retaining rolled-back TEMP state', async () => {
    const {db, load} = fixture(), cache = createVisualDuplicateCache(vi.fn(compute))
    db.sqlite.exec('BEGIN')
    expect(await cache.get(db, 'all', {}, load)).toHaveLength(1)
    db.sqlite.exec('ROLLBACK')
    expect(await cache.get(db, 'all', {}, load)).toHaveLength(1)
  })

  it('invalidates thumbnail and tile edits without relying on repository hooks', async () => {
    const {db, load} = fixture(), run = vi.fn(compute), cache = createVisualDuplicateCache(run)
    await cache.get(db, 'all', {}, load)
    db.sqlite.exec("UPDATE media SET visualHashThumbnail = '0000000000000000' WHERE id = 1")
    await cache.get(db, 'all', {}, load)
    db.sqlite.exec("UPDATE media SET visualHashTiles = '0000000000000000' WHERE id = 1")
    await cache.get(db, 'all', {}, load)
    expect(run).toHaveBeenCalledTimes(3)
  })

  it('rejects stale in-flight results after edits, explicit invalidation or connection replacement', async () => {
    for (const change of ['edit', 'clear', 'switch']) {
      const {db, load} = fixture()
      let release!: (value: ReturnType<typeof clusterVisualMatches>) => void
      const cache = createVisualDuplicateCache(() => new Promise(resolve => { release = resolve }))
      const pending = cache.get(db, 'all', {}, load)
      const rejected = expect(pending).rejects.toMatchObject({status: 409})
      if (change === 'edit') db.sqlite.exec('DELETE FROM media WHERE id = 2')
      if (change === 'clear') cache.clear()
      if (change === 'switch') db.sqlite = fixture().db.sqlite
      release([])
      await rejected
    }
  })

  it('limits concurrent scopes before launching more work', async () => {
    const {db, load} = fixture()
    let release!: (value: ReturnType<typeof clusterVisualMatches>) => void
    const run = vi.fn(() => new Promise<ReturnType<typeof clusterVisualMatches>>(resolve => { release = resolve }))
    const cache = createVisualDuplicateCache(run, {entries: 1, weight: 100})
    const pending = cache.get(db, 'a', {}, load)
    await expect(cache.get(db, 'b', {}, load)).rejects.toMatchObject({status: 503})
    expect(run).toHaveBeenCalledTimes(1)
    release([])
    await pending
  })

  it('cancels an obsolete computation when a new request sees changed fingerprints', async () => {
    const {db, load} = fixture()
    const run = vi.fn((_request: VisualDuplicateWorkerRequest, signal?: AbortSignal) => new Promise<ReturnType<typeof clusterVisualMatches>>((_resolve, reject) => {
      signal?.addEventListener('abort', () => reject(signal.reason), {once: true})
    }))
    const cache = createVisualDuplicateCache(run)
    const stale = cache.get(db, 'all', {}, load)
    const rejected = expect(stale).rejects.toMatchObject({status: 409})
    db.sqlite.exec("UPDATE media SET visualHash = '0000000000000000' WHERE id = 2")
    run.mockImplementationOnce(compute)
    expect(await cache.get(db, 'all', {}, load)).toEqual([])
    await rejected
    expect(run.mock.calls[0][1]?.aborted).toBe(true)
  })

  it('does not cache failures and evicts old or oversized results', async () => {
    const {db, load} = fixture(), run = vi.fn(compute)
    run.mockRejectedValueOnce(new Error('worker failed'))
    const cache = createVisualDuplicateCache(run, {entries: 1, weight: 100})
    await expect(cache.get(db, 'a', {}, load)).rejects.toThrow('worker failed')
    await cache.get(db, 'a', {}, load)
    await cache.get(db, 'b', {}, load)
    await cache.get(db, 'a', {}, load)
    expect(run).toHaveBeenCalledTimes(4)
    const tiny = createVisualDuplicateCache(run, {entries: 1, weight: 1})
    await tiny.get(db, 'a', {}, load)
    await tiny.get(db, 'a', {}, load)
    expect(run).toHaveBeenCalledTimes(6)
  })

  it('one cancelled subscriber does not cancel a shared search', async () => {
    const {db, load} = fixture()
    let release!: (value: ReturnType<typeof clusterVisualMatches>) => void
    let jobSignal: AbortSignal | undefined
    const cache = createVisualDuplicateCache((_request, signal) => {
      jobSignal = signal
      return new Promise(resolve => { release = resolve })
    })
    const controller = new AbortController()
    const first = cache.get(db, 'all', {}, load, controller.signal)
    const rejected = expect(first).rejects.toMatchObject({name: 'AbortError'})
    const second = cache.get(db, 'all', {}, load)
    controller.abort()
    await rejected
    expect(jobSignal?.aborted).toBe(false)
    release([])
    expect(await second).toEqual([])
  })
  it('aborts work once its last subscriber cancels and allows a fresh request', async () => {
    const {db, load} = fixture()
    const run = vi.fn((_request: VisualDuplicateWorkerRequest, signal?: AbortSignal) => new Promise<ReturnType<typeof clusterVisualMatches>>((_resolve, reject) => {
      signal?.addEventListener('abort', () => reject(signal.reason), {once: true})
    }))
    const cache = createVisualDuplicateCache(run)
    const controller = new AbortController()
    const pending = cache.get(db, 'all', {}, load, controller.signal)
    const rejected = expect(pending).rejects.toMatchObject({name: 'AbortError'})
    controller.abort()
    await rejected
    expect(run.mock.calls[0][1]?.aborted).toBe(true)
    run.mockImplementationOnce(compute)
    expect(await cache.get(db, 'all', {}, load)).toHaveLength(1)
  })

})
