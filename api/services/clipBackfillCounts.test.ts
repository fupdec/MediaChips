import fs from 'fs'
import os from 'os'
import path from 'path'
import Database from 'better-sqlite3'
import {ModuleKind, transpileModule} from 'typescript'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import type {ApiDb} from '../types/db'
import {queryAll} from '../db/utils/rawQuery'
import {createClipBackfillCounter, type ClipBackfillCounts} from './clipBackfillCounts'

const baseline: {computeClipEmbeddingBackfillStatus?: (db: ApiDb, model: string) => Promise<ClipBackfillCounts>} = {}
new Function('exports', 'require', transpileModule(fs.readFileSync(path.join(process.cwd(),
  'api/services/testFixtures/clipBackfillCounts.baseline.txt'), 'utf8'), {
  compilerOptions: {module: ModuleKind.CommonJS, esModuleInterop: true},
}).outputText)(baseline, (id: string) => id === 'fs' ? fs : id === 'path' ? path : {queryAll})

let fixture: TestDb, db: ApiDb, root: string
let counter: ReturnType<typeof createClipBackfillCounter>
const model = 'test-model'
const preview = (directory: string, name: number | string) => path.join(root, `media/${directory}`, `${name}.jpg`)
function media(id: number, type = 2) {
  db.sqlite.prepare("INSERT INTO media(id,path,mediaTypeId,createdAt,updatedAt) VALUES(?,?,?,'now','now')").run(id, `/${id}`, type)
}
function embedding(id: number, vectors = 1, dims = 3, key = model) {
  db.sqlite.prepare(`INSERT INTO mediaClipEmbeddings VALUES(?,?,?,?, 'now') ON CONFLICT(mediaId)
    DO UPDATE SET embedding=excluded.embedding,dims=excluded.dims,model=excluded.model`)
    .run(id, Buffer.alloc(Math.max(0, vectors * Math.max(dims, 1) * 4)), dims, key)
}
const fullReads = () => (db.sqlite.prepare as unknown as ReturnType<typeof vi.fn>).mock.calls
  .filter(([sql]) => String(sql).includes('SELECT m.id,mt.type,length(') && !String(sql).includes('AND m.id IN')).length
const parity = async () => expect(await counter.get(db, model)).toEqual(await baseline.computeClipEmbeddingBackfillStatus!(db, model))

beforeEach(() => {
  fixture = createTestDb('clip-status')
  root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-clip-status-'))
  for (const directory of ['videos/grids', 'videos/thumbs', 'images/thumbs']) fs.mkdirSync(path.join(root, 'media', directory), {recursive: true})
  db = {...fixture, path: root}
  db.sqlite.exec("INSERT INTO mediaTypes(id,type,createdAt,updatedAt) VALUES(1,'video','now','now'),(2,'image','now','now'),(3,'audio','now','now')")
  media(1)
  media(2)
  fs.writeFileSync(preview('images/thumbs', 1), '')
  fs.writeFileSync(preview('images/thumbs', 2), '')
  embedding(1)
  counter = createClipBackfillCounter()
  vi.spyOn(db.sqlite, 'prepare')
})
afterEach(() => {
  counter.clear()
  vi.restoreAllMocks()
  closeTestDb(fixture)
  fs.rmSync(root, {recursive: true, force: true})
})

describe('incremental AI index counts', () => {
  it('reads only the changed embedding row and does not enumerate unchanged preview folders', async () => {
    const listing = vi.spyOn(fs.promises, 'readdir')
    expect(await counter.get(db, model)).toEqual({total: 2, hashed: 1, pending: 1})
    expect(fullReads()).toBe(1)
    expect(listing).toHaveBeenCalledTimes(3)
    embedding(2)
    expect(await counter.get(db, model)).toEqual({total: 2, hashed: 2, pending: 0})
    expect(fullReads()).toBe(1)
    expect(listing).toHaveBeenCalledTimes(3)
    db.sqlite.exec('DELETE FROM mediaClipEmbeddings WHERE mediaId=1')
    await parity()
    embedding(2, 1, 3, 'old-model')
    await parity()
    embedding(2, 1, 0)
    await parity()
  })

  it('refreshes just a modified folder and tracks grid upgrades, removals and orphan previews', async () => {
    media(3, 1)
    embedding(3)
    fs.writeFileSync(preview('videos/thumbs', 3), '')
    await parity()
    const listing = vi.spyOn(fs.promises, 'readdir')
    fs.writeFileSync(preview('videos/grids', 3), '')
    expect(await counter.get(db, model)).toEqual({total: 3, hashed: 1, pending: 2})
    expect(listing).toHaveBeenCalledTimes(1)
    embedding(3, 9)
    await parity()
    fs.unlinkSync(preview('videos/grids', 3))
    await parity()
    fs.unlinkSync(preview('videos/thumbs', 3))
    await parity()
    fs.writeFileSync(preview('images/thumbs', 99), '')
    await parity()
    media(99)
    await parity()
    db.sqlite.exec('DELETE FROM media WHERE id=99')
    await parity()
  })

  it('retains legacy filename, wrong-folder and packed-vector counting rules', async () => {
    media(0)
    media(4, 1)
    media(5)
    fs.writeFileSync(preview('videos/thumbs', 0), '')
    fs.writeFileSync(path.join(root, 'media/images/thumbs/4.JPG'), '')
    fs.writeFileSync(preview('images/thumbs', '0005'), '')
    await parity()
    fs.writeFileSync(preview('images/thumbs', 5), '')
    await parity()
    embedding(5, 1, -3)
    await parity()
    fs.unlinkSync(preview('images/thumbs', 5))
    await parity()
  })

  it('tracks pending media/type changes and implicit REPLACE deletions without rescanning directories', async () => {
    media(3)
    fs.writeFileSync(preview('images/thumbs', 3), '')
    await parity()
    const listing = vi.spyOn(fs.promises, 'readdir')
    db.sqlite.exec('UPDATE media SET mediaTypeId=3 WHERE id=2')
    await counter.get(db, model)
    expect(listing).not.toHaveBeenCalled()
    db.sqlite.exec("INSERT OR REPLACE INTO media(id,path,mediaTypeId,createdAt,updatedAt) VALUES(4,'/3',2,'now','now')")
    await parity()
    db.sqlite.exec("UPDATE mediaTypes SET type='audio' WHERE id=2")
    await parity()
    db.sqlite.exec("UPDATE mediaTypes SET type='image' WHERE id=2")
    await parity()
  })

  it('does not retain counts from a rolled-back transaction or consume its journal', async () => {
    await counter.get(db, model)
    db.sqlite.exec('BEGIN')
    try {
      embedding(2)
      await parity()
    } finally { db.sqlite.exec('ROLLBACK') }
    expect(await counter.get(db, model)).toEqual({total: 2, hashed: 1, pending: 1})
    db.sqlite.exec('BEGIN')
    embedding(2)
    db.sqlite.exec('COMMIT')
    expect(await counter.get(db, model)).toEqual({total: 2, hashed: 2, pending: 0})
  })

  it('reconciles external writers, schema changes and missing TEMP triggers', async () => {
    const version = db.sqlite.pragma('schema_version', {simple: true})
    await counter.get(db, model)
    expect(db.sqlite.pragma('schema_version', {simple: true})).toBe(version)
    const external = new Database(fixture.dbPath)
    try { external.exec('DELETE FROM mediaClipEmbeddings') } finally { external.close() }
    await parity()
    db.sqlite.exec('CREATE INDEX clip_status_test_index ON media(mediaTypeId)')
    await parity()
    db.sqlite.exec('DROP TRIGGER temp.mc_clip_status_embedding_insert')
    embedding(2)
    await parity()
  })

  it('isolates path/model changes, explicit refresh and periodic full reconciliation', async () => {
    let now = 0
    counter = createClipBackfillCounter({now: () => now, reconcileMs: 100})
    await counter.get(db, model)
    expect(fullReads()).toBe(1)
    await counter.get(db, model)
    expect(fullReads()).toBe(1)
    now = 101
    await counter.get(db, model)
    expect(fullReads()).toBe(2)
    await counter.get(db, model, {fresh: true})
    expect(fullReads()).toBe(3)
    expect(await counter.get(db, 'other-model')).toEqual({total: 2, hashed: 0, pending: 2})
    expect(await counter.get({...db, path: path.join(root, 'absent')}, model)).toEqual({total: 0, hashed: 0, pending: 0})
  })

  it('serializes concurrent reads and detects invalidation of queued work', async () => {
    expect(await Promise.all(Array.from({length: 5}, () => counter.get(db, model))))
      .toEqual(Array(5).fill({total: 2, hashed: 1, pending: 1}))
    expect(fullReads()).toBe(1)
    const pending = counter.get(db, model)
    counter.clear()
    await expect(pending).rejects.toMatchObject({status: 409})
    await parity()
  })

  it('keeps independent consumers correct after journal entries are acknowledged', async () => {
    const other = createClipBackfillCounter()
    await counter.get(db, model)
    await other.get(db, model)
    embedding(2)
    await counter.get(db, model)
    expect(await other.get(db, model)).toEqual({total: 2, hashed: 2, pending: 0})
    await parity()
  })

  it('captures writes during asynchronous scans and recovers after a failed directory read', async () => {
    const read = fs.promises.readdir
    vi.spyOn(fs.promises, 'readdir').mockImplementationOnce((async (...args: unknown[]) => {
      embedding(2)
      return Reflect.apply(read, fs.promises, args)
    }) as typeof fs.promises.readdir)
    expect(await counter.get(db, model)).toEqual({total: 2, hashed: 2, pending: 0})
    vi.restoreAllMocks()
    vi.spyOn(fs.promises, 'readdir').mockRejectedValueOnce(Object.assign(new Error('denied'), {code: 'EACCES'}))
    await expect(counter.get(db, model, {fresh: true})).rejects.toThrow('denied')
    db.sqlite.exec('DELETE FROM mediaClipEmbeddings WHERE mediaId=2')
    await parity()
  })

  it('retries an inventory that changes while it is being scanned', async () => {
    media(3, 1)
    embedding(3)
    fs.writeFileSync(preview('videos/thumbs', 3), '')
    const read = fs.promises.readdir
    vi.spyOn(fs.promises, 'readdir').mockImplementationOnce((async (...args: unknown[]) => {
      const names = await Reflect.apply(read, fs.promises, args)
      fs.writeFileSync(preview('videos/grids', 3), '')
      return names
    }) as typeof fs.promises.readdir)
    expect(await counter.get(db, model)).toEqual({total: 3, hashed: 1, pending: 2})
    await parity()
  })

  it('moves embeddings between IDs and ignores unrelated annotation/trash edits', async () => {
    await counter.get(db, model)
    db.sqlite.exec('UPDATE mediaClipEmbeddings SET mediaId=2 WHERE mediaId=1')
    await parity()
    const listing = vi.spyOn(fs.promises, 'readdir')
    const reads = fullReads()
    db.sqlite.exec("UPDATE media SET name='edited',deletedAt='now' WHERE id=1")
    expect(await counter.get(db, model)).toEqual({total: 2, hashed: 1, pending: 1})
    expect(fullReads()).toBe(reads)
    expect(listing).not.toHaveBeenCalled()
  })
})
