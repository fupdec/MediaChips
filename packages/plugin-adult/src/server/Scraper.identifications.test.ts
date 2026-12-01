/**
 * @vitest-environment node
 */
import {describe, expect, it} from 'vitest'
import type {ApiDb} from '../../../../api/types/db'
import type {ApiRequest, ApiResponse} from '../../../../api/types/http'
import {closeTestDb, createTestDb} from '../../../../api/db/testUtils/createTestDb'
import {createSceneIdentificationsRepository} from '../../../../api/db/repositories/sceneIdentifications'
import createScraperController from './Scraper.controller'

function setup() {
  const handle = createTestDb('scraper-identifications')
  handle.sqlite.exec(`
    INSERT INTO media (id, path, mediaTypeId, createdAt, updatedAt) VALUES
      (1, '/a.mp4', 10, '2024', '2024'),
      (2, '/b.mp4', 10, '2024', '2024'),
      (3, '/c.mp4', 10, '2024', '2024');
  `)
  const db = {drizzle: handle.drizzle, sqlite: handle.sqlite} as unknown as ApiDb
  return {...handle, db, controller: createScraperController(db), repo: createSceneIdentificationsRepository(handle.drizzle)}
}

function call(handler: (req: ApiRequest, res: ApiResponse) => unknown, req: Partial<ApiRequest>) {
  const out: {status?: number; body?: unknown} = {}
  const res = {
    status(code: number) {
      out.status = code
      return res
    },
    send(body: unknown) {
      out.body = body
      return res
    },
  }
  return Promise.resolve(handler(req as ApiRequest, res as unknown as ApiResponse)).then(() => out)
}

describe('scene identification endpoints', () => {
  it('records outcomes, drops the scene of a miss and ignores unknown media', async () => {
    const {controller, repo, sqlite, dbPath} = setup()
    const out = await call(controller.recordIdentifications, {
      body: {
        items: [
          {mediaId: 1, status: 'matched', sceneId: 'scene-1', method: 'oshash', confidence: 1},
          {mediaId: '2', status: 'not_found', sceneId: 'ignored'},
          {mediaId: 999, status: 'matched', sceneId: 'ghost'},
        ],
      },
    })

    expect(out).toEqual({status: 200, body: {recorded: 2}})
    expect(repo.findByMediaId(1, 'tpdb')).toMatchObject({status: 'matched', sceneId: 'scene-1', method: 'oshash'})
    expect(repo.findByMediaId(2, 'tpdb')).toMatchObject({status: 'not_found', sceneId: null})
    expect(repo.findByMediaId(999, 'tpdb')).toBeUndefined()
    closeTestDb({sqlite, dbPath})
  })

  it('lists unchecked files, optionally retrying misses', async () => {
    const {controller, repo, sqlite, dbPath} = setup()
    repo.upsertMany([
      {mediaId: 1, provider: 'tpdb', status: 'matched', sceneId: 's'},
      {mediaId: 2, provider: 'tpdb', status: 'not_found'},
    ])

    expect(await call(controller.getUnidentified, {query: {mediaTypeId: '10'}}))
      .toEqual({status: 200, body: {ids: [3]}})
    expect(await call(controller.getUnidentified, {query: {mediaTypeId: '10', includeNotFound: '1'}}))
      .toEqual({status: 200, body: {ids: [2, 3]}})
    closeTestDb({sqlite, dbPath})
  })

  it('reports statistics for one media type or the whole library', async () => {
    const {controller, repo, sqlite, dbPath} = setup()
    repo.upsertMany([
      {mediaId: 1, provider: 'tpdb', status: 'matched', sceneId: 's', method: 'oshash', confidence: 1},
      {mediaId: 2, provider: 'tpdb', status: 'not_found'},
    ])

    const all = await call(controller.getIdentificationStats, {query: {}})
    expect(all.status).toBe(200)
    expect(all.body).toMatchObject({totalMedia: 3, matched: 1, notFound: 1, byMethod: {oshash: 1}})

    const typed = await call(controller.getIdentificationStats, {query: {mediaTypeId: '10'}})
    expect(typed.body).toMatchObject({totalMedia: 3, matched: 1})
    closeTestDb({sqlite, dbPath})
  })

  it('requires a media type', async () => {
    const {controller, sqlite, dbPath} = setup()
    expect((await call(controller.getUnidentified, {query: {}})).status).toBe(400)
    closeTestDb({sqlite, dbPath})
  })

  it('refuses to work while the adult plugin is disabled', async () => {
    const {controller, sqlite, dbPath} = setup()
    sqlite.exec(`INSERT INTO settings (option, value, createdAt, updatedAt) VALUES ('enabledPlugins', '[]', '2024', '2024')`)
    expect((await call(controller.recordIdentifications, {body: {items: [{mediaId: 1, status: 'matched'}]}})).status).toBe(503)
    expect((await call(controller.getUnidentified, {query: {mediaTypeId: '10'}})).status).toBe(503)
    expect((await call(controller.getIdentificationStats, {query: {}})).status).toBe(503)
    closeTestDb({sqlite, dbPath})
  })
})
