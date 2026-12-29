import {beforeEach, describe, expect, it, vi} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'
import {useItemsStore} from './items'

const mocks = vi.hoisted(() => ({getMarkIds: vi.fn(), getMediaIds: vi.fn(), postItemsList: vi.fn()}))
vi.mock('@/services/typedApi', () => ({typedApi: mocks}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({mediaTypes: []})}))

beforeEach(() => {setActivePinia(createPinia()); vi.clearAllMocks()})

describe('shared selection actions', () => {
  it('selects markers beyond the loaded page only for the full selection', async () => {
    const store = useItemsStore()
    store.type = 'mark'
    store.itemsOnPage = [{id: 8}] as typeof store.itemsOnPage
    store.selectAllOnPage()
    expect(store.selection).toEqual([8])
    mocks.getMarkIds.mockResolvedValueOnce({data: {ids: [8, 9]}})
    await store.selectAllFiltered()
    expect(store.selection).toEqual([8, 9])
  })

  it('shares a cached lookup and refreshes it after replacement and in-place edits', () => {
    const store = useItemsStore()
    store.selection = [9, 3]
    const ids = store.selectedIds
    expect([...ids]).toEqual([9, 3])
    expect(store.selectedIds).toBe(ids)
    store.selected_last = 9
    expect(store.selectedIds).toBe(ids)

    store.selection.push(1)
    expect(store.selectedIds.has(1)).toBe(true)
    expect(store.selectedIds).not.toBe(ids)
    store.selection.splice(0, 1)
    expect(store.selectedIds.has(9)).toBe(false)
    store.selection = [2]
    expect([...store.selectedIds]).toEqual([2])
    store.clearSelection()
    expect(store.selectedIds.size).toBe(0)
  })

  it('checks page selection through the shared lookup without scanning the selection per item', () => {
    const store = useItemsStore()
    store.selection = Array.from({length: 100_000}, (_, index) => index + 1)
    store.itemsOnPage = [{id: 100_000}, {id: 50_000}]
    const scan = vi.spyOn(store.selection, 'includes')
    expect(store.isAllSelectedOnPage).toBe(true)
    store.itemsOnPage.push({id: 100_001})
    expect(store.isAllSelectedOnPage).toBe(false)
    expect(scan).not.toHaveBeenCalled()
    store.itemsOnPage = []
    expect(store.isAllSelectedOnPage).toBe(false)
  })

  it('adds a page idempotently and preserves selected files from other pages', () => {
    const store = useItemsStore()
    store.itemsOnPage = [{id: 3}, {id: 1}]
    store.selection = [9, 3]
    store.selectAllOnPage()
    store.selectAllOnPage()
    expect(store.selection).toEqual([9, 3, 1])
    expect(store.isSelect).toBe(true)
  })

  it('focuses one card and drops the rest of a multi-selection', () => {
    const store = useItemsStore()
    store.selection = [1, 2]
    store.isSelect = true
    store.selected_last = 2
    store.selectionAnchor = 1
    store.focusForInspector({id: 3})
    expect(store.selection).toEqual([3])
    expect(store.isSelect).toBe(false)
    expect(store.selected_last).toBe(3)
    expect(store.selectionAnchor).toBe(null)
  })

  it('clears the selection and stays in select mode', () => {
    const store = useItemsStore()
    store.selection = [1, 2]
    store.isSelect = true
    store.selected_last = 2
    store.selectionAnchor = 1
    store.clearSelectionKeepMode()
    expect(store.selection).toEqual([])
    expect(store.isSelect).toBe(true)
    expect(store.selected_last).toBe(null)
    expect(store.selectionAnchor).toBe(null)
  })

  it('selects one card for a context menu without leaving select mode', () => {
    const store = useItemsStore()
    store.selection = [1, 2]
    store.isSelect = true
    store.selected_last = 2
    store.selectionAnchor = 1
    store.selectSingle({id: 3})
    expect(store.selection).toEqual([3])
    expect(store.isSelect).toBe(true)
    expect(store.selected_last).toBe(3)
    expect(store.selectionAnchor).toBe(null)
  })

  it('toggles a card in select mode without leaving the mode', () => {
    const store = useItemsStore()
    store.isSelect = true
    store.selection = [1]
    store.toggleSelect(null, {id: 2})
    expect(store.selection).toEqual([1, 2])
    expect(store.isSelect).toBe(true)
    store.toggleSelect(null, {id: 1})
    expect(store.selection).toEqual([2])
    expect(store.isSelect).toBe(true)
  })

  it('uses displayed order for Shift-click, preserves other pages, and shrinks the range', () => {
    const store = useItemsStore()
    store.entities = [{id: 1}, {id: 2}, {id: 3}, {id: 4}, {id: 9}]
    store.itemsOnPage = [{id: 4}, {id: 2}, {id: 3}, {id: 1}]
    store.selection = [9]
    store.toggleSelect(null, {id: 4})
    store.toggleSelect({shiftKey: true} as MouseEvent, {id: 1})
    expect(store.selection).toEqual([9, 4, 2, 3, 1])
    expect(store.selected_last).toBe(1)
    expect(store.selectionTrail).toEqual([9, 4, 2, 3, 1])
    store.selectRange(4, 2)
    expect(store.selection).toEqual([9, 4, 2])
    expect(store.selected_last).toBe(2)
    expect(store.selectionTrail).toEqual([9, 4, 2])
  })

  it('remembers a backward mouse range by the card where the gesture ended', () => {
    const store = useItemsStore()
    store.itemsOnPage = [{id: 1}, {id: 2}, {id: 3}, {id: 4}, {id: 5}]
    store.isSelect = true
    store.toggleSelect({} as MouseEvent, {id: 5})
    store.toggleSelect({shiftKey: true} as MouseEvent, {id: 2})
    expect(store.selection).toEqual([2, 3, 4, 5])
    expect(store.selected_last).toBe(2)
    expect(store.selectionTrail).toEqual([5, 4, 3, 2])
  })

  it('Ctrl+Shift adds a range without replacing independently selected files', () => {
    const store = useItemsStore()
    store.itemsOnPage = [{id: 1}, {id: 2}, {id: 3}, {id: 4}]
    store.selection = [4, 9]
    store.selectionAnchor = 1
    store.toggleSelect({shiftKey: true, ctrlKey: true} as MouseEvent, {id: 2})
    expect(store.selection).toEqual([4, 9, 1, 2])
  })

  it('drops a select-all set when a marquee starts a new selection', () => {
    const store = useItemsStore()
    store.itemsOnPage = [{id: 1}, {id: 2}, {id: 3}]
    store.totalFiltered = 5
    store.selection = [1, 2, 3, 4, 5]
    store.filterSelectionScope = {revision: 1, count: 5, filter: {}}
    store.applyMarqueeSelection([2], [1, 2, 3, 4, 5])
    expect(store.selection).toEqual([2])
    expect(store.selected_last).toBe(2)
    store.selection = [1, 2, 3, 4, 5]
    store.applyMarqueeSelection([2], [1, 2, 3, 4, 5], true)
    expect(store.selection).toEqual([1, 3, 4, 5])
  })

  it('replaces the current page for a marquee and keeps other pages', () => {
    const store = useItemsStore()
    store.itemsOnPage = [{id: 1}, {id: 2}, {id: 3}]
    store.selection = [9, 1]
    store.applyMarqueeSelection([2, 3], [9, 1])
    expect(store.selection).toEqual([9, 2, 3])
    expect(store.isSelect).toBe(true)
    expect(store.selected_last).toBe(3)
    expect(store.selectionAnchor).toBe(3)
    expect(store.selectionTrail).toEqual([9, 2, 3])
    store.applyMarqueeSelection([1, 3], [9, 1], true)
    expect(store.selection).toEqual([9, 3])
    store.applyMarqueeSelection([1, 2], [], false, [2, 1])
    expect(store.selection).toEqual([1, 2])
    expect(store.selected_last).toBe(1)
    expect(store.selectionTrail).toEqual([2, 1])
  })

  it('does not invent a range across unloaded pages when the old anchor is absent', () => {
    const store = useItemsStore()
    store.selection = [1]
    store.itemsOnPage = [{id: 3}, {id: 4}]
    store.selectRange(1, 4)
    expect(store.selection).toEqual([1, 4])
    expect(store.selectionAnchor).toBe(4)
  })

  it('ignores a late select-all response after clearing or editing the selection', async () => {
    const store = useItemsStore()
    store.type = 'media'
    let resolve!: (value: unknown) => void
    mocks.getMediaIds.mockImplementation(() => new Promise(done => {resolve = done}))
    const pending = store.selectAllFiltered()
    store.clearSelection()
    store.toggleSelect(null, {id: 7})
    resolve({data: {ids: [1, 2, 3]}})
    await pending
    expect(store.selection).toEqual([7])
  })

  it('selects matching tags beyond the loaded window', async () => {
    const store = useItemsStore()
    store.type = 'tag'
    store.environment.meta_id = 17
    store.entities = [{id: 2}]
    store.namePrefix = 'A'
    store.colorFilter = 'none'
    mocks.postItemsList.mockResolvedValue({data: {items: [{id: 1}, {id: 2}, {id: 3}]}})
    await store.selectAllFiltered()
    expect(mocks.postItemsList).toHaveBeenCalledWith('/api/tag/items/', expect.objectContaining({
      metaId: 17, namePrefix: 'A', colorFilter: 'none', idsOnly: true,
    }))
    expect(store.selection).toEqual([1, 2, 3])
    expect(store.isSelect).toBe(true)
  })

  it('uses filter join mode and limits select-all to an explicit search scope', async () => {
    const store = useItemsStore()
    store.type = 'media'
    store.filtersJoin = 'or'
    store.listScopeIds = [2, 3]
    mocks.getMediaIds.mockResolvedValue({data: {ids: [1, 2, 3, 4]}})
    await store.selectAllFiltered()
    expect(mocks.getMediaIds).toHaveBeenCalledWith(expect.objectContaining({filtersJoin: 'or'}))
    expect(store.selection).toEqual([2, 3])
  })
})
