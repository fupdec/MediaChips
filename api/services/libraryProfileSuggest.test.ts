import {afterEach, describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb} from '../db/testUtils/createTestDb'
import type {ApiDb} from '../types/db'
import {
  PROFILE_RECIPE_IDS,
  suggestLibraryProfile,
} from './libraryProfileSuggest'

describe('suggestLibraryProfile', () => {
  let apiDb: ApiDb
  let dbPath: string

  afterEach(() => {
    if (apiDb?.sqlite) closeTestDb({sqlite: apiDb.sqlite, dbPath})
  })

  function openDb() {
    const testDb = createTestDb('library-profile-suggest')
    dbPath = testDb.dbPath
    apiDb = {sqlite: testDb.sqlite, drizzle: testDb.drizzle}
    const now = '2026-01-01T00:00:00.000Z'
    testDb.sqlite.prepare(`
      INSERT INTO mediaTypes (id, name, type, extensions, custom, hidden, "order", createdAt, updatedAt)
      VALUES
        (1, 'Videos', 'video', 'mp4', 0, 0, 1, ?, ?),
        (2, 'Images', 'image', 'jpg', 0, 0, 2, ?, ?)
    `).run(now, now, now, now)
  }

  function insertMedia(rows: Array<{id: number; path: string; mediaTypeId: number}>) {
    const now = '2026-01-01T00:00:00.000Z'
    const stmt = apiDb.sqlite.prepare(`
      INSERT INTO media (id, path, name, basename, ext, mediaTypeId, createdAt, updatedAt)
      VALUES (?, ?, ?, ?, ?, ?, ?, ?)
    `)
    for (const row of rows) {
      const name = row.path.split('/').pop() || 'file'
      stmt.run(row.id, row.path, name, name, 'mp4', row.mediaTypeId, now, now)
    }
  }

  it('scores photo dumps and marks young libraries eligible', () => {
    openDb()
    insertMedia([
      {id: 1, path: '/Users/me/Pictures/vacation/a.jpg', mediaTypeId: 2},
      {id: 2, path: '/Users/me/DCIM/album/b.jpg', mediaTypeId: 2},
      {id: 3, path: '/Users/me/Photos/c.jpg', mediaTypeId: 2},
    ])

    const result = suggestLibraryProfile(apiDb, {adultUiAvailable: true})
    expect(result.suggested).toBe('photos')
    expect(result.eligible).toBe(true)
    expect(result.mediaTotal).toBe(3)
    expect(result.sampleSize).toBe(3)
    expect(result.recipes.photos.id).toBe(PROFILE_RECIPE_IDS.photos)
  })

  it('boosts adult for stash sourceHint', () => {
    openDb()
    insertMedia([
      {id: 1, path: '/library/scenes/one.mp4', mediaTypeId: 1},
      {id: 2, path: '/library/scenes/two.mp4', mediaTypeId: 1},
    ])

    const result = suggestLibraryProfile(apiDb, {
      sourceHint: 'stash',
      adultUiAvailable: true,
    })
    expect(result.suggested).toBe('adult')
    expect(result.reasons).toContain('source_stash')
    expect(result.recipes.adult.id).toBe('adult-basic')
  })

  it('is ineligible when suggestion was dismissed or library is large', () => {
    openDb()
    insertMedia([{id: 1, path: '/Movies/Inception (2010)/a.mkv', mediaTypeId: 1}])
    apiDb.sqlite.prepare(`
      INSERT INTO settings (option, value, createdAt, updatedAt)
      VALUES ('libraryProfileSuggestion', 'dismissed', '2026-01-01', '2026-01-01')
    `).run()

    expect(suggestLibraryProfile(apiDb).eligible).toBe(false)

    apiDb.sqlite.prepare(`DELETE FROM settings WHERE option = 'libraryProfileSuggestion'`).run()
    const many = Array.from({length: 51}, (_, i) => ({
      id: i + 10,
      path: `/Movies/Title (${2000 + (i % 20)})/file${i}.mkv`,
      mediaTypeId: 1,
    }))
    insertMedia(many)
    expect(suggestLibraryProfile(apiDb).eligible).toBe(false)
    expect(suggestLibraryProfile(apiDb).mediaTotal).toBe(52)
  })

  it('stays eligible for a large first fill from an empty library', () => {
    openDb()
    const many = Array.from({length: 180}, (_, i) => ({
      id: i + 1,
      path: `/stash/performers/scene${i}.mp4`,
      mediaTypeId: 1,
    }))
    insertMedia(many)

    const result = suggestLibraryProfile(apiDb, {
      sourceHint: 'folder',
      addedCount: 180,
      adultUiAvailable: true,
    })
    expect(result.mediaTotal).toBe(180)
    expect(result.eligible).toBe(true)
    expect(result.suggested).toBe('adult')
  })
})
