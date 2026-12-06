// @vitest-environment node
import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {createSettingsRepository} from '../db/repositories/settings'
import {createAutomaticImageTagsBackground} from './automaticImageTagsBackground'
import {applyAutomaticImageTags} from './automaticImageTags'
import {canUseProFeature} from './proAccess'
import {getClipEmbeddingStatus, CLIP_EMBEDDING_INDEX_KEY} from './clipEmbeddingModel'
import {upsertClipEmbeddingForMedia} from './mediaClipEmbeddings'
import {withExclusiveLibraryOperation} from './libraryMaintenance'
import type {ApiDb} from '../types/db'

vi.mock('./automaticImageTags', async importOriginal => ({...await importOriginal<typeof import('./automaticImageTags')>(), applyAutomaticImageTags: vi.fn(async () => 0)}))
vi.mock('./proAccess', () => ({canUseProFeature: vi.fn(() => true)}))
vi.mock('./mediaClipEmbeddings', () => ({upsertClipEmbeddingForMedia: vi.fn(async () => null)}))
vi.mock('./clipEmbeddingModel', () => ({CLIP_EMBEDDING_INDEX_KEY: 'test', getClipEmbeddingStatus: vi.fn(() => ({status: 'not_downloaded'}))}))
vi.mock('./mediaCacheInvalidation', () => ({invalidateMediaDerivedCaches: vi.fn()}))
let fixture: TestDb, db: ApiDb
let workers: Array<ReturnType<typeof createAutomaticImageTagsBackground>>
const worker = () => { const w = createAutomaticImageTagsBackground(db); workers.push(w); return w }
const config = (enabled = true) => createSettingsRepository(db.drizzle).upsertByOption('automaticImageTags', JSON.stringify({enabled, metaIds: [5]}))
const add = (id: number, indexed = true) => {
  db.sqlite.prepare("INSERT INTO media(id,path,mediaTypeId,createdAt,updatedAt) VALUES(?,?,1,'now','now')").run(id, `/image${id}.jpg`)
  if (indexed) db.sqlite.prepare("INSERT INTO mediaClipEmbeddings(mediaId,embedding,dims,model,updatedAt) VALUES(?,x'0000803f',1,?,'now')").run(id, CLIP_EMBEDDING_INDEX_KEY)
}

beforeEach(() => {
  fixture = createTestDb('automatic-tags-worker')
  db = {...fixture, path: fixture.dbPath}
  workers = []
  db.sqlite.exec("INSERT INTO mediaTypes(id,type,createdAt,updatedAt) VALUES(1,'image','now','now')")
  config()
  vi.mocked(canUseProFeature).mockReturnValue(true)
  vi.mocked(getClipEmbeddingStatus).mockReturnValue({status: 'not_downloaded', model: 'test'})
})
afterEach(() => { workers.forEach(w => w.dispose()); closeTestDb(fixture); vi.clearAllMocks() })

it('processes bounded batches, resumes after restart and picks up new files', async () => {
  for (let id = 1; id <= 6; id++) add(id)
  const first = worker()
  await first.tick()
  expect(applyAutomaticImageTags).toHaveBeenCalledTimes(4)
  first.dispose()
  const second = worker()
  await second.tick()
  expect(applyAutomaticImageTags).toHaveBeenCalledTimes(6)
  await second.tick()
  expect(applyAutomaticImageTags).toHaveBeenCalledTimes(6)
  add(7)
  await second.tick()
  expect(applyAutomaticImageTags).toHaveBeenCalledTimes(7)
  expect(upsertClipEmbeddingForMedia).not.toHaveBeenCalled()
})
it('pauses without opt-in, after trial, during maintenance, and after disposal', async () => {
  add(1)
  const w = worker()
  config(false)
  await w.tick()
  config()
  vi.mocked(canUseProFeature).mockReturnValue(false)
  await w.tick()
  vi.mocked(canUseProFeature).mockReturnValue(true)
  await withExclusiveLibraryOperation('compact', () => w.tick())
  w.dispose()
  await w.tick()
  expect(applyAutomaticImageTags).not.toHaveBeenCalled()
})
it('continues past a failed file and retries it later', async () => {
  add(1); add(2)
  vi.mocked(applyAutomaticImageTags).mockRejectedValueOnce(new Error('bad vector'))
  const w = worker()
  await w.tick()
  expect(applyAutomaticImageTags).toHaveBeenCalledTimes(2)
  expect(db.sqlite.prepare('SELECT mediaId FROM automaticTagScans WHERE retryAfter = 0').all()).toEqual([{mediaId: 2}])
  await w.tick()
  expect(applyAutomaticImageTags).toHaveBeenCalledTimes(2)
  db.sqlite.exec('UPDATE automaticTagScans SET retryAfter = 0')
  await w.tick()
  expect(applyAutomaticImageTags).toHaveBeenCalledTimes(3)
})
it('revisits updated embeddings and manually changed example revisions', async () => {
  add(1)
  const w = worker()
  await w.tick()
  db.sqlite.exec("UPDATE mediaClipEmbeddings SET updatedAt = 'later' WHERE mediaId=1")
  await w.tick()
  expect(applyAutomaticImageTags).toHaveBeenCalledTimes(2)
  db.sqlite.exec("INSERT INTO changeHistory(operationId,source,occurredAt,entityType,entityId,field,beforeValue,afterValue) VALUES('manual','manual','now','media',1,'tag:5:10','false','true')")
  await w.tick()
  expect(applyAutomaticImageTags).toHaveBeenCalledTimes(3)
})
it('indexes only with an installed model and continues after missing previews', async () => {
  add(1, false); add(2, false)
  const w = worker()
  await w.tick()
  expect(upsertClipEmbeddingForMedia).not.toHaveBeenCalled()
  vi.mocked(getClipEmbeddingStatus).mockReturnValue({status: 'downloaded', model: 'test'})
  await w.tick()
  expect(upsertClipEmbeddingForMedia).toHaveBeenCalledTimes(2)
})
it('stops the remaining batch when the user disables automatic tagging', async () => {
  add(1); add(2)
  vi.mocked(applyAutomaticImageTags).mockImplementationOnce(async () => { config(false); return 0 })
  await worker().tick()
  expect(applyAutomaticImageTags).toHaveBeenCalledTimes(1)
})

it('does not let a batch of permanently broken vectors starve later files', async () => {
  for (let id = 1; id <= 5; id++) add(id)
  vi.mocked(applyAutomaticImageTags).mockImplementation(async (_db, id) => {
    if (id < 5) throw new Error('bad vector')
    return 0
  })
  const w = worker()
  await w.tick()
  await w.tick()
  expect(applyAutomaticImageTags).toHaveBeenCalledTimes(5)
  expect(db.sqlite.prepare('SELECT mediaId FROM automaticTagScans WHERE retryAfter = 0').all()).toEqual([{mediaId: 5}])
})
