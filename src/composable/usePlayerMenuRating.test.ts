import {createPinia, setActivePinia} from 'pinia'
import {effectScope, nextTick, ref, type EffectScope} from 'vue'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {usePlayerStore} from '@/stores/player'
import {useItemsStore} from '@/stores/items'
import {usePlayerMenuRating} from './usePlayerMenuRating'

const mocks = vi.hoisted(() => ({
  getMediaItems: vi.fn(),
  updateEntity: vi.fn(),
  getItemsFromDb: vi.fn(),
  notifyRequestError: vi.fn(),
}))

vi.mock('@/services/typedApi', () => ({typedApi: {
  getMediaItems: mocks.getMediaItems,
  updateEntity: mocks.updateEntity,
}}))
vi.mock('@/composable/itemsListSync', () => ({useItemsListSync: () => ({getItemsFromDb: mocks.getItemsFromDb})}))
vi.mock('@/services/requestErrorNotice', () => ({notifyRequestError: mocks.notifyRequestError}))

const flush = async () => {
  await nextTick()
  await new Promise((resolve) => setTimeout(resolve, 0))
  await nextTick()
}

describe('usePlayerMenuRating', () => {
  let scope: EffectScope

  beforeEach(() => {
    vi.resetAllMocks()
    setActivePinia(createPinia())
    mocks.getMediaItems.mockResolvedValue({data: {items: [{id: 7, rating: 2, favorite: false}]}})
    mocks.updateEntity.mockResolvedValue({})
    scope = effectScope()
  })

  afterEach(() => {
    scope.stop()
    vi.restoreAllMocks()
    window.history.replaceState({}, '', '/')
  })

  function setup() {
    const player = usePlayerStore()
    player.setPlaylistItems([{id: 7}, {id: 8, rating: 1}, {id: 7, segmentStart: 5}])
    player.nowPlaying = 0
    player.media = {id: 7}
    const open = ref(false)
    const controls = scope.run(() => usePlayerMenuRating(open))!
    return {player, open, controls, items: useItemsStore()}
  }

  it('loads saved values only when the menu opens', async () => {
    const {open, controls} = setup()
    expect(mocks.getMediaItems).not.toHaveBeenCalled()
    open.value = true
    await flush()
    expect(controls.rating.value).toBe(2)
    expect(controls.favorite.value).toBe(false)
    expect(controls.disabled.value).toBe(false)
  })

  it('saves rating and favorite and synchronizes the player and library', async () => {
    const {player, open, controls, items} = setup()
    items.type = 'media'
    const update = vi.spyOn(items, 'updateItemField')
    open.value = true
    await flush()

    await controls.setRating(4.5)
    await controls.toggleFavorite()

    expect(mocks.updateEntity).toHaveBeenNthCalledWith(1, 'media', 7, {rating: 4.5})
    expect(mocks.updateEntity).toHaveBeenNthCalledWith(2, 'media', 7, {favorite: 1})
    expect(player.media).toMatchObject({rating: 4.5, favorite: true})
    expect(player.playlist[2]).toMatchObject({rating: 4.5, favorite: true, segmentStart: 5})
    expect(update).toHaveBeenCalledWith({id: 7, field: 'rating', value: 4.5})
    expect(update).toHaveBeenCalledWith({id: 7, field: 'favorite', value: 1})
  })

  it('refreshes the main library from the separate player window', async () => {
    window.history.replaceState({}, '', '/?player=true')
    const {open, controls, items} = setup()
    items.type = 'media'
    open.value = true
    await flush()
    await controls.toggleFavorite()
    expect(mocks.getItemsFromDb).toHaveBeenCalledWith({ids: [7], type: 'media'})
  })

  it('applies a pending save to the original media after playback changes', async () => {
    const {player, open, controls} = setup()
    open.value = true
    await flush()
    let finish!: () => void
    mocks.updateEntity.mockReturnValue(new Promise<void>((resolve) => { finish = resolve }))
    const saving = controls.setRating(5)
    player.nowPlaying = 1
    await nextTick()
    mocks.getMediaItems.mockResolvedValue({data: {items: [{id: 8, rating: 1, favorite: false}]}})
    finish()
    await saving
    await flush()
    expect(player.playlist[0].rating).toBe(5)
    expect(controls.rating.value).toBe(1)
  })

  it('keeps previous values and reports a failed save', async () => {
    const {open, controls} = setup()
    open.value = true
    await flush()
    const error = new Error('failed')
    mocks.updateEntity.mockRejectedValue(error)
    vi.spyOn(console, 'error').mockImplementation(() => {})
    await controls.toggleFavorite()
    expect(controls.favorite.value).toBe(false)
    expect(mocks.notifyRequestError).toHaveBeenCalledWith(error)
    expect(controls.disabled.value).toBe(false)
  })

  it('does not overwrite a new value with an earlier refresh', async () => {
    const {player, open, controls} = setup()
    player.playlist[0].rating = 1
    player.playlist[0].favorite = false
    let finish!: (value: unknown) => void
    mocks.getMediaItems.mockReturnValue(new Promise((resolve) => { finish = resolve }))
    open.value = true
    await nextTick()
    await controls.setRating(5)
    finish({data: {items: [{id: 7, rating: 2, favorite: false}]}})
    await flush()
    expect(controls.rating.value).toBe(5)
  })
})
