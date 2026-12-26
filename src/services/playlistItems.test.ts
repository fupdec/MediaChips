import {beforeEach, describe, expect, it, vi} from 'vitest'

const api = vi.hoisted(() => ({getSavedFilterMedia: vi.fn(), getMediaInPlaylist: vi.fn(), findSavedFiltersHydrated: vi.fn()}))
vi.mock('@/services/typedApi', () => ({typedApi: api}))

import {loadPlaylistItems, loadSmartPlaylistFilter} from './playlistItems'

describe('loadPlaylistItems', () => {
  beforeEach(() => vi.clearAllMocks())

  it('returns the media of a manual playlist in order and skips links without media', async () => {
    api.getMediaInPlaylist.mockResolvedValue({data: [
      {mediaId: 2, media: {id: 2, name: 'b'}}, {mediaId: 9, media: null}, {mediaId: 1, media: {id: 1, name: 'a', tags: [{id: 5}]}},
    ]})
    const items = await loadPlaylistItems('manual', 4)
    expect(api.getMediaInPlaylist).toHaveBeenCalledWith(4)
    expect(items).toMatchObject([{id: 2, tags: [], values: [], key: '2'}, {id: 1, tags: [{id: 5}], key: '1'}])
  })

  it('asks for the playback list of a smart playlist', async () => {
    api.getSavedFilterMedia.mockResolvedValue({data: {items: [{id: 3}], count: 1}})
    expect((await loadPlaylistItems('smart', 7)).map((item) => item.id)).toEqual([3])
    expect(api.getSavedFilterMedia).toHaveBeenCalledWith(7, {mode: 'play'})
  })
})

describe('loadSmartPlaylistFilter', () => {
  it('finds the conditions whatever list was opened last', async () => {
    const filters = [{param: 'rating', type: 'rating', cond: '>', val: '4'}]
    api.findSavedFiltersHydrated.mockResolvedValue({data: [{id: 1, filters: []}, {id: 7, filtersJoin: 'or', filters}]})
    expect(await loadSmartPlaylistFilter(7)).toMatchObject({filtersJoin: 'or', filters})
    expect(api.findSavedFiltersHydrated).toHaveBeenCalledWith({})
    expect(await loadSmartPlaylistFilter(8)).toBeNull()
  })
})
