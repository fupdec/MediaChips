import {describe, expect, it, vi} from 'vitest'
import {loadTagCategoryOrders, toCategorySort} from './tagCategoryOrders'

describe('loadTagCategoryOrders', () => {
  it('returns sorted ids per category and null where no usable sort is saved', async () => {
    const sorts: Record<number, {sortBy: string; sortDir: 'asc' | 'desc'} | null> = {
      1: {sortBy: 'name', sortDir: 'desc'},
      2: null,
      3: {sortBy: 'shuffle', sortDir: 'asc'},
    }
    const sortedIds = vi.fn(async (metaId: number) => [metaId * 10, metaId * 10 + 1])
    const orders = await loadTagCategoryOrders([1, 2, 3, 1], {findSort: (id) => sorts[id] ?? null, sortedIds})

    expect(orders).toEqual({1: [10, 11], 2: null, 3: null})
    expect(sortedIds).toHaveBeenCalledTimes(1)
    expect(sortedIds).toHaveBeenCalledWith(1, {sortBy: 'name', sortDir: 'desc'})
  })

  it('isolates a failing category', async () => {
    const orders = await loadTagCategoryOrders([1, 2], {
      findSort: () => ({sortBy: 'name', sortDir: 'asc'}),
      sortedIds: async (metaId) => {
        if (metaId === 1) throw new Error('boom')
        return [5]
      },
    })
    expect(orders).toEqual({1: null, 2: [5]})
  })
})

describe('toCategorySort', () => {
  it('normalizes saved page settings', () => {
    expect(toCategorySort(null)).toBeNull()
    expect(toCategorySort({sortBy: ''})).toBeNull()
    expect(toCategorySort({sortBy: 'views', sortDir: 'desc'})).toEqual({sortBy: 'views', sortDir: 'desc'})
    expect(toCategorySort({sortBy: 'views', sortDir: 'weird'})).toEqual({sortBy: 'views', sortDir: 'asc'})
  })
})
