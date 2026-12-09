import {beforeEach, describe, expect, it, vi} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'

const mocks = vi.hoisted(() => ({
  getMediaItems: vi.fn(),
  postTagItems: vi.fn(),
}))

vi.mock('@/services/typedApi', () => ({
  typedApi: {
    getMediaItems: mocks.getMediaItems,
    postTagItems: mocks.postTagItems,
  },
}))

import {useItemsStore} from '@/stores/items'
import {
  applyItemsListPatch,
  isPlaybackOnlyPatch,
  refreshListedCards,
  removeListedCards,
} from '@/composable/itemsListCardRefresh'

beforeEach(() => {
  setActivePinia(createPinia())
  mocks.getMediaItems.mockReset()
  mocks.postTagItems.mockReset()
})

describe('isPlaybackOnlyPatch', () => {
  it('accepts resume/view counters only', () => {
    expect(isPlaybackOnlyPatch({time: 12})).toBe(true)
    expect(isPlaybackOnlyPatch({views: 3, viewedAt: '2026-01-01'})).toBe(true)
    expect(isPlaybackOnlyPatch({time: 1, name: 'x'})).toBe(false)
    expect(isPlaybackOnlyPatch({})).toBe(false)
    expect(isPlaybackOnlyPatch(null)).toBe(false)
  })
})

describe('applyItemsListPatch', () => {
  it('applies optimistic patches to listed cards', () => {
    const store = useItemsStore()
    store.itemsOnPage = [{id: 7, time: 1}]
    applyItemsListPatch({ids: [7], type: 'media', patch: {time: 42}})
    expect(store.itemsOnPage[0].time).toBe(42)
    expect(store.cardRevision[7]).toBe(1)
  })
})

describe('refreshListedCards', () => {
  it('merges media payloads from the API into the store', async () => {
    const store = useItemsStore()
    store.itemsOnPage = [{id: 3, name: 'old', tags: []}]
    mocks.getMediaItems.mockResolvedValue({
      data: {items: [{id: 3, name: 'new', tags: [{tagId: 9, metaId: 1}]}]},
    })

    await refreshListedCards({ids: [3], type: 'media', patch: {name: 'new', tags: [{tagId: 9, metaId: 1}]}})

    expect(store.itemsOnPage[0]).toMatchObject({
      name: 'new',
      tags: [{tagId: 9, metaId: 1}],
    })
    expect(mocks.getMediaItems).toHaveBeenCalledWith(expect.objectContaining({
      ids: [3],
      skipTotals: true,
    }))
  })

  it('applies playback patches without refetching media cards', async () => {
    const store = useItemsStore()
    store.itemsOnPage = [{id: 3, name: 'keep', time: 1, tags: []}]

    await refreshListedCards({ids: [3], type: 'media', patch: {time: 5}})

    expect(store.itemsOnPage[0]).toMatchObject({name: 'keep', time: 5})
    expect(mocks.getMediaItems).not.toHaveBeenCalled()
  })

  it('refreshes tag cards without a mounted list page', async () => {
    const store = useItemsStore()
    store.itemsOnPage = [{id: 2, name: 'a'}]
    mocks.postTagItems.mockResolvedValue({
      data: {items: [{id: 2, name: 'b'}]},
    })

    await refreshListedCards({ids: [2], type: 'tag'})

    expect(store.itemsOnPage[0].name).toBe('b')
    expect(mocks.postTagItems).toHaveBeenCalled()
  })
})

describe('removeListedCards', () => {
  it('removes cards when LayoutItems is not mounted', () => {
    const store = useItemsStore()
    store.itemsOnPage = [{id: 1}, {id: 2}]
    removeListedCards({ids: [1], type: 'media'})
    expect(store.itemsOnPage.map((item) => item.id)).toEqual([2])
  })
})
