/**
 * @vitest-environment node
 */
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import type {ApiDb} from '../types/db'
import {createTestDb as createSharedTestDb, closeTestDb} from '../db/testUtils/createTestDb'
import {loadMarkItems} from './markItemsLoader'
import {getRandomMarks} from './homeMarkers'
import {
  buildMarkOrderSql,
  buildMarkSearchSql,
  buildMarkTypeSql,
  countMarksFiltered,
  queryMarkPageIds,
} from './markItemsSql'
import {matchesMarkTypeFilter} from './markItemsFilter'

function createMarksTestDb(): ApiDb & {dbPath: string} {
  const {sqlite, drizzle, dbPath} = createSharedTestDb('mark-items-sql')
  sqlite.exec(`
    INSERT INTO media (id, path, name, basename, createdAt, updatedAt) VALUES
      (1, '/a.mp4', 'Alpha Video', 'a.mp4', '2024-01-01', '2024-01-01'),
      (2, '/b.mp4', 'Beta Clip', 'b.mp4', '2024-01-01', '2024-01-01');
    INSERT INTO meta (id, name, createdAt, updatedAt) VALUES (10, 'People', '2024-01-01', '2024-01-01');
    INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES
      (100, 'Ada', 10, '2024-01-01', '2024-01-01'),
      (101, 'Bob', 10, '2024-01-01', '2024-01-01');
    INSERT INTO marks (id, type, text, time, tagId, mediaId) VALUES
      (1, 'favorite', 'fav note', 30, NULL, 1),
      (2, 'bookmark', 'book note', 10, NULL, 2),
      (3, 'meta', NULL, 20, 100, 1),
      (4, 'meta', 'other', 40, 101, 2);
  `)

  return {sqlite, drizzle, dbPath} as ApiDb & {dbPath: string}
}

describe('markItemsSql', () => {
  it('builds type/search/order fragments', () => {
    const replacements: Record<string, unknown> = {}
    expect(buildMarkTypeSql([], replacements)).toBe('0 = 1')
    expect(buildMarkTypeSql(['favorite', 10], replacements)).toContain("marks.type = 'favorite'")
    expect(buildMarkTypeSql(['favorite', 10], replacements)).toContain('tags.metaId IN (:markMetaIds)')
    expect(replacements.markMetaIds).toEqual([10])

    expect(buildMarkSearchSql('', {})).toBeNull()
    expect(buildMarkSearchSql('Ada', replacements)).toContain('LIKE :markSearch')
    expect(buildMarkOrderSql('videoName', 'asc')).toContain('media.name')
    expect(buildMarkOrderSql('shuffle', 'desc')).toBe('RANDOM()')
  })

  it('filters, sorts, and pages mark ids in SQL', () => {
    const db = createMarksTestDb()
    try {
      expect(countMarksFiltered(db, {types: []})).toBe(0)
      expect(countMarksFiltered(db, {types: ['favorite', 'bookmark']})).toBe(2)
      expect(countMarksFiltered(db, {types: [10]})).toBe(2)
      expect(countMarksFiltered(db, {types: ['favorite', 10], search: 'alpha'})).toBe(2)

      expect(queryMarkPageIds(db, {
        types: ['favorite', 'bookmark', 10],
        sortBy: 'time',
        sortDir: 'asc',
        limit: 2,
        offset: 0,
      })).toEqual([2, 3])

      expect(queryMarkPageIds(db, {
        types: ['favorite', 'bookmark', 10],
        sortBy: 'time',
        sortDir: 'asc',
        limit: 2,
        offset: 2,
      })).toEqual([1, 4])
    } finally {
      closeTestDb({sqlite: db.sqlite, dbPath: db.dbPath})
    }
  })
})

describe('loadMarkItems', () => {
  let db: ApiDb & {dbPath: string}

  beforeEach(() => {
    db = createMarksTestDb()
  })

  afterEach(() => {
    closeTestDb({sqlite: db.sqlite, dbPath: db.dbPath})
  })

  it('returns a hydrated page without loading every mark', async () => {
    const result = await loadMarkItems(db, {
      types: ['favorite', 'bookmark', 10],
      sortBy: 'time',
      sortDir: 'asc',
      page: 1,
      limit: 2,
    })

    expect(result.total).toBe(4)
    expect(result.totalFiltered).toBe(4)
    expect(result.items).toHaveLength(2)
    expect(result.items.map((item) => item.id)).toEqual([2, 3])
    expect(result.items[0].media).toMatchObject({name: 'Beta Clip'})
    expect(result.items[1].tag).toMatchObject({name: 'Ada', metaId: 10})
  })

  it('returns the same media relation for home markers', async () => {
    const items = await getRandomMarks(db, 4)
    expect(items).toHaveLength(4)
    for (const item of items) {
      expect(item.media?.id).toBe(item.mediaId)
      expect(item.media?.path).toMatch(/\/[ab]\.mp4$/)
    }
  })

  it('applies search against text and related names', async () => {
    const result = await loadMarkItems(db, {
      types: ['favorite', 'bookmark', 10],
      search: 'bob',
      page: 1,
      limit: 10,
    })
    expect(result.totalFiltered).toBe(1)
    expect(result.items[0].id).toBe(4)
  })
})

describe('mark type filters match the player', () => {
  const MARKS = [
    {id: 11, type: 'favorite', icon: null, tagId: null},
    {id: 12, type: 'bookmark', icon: null, tagId: null},
    {id: 13, type: 'bookmark', icon: 'flag', tagId: null},
    {id: 14, type: 'bookmark', icon: 'movie-open-outline', tagId: null},
    {id: 15, type: 'bookmark', icon: 'mdi-movie-open-outline', tagId: null},
    {id: 16, type: 'scene', icon: null, tagId: null},
    {id: 17, type: 'Scene', icon: null, tagId: null},
    {id: 18, type: 'meta', icon: null, tagId: 100},
    {id: 19, type: 'meta', icon: null, tagId: 200},
    {id: 20, type: 'bookmark', icon: ' MDI-movie-open-outline ', tagId: null},
    {id: 21, type: 'bookmark', icon: 'movie-open-outline', tagId: 100},
  ]
  const TAG_META: Record<number, number> = {100: 10, 200: 20}
  let db: ApiDb & {dbPath: string}

  beforeEach(() => {
    db = createMarksTestDb()
    db.sqlite.exec(`
      DELETE FROM marks;
      INSERT INTO meta (id, name, createdAt, updatedAt) VALUES (20, 'Places', '2024-01-01', '2024-01-01');
      INSERT INTO tags (id, name, metaId, createdAt, updatedAt) VALUES (200, 'Beach', 20, '2024-01-01', '2024-01-01');
    `)
    const insert = db.sqlite.prepare('INSERT INTO marks (id, type, time, tagId, mediaId, icon) VALUES (?, ?, ?, ?, 1, ?)')
    for (const mark of MARKS) insert.run(mark.id, mark.type, mark.id, mark.tagId, mark.icon)
  })

  afterEach(() => {
    closeTestDb({sqlite: db.sqlite, dbPath: db.dbPath})
  })

  it('selects every matching marker across pages', () => {
    expect(queryMarkPageIds(db, {
      types: ['favorite', 'bookmark'], sortBy: 'id', sortDir: 'asc', limit: 1, offset: 1,
    }, 'all')).toEqual([11, 12, 13, 21])
  })

  it.each([
    [['favorite']],
    [['bookmark']],
    [['chapter']],
    [[10]],
    [['20']],
    [['bookmark', 'chapter']],
    [['favorite', 'bookmark', 'chapter', 10, 20]],
  ])('%j', (types) => {
    const sql = queryMarkPageIds(db, {types, sortBy: 'id', sortDir: 'asc', limit: 100})
    const player = MARKS
      .filter((mark) => matchesMarkTypeFilter({
        ...mark,
        tag: mark.tagId ? {metaId: TAG_META[mark.tagId]} : null,
      } as never, types))
      .map((mark) => mark.id)
    expect(sql).toEqual(player)
  })
})
