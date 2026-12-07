/** @vitest-environment node */
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import Database from 'better-sqlite3'
import fs from 'node:fs'
import path from 'node:path'
import {createClipWorkerFixture} from '../db/testUtils/clipWorkerFixture'
import type {ApiDb} from '../types/db'
import {createClipSearchWorker} from './clipSearchWorkerRunner'
import {packFloat32Embeddings, rankByMaxCosineSimilarityHits, rankByMaxPairwiseCosineSimilarityHits, unpackFloat32Embeddings} from './clipEmbeddingMath'
import {getActiveConnection, getSqliteProxy, setActiveConnection, closeActiveConnection} from '../db/connectionHolder'

let fixture: ReturnType<typeof createClipWorkerFixture>
let db: ApiDb
let worker: ReturnType<typeof createClipSearchWorker>
const others: Database.Database[] = []
const model = 'test-model'
const text = {kind: 'text' as const, query: [1, 0], limit: 3}
function put(id: number, embeddings: number[][], type = 1) {
  db.sqlite.prepare('INSERT OR REPLACE INTO media VALUES (?, ?)').run(id, type)
  db.sqlite.prepare('INSERT OR REPLACE INTO mediaClipEmbeddings VALUES (?, ?, 2, ?, ?)').run(id, packFloat32Embeddings(embeddings), model, 'now')
}
function candidates() {
  return (db.sqlite.prepare('SELECT e.mediaId AS id, e.embedding, e.dims FROM mediaClipEmbeddings e JOIN media m ON m.id = e.mediaId WHERE e.model = ?').all(model) as {id: number; embedding: Buffer; dims: number}[])
    .map(row => ({id: row.id, embeddings: unpackFloat32Embeddings(row.embedding, row.dims)}))
}
beforeEach(() => {
  fixture = createClipWorkerFixture()
  const sqlite = new Database(path.join(fixture.root, 'db.sqlite'))
  sqlite.pragma('journal_mode = WAL')
  sqlite.exec(`CREATE TABLE media (id INTEGER PRIMARY KEY, mediaTypeId INTEGER);
    CREATE TABLE mediaClipEmbeddings (mediaId INTEGER PRIMARY KEY, embedding BLOB, dims INTEGER, model TEXT, updatedAt TEXT)`)
  db = {sqlite, path: fixture.root} as ApiDb
  put(1, [[1, 0]])
  put(2, [[0.8, 0.2]])
  put(3, [[0, 1]], 2)
  put(4, Array.from({length: 9}, (_, i) => i === 3 ? [1, 0] : [0, 1]))
  worker = createClipSearchWorker({scriptPath: fixture.scriptPath})
})
afterEach(async () => {
  await worker.terminate()
  for (const connection of others.splice(0)) if (connection.open) connection.close()
  if (db.sqlite.open) db.sqlite.close()
  fixture.dispose()
})

describe('resident CLIP search worker', () => {
  it('preserves text and pairwise scores, tile ties and filters without rereading warm vectors', async () => {
    const first = await worker.run(db, model, text)
    expect(first.hits.map(({tileCount: _tileCount, ...hit}) => hit)).toEqual(rankByMaxCosineSimilarityHits(text.query, candidates(), 3))
    expect(first.hits.find(hit => hit.id === 4)?.tileIndex).toBe(3)
    expect(first.diagnostics).toEqual({fullLoads: 1, deltaLoads: 0, rowsRead: 4})
    const second = await worker.run(db, model, {kind: 'pairwise', seed: [[1, 0], [0, 1]], excludeId: 1, limit: 2})
    expect(second.hits).toEqual(rankByMaxPairwiseCosineSimilarityHits([[1, 0], [0, 1]], candidates().filter(row => row.id !== 1), 2))
    expect(second.diagnostics).toEqual(first.diagnostics)
    expect((await worker.run(db, model, {...text, mediaTypeId: 2})).hits.map(hit => hit.id)).toEqual([3])
  })

  it('applies a same-row vector update as a delta and observes insert/delete/type/model changes', async () => {
    await worker.run(db, model, text)
    db.sqlite.prepare('UPDATE mediaClipEmbeddings SET embedding = ? WHERE mediaId = 2').run(packFloat32Embeddings([[1, 0]]))
    const changed = await worker.run(db, model, text)
    expect(changed.hits.map(hit => hit.id)).toEqual([1, 2, 4])
    expect(changed.diagnostics).toEqual({fullLoads: 1, deltaLoads: 1, rowsRead: 5})
    put(5, [[1, 0]], 2)
    expect((await worker.run(db, model, {...text, mediaTypeId: 2})).hits.map(hit => hit.id)).toEqual([5, 3])
    db.sqlite.exec('DELETE FROM media WHERE id = 5; UPDATE media SET mediaTypeId = 2 WHERE id = 2')
    expect((await worker.run(db, model, {...text, mediaTypeId: 2})).hits.map(hit => hit.id)).toEqual([2, 3])
    db.sqlite.exec("UPDATE mediaClipEmbeddings SET model = 'other' WHERE mediaId = 2")
    expect((await worker.run(db, model, {...text, mediaTypeId: 2})).hits.map(hit => hit.id)).toEqual([3])
    expect((await worker.run(db, 'other', text)).hits.map(hit => hit.id)).toEqual([2])
  })

  it('keeps the matrix warm while importing media without embeddings', async () => {
    const first = await worker.run(db, model, text)
    db.sqlite.exec('INSERT INTO media VALUES(8,1); UPDATE media SET mediaTypeId = 2 WHERE id = 8; DELETE FROM media WHERE id = 8')
    expect((await worker.run(db, model, text)).diagnostics).toEqual(first.diagnostics)
  })

  it('reloads after an external same-count edit and schema rebuild', async () => {
    await worker.run(db, model, text)
    const external = new Database(db.sqlite.name)
    others.push(external)
    external.prepare('UPDATE mediaClipEmbeddings SET embedding = ? WHERE mediaId = 2').run(packFloat32Embeddings([[1, 0]]))
    expect((await worker.run(db, model, text)).diagnostics.fullLoads).toBe(2)
    db.sqlite.exec('ALTER TABLE media RENAME TO previous_media; CREATE TABLE media AS SELECT * FROM previous_media')
    expect((await worker.run(db, model, text)).diagnostics.fullLoads).toBe(3)
    db.sqlite.exec('UPDATE media SET mediaTypeId = 2 WHERE id = 2')
    expect((await worker.run(db, model, {...text, mediaTypeId: 2})).hits[0].id).toBe(2)
  })

  it('keeps libraries isolated behind the stable SQLite proxy', async () => {
    const previous = getActiveConnection()
    const second = new Database(path.join(fixture.root, 'second.sqlite'))
    others.push(second)
    second.exec("CREATE TABLE media AS SELECT 9 AS id, 1 AS mediaTypeId; CREATE TABLE mediaClipEmbeddings(mediaId INTEGER PRIMARY KEY, embedding BLOB, dims INTEGER, model TEXT, updatedAt TEXT)")
    second.prepare('INSERT INTO mediaClipEmbeddings VALUES (9, ?, 2, ?, ?)').run(packFloat32Embeddings([[1, 0]]), model, 'now')
    const proxy = {...db, sqlite: getSqliteProxy()}
    try {
      setActiveConnection({sqlite: db.sqlite, drizzle: db.drizzle})
      expect((await worker.run(proxy, model, text)).hits[0].id).toBe(1)
      setActiveConnection({sqlite: second, drizzle: db.drizzle})
      expect((await worker.run(proxy, model, text)).hits.map(hit => hit.id)).toEqual([9])
    } finally {
      if (previous) setActiveConnection(previous)
      else closeActiveConnection()
    }
  })

  it('removes vectors implicitly deleted by REPLACE on a unique media path', async () => {
    db.sqlite.exec("ALTER TABLE media ADD COLUMN path TEXT; CREATE UNIQUE INDEX media_path ON media(path); UPDATE media SET path = '/one' WHERE id = 1")
    await worker.run(db, model, text)
    db.sqlite.exec("INSERT OR REPLACE INTO media(id,mediaTypeId,path) VALUES(9,1,'/one')")
    expect((await worker.run(db, model, text)).hits.map(hit => hit.id)).not.toContain(1)
    db.sqlite.exec("UPDATE media SET path = '/two' WHERE id = 2; UPDATE media SET path = '/four' WHERE id = 4")
    await worker.run(db, model, text)
    db.sqlite.exec("UPDATE OR REPLACE media SET path = '/two' WHERE id = 4")
    expect((await worker.run(db, model, text)).hits.map(hit => hit.id)).not.toContain(2)
  })

  it('rejects transaction-local snapshots and recovers after rollback', async () => {
    db.sqlite.exec('BEGIN')
    await expect(worker.run(db, model, text)).rejects.toMatchObject({status: 409})
    db.sqlite.exec('ROLLBACK')
    expect((await worker.run(db, model, text)).indexedCount).toBe(4)
  })

  it('bounds and cancels queued work, awaits active cancellation, and reloads after restart', async () => {
    await worker.terminate()
    worker = createClipSearchWorker({scriptPath: fixture.scriptPath, maxPending: 1})
    const active = new AbortController(), queued = new AbortController()
    const first = worker.run(db, model, text, active.signal)
    const second = worker.run(db, model, text, queued.signal)
    const a = expect(first).rejects.toMatchObject({name: 'AbortError'})
    const b = expect(second).rejects.toMatchObject({name: 'AbortError'})
    await expect(worker.run(db, model, text)).rejects.toMatchObject({status: 503})
    queued.abort()
    active.abort()
    await Promise.all([a, b])
    expect((await worker.run(db, model, text)).hits[0].id).toBe(1)
  })

  it('rejects in-flight results after a revision change and rebuilds before the next query', async () => {
    const pending = worker.run(db, model, text)
    const rejected = expect(pending).rejects.toMatchObject({status: 409})
    db.sqlite.prepare('UPDATE mediaClipEmbeddings SET embedding = ? WHERE mediaId = 2').run(packFloat32Embeddings([[1, 0]]))
    await rejected
    expect((await worker.run(db, model, text)).hits.map(hit => hit.id)).toEqual([1, 2, 4])
  })

  it('times out stuck work and rebuilds after recovery', async () => {
    await worker.terminate()
    const file = path.join(fixture.root, 'stuck.js')
    fs.writeFileSync(file, "require('node:worker_threads').parentPort.on('message', () => {})")
    worker = createClipSearchWorker({scriptPath: file, timeoutMs: 1000})
    await expect(worker.run(db, model, text)).rejects.toThrow('timed out')
    fs.writeFileSync(file, fs.readFileSync(fixture.scriptPath, 'utf8').replace('../services/clipEmbeddingMath', './services/clipEmbeddingMath'))
    expect((await worker.run(db, model, text)).indexedCount).toBe(4)
  })

  it('expires idle vectors and tracking, then rebuilds lazily', async () => {
    await worker.terminate()
    worker = createClipSearchWorker({scriptPath: fixture.scriptPath, idleMs: 10})
    await worker.run(db, model, text)
    await new Promise(resolve => setTimeout(resolve, 50))
    expect(db.sqlite.prepare("SELECT name FROM sqlite_temp_master WHERE name = 'mc_clip_changes'").get()).toBeUndefined()
    expect((await worker.run(db, model, text)).diagnostics).toEqual({fullLoads: 1, deltaLoads: 0, rowsRead: 4})
  })

  it('rejects worker failures and can reload instead of falling back to main-thread ranking', async () => {
    await worker.terminate()
    const file = path.join(fixture.root, 'exit.js')
    fs.writeFileSync(file, 'process.exit(0)')
    worker = createClipSearchWorker({scriptPath: file})
    await expect(worker.run(db, model, text)).rejects.toThrow('exited (0)')
    fs.copyFileSync(fixture.scriptPath, file)
    fs.writeFileSync(file, fs.readFileSync(file, 'utf8').replace('../services/clipEmbeddingMath', './services/clipEmbeddingMath'))
    expect((await worker.run(db, model, text)).indexedCount).toBe(4)
  })
})
