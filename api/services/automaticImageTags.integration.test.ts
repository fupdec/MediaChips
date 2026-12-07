// @vitest-environment node
import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {installChangeHistory} from '../db/changeHistory'
import {createSettingsRepository} from '../db/repositories/settings'
import {packFloat32Embedding, l2Normalize} from './clipEmbeddingMath'
import {CLIP_EMBEDDING_INDEX_KEY} from './clipEmbeddingModel'
import {createAutomaticImageTagsBackground} from './automaticImageTagsBackground'
import {configureProAccess} from './proAccess'
import type {ApiDb} from '../types/db'
import {createClipWorkerFixture} from '../db/testUtils/clipWorkerFixture'
import {createClipSearchWorker} from './clipSearchWorkerRunner'

const clip = vi.hoisted(() => ({worker: undefined as ReturnType<typeof import('./clipSearchWorkerRunner').createClipSearchWorker> | undefined}))
vi.mock('./clipSearchWorkerRunner', async importOriginal => ({
  ...await importOriginal<typeof import('./clipSearchWorkerRunner')>(),
  searchClipIndex: (...args: Parameters<typeof import('./clipSearchWorkerRunner').searchClipIndex>) => clip.worker!.run(...args),
}))
let workerFixture: ReturnType<typeof createClipWorkerFixture>

let fixture: TestDb, db: ApiDb
beforeEach(() => {
  workerFixture = createClipWorkerFixture()
  clip.worker = createClipSearchWorker({scriptPath: workerFixture.scriptPath})
  fixture = createTestDb('automatic-tags-integration')
  db = {...fixture, path: fixture.dbPath}
  installChangeHistory(db.sqlite)
  configureProAccess(() => ({registered: true, settled: true, grandfathered: false}))
  createSettingsRepository(db.drizzle).upsertByOption('automaticImageTags', '{"enabled":true,"metaIds":[5]}')
  db.sqlite.exec(`INSERT INTO mediaTypes(id,type,createdAt,updatedAt) VALUES(1,'image','now','now');
    INSERT INTO meta(id,type,name,createdAt,updatedAt) VALUES(5,'array','Content','now','now');
    INSERT INTO tags(id,name,metaId,createdAt,updatedAt) VALUES(10,'Forest',5,'now','now');`)
  const names = ['Seed', 'Pine', 'Birch', 'Cedar', 'Other']
  for (let id = 1; id <= names.length; id++) {
    db.sqlite.prepare("INSERT INTO media(id,path,name,mediaTypeId,createdAt,updatedAt) VALUES(?,?,?,1,'now','now')").run(id, `/${names[id - 1]}.jpg`, names[id - 1])
    const vector = id === 5 ? [0, 1, 0] : [1, id * 0.01, 0]
    db.sqlite.prepare("INSERT INTO mediaClipEmbeddings(mediaId,embedding,dims,model,updatedAt) VALUES(?,?,3,?,'now')").run(id, packFloat32Embedding(l2Normalize(vector)), CLIP_EMBEDDING_INDEX_KEY)
  }
  db.sqlite.exec('INSERT INTO tagsInMedia VALUES(2,10,5),(3,10,5),(4,10,5)')
})
afterEach(async () => {
  await clip.worker?.terminate()
  workerFixture.dispose()
  closeTestDb(fixture)
  configureProAccess(() => ({registered: false, settled: false, grandfathered: false}))
})

it('runs the real vector search in the background, applies the agreed tag and leaves unrelated images alone', async () => {
  const worker = createAutomaticImageTagsBackground(db)
  try {
    await worker.tick()
    await worker.tick()
    expect(db.sqlite.prepare('SELECT tagId FROM tagsInMedia WHERE mediaId=1').all()).toEqual([{tagId: 10}])
    expect(db.sqlite.prepare('SELECT tagId FROM tagsInMedia WHERE mediaId=5').all()).toEqual([])
    expect(db.sqlite.prepare('SELECT COUNT(*) AS n FROM automaticTagScans').get()).toEqual({n: 5})
    expect(db.sqlite.prepare('SELECT source FROM changeHistory WHERE entityId=1 AND field LIKE \'tag:%\'').all()).toEqual([{source: 'automatic:image-tags'}])
  } finally { worker.dispose() }
})
