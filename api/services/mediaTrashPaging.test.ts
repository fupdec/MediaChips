// @vitest-environment node
import {afterEach, describe, expect, it} from 'vitest'
import {closeTestDb} from '../db/testUtils/createTestDb'
import {seedMediaFixture, type SeedMediaFixtureResult} from '../db/testUtils/seedMediaFixture'
import {countTrashMedia, listTrashMedia, restoreTrashMedia, softDeleteMediaMany} from './mediaTrash'
import type {ApiDb} from '../types/db'

// Regression: a bulk delete of 3 691 videos showed only the newest 500 in Trash, with no way
// to reach or restore the rest.
describe('Trash with more items than one page', () => {
  const fixtures: SeedMediaFixtureResult[] = []
  afterEach(() => { while (fixtures.length) closeTestDb(fixtures.pop()!) })

  it('pages through every trashed row and restores them all in one call', () => {
    const fixture = seedMediaFixture({count: 1_203, pathPrefix: '/fixture/media'})
    fixtures.push(fixture)
    const db = fixture as unknown as ApiDb
    const ids = (fixture.sqlite.prepare('SELECT id FROM media ORDER BY id').all() as {id: number}[]).map(row => row.id)
    const originalPaths = new Map((fixture.sqlite.prepare('SELECT id, path FROM media').all() as {id: number; path: string}[])
      .map(row => [row.id, row.path]))

    // Same chunking as the bulk delete job.
    for (let offset = 0; offset < ids.length; offset += 500) softDeleteMediaMany(db, ids.slice(offset, offset + 500))
    expect(countTrashMedia(db)).toBe(ids.length)

    const seen: number[] = []
    for (let offset = 0; ; offset += 500) {
      const page = listTrashMedia(db, 500, offset)
      if (!page.length) break
      seen.push(...page.map(item => item.id))
    }
    expect(new Set(seen).size).toBe(ids.length)
    expect(seen.length).toBe(ids.length)

    expect(restoreTrashMedia(db, ids).length).toBe(ids.length)
    expect(countTrashMedia(db)).toBe(0)
    const restored = fixture.sqlite.prepare('SELECT id, path FROM media').all() as {id: number; path: string}[]
    for (const row of restored) expect(row.path).toBe(originalPaths.get(row.id))
  })

  it('still caps one page at 500 rows', () => {
    const fixture = seedMediaFixture({count: 600, pathPrefix: '/fixture/media'})
    fixtures.push(fixture)
    const db = fixture as unknown as ApiDb
    const ids = (fixture.sqlite.prepare('SELECT id FROM media').all() as {id: number}[]).map(row => row.id)
    softDeleteMediaMany(db, ids)
    expect(listTrashMedia(db, 5_000).length).toBe(500)
    expect(listTrashMedia(db, 500, 500).length).toBe(100)
  })
})
