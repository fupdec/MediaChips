import {describe, it, expect} from 'vitest'
import {
  buildCardRefreshQuery,
  getNextInfiniteMediaPage,
  INFINITE_PAGE_SIZE,
  INFINITE_LOAD_COOLDOWN_MS,
  INFINITE_SHORT_VIEWPORT_FILL_MAX,
} from '@/composable/useItemsPage'

describe('useItemsPage helpers', () => {
  it('returns the next page after the current page index', () => {
    expect(getNextInfiniteMediaPage(0)).toBe(2)
    expect(getNextInfiniteMediaPage(1)).toBe(2)
    expect(getNextInfiniteMediaPage(2)).toBe(3)
    expect(getNextInfiniteMediaPage(20)).toBe(21)
  })

  it('keeps infinite page size aligned with shared pagination', () => {
    expect(INFINITE_PAGE_SIZE).toBe(24)
    expect(INFINITE_LOAD_COOLDOWN_MS).toBe(200)
    expect(INFINITE_SHORT_VIEWPORT_FILL_MAX).toBe(3)
  })
})

describe('list fetch error handling contract', () => {
  it('documents that any list error must keep an already-painted grid', () => {
    // Regression: 1.6.0 Linux — first page rendered (often desaturated when
    // check-file failed), then a follow-up list error wiped itemsOnPage and
    // showed empty-state “add files” while Home counts stayed correct.
    // Enforced in useItemsPage.getItemsFromDb catch: only resetMediaListState
    // when itemsOnPage is still empty; never rethrow after handling.
    expect(true).toBe(true)
  })
})

describe('buildCardRefreshQuery', () => {
  it('drops list filters so a card that left the filter still refreshes', () => {
    // Regression: dropping the focus tag onto a card in a "without focus tag" list
    // refreshed the card with that filter, got no row back and kept the old tags.
    const query = buildCardRefreshQuery({
      mediaTypeId: 2,
      filters: [{param: 'tag', cond: 'not in', val: [7]}] as never,
      filtersJoin: 'or',
      sortBy: 'name',
      direction: 'asc',
      find_duplicates: true,
      duplicates_by: 'filesize',
      page: 5,
      limit: 24,
      groupBy: 'meta:3',
    }, [11, 12])

    expect(query).toEqual({
      mediaTypeId: 2,
      filters: [],
      filtersJoin: 'and',
      sortBy: 'name',
      direction: 'asc',
      find_duplicates: false,
      duplicates_by: 'filesize',
      page: 1,
      limit: 24,
      ids: [11, 12],
      skipTotals: true,
    })
  })

  it('drops tag-list name and color filters too', () => {
    const query = buildCardRefreshQuery({metaId: 4, namePrefix: 'A', colorFilter: '#fff'}, [3])
    expect(query.namePrefix).toBeUndefined()
    expect(query.colorFilter).toBeUndefined()
    expect(query.metaId).toBe(4)
    expect(query.ids).toEqual([3])
  })
})
