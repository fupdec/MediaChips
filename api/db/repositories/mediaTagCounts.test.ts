/**
 * @vitest-environment node
 */
import {afterEach, describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../testUtils/createTestDb'
import {createMediaRepository} from './media'

let testDb: TestDb | null = null

afterEach(() => {
  if (testDb) closeTestDb(testDb)
  testDb = null
})

function seed(): TestDb {
  testDb = createTestDb('media-tag-counts')
  testDb.sqlite.exec(`
    INSERT INTO media (id, path, mediaTypeId, createdAt, updatedAt) VALUES
      (1, '/lib/a.mp4', 10, '2024-01-01', '2024-01-01'),
      (2, '/lib/b.mp4', 10, '2024-01-01', '2024-01-01'),
      (3, '/lib/c.jpg', 11, '2024-01-01', '2024-01-01'),
      (4, '/tagged/d.jpg', 11, '2024-01-01', '2024-01-01'),
      (5, '/tagged/sub/e.mp4', NULL, '2024-01-01', '2024-01-01');
    INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES
      (1, 7, 1), (2, 7, 1), (3, 7, 1),
      (3, 7, 2),
      (1, 8, 1);
    INSERT INTO folderPaths (id, path, createdAt, updatedAt) VALUES (1, '/tagged', '2024-01-01', '2024-01-01');
    INSERT INTO tagsInFolders (folderId, tagId, metaId) VALUES (1, 8, 1);
  `)
  return testDb
}

describe('media repository tag counts', () => {
  it('counts directly linked media once per media, split by media type', () => {
    const repo = createMediaRepository(seed().drizzle)
    expect(repo.countsWithTag(7)).toEqual({count: 3, byMediaType: {10: 2, 11: 1}})
    expect(repo.countWithTag(7)).toBe(3)
  })

  it('includes media inherited from tagged folders without double counting', () => {
    const repo = createMediaRepository(seed().drizzle)
    // Media 1 direct, media 4 and 5 under /tagged; media 5 has no type.
    expect(repo.countsWithTag(8)).toEqual({count: 3, byMediaType: {10: 1, 11: 1}})
    expect(repo.countWithTag(8)).toBe(3)
  })

  it('returns zero for a tag without media', () => {
    const repo = createMediaRepository(seed().drizzle)
    expect(repo.countsWithTag(99)).toEqual({count: 0, byMediaType: {}})
  })
})
