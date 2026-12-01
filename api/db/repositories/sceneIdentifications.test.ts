/**
 * @vitest-environment node
 */
import {describe, expect, it} from 'vitest'
import {closeTestDb, createTestDb} from '../testUtils/createTestDb'
import {createSceneIdentificationsRepository} from './sceneIdentifications'

function setup() {
  const handle = createTestDb('scene-identifications')
  handle.sqlite.exec(`
    INSERT INTO media (id, path, mediaTypeId, createdAt, updatedAt) VALUES
      (1, '/a.mp4', 10, '2024', '2024'),
      (2, '/b.mp4', 10, '2024', '2024'),
      (3, '/c.mp4', 10, '2024', '2024'),
      (4, '/d.jpg', 11, '2024', '2024');
  `)
  return {...handle, repo: createSceneIdentificationsRepository(handle.drizzle)}
}

describe('scene identifications repository', () => {
  it('lists only files without a recorded outcome', () => {
    const {repo, sqlite, dbPath} = setup()
    repo.upsertMany([
      {mediaId: 1, provider: 'tpdb', status: 'matched', sceneId: 's1', method: 'oshash', confidence: 1},
      {mediaId: 2, provider: 'tpdb', status: 'not_found'},
    ])

    expect(repo.findUnidentifiedMediaIds({provider: 'tpdb', mediaTypeId: 10})).toEqual([3])
    expect(repo.findUnidentifiedMediaIds({provider: 'tpdb', mediaTypeId: 10, includeNotFound: true})).toEqual([2, 3])
    // Another provider has not looked at anything yet; other media types are not mixed in.
    expect(repo.findUnidentifiedMediaIds({provider: 'stashdb', mediaTypeId: 10})).toEqual([1, 2, 3])
    expect(repo.findUnidentifiedMediaIds({provider: 'tpdb', mediaTypeId: 11})).toEqual([4])
    closeTestDb({sqlite, dbPath})
  })

  it('keeps the latest outcome per file and provider', () => {
    const {repo, sqlite, dbPath} = setup()
    repo.upsertMany([{mediaId: 1, provider: 'tpdb', status: 'not_found'}], '2024-01-01')
    repo.upsertMany([
      {mediaId: 1, provider: 'tpdb', status: 'matched', sceneId: 's9', method: 'review', confidence: 0.9},
      {mediaId: 1, provider: 'tpdb', status: 'matched', sceneId: 's10', method: 'manual'},
    ], '2024-02-02')

    expect(repo.findByMediaId(1, 'tpdb')).toEqual({
      mediaId: 1, provider: 'tpdb', status: 'matched', sceneId: 's10', method: 'manual',
      confidence: null, checkedAt: '2024-02-02',
    })
    closeTestDb({sqlite, dbPath})
  })

  it('forgets only "not found" outcomes', () => {
    const {repo, sqlite, dbPath} = setup()
    repo.upsertMany([
      {mediaId: 1, provider: 'tpdb', status: 'matched', sceneId: 's1'},
      {mediaId: 2, provider: 'tpdb', status: 'not_found'},
    ])
    expect(repo.clearNotFound('tpdb')).toBe(1)
    expect(repo.findUnidentifiedMediaIds({provider: 'tpdb', mediaTypeId: 10})).toEqual([2, 3])
    closeTestDb({sqlite, dbPath})
  })

  it('removes outcomes together with the media', () => {
    const {repo, sqlite, dbPath} = setup()
    repo.upsertMany([{mediaId: 1, provider: 'tpdb', status: 'matched', sceneId: 's1'}])
    sqlite.pragma('foreign_keys = ON')
    sqlite.exec('DELETE FROM media WHERE id = 1')
    expect(repo.findByMediaId(1, 'tpdb')).toBeUndefined()
    closeTestDb({sqlite, dbPath})
  })

  it('summarises coverage, methods and the confidence spread', () => {
    const {repo, sqlite, dbPath} = setup()
    repo.upsertMany([
      {mediaId: 1, provider: 'tpdb', status: 'matched', sceneId: 'a', method: 'oshash', confidence: 1},
      {mediaId: 2, provider: 'tpdb', status: 'matched', sceneId: 'b', method: 'search', confidence: 0.9},
      {mediaId: 3, provider: 'tpdb', status: 'not_found'},
      {mediaId: 4, provider: 'tpdb', status: 'matched', sceneId: 'c', method: 'review', confidence: 0.6},
    ], '2024-05-05')

    const all = repo.getStats({provider: 'tpdb'})
    expect(all).toMatchObject({
      totalMedia: 4, matched: 3, notFound: 1, lastCheckedAt: '2024-05-05',
      byMethod: {oshash: 1, search: 1, review: 1, manual: 0},
    })
    expect(all.confidence.search).toEqual([0, 0, 0, 1, 0])
    expect(all.confidence.review).toEqual([0, 1, 0, 0, 0])

    // Only the videos (media type 10) count; the image is not "unchecked".
    expect(repo.getStats({provider: 'tpdb', mediaTypeId: 10})).toMatchObject({totalMedia: 3, matched: 2, notFound: 1})
    expect(repo.getStats({provider: 'stashdb'})).toMatchObject({totalMedia: 4, matched: 0, notFound: 0, lastCheckedAt: null})
    closeTestDb({sqlite, dbPath})
  })
})
