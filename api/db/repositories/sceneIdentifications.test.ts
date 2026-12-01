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
})
