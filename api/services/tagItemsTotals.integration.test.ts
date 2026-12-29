import {afterAll, beforeAll, describe, expect, it, vi} from 'vitest'
import {closeTestDb, createTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {loadTagItems} from './tagItemsLoader'

describe('tag totals with aggregate sorting', () => {
  let db: TestDb
  beforeAll(() => {
    db = createTestDb('tag-sort-totals')
    db.sqlite.exec(`
      INSERT INTO mediaTypes (id, name, type, createdAt, updatedAt) VALUES
        (1, 'Videos', 'video', '', ''), (2, 'Images', 'image', '', '');
      INSERT INTO media (id, path, mediaTypeId, createdAt, updatedAt) VALUES
        (1, '/one.mp4', 1, '', ''), (2, '/two.jpg', 2, '', ''),
        (3, '/three.mp4', 1, '', ''), (4, '/four.jpg', 2, '', '');
      INSERT INTO tags (id, name, metaId, deletedAt, createdAt, updatedAt) VALUES
        (1, 'Zulu', 17, NULL, '', ''), (2, 'Alpha', 17, NULL, '', ''),
        (3, 'Beta', 17, NULL, '', ''), (4, 'Trashed', 17, '2026-01-01', '', ''),
        (10, 'Label', 18, NULL, '', ''), (11, 'Extra', 18, NULL, '', '');
      INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES
        (1, 1, 17), (2, 1, 17), (3, 1, 17), (1, 2, 17), (4, 2, 17);
      INSERT INTO tagsInTags (parentTagId, tagId, metaId) VALUES
        (1, 10, 18), (1, 11, 18), (2, 10, 18), (3, 10, 18), (4, 10, 18);
    `)
  })
  afterAll(() => closeTestDb(db))

  it('returns only ids across all pages for matching tags', async () => {
    const result = await loadTagItems(db, {
      metaId: 17, idsOnly: true, skipTotals: true, sortBy: 'name', direction: 'asc',
      filters: [{param: 18, type: 'array', cond: 'in', val: [10], active: true}],
    })
    expect(result.items).toEqual([{id: 2}, {id: 3}, {id: 1}])
  })

  it.each([
    {sortBy: 'mediaCount', ids: [1, 2, 3]},
    {sortBy: 'videoCount', ids: [1, 2, 3]},
    {sortBy: 'imageCount', ids: [2, 1, 3]},
    {sortBy: 'tagCount', ids: [1, 2, 3]},
  ])('keeps $sortBy order and filtered totals without repeating sort aggregates', async ({sortBy, ids}) => {
    const prepare = vi.spyOn(db.sqlite, 'prepare')
    try {
      const options = {
        metaId: 17, sortBy, direction: 'desc', limit: 1, page: 2,
        filters: [{param: 18, type: 'array', cond: 'in', val: [10], active: true}],
      }
      const result = await loadTagItems(db, options)
      expect((result.items as Array<{id: number}>).map(row => row.id)).toEqual(ids.slice(1, 2))
      expect(result).toMatchObject({total: 4, totalFiltered: 3, pages: 3, page: 2})

      const countQueries = prepare.mock.calls.map(([sql]) => sql).filter(sql => sql.includes('COUNT(*) AS totalFiltered'))
      expect(countQueries).toHaveLength(1)
      expect(countQueries[0]).toContain('tagsInTags')
      expect(countQueries[0]).not.toContain('tag_sort_')

      const withoutTotals = await loadTagItems(db, {...options, limit: 10, page: 1, skipTotals: true})
      expect((withoutTotals.items as Array<{id: number}>).map(row => row.id)).toEqual(ids)
      expect(withoutTotals.totalFiltered).toBeNull()
    } finally {
      prepare.mockRestore()
    }
  })
})
