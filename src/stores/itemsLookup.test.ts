import {beforeEach, describe, expect, it, vi} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'
import {useItemsStore} from './items'

vi.mock('@/services/typedApi', () => ({typedApi: {}}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({mediaTypes: []})}))

beforeEach(() => setActivePinia(createPinia()))

describe('indexed card updates', () => {
  it('reuses indexes for repeated lookups and preserves list priority', () => {
    const store = useItemsStore()
    store.itemsOnPage = [{id: 1}, {id: 1, rating: 5}]
    store.navigationItems = [{id: 1}, {id: 2}]
    store.entities = [{id: 1}, {id: 2}, {id: 3}]
    const pageIndex = store.pageItemsById
    expect(store.getItemById(1)).toBe(store.itemsOnPage[0])
    expect(store.resolveMediaById(1)).toBe(store.itemsOnPage[0])
    expect(store.getItemById(2)).toBe(store.entities[1])
    expect(store.resolveMediaById(2)).toBe(store.navigationItems[1])
    expect(store.resolveMediaById(3)).toBe(store.entities[2])
    expect(store.getItemById(999)).toBeUndefined()
    expect(store.resolveMediaById(999)).toBeNull()
    store.itemsOnPage[0].rating = 4
    expect(store.getItemById(1)?.rating).toBe(4)
    expect(store.pageItemsById).toBe(pageIndex)
    store.itemsOnPage = []
    expect(store.getItemById(1)).toBe(store.entities[0])
    expect(store.resolveMediaById(1)).toBe(store.navigationItems[0])
    store.navigationItems.splice(0, 1)
    expect(store.resolveMediaById(1)).toBe(store.entities[0])
  })

  it('updates independent copies in all lists without rebuilding indexes for field edits', () => {
    const store = useItemsStore()
    store.itemsOnPage = [{id: 1}, {id: 2}]
    store.entities = [{id: 1}]
    store.navigationItems = [{id: 1}]
    const indexes = [store.pageItemsById, store.entityItemsById, store.navigationItemsById]
    store.updateItem({id: 1, item: {rating: 4, tags: [{tagId: 7}]}})
    expect(store.cardRevision[1]).toBe(1)
    store.updateItemField({id: 1, field: 'rating', value: 5})
    expect(store.cardRevision[1]).toBe(2)
    for (const list of [store.itemsOnPage, store.entities, store.navigationItems]) {
      expect(list[0].rating).toBe(5)
      expect(list[0].tags).toEqual([{tagId: 7}])
    }
    store.removeTagFromItem({itemId: 1, tagId: 7})
    expect(store.cardRevision[1]).toBe(3)
    for (const list of [store.itemsOnPage, store.entities, store.navigationItems]) {
      expect(list[0].tags).toEqual([])
    }
    expect(store.pageItemsById).toBe(indexes[0])
    expect(store.entityItemsById).toBe(indexes[1])
    expect(store.navigationItemsById).toBe(indexes[2])
  })

  it('bumps cardRevision only when a listed card is actually patched', () => {
    const store = useItemsStore()
    store.itemsOnPage = [{id: 1}]
    store.updateItem({id: 999, item: {rating: 5}})
    store.updateItemField({id: 999, field: 'rating', value: 1})
    store.removeTagFromItem({itemId: 999, tagId: 1})
    expect(store.cardRevision[999]).toBeUndefined()
    store.bumpCardRevision(1)
    expect(store.cardRevision[1]).toBe(1)
  })

  it('refreshes lookups on replacement, append, removal and ID changes', () => {
    const store = useItemsStore()
    store.itemsOnPage = [{id: 1}]
    const first = store.pageItemsById
    store.itemsOnPage.push({id: 2})
    expect(store.pageItemsById).not.toBe(first)
    expect(store.pageItemsById.get(2)).toBe(store.itemsOnPage[1])
    store.itemsOnPage[0].id = 3
    expect(store.pageItemsById.has(1)).toBe(false)
    expect(store.pageItemsById.get(3)).toBe(store.itemsOnPage[0])
    store.itemsOnPage.splice(1, 1)
    expect(store.pageItemsById.has(2)).toBe(false)
    store.itemsOnPage = [{id: 4}]
    expect(store.pageItemsById.has(3)).toBe(false)
    store.updateItemField({id: 4, field: 'rating', value: 2})
    expect(store.itemsOnPage[0].rating).toBe(2)
    store.updateItem({id: 999, item: {rating: 5}})
    expect(store.itemsOnPage[0].rating).toBe(2)
  })
})
