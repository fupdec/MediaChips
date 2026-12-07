import {afterAll, beforeAll, describe, expect, it, vi} from 'vitest'
import {closeTestDb, createTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {loadTagItems, loadTagSortedIds} from './tagItemsLoader'

describe('tag custom field sort joins', () => {
  let db: TestDb
  beforeAll(() => {
    db = createTestDb('tag-meta-sorts')
    db.sqlite.exec(`
      INSERT INTO meta (id, name, type, createdAt, updatedAt) VALUES
        (7, 'Number', 'number', '', ''), (8, 'String', 'string', '', ''),
        (9, 'Boolean', 'boolean', '', ''), (10, 'Date', 'date', '', ''),
        (11, 'Rating', 'rating', '', '');
      INSERT INTO tags (id, name, metaId, deletedAt, createdAt, updatedAt) VALUES
        (1, 'Zulu', 17, NULL, '', ''), (2, 'Alpha', 17, NULL, '', ''),
        (3, 'Beta', 17, NULL, '', ''), (4, 'Delta', 17, NULL, '', ''),
        (5, 'Echo', 17, NULL, '', ''), (6, 'Foxtrot', 17, NULL, '', ''),
        (7, 'Trashed', 17, '2026-01-01', '', ''),
        (90, 'Label', 18, NULL, '', ''), (91, 'Extra', 18, NULL, '', '');
      INSERT INTO valuesInTags (tagId, metaId, value) VALUES
        (2, 7, NULL), (3, 7, ''), (4, 7, '-5'), (5, 7, '0'), (6, 7, '2.5'),
        (2, 8, NULL), (3, 8, ''), (4, 8, 'Z'), (5, 8, 'a'), (6, 8, 'B'),
        (2, 9, NULL), (3, 9, ''), (4, 9, 'true'), (5, 9, 'FALSE'), (6, 9, '1'),
        (2, 10, NULL), (3, 10, ''), (4, 10, '2026-12-04'), (5, 10, '2025-01-01'), (6, 10, '2026-12-05'),
        (2, 11, NULL), (3, 11, ''), (4, 11, '-5'), (5, 11, '0'), (6, 11, '2.5');
      INSERT INTO tagsInTags (parentTagId, tagId, metaId) VALUES
        (1, 90, 18), (1, 91, 18), (2, 90, 18), (4, 91, 18), (6, 90, 18);
    `)
  })
  afterAll(() => closeTestDb(db))

  it.each([
    {metaId: 7, asc: [4, 2, 3, 5, 1, 6], desc: [6, 2, 3, 5, 1, 4]},
    {metaId: 8, asc: [2, 3, 1, 6, 4, 5], desc: [5, 4, 6, 2, 3, 1]},
    {metaId: 9, asc: [2, 3, 5, 1, 4, 6], desc: [4, 6, 2, 3, 5, 1]},
    {metaId: 10, asc: [2, 3, 1, 5, 4, 6], desc: [6, 4, 5, 2, 3, 1]},
    {metaId: 11, asc: [4, 2, 3, 5, 1, 6], desc: [6, 2, 3, 5, 1, 4]},
  ])('preserves field $metaId ordering, defaults, filtered pagination and counts', async ({metaId, asc, desc}) => {
    for (const [direction, expected] of [['asc', asc], ['desc', desc]] as const) {
      expect(await loadTagSortedIds(db, {metaId: 17, sortBy: String(metaId), direction})).toEqual(expected)
      const options = {metaId: 17, sortBy: String(metaId), direction, limit: 2, page: 2}
      const all = await loadTagItems(db, options)
      expect((all.items as Array<{id: number}>).map(row => row.id)).toEqual(expected.slice(2, 4))
      expect(all).toMatchObject({total: 7, totalFiltered: 6, pages: 3})

      const prepare = vi.spyOn(db.sqlite, 'prepare')
      try {
        const filtered = await loadTagItems(db, {
          ...options,
          filters: [{param: 18, type: 'array', cond: 'in', val: [90, 91], active: true}],
        })
        const filteredIds = expected.filter(id => [1, 2, 4, 6].includes(id))
        expect((filtered.items as Array<{id: number}>).map(row => row.id)).toEqual(filteredIds.slice(2, 4))
        expect(filtered).toMatchObject({totalFiltered: 4, pages: 2})
        const countQueries = prepare.mock.calls.map(([sql]) => sql).filter(sql => sql.includes('COUNT(*) AS totalFiltered'))
        expect(countQueries).toHaveLength(1)
        expect(countQueries[0]).not.toContain('tag_sort_meta')
      } finally {
        prepare.mockRestore()
      }
    }
  })
})
