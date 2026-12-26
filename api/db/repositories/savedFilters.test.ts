// @vitest-environment node
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../testUtils/createTestDb'
import {createSavedFiltersRepository} from './savedFilters'
import type {ApiDb} from '../../types/db'

describe('savedFilters repository quick filters', () => {
  let db: TestDb
  beforeEach(() => {
    db = createTestDb('saved-filter-quick')
  })
  afterEach(() => closeTestDb(db))

  it('stores, reads and keeps quick filters when renaming', () => {
    const repo = createSavedFiltersRepository((db as unknown as ApiDb).drizzle)
    const created = repo.create({
      name: 'Favorites unseen',
      mediaTypeId: 1,
      quickFilters: JSON.stringify({favorite: true, unwatched: true, addedDays: 7}),
    })
    expect(created.quickFilters).toContain('favorite')
    repo.updateById(created.id, {name: 'Renamed'})
    expect(repo.findById(created.id)).toMatchObject({
      name: 'Renamed',
      quickFilters: created.quickFilters,
    })
  })

  it('leaves old views without a quick-filter payload', () => {
    const repo = createSavedFiltersRepository((db as unknown as ApiDb).drizzle)
    const created = repo.create({name: 'Legacy', mediaTypeId: 1})
    expect(created.quickFilters).toBeNull()
  })
})
