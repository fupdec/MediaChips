import {beforeEach, describe, expect, it, vi} from 'vitest'
import {ref} from 'vue'
import {createPinia, setActivePinia} from 'pinia'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {typedApi} from '@/services/typedApi'
import {useItemsPageInit} from './useItemsPageInit'
import type {MediaType} from '@/types/media'
import type {Meta} from '@/types/stores'

vi.mock('vue-router', () => ({useRoute: () => ({query: {}})}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/services/typedApi', () => ({typedApi: {
  getMediaTypeById: vi.fn(),
  getMetaById: vi.fn(),
  postSavedFilterContext: vi.fn(),
  getAssignedMetaForMediaType: vi.fn(),
  getPinnedChildMeta: vi.fn(),
  fetchPageSettings: vi.fn(),
  putPageSetting: vi.fn(),
}}))

function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (reason: Error) => void
  const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no })
  return {promise, resolve, reject}
}

const video: MediaType = {id: 1, type: 'video', name: 'Videos', icon: 'video'}
const settings = {page: 1, view: 1, limit: 101, size: 2.25, sortBy: 'name', sortDir: 'asc', firstChar: 'none'}
const saved = {id: 15, filtersJoin: 'or', filters: [{param: 'favorite', type: 'boolean', cond: 'is', val: true}]}

function setup() {
  const app = useAppStore()
  const items = useItemsStore()
  app.localhost = 'http://localhost:12321'
  items.updateEnvironment({media_type_id: 1, meta_id: null, tag_id: null, tab_id: null})
  app.mediaTypes = [video]
  const mediaType = ref<MediaType | null>(null)
  const meta = ref<Meta | null>(null)
  const init = useItemsPageInit({props: {items_type: 'media', mediaTypeId: 1}, mediaType, meta})
  const getItemsFromDb = vi.fn(async () => {})
  const deps = {disposeListFetching: vi.fn(), resetMediaListState: vi.fn(), getItemsFromDb}
  return {app, items, mediaType, init, deps}
}

beforeEach(() => {
  setActivePinia(createPinia())
  vi.resetAllMocks()
  vi.mocked(typedApi.postSavedFilterContext).mockResolvedValue({data: [saved, false]} as never)
  vi.mocked(typedApi.getAssignedMetaForMediaType).mockResolvedValue({data: []} as never)
  vi.mocked(typedApi.fetchPageSettings).mockResolvedValue({data: [settings, false]} as never)
  vi.mocked(typedApi.putPageSetting).mockResolvedValue({} as never)
})

describe('items page startup', () => {
  it('starts independent reads together but requests cards only after all settings and filters are applied', async () => {
    const f = setup()
    const filters = deferred<never>(), page = deferred<never>(), pinned = deferred<never>()
    vi.mocked(typedApi.postSavedFilterContext).mockReturnValue(filters.promise)
    vi.mocked(typedApi.fetchPageSettings).mockReturnValue(page.promise)
    vi.mocked(typedApi.getAssignedMetaForMediaType).mockReturnValue(pinned.promise)
    const pending = f.init.init(f.deps)
    expect(typedApi.postSavedFilterContext).toHaveBeenCalledTimes(1)
    expect(typedApi.fetchPageSettings).toHaveBeenCalledTimes(1)
    expect(typedApi.getAssignedMetaForMediaType).toHaveBeenCalledTimes(1)
    expect(typedApi.getMediaTypeById).not.toHaveBeenCalled()
    page.resolve({data: [settings, false]} as never)
    filters.resolve({data: [saved, false]} as never)
    await Promise.resolve()
    expect(f.deps.getItemsFromDb).not.toHaveBeenCalled()
    pinned.resolve({data: []} as never)
    await pending
    expect(f.deps.getItemsFromDb).toHaveBeenCalledTimes(1)
    expect(f.items).toMatchObject({limit: 101, size: 2.25, sortBy: 'name', sortDir: 'asc', filtersJoin: 'or', filters: saved.filters})
    expect(f.mediaType.value).toEqual(video)
    expect(f.mediaType.value).not.toBe(f.app.mediaTypes[0])
    expect(typedApi.putPageSetting).not.toHaveBeenCalled()
  })

  it('fetches a missing media type without serializing the other reads behind it', async () => {
    const f = setup()
    f.app.mediaTypes = []
    const media = deferred<never>()
    vi.mocked(typedApi.getMediaTypeById).mockReturnValue(media.promise)
    const pending = f.init.init(f.deps)
    expect(typedApi.getMediaTypeById).toHaveBeenCalledWith(1)
    expect(typedApi.fetchPageSettings).toHaveBeenCalledTimes(1)
    expect(typedApi.postSavedFilterContext).toHaveBeenCalledTimes(1)
    expect(f.deps.getItemsFromDb).not.toHaveBeenCalled()
    media.resolve({data: video} as never)
    await pending
    expect(f.deps.getItemsFromDb).toHaveBeenCalledTimes(1)
  })

  it('does not issue an unfiltered list request if a required read fails', async () => {
    const f = setup()
    vi.mocked(typedApi.fetchPageSettings).mockRejectedValue(new Error('offline'))
    await expect(f.init.init(f.deps)).rejects.toThrow('offline')
    expect(f.deps.getItemsFromDb).not.toHaveBeenCalled()
    expect(f.init.isFiltersReady.value).toBe(false)
  })

  it('preserves sorting by an assigned custom field on the first request', async () => {
    const f = setup()
    vi.mocked(typedApi.getAssignedMetaForMediaType).mockResolvedValue({data: [{meta: {id: 27, type: 'number', name: 'Score'}}]} as never)
    vi.mocked(typedApi.fetchPageSettings).mockResolvedValue({data: [{...settings, sortBy: '27', sortDir: 'desc'}, false]} as never)
    f.deps.getItemsFromDb.mockImplementation(async () => {
      expect(f.items.sortBy).toBe('27')
      expect(f.items.sortDir).toBe('desc')
      expect(f.items.filters).toEqual(saved.filters)
    })
    await f.init.init(f.deps)
    expect(f.deps.getItemsFromDb).toHaveBeenCalledTimes(1)
    expect(typedApi.putPageSetting).not.toHaveBeenCalled()
  })

  it('waits for required sort normalization writes before starting the list', async () => {
    const f = setup()
    vi.mocked(typedApi.fetchPageSettings).mockResolvedValue({data: [{...settings, firstChar: 'firstLetter', sortBy: 'createdAt'}, false]} as never)
    const write = deferred<never>()
    vi.mocked(typedApi.putPageSetting).mockReturnValue(write.promise)
    const pending = f.init.init(f.deps)
    await vi.waitFor(() => expect(typedApi.putPageSetting).toHaveBeenCalled())
    expect(f.deps.getItemsFromDb).not.toHaveBeenCalled()
    write.resolve({} as never)
    await pending
    expect(f.items.sortBy).toBe('name')
    expect(f.deps.getItemsFromDb).toHaveBeenCalledTimes(1)
  })
})
