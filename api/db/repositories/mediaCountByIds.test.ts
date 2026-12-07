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

describe('media repository countByIdsAndMediaType', () => {
  it('counts only unique, existing ids of the requested media type', () => {
    testDb = createTestDb('media-count-by-ids')
    testDb.sqlite.exec(`
      INSERT INTO media (id, path, mediaTypeId, createdAt, updatedAt) VALUES
        (1, '/lib/a.mp4', 10, '2024-01-01', '2024-01-01'),
        (2, '/lib/b.mp4', 10, '2024-01-01', '2024-01-01'),
        (3, '/lib/c.jpg', 11, '2024-01-01', '2024-01-01');
    `)
    const repo = createMediaRepository(testDb.drizzle)

    expect(repo.countByIdsAndMediaType(10, [1, 1, 2, 3, 99, 0, -5, Number.NaN])).toBe(2)
    expect(repo.countByIdsAndMediaType(11, [1, 3])).toBe(1)
    expect(repo.countByIdsAndMediaType(10, [])).toBe(0)
  })
})
