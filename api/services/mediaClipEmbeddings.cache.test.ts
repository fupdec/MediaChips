// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {packFloat32Embedding, l2Normalize} from './clipEmbeddingMath'
import type {ApiDb} from '../types/db'
import {CLIP_EMBEDDING_INDEX_KEY, findSimilarByClip, getClipEmbeddingBackfillStatus, upsertClipEmbeddingForMedia} from './mediaClipEmbeddings'

const vectors = vi.hoisted(() => new Map<string, number[]>())
vi.mock('./clipEmbeddingModel', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./clipEmbeddingModel')>()
  return {
    ...actual,
    embedClipImageFile: vi.fn(async (_db: unknown, file: string) => new Float32Array(vectors.get(path.basename(file)) ?? [])),
    getClipEmbeddingStatus: vi.fn(() => ({status: 'loaded', model: 'test-model'})),
  }
})


let fixture: TestDb, db: ApiDb, folder: string
const fullLoads = () => (db.sqlite.prepare as unknown as ReturnType<typeof vi.fn>).mock.calls
  .filter(([sql]) => /FROM mediaClipEmbeddings e\s+INNER JOIN media m/.test(String(sql))).length
const addImage = (id: number, vector: number[] | null) => {
  db.sqlite.prepare("INSERT INTO media(id,path,name,mediaTypeId,createdAt,updatedAt) VALUES(?,?,?,1,'now','now')").run(id, `/${id}.jpg`, `m${id}`)
  fs.writeFileSync(path.join(folder, 'media/images/thumbs', `${id}.jpg`), 'jpg')
  vectors.set(`${id}.jpg`, l2Normalize(vector ?? [0, 0, 1]))
  if (vector) {
    db.sqlite.prepare("INSERT INTO mediaClipEmbeddings(mediaId,embedding,dims,model,updatedAt) VALUES(?,?,3,?,'now')")
      .run(id, packFloat32Embedding(l2Normalize(vector)), CLIP_EMBEDDING_INDEX_KEY)
  }
}

beforeEach(() => {
  fixture = createTestDb('clip-cache')
  folder = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-clip-cache-'))
  fs.mkdirSync(path.join(folder, 'media/images/thumbs'), {recursive: true})
  db = {...fixture, path: folder}
  db.sqlite.exec("INSERT INTO mediaTypes(id,type,createdAt,updatedAt) VALUES(1,'image','now','now')")
  addImage(1, [1, 0, 0])
  addImage(2, [0.9, 0.1, 0])
  addImage(3, [0, 1, 0])
  vi.spyOn(db.sqlite, 'prepare')
})
afterEach(() => {
  vi.restoreAllMocks()
  closeTestDb(fixture)
  fs.rmSync(folder, {recursive: true, force: true})
})

describe('CLIP vector cache', () => {
  it('takes a newly written vector in place instead of reloading every vector', async () => {
    expect((await findSimilarByClip(db, 1, {limit: 5, encodeSeedIfMissing: false})).ids).toEqual([1, 2, 3])
    expect(fullLoads()).toBe(1)

    addImage(4, null)
    vectors.set('4.jpg', l2Normalize([1, 0.01, 0]))
    await upsertClipEmbeddingForMedia(db, 4)
    vectors.set('3.jpg', l2Normalize([1, 0.02, 0]))
    await upsertClipEmbeddingForMedia(db, 3)

    expect((await findSimilarByClip(db, 1, {limit: 5, encodeSeedIfMissing: false})).ids).toEqual([1, 4, 3, 2])
    expect(fullLoads()).toBe(1)
  })

  it('reloads when rows disappear behind its back', async () => {
    await findSimilarByClip(db, 1, {limit: 5, encodeSeedIfMissing: false})
    db.sqlite.exec('DELETE FROM mediaClipEmbeddings WHERE mediaId = 2')
    expect((await findSimilarByClip(db, 1, {limit: 5, encodeSeedIfMissing: false})).ids).toEqual([1, 3])
    expect(fullLoads()).toBe(2)
  })
})

describe('CLIP backfill status', () => {
  it('reuses the count until an embedding is written', async () => {
    addImage(4, null)
    expect(await getClipEmbeddingBackfillStatus(db)).toMatchObject({total: 4, hashed: 3, pending: 1, modelStatus: 'loaded'})
    addImage(5, null)
    expect(await getClipEmbeddingBackfillStatus(db)).toMatchObject({total: 4, pending: 1})
    expect(await getClipEmbeddingBackfillStatus(db, {fresh: true})).toMatchObject({total: 5, pending: 2})
    await upsertClipEmbeddingForMedia(db, 4)
    expect(await getClipEmbeddingBackfillStatus(db)).toMatchObject({total: 5, hashed: 4, pending: 1})
  })
})
