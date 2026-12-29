/**
 * @vitest-environment node
 */
import { describe, expect, it } from 'vitest'
import type { ApiDb } from '../types/db'
import { ensureSearchFtsIndex } from '../db/searchFts'
import { createTestDb, closeTestDb } from '../db/testUtils/createTestDb'
import {
  searchMediaByName,
  searchMediaByBookmark,
  searchTagsByName,
  searchTagsByBookmark,
  searchGlobal,
  searchGlobalMediaPage,
} from './globalSearch'

function createSearchTestDb() {
  const {sqlite, dbPath} = createTestDb('global-search')
  sqlite.exec(`
    INSERT INTO media (path, name, bookmark, mediaTypeId, createdAt, updatedAt) VALUES
      ('/a.mp4', 'Action Hero', 'favorite scene notes', 1, '2024-01-01', '2024-01-01'),
      ('/b.mp4', 'Drama Night', NULL, 1, '2024-01-01', '2024-01-01'),
      ('/c.mp4', 'Актер дня', NULL, 1, '2024-01-01', '2024-01-01'),
      ('/d.mp4', 'Quiet Film', 'watched on vacation trip', 1, '2024-01-01', '2024-01-01');

    INSERT INTO tags (name, synonyms, bookmark, metaId, createdAt, updatedAt) VALUES
      ('Actor', 'Performer', NULL, 1, '2024-01-01', '2024-01-01'),
      ('Director', NULL, 'vacation notes here', 1, '2024-01-01', '2024-01-01'),
      ('YasmiButt', 'anal, gape', NULL, 2, '2024-01-01', '2024-01-01'),
      ('Anal Gape', NULL, NULL, 3, '2024-01-01', '2024-01-01'),
      ('Lana Analise', NULL, NULL, 2, '2024-01-01', '2024-01-01'),
      ('Режиссёр', 'исполнитель', NULL, 1, '2024-01-01', '2024-01-01');

    INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES
      (2, 1, 1),
      (2, 2, 1),
      (1, 1, 1);
  `)

  ensureSearchFtsIndex(sqlite)

  const db = { sqlite } as ApiDb

  return { sqlite, db, dbPath }
}

describe('globalSearch FTS', () => {
  it('finds media by prefix using FTS', async () => {
    const { sqlite, db, dbPath } = createSearchTestDb()

    try {
      const results = await searchMediaByName(db, 'act', 10) as Array<{ name?: string }>
      expect(results).toHaveLength(1)
      expect(results[0].name).toBe('Action Hero')
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('limits ranked name hits after pinned/trash filters and preserves image/video dimensions', async () => {
    const {sqlite, db, dbPath} = createSearchTestDb()
    try {
      sqlite.exec(`
        INSERT INTO media (id, path, name, mediaTypeId, deletedAt, createdAt, updatedAt) VALUES
          (5, '/rank-image.jpg', 'Mountain', 2, NULL, '', ''),
          (6, '/rank-video.mp4', 'Mountain', 1, NULL, '', ''),
          (7, '/rank-unpinned.mp4', 'Mountain', 1, NULL, '', ''),
          (8, '/rank-trash.mp4', 'Mountain', 1, '2026-01-01', '', ''),
          (9, '/rank-long.mp4', 'Mountain expedition chapter one', 1, NULL, '', '');
        INSERT INTO imageMetadata (mediaId, width, height) VALUES (5, 1200, 800);
        INSERT INTO videoMetadata (mediaId, width, height) VALUES (6, 1920, 1080);
        INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES
          (5, 1, 1), (6, 1, 1), (8, 1, 1), (9, 1, 1);
      `)
      const results = await searchMediaByName(db, 'mountain', 2, [1])
      expect(results.map(({id, width, height}) => ({id, width, height}))).toEqual([
        {id: 5, width: 1200, height: 800},
        {id: 6, width: 1920, height: 1080},
      ])
      expect((await searchMediaByName(db, 'mountain', 10, [1])).map(row => row.id)).toEqual([5, 6, 9])
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('includes video hits when images dominate the global name ranking', async () => {
    const {sqlite, db, dbPath} = createSearchTestDb()

    try {
      sqlite.exec(`
        INSERT INTO media (path, name, mediaTypeId, createdAt, updatedAt) VALUES
          ('/one.jpg', 'Orchard', 2, '2024-01-01', '2024-01-01'),
          ('/two.jpg', 'Orchard', 2, '2024-01-01', '2024-01-01'),
          ('/orchard.mp4', 'Orchard documentary chapter one', 1, '2024-01-01', '2024-01-01');
      `)

      const byName = await searchMediaByName(db, 'orchard', 2)
      expect(byName.map((row) => row.mediaTypeId)).toEqual([2, 2])

      const global = await searchGlobal(db, 'orchard', {limit: 2})
      expect(global.media.map((row) => (row as {mediaTypeId?: number}).mediaTypeId)).toEqual([2, 1])
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('paginates one media type through name, substring and tag matches', async () => {
    const {sqlite, db, dbPath} = createSearchTestDb()
    try {
      sqlite.exec(`
        INSERT INTO media (path, name, mediaTypeId, createdAt, updatedAt) VALUES
          ('/actor.jpg', 'Actor', 2, '2024-01-01', '2024-01-01'),
          ('/actor.mp4', 'Actor interview', 1, '2024-01-01', '2024-01-01'),
          ('/reactor.mp4', 'Reactor', 1, '2024-01-01', '2024-01-01'),
          ('/discarded.mp4', 'Actor archive', 1, '2024-01-01', '2024-01-01');
        UPDATE media SET deletedAt = '2024-01-01' WHERE path = '/discarded.mp4';
      `)
      const first = await searchGlobalMediaPage(db, 'actor', 1, 0, {limit: 2})
      expect(first.items.map((row) => row.name)).toEqual(['Actor interview', 'Action Hero'])
      expect(first.nextOffset).toBe(2)

      const second = await searchGlobalMediaPage(db, 'actor', 1, first.nextOffset!, {limit: 2})
      expect(second.items.map((row) => row.name)).toEqual(['Drama Night', 'Reactor'])
      expect(second.nextOffset).toBeNull()
      const count = await searchGlobalMediaPage(db, 'actor', 1, 0, {limit: 2, countOnly: true})
      expect(count.total).toBe(first.items.length + second.items.length)
      expect(count.items).toEqual([])
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('counts pinned-tag matches across all pages without counting other types or trash', async () => {
    const {sqlite, db, dbPath} = createSearchTestDb()
    try {
      sqlite.exec(`
        INSERT INTO media (id, path, name, mediaTypeId, deletedAt, createdAt, updatedAt) VALUES
          (5, '/pinned.jpg', 'Pinned image', 2, NULL, '', ''),
          (6, '/trashed.mp4', 'Trashed video', 1, '2026-01-01', '', ''),
          (7, '/active.mp4', 'Active video', 1, '', '', '');
        INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES
          (1, 1, 2), (5, 1, 1), (6, 1, 1), (7, 1, 1);
      `)
      for (const {tagIds, mediaTypeId, total} of [
        {tagIds: [1], mediaTypeId: 1, total: 3},
        {tagIds: [1, 1], mediaTypeId: 1, total: 3},
        {tagIds: [1, 2], mediaTypeId: 1, total: 1},
        {tagIds: [1], mediaTypeId: 2, total: 1},
        {tagIds: [999], mediaTypeId: 1, total: 0},
        {tagIds: [], mediaTypeId: 1, total: 0},
      ]) {
        const count = await searchGlobalMediaPage(db, '  ', mediaTypeId, 100, {
          tagIds, limit: 1, countOnly: true,
        })
        expect(count).toEqual({items: [], nextOffset: null, total})
        const page = await searchGlobalMediaPage(db, '', mediaTypeId, 0, {tagIds, limit: 200})
        expect(page.items).toHaveLength(total)
      }
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('finds tags by name using FTS', async () => {
    const { sqlite, db, dbPath } = createSearchTestDb()

    try {
      const byName = await searchTagsByName(db, 'act', 10) as Array<{ name?: string; matchSource?: string }>
      expect(byName.some((tag) => tag.name === 'Actor')).toBe(true)
      expect(byName.find((tag) => tag.name === 'Actor')?.matchSource).toBe('name')

      const bySynonym = await searchTagsByName(db, 'perform', 10) as Array<{
        name?: string
        matchSource?: string
        matchedSynonyms?: string[]
      }>
      expect(bySynonym.some((tag) => tag.name === 'Actor')).toBe(true)
      expect(bySynonym.find((tag) => tag.name === 'Actor')?.matchSource).toBe('synonym')
      expect(bySynonym.find((tag) => tag.name === 'Actor')?.matchedSynonyms).toContain('Performer')
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('matches tags by name LIKE and by synonyms', async () => {
    const { sqlite, db, dbPath } = createSearchTestDb()

    try {
      const results = await searchTagsByName(db, 'anal', 10) as Array<{
        name?: string
        matchSource?: string
        matchedSynonyms?: string[]
      }>
      const names = results.map((tag) => tag.name)

      expect(names).toContain('Anal Gape')
      expect(names).toContain('YasmiButt')
      expect(names).toContain('Lana Analise')

      const yasmi = results.find((tag) => tag.name === 'YasmiButt')
      expect(yasmi?.matchSource).toBe('synonym')
      expect(yasmi?.matchedSynonyms).toContain('anal')
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('returns slim media fields only', async () => {
    const { sqlite, db, dbPath } = createSearchTestDb()

    try {
      const results = await searchMediaByName(db, 'act', 10) as Array<Record<string, unknown>>
      expect(results).toHaveLength(1)
      expect(Object.keys(results[0]).sort()).toEqual(['height', 'id', 'mediaTypeId', 'name', 'path', 'width'])
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('combines media and tag search', async () => {
    const { sqlite, db, dbPath } = createSearchTestDb()

    try {
      const results = await searchGlobal(db, 'act', 10)
      expect(results.media.map((item) => (item as {name?: string}).name).sort()).toEqual(['Action Hero', 'Drama Night'])
      const action = results.media.find((item) => (item as {name?: string}).name === 'Action Hero') as {
        matchSource?: string
      }
      const drama = results.media.find((item) => (item as {name?: string}).name === 'Drama Night') as {
        matchSource?: string
        matchedTags?: Array<{name: string}>
      }
      expect(action?.matchSource).toBe('both')
      expect(drama?.matchSource).toBe('tag')
      expect(drama?.matchedTags?.some((tag) => tag.name === 'Actor')).toBe(true)
      expect(results.tags.some((tag) => tag.name === 'Actor')).toBe(true)
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('finds tags within a meta category', async () => {
    const { sqlite, db, dbPath } = createSearchTestDb()

    try {
      const results = await searchTagsByName(db, 'anal', {limit: 10, metaId: 2})
      const names = results.map((tag) => tag.name)
      expect(names).toContain('YasmiButt')
      expect(names).not.toContain('Anal Gape')
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('includes media linked to matching tags in global search', async () => {
    const { sqlite, db, dbPath } = createSearchTestDb()

    try {
      const results = await searchGlobal(db, 'perform', 10)
      const drama = results.media.find((item) => item.name === 'Drama Night') as {
        matchSource?: string
        matchedTags?: Array<{id: number; name: string}>
      } | undefined
      expect(drama).toBeTruthy()
      expect(drama?.matchSource).toBe('tag')
      expect(drama?.matchedTags?.some((tag) => tag.name === 'Actor')).toBe(true)
      expect(results.tags.some((tag) => tag.name === 'Actor')).toBe(true)
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('finds media and tags with non-ascii names', async () => {
    const { sqlite, db, dbPath } = createSearchTestDb()

    try {
      const media = await searchMediaByName(db, 'акт', 10) as Array<{ name?: string }>
      expect(media).toHaveLength(1)
      expect(media[0].name).toBe('Актер дня')

      const tags = await searchTagsByName(db, 'реж', 10) as Array<{ name?: string }>
      expect(tags.some((tag) => tag.name === 'Режиссёр')).toBe(true)
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('matches non-ASCII bookmark notes regardless of letter case', async () => {
    const { sqlite, db, dbPath } = createSearchTestDb()

    try {
      sqlite.prepare(`UPDATE media SET bookmark = 'Снято в Отпуске' WHERE name = 'Drama Night'`).run()
      for (const query of ['отпуске', 'ОТПУСКЕ', 'Отпуске']) {
        const results = await searchMediaByBookmark(db, query, 10) as Array<{name?: string}>
        expect(results.map((row) => row.name)).toEqual(['Drama Night'])
      }
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('finds media by bookmark notes', async () => {
    const { sqlite, db, dbPath } = createSearchTestDb()

    try {
      const results = await searchMediaByBookmark(db, 'vacation', 10) as Array<{
        name?: string
        matchSource?: string
        matchedBookmark?: string
      }>
      expect(results).toHaveLength(1)
      expect(results[0].name).toBe('Quiet Film')
      expect(results[0].matchSource).toBe('bookmark')
      expect(results[0].matchedBookmark).toBe('watched on vacation trip')
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('finds tags by bookmark notes', async () => {
    const { sqlite, db, dbPath } = createSearchTestDb()

    try {
      const results = await searchTagsByBookmark(db, 'vacation', 10)
      expect(results).toHaveLength(1)
      expect(results[0].name).toBe('Director')
      expect(results[0].matchSource).toBe('bookmark')
      expect(results[0].matchedBookmark).toBe('vacation notes here')
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('skips bookmark scans on the default (fast) global search path', async () => {
    const { sqlite, db, dbPath } = createSearchTestDb()

    try {
      const byBookmark = await searchGlobal(db, 'vacation', 10)
      expect(byBookmark.media.some((item) => (item as {name?: string}).name === 'Quiet Film')).toBe(false)
      expect(byBookmark.tags.some((tag) => tag.name === 'Director')).toBe(false)
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('includes bookmark matches when deep search is enabled', async () => {
    const { sqlite, db, dbPath } = createSearchTestDb()

    try {
      const byBookmark = await searchGlobal(db, 'vacation', {limit: 10, deep: true})
      expect(byBookmark.media.some((item) => (item as {name?: string}).name === 'Quiet Film')).toBe(true)
      expect(byBookmark.tags.some((tag) => tag.name === 'Director')).toBe(true)

      const quiet = byBookmark.media.find((item) => (item as {name?: string}).name === 'Quiet Film') as {
        matchSource?: string
        matchedBookmark?: string
      }
      expect(quiet?.matchSource).toBe('bookmark')
      expect(quiet?.matchedBookmark).toContain('vacation')

      const byBoth = await searchGlobal(db, 'favorite', {limit: 10, deep: true})
      const action = byBoth.media.find((item) => (item as {name?: string}).name === 'Action Hero') as {
        matchSource?: string
        matchedBookmark?: string
      }
      expect(action?.matchSource).toBe('bookmark')
      expect(action?.matchedBookmark).toBe('favorite scene notes')

      const byNameAndBookmark = await searchGlobal(db, 'action', {limit: 10, deep: true})
      const actionByName = byNameAndBookmark.media.find((item) => (item as {name?: string}).name === 'Action Hero') as {
        matchSource?: string
        matchedBookmark?: string
      }
      // "action" matches name; bookmark "favorite scene notes" does not match "action"
      expect(actionByName?.matchSource).toBe('name')
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('reports both when media name and bookmark match the same query (deep)', async () => {
    const { sqlite, db, dbPath } = createSearchTestDb()

    try {
      sqlite.prepare(`UPDATE media SET bookmark = 'action notes' WHERE name = 'Action Hero'`).run()
      ensureSearchFtsIndex(sqlite)

      const results = await searchGlobal(db, 'action', {limit: 10, deep: true})
      const action = results.media.find((item) => (item as {name?: string}).name === 'Action Hero') as {
        matchSource?: string
        matchedBookmark?: string
      }
      expect(action?.matchSource).toBe('both')
      expect(action?.matchedBookmark).toBe('action notes')
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('filters media and co-occurring tags by pinned tagIds', async () => {
    const { sqlite, db, dbPath } = createSearchTestDb()

    try {
      const pinnedOnly = await searchGlobal(db, '', {limit: 10, tagIds: [1]})
      expect(pinnedOnly.media.map((item) => (item as {name?: string}).name).sort()).toEqual([
        'Action Hero',
        'Drama Night',
      ])
      expect(pinnedOnly.tags.some((tag) => tag.name === 'Director')).toBe(true)
      expect(pinnedOnly.tags.some((tag) => tag.name === 'Actor')).toBe(false)

      const pinnedAndQuery = await searchGlobal(db, 'drama', {limit: 10, tagIds: [1]})
      expect(pinnedAndQuery.media.map((item) => (item as {name?: string}).name)).toEqual(['Drama Night'])
      expect(pinnedAndQuery.media.some((item) => (item as {name?: string}).name === 'Action Hero')).toBe(false)

      const bothPinned = await searchGlobal(db, '', {limit: 10, tagIds: [1, 2]})
      expect(bothPinned.media.map((item) => (item as {name?: string}).name)).toEqual(['Drama Night'])

      // New text still finds tags for further pinning, not only co-occurring ones.
      const pinCandidates = await searchGlobal(db, 'anal', {limit: 10, tagIds: [1]})
      expect(pinCandidates.tags.some((tag) => tag.name === 'YasmiButt')).toBe(true)
      expect(pinCandidates.tags.some((tag) => tag.name === 'Actor')).toBe(false)
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })

  it('names a tag that sounds like the query only when asked and nothing was found', async () => {
    const { sqlite, db, dbPath } = createSearchTestDb()

    try {
      const suggestSimilar = true
      expect(await searchGlobal(db, 'лана анализе', {suggestSimilar})).toEqual({media: [], tags: [], similar: 'Lana Analise'})
      expect(await searchGlobal(db, 'Derector', {suggestSimilar})).toMatchObject({similar: 'Director'})
      expect(await searchGlobal(db, 'Preformer', {suggestSimilar})).toMatchObject({similar: 'Actor'})
      expect(await searchGlobal(db, 'Derector')).not.toHaveProperty('similar')
      expect(await searchGlobal(db, 'Director', {suggestSimilar})).not.toHaveProperty('similar')
      expect(await searchGlobal(db, 'something else', {suggestSimilar})).not.toHaveProperty('similar')
      // A pinned tag is already applied; a tag in Trash is not part of the library.
      expect(await searchGlobal(db, 'Derector', {suggestSimilar, tagIds: [2]})).not.toHaveProperty('similar')
      sqlite.exec("UPDATE tags SET deletedAt = '2024-02-02' WHERE name = 'Director'")
      expect(await searchGlobal(db, 'Derector', {suggestSimilar})).not.toHaveProperty('similar')
    } finally {
      closeTestDb({sqlite, dbPath})
    }
  })
})
