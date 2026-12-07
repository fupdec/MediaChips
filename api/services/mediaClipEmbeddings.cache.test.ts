// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {packFloat32Embedding, packFloat32Embeddings, l2Normalize} from './clipEmbeddingMath'
import type {ApiDb} from '../types/db'
import {createClipWorkerFixture} from '../db/testUtils/clipWorkerFixture'
import {createClipSearchWorker} from './clipSearchWorkerRunner'
import type {ClipSearchResult} from '../types/clipSearchWorker'
import {CLIP_EMBEDDING_INDEX_KEY, semanticSearchMedia, findSimilarByClip, getClipEmbeddingBackfillStatus, upsertClipEmbeddingForMedia} from './mediaClipEmbeddings'

const state = vi.hoisted(() => ({worker: undefined as ReturnType<typeof import('./clipSearchWorkerRunner').createClipSearchWorker> | undefined, responses: [] as import('../types/clipSearchWorker').ClipSearchResult[]}))
vi.mock('./clipSearchWorkerRunner', async importOriginal => ({
  ...await importOriginal<typeof import('./clipSearchWorkerRunner')>(),
  searchClipIndex: async (...args: Parameters<typeof import('./clipSearchWorkerRunner').searchClipIndex>) => {
    const result = await state.worker!.run(...args)
    state.responses.push(result)
    return result
  },
}))
vi.mock('./semanticQueryTranslate', () => ({translateQueryToEnglish: async (_db: unknown, text: string) => ({query: text, originalQuery: text, translated: false, sourceLang: null})}))
const vectors = vi.hoisted(() => new Map<string, number[]>())
vi.mock('./clipEmbeddingModel', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./clipEmbeddingModel')>()
  return {
    ...actual,
    embedClipText: vi.fn(async () => [1, 0, 0]),
    embedClipImageFile: vi.fn(async (_db: unknown, file: string) => new Float32Array(vectors.get(path.basename(file)) ?? [])),
    getClipEmbeddingStatus: vi.fn(() => ({status: 'loaded', model: 'test-model'})),
  }
})


let fixture: TestDb, db: ApiDb, folder: string
let workerFixture: ReturnType<typeof createClipWorkerFixture>
const diagnostics = (): ClipSearchResult['diagnostics'] => state.responses[state.responses.length - 1].diagnostics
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
  workerFixture = createClipWorkerFixture()
  state.worker = createClipSearchWorker({scriptPath: workerFixture.scriptPath})
  state.responses = []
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
afterEach(async () => {
  await state.worker?.terminate()
  workerFixture.dispose()
  vi.restoreAllMocks()
  closeTestDb(fixture)
  fs.rmSync(folder, {recursive: true, force: true})
})

describe('CLIP vector cache', () => {
  it('takes a newly written vector in place instead of reloading every vector', async () => {
    expect((await findSimilarByClip(db, 1, {limit: 5, encodeSeedIfMissing: false})).ids).toEqual([1, 2, 3])
    expect(fullLoads()).toBe(0)

    addImage(4, null)
    vectors.set('4.jpg', l2Normalize([1, 0.01, 0]))
    await upsertClipEmbeddingForMedia(db, 4)
    vectors.set('3.jpg', l2Normalize([1, 0.02, 0]))
    await upsertClipEmbeddingForMedia(db, 3)

    expect((await findSimilarByClip(db, 1, {limit: 5, encodeSeedIfMissing: false})).ids).toEqual([1, 4, 3, 2])
    expect(fullLoads()).toBe(0)
    expect(diagnostics()).toEqual({fullLoads: 1, deltaLoads: 1, rowsRead: 5})
  })

  it('removes deleted vectors with a delta', async () => {
    await findSimilarByClip(db, 1, {limit: 5, encodeSeedIfMissing: false})
    db.sqlite.exec('DELETE FROM mediaClipEmbeddings WHERE mediaId = 2')
    expect((await findSimilarByClip(db, 1, {limit: 5, encodeSeedIfMissing: false})).ids).toEqual([1, 3])
    expect(fullLoads()).toBe(0)
    expect(diagnostics()).toEqual({fullLoads: 1, deltaLoads: 1, rowsRead: 3})
  })
})

describe('CLIP backfill status', () => {
  it('updates counts for pending media and embedding writes without waiting for expiry', async () => {
    addImage(4, null)
    expect(await getClipEmbeddingBackfillStatus(db)).toMatchObject({total: 4, hashed: 3, pending: 1, modelStatus: 'loaded'})
    addImage(5, null)
    expect(await getClipEmbeddingBackfillStatus(db)).toMatchObject({total: 5, pending: 2})
    expect(await getClipEmbeddingBackfillStatus(db, {fresh: true})).toMatchObject({total: 5, pending: 2})
    await upsertClipEmbeddingForMedia(db, 4)
    expect(await getClipEmbeddingBackfillStatus(db)).toMatchObject({total: 5, hashed: 4, pending: 1})
  })
})


describe('semantic search through the resident index', () => {
  it('preserves ID order, indexed counts and winning tile seek metadata', async () => {
    db.sqlite.exec("INSERT INTO mediaTypes(id,type,createdAt,updatedAt) VALUES(2,'video','now','now'); INSERT INTO media(id,path,mediaTypeId,createdAt,updatedAt) VALUES(4,'/4.mp4',2,'now','now'); INSERT INTO videoMetadata(mediaId,duration) VALUES(4,90)")
    db.sqlite.prepare("INSERT INTO mediaClipEmbeddings VALUES(?,?,3,?,'now')").run(4,
      packFloat32Embeddings(Array.from({length: 9}, (_, i) => i === 5 ? [1, 0, 0] : [0, 1, 0])), CLIP_EMBEDDING_INDEX_KEY)
    const result = await semanticSearchMedia(db, {query: 'test', limit: 3})
    expect(result.error).toBeUndefined()
    expect(result.ids).toEqual([1, 4, 2])
    expect(result.indexedCount).toBe(4)
    expect(result.hits[0]).toEqual({id: 1, tileIndex: null, time: null})
    expect(result.hits[1]).toMatchObject({id: 4, tileIndex: 5})
    expect(result.hits[1].time).toBeGreaterThan(0)
    expect((await semanticSearchMedia(db, {query: 'test', mediaTypeId: 1, limit: 3})).ids).toEqual([1, 2, 3])
    expect(diagnostics().fullLoads).toBe(1)
    expect(fullLoads()).toBe(0)
  })
})
