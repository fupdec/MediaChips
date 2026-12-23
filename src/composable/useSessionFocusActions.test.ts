import {beforeEach, describe, expect, it, vi} from 'vitest'
import {useSessionFocusActions} from './useSessionFocusActions'

const mocks = vi.hoisted(() => ({
  focus: {tags: [] as Array<{tagId: number; metaId: number; name: string}>, namesLabel: 'tags'},
  items: {} as any, app: {} as any,
  postMedia: vi.fn(), postTag: vi.fn(), bulk: vi.fn(), notify: vi.fn(), refresh: vi.fn(),
}))
vi.mock('@/router', () => ({default: {push: vi.fn()}}))
vi.mock('@/stores/sessionFocus', () => ({useSessionFocusStore: () => mocks.focus}))
vi.mock('@/stores/items', () => ({useItemsStore: () => mocks.items}))
vi.mock('@/stores/app', () => ({useAppStore: () => mocks.app}))
vi.mock('@/stores/settings', () => ({useSettingsStore: () => ({locale: 'en'})}))
vi.mock('@/utils/openMediaList', () => ({useOpenMediaList: () => ({openMediaList: vi.fn()})}))
vi.mock('@/composable/itemsListSync', () => ({useItemsListSync: () => ({getItemsFromDb: mocks.refresh})}))
vi.mock('@/services/notificationService', () => ({setNotification: mocks.notify}))
vi.mock('@/services/typedApi', () => ({typedApi: {postTagsInMedia: mocks.postMedia, postTagsInTag: mocks.postTag, applyBulkMeta: mocks.bulk}}))

beforeEach(() => {
  vi.resetAllMocks()
  mocks.focus.tags = [{tagId: 10, metaId: 1, name: 'a'}, {tagId: 11, metaId: 2, name: 'b'}]
  // Tag 11 was moved from category 2 to 3 after it was put in the tray.
  mocks.app = {getTagById: (id: number) => ({id, metaId: id === 11 ? 3 : 1})}
  const loaded = new Map([[1, {id: 1, tags: [{tagId: 10}]}], [2, {id: 2, tags: []}]])
  mocks.items = {itemsOnPage: [], entities: [], getItemById: (id: number) => loaded.get(id), removeTagFromItem: vi.fn()}
})

describe('tag tray on many items', () => {
  it('links everything that is missing in one request', async () => {
    mocks.postMedia.mockImplementation(async (links: unknown[]) => ({data: links}))
    expect(await useSessionFocusActions().applyTrayToItems([1, 2], 'media')).toBe(3)
    expect(mocks.postMedia).toHaveBeenCalledTimes(1)
    expect(mocks.postMedia.mock.calls[0][0]).toEqual([
      {mediaId: 1, tagId: 11, metaId: 3}, {mediaId: 2, tagId: 10, metaId: 1}, {mediaId: 2, tagId: 11, metaId: 3},
    ])
    expect(mocks.refresh).toHaveBeenCalledWith({ids: [1, 2], type: 'media'})
  })

  it('never links a tag to itself', async () => {
    mocks.postTag.mockImplementation(async (links: unknown[]) => ({data: links}))
    await useSessionFocusActions().applyTrayToItems([10], 'tag')
    expect(mocks.postTag.mock.calls[0][0]).toEqual([{parentTagId: 10, tagId: 11, metaId: 3}])
  })

  it('removes the tray in one request and skips items known to have none of it', async () => {
    mocks.bulk.mockResolvedValue({data: {}})
    await useSessionFocusActions().removeTrayFromItems([1, 2, 99], 'media')
    expect(mocks.bulk).toHaveBeenCalledTimes(1)
    expect(mocks.bulk).toHaveBeenCalledWith({itemType: 'media', itemIds: [1, 99], changes: [
      {editType: 4, metaId: 1, metaType: 'array', value: [10]}, {editType: 4, metaId: 3, metaType: 'array', value: [11]},
    ]})
  })

  it('tells the user about failures and leaves the list as it was', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {})
    mocks.bulk.mockRejectedValue(new Error('offline'))
    mocks.postMedia.mockRejectedValue(new Error('offline'))
    const actions = useSessionFocusActions()
    expect(await actions.removeTrayFromItems([1], 'media')).toBe(0)
    expect(await actions.applyTrayToItems([2], 'media')).toBe(0)
    expect(mocks.items.removeTagFromItem).not.toHaveBeenCalled()
    expect(mocks.notify.mock.calls.map(([entry]) => entry.type)).toEqual(['error', 'error'])
    log.mockRestore()
  })
})
