import {beforeEach, describe, expect, it, vi} from 'vitest'

const mocks = vi.hoisted(() => ({
  push: vi.fn(async () => undefined),
  route: {path: '/media', query: {mediaTypeId: '1'} as Record<string, string>},
  filters: [] as Array<Record<string, unknown>>,
  updateState: vi.fn(),
  reloadItems: vi.fn(async () => undefined),
  commandsRegistered: true,
  mediaTypes: [{id: 1, hidden: false}],
}))

vi.mock('vue-router', () => ({
  useRouter: () => ({push: mocks.push}),
  useRoute: () => mocks.route,
}))

vi.mock('@/stores/app', () => ({
  useAppStore: () => ({mediaTypes: mocks.mediaTypes}),
}))

vi.mock('@/stores/items', () => ({
  useItemsStore: () => ({
    get filters() { return mocks.filters },
    set filters(value: Array<Record<string, unknown>>) { mocks.filters = value },
    environment: {media_type_id: 1},
    updateState: mocks.updateState,
  }),
}))

vi.mock('@/composable/itemsPageCommands', () => ({
  useItemsPageCommands: () => ({reloadItems: mocks.reloadItems}),
  isItemsPageCommandsRegistered: () => mocks.commandsRegistered,
}))

vi.mock('@/services/formatUtils', () => ({
  getFilterObject: (obj: Record<string, unknown>) => ({
    id: null,
    param: null,
    type: null,
    cond: null,
    val: null,
    note: null,
    active: true,
    lock: false,
    order: null,
    clientKey: 'test',
    ...obj,
  }),
}))

vi.mock('@/composable/useLibraryNavItems', () => ({
  mediaTypePath: (id: number | string) => `/media?mediaTypeId=${id}`,
}))

import {BROWSER_SIDEBAR_TAG_NOTE, useBrowserTagFilter} from '@/composable/useBrowserTagFilter'

describe('useBrowserTagFilter', () => {
  beforeEach(() => {
    mocks.push.mockClear()
    mocks.updateState.mockClear()
    mocks.reloadItems.mockClear()
    mocks.filters = [{
      param: 'path',
      type: 'string',
      cond: 'includes',
      val: '/Movies',
      note: null,
      active: true,
    }]
    mocks.route.path = '/media'
    mocks.route.query = {mediaTypeId: '1'}
    mocks.commandsRegistered = true
  })

  it('exports the sidebar filter note', () => {
    expect(BROWSER_SIDEBAR_TAG_NOTE).toBe('browser-sidebar-tag')
  })

  it('applies a tag filter and reloads the grid without dropping other filters', async () => {
    const {filterByTag, isTagFilterActive} = useBrowserTagFilter()

    await filterByTag({id: 42, metaId: 7})

    expect(mocks.push).not.toHaveBeenCalled()
    expect(mocks.updateState).toHaveBeenCalledWith({key: 'page', value: 1})
    expect(mocks.reloadItems).toHaveBeenCalledTimes(1)
    expect(mocks.filters).toHaveLength(2)
    expect(mocks.filters[0]).toMatchObject({param: 'path'})
    expect(mocks.filters[1]).toMatchObject({
      param: 7,
      metaId: 7,
      type: 'array',
      cond: 'in all',
      val: [42],
      note: BROWSER_SIDEBAR_TAG_NOTE,
      active: true,
    })
    expect(isTagFilterActive(42)).toBe(true)
  })

  it('replaces a previous sidebar tag filter', async () => {
    mocks.filters = [{
      param: 7,
      type: 'array',
      cond: 'in all',
      val: [11],
      note: BROWSER_SIDEBAR_TAG_NOTE,
      active: true,
    }]
    const {filterByTag} = useBrowserTagFilter()

    await filterByTag({id: 99, metaId: 7})

    expect(mocks.filters).toHaveLength(1)
    expect(mocks.filters[0]).toMatchObject({val: [99], note: BROWSER_SIDEBAR_TAG_NOTE})
  })

  it('navigates to a media page before applying when needed', async () => {
    mocks.route.path = '/home'
    mocks.route.query = {}
    const {filterByTag} = useBrowserTagFilter()

    await filterByTag({id: 5, metaId: 3})

    expect(mocks.push).toHaveBeenCalledWith('/media?mediaTypeId=1')
    expect(mocks.reloadItems).toHaveBeenCalled()
    expect(mocks.filters.at(-1)).toMatchObject({val: [5], metaId: 3})
  })
})
