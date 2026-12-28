import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, shallowRef, type App} from 'vue'
import {createPinia, setActivePinia} from 'pinia'
import {useItemsStore} from '@/stores/items'
import {usePlayerStore} from '@/stores/player'
import {useAppStore} from '@/stores/app'
import {useReviewModeStore} from '@/stores/reviewMode'
import {useDialogsStore} from '@/stores/dialogs'
import {usePlayerHotkeys} from './usePlayerHotkeys'
import {usePlayerKeyboardRating} from './usePlayerKeyboardRating'
import {useLibraryKeyboardRating} from './useLibraryKeyboardRating'
import {handlePlayerKeydown} from '@/utils/playerHotkeys'

const mocks = vi.hoisted(() => ({
  route: null as any,
  updateEntity: vi.fn(),
  applyBulkMeta: vi.fn(),
  getItemsFromDb: vi.fn(),
  notifyRequestError: vi.fn(),
}))

vi.mock('vue-router', async importOriginal => ({
  ...await importOriginal<typeof import('vue-router')>(),
  useRouter: () => ({currentRoute: mocks.route}),
}))
vi.mock('@/services/typedApi', () => ({typedApi: {
  updateEntity: mocks.updateEntity,
  applyBulkMeta: mocks.applyBulkMeta,
}}))
vi.mock('@/composable/itemsListSync', () => ({useItemsListSync: () => ({getItemsFromDb: mocks.getItemsFromDb})}))
vi.mock('@/services/requestErrorNotice', () => ({notifyRequestError: mocks.notifyRequestError}))
vi.mock('@/i18n/loadLocale', () => ({i18n: {global: {
  t: (key: string, params?: Record<string, unknown>) => {
    if (key === 'review_mode.status_rating') return `Rating ${params?.rating}`
    if (key === 'review_mode.status_rating_cleared') return 'Rating cleared'
    if (key === 'keyboard_shortcuts.rating_selected_count') return `Selected: ${params?.count}`
    return key
  },
}}}))

let app: App | undefined
let root: HTMLElement
let library: ReturnType<typeof useLibraryKeyboardRating>
const openAddingMark = vi.fn()
const showControls = vi.fn()

const flush = async () => {
  for (let i = 0; i < 5; i++) await new Promise((resolve) => setTimeout(resolve, 0))
  await nextTick()
}

function mount() {
  const pinia = createPinia()
  setActivePinia(pinia)
  root = document.createElement('div')
  document.body.appendChild(root)
  app = createApp({setup() {
    library = useLibraryKeyboardRating()
    const player = usePlayerStore()
    const {setRating} = usePlayerKeyboardRating()
    const hotkeys = usePlayerHotkeys(() => ({
      playerStore: player,
      openAddingMark,
      showControls,
      setRating: (rating) => { void setRating(rating) },
    }))
    hotkeys.attach()
    return () => h('div')
  }})
  app.use(pinia)
  app.mount(root)
  const items = useItemsStore()
  items.type = 'media'
  items.itemsOnPage = [{id: 7, rating: 1}, {id: 8, rating: 2}, {id: 9, rating: 3}]
  const player = usePlayerStore()
  player.setPlaylistItems([{id: 7, rating: 1}, {id: 8, rating: 2}])
  player.media = {id: 7, rating: 1}
  return {items, player}
}

function key(code: string, modifiers: KeyboardEventInit = {}, target: EventTarget = window) {
  const event = new KeyboardEvent('keydown', {code, bubbles: true, cancelable: true, ...modifiers})
  target.dispatchEvent(event)
  return event
}

beforeEach(() => {
  vi.resetAllMocks()
  mocks.route = shallowRef({path: '/media', fullPath: '/media'})
  mocks.updateEntity.mockResolvedValue({})
  mocks.applyBulkMeta.mockResolvedValue({})
})

afterEach(() => {
  app?.unmount()
  app = undefined
  root?.remove()
  document.body.innerHTML = ''
  window.history.replaceState({}, '', '/')
  vi.restoreAllMocks()
})

describe('keyboard rating in the player', () => {
  it('sets and clears the current rating with digits and creates marks with B', async () => {
    const {items, player} = mount()
    player.active = true
    items.selection = [9]

    expect(key('Digit1', {key: '1'}).defaultPrevented).toBe(true)
    await flush()
    expect(mocks.updateEntity).toHaveBeenLastCalledWith('media', 7, {rating: 1})
    expect(player.statusText).toBe('Rating 1  ★☆☆☆☆')

    key('Digit5')
    await flush()
    expect(player.media?.rating).toBe(5)
    expect(player.playlist[0].rating).toBe(5)
    expect(items.itemsOnPage[0].rating).toBe(5)
    expect(items.itemsOnPage[2].rating).toBe(3)

    key('Digit0', {shiftKey: true})
    await flush()
    expect(mocks.updateEntity).toHaveBeenLastCalledWith('media', 7, {rating: 0})
    expect(player.statusText).toBe('Rating cleared')
    expect(openAddingMark).not.toHaveBeenCalled()
    expect(showControls).not.toHaveBeenCalled()

    key('KeyB')
    key('KeyB', {shiftKey: true})
    key('KeyB', {ctrlKey: true})
    key('KeyB', {metaKey: true})
    key('KeyB', {altKey: true})
    key('KeyB', {repeat: true})
    expect(openAddingMark.mock.calls).toEqual([['bookmark'], ['favorite']])
    await flush()

    key('Digit3', {shiftKey: true})
    await flush()
    expect(mocks.updateEntity).toHaveBeenLastCalledWith('media', 7, {rating: 3})

    mocks.updateEntity.mockClear()
    key('Digit0')
    key('Digit4', {ctrlKey: true})
    await flush()
    expect(mocks.updateEntity).not.toHaveBeenCalled()
  })

  it('does not fall back to marker or picture actions for playback-only media', async () => {
    const {player} = mount()
    player.active = true
    player.setPlaylistItems([{id: 0}])
    player.media = {id: 0}
    key('Digit1')
    key('Digit0', {shiftKey: true})
    await flush()
    expect(mocks.updateEntity).not.toHaveBeenCalled()
    expect(openAddingMark).not.toHaveBeenCalled()
    expect(handlePlayerKeydown(new KeyboardEvent('keydown', {code: 'Digit2'}), {
      playerStore: {active: true},
      openAddingMark,
    })).toBe(false)
    expect(openAddingMark).not.toHaveBeenCalled()
  })

  it('refreshes the library from a separate player window', async () => {
    window.history.replaceState({}, '', '/?player=true')
    const {player} = mount()
    player.active = true
    key('Numpad3')
    await flush()
    expect(mocks.getItemsFromDb).toHaveBeenCalledWith({ids: [7], type: 'media', patch: {rating: 3}})
  })

  it('saves to the original video and hides its hint after switching videos', async () => {
    const {player} = mount()
    player.active = true
    let finish!: () => void
    mocks.updateEntity.mockReturnValueOnce(new Promise<void>((resolve) => { finish = resolve }))
    key('Digit4')
    await flush()
    player.nowPlaying = 1
    player.media = {id: 8, rating: 2}
    finish()
    await flush()
    expect(player.playlist[0].rating).toBe(4)
    expect(player.media.rating).toBe(2)
    expect(player.statusText).toBe('')
  })

  it('ignores shortcuts while editing or adding marks', async () => {
    const {player} = mount()
    player.active = true
    const dialogs = useDialogsStore()
    dialogs.markAdding.show = true
    key('Digit4')
    dialogs.markAdding.show = false
    player.setKeyboardBlocked('edit', true)
    key('Digit4')
    player.setKeyboardBlocked('edit', false)
    const input = document.createElement('input')
    root.appendChild(input)
    key('Digit4', {}, input)
    await flush()
    expect(mocks.updateEntity).not.toHaveBeenCalled()
  })
})

describe('keyboard rating in the library', () => {
  it('rates and clears all selected media and keeps the selection', async () => {
    const {items, player} = mount()
    items.selection = [7, 8]
    items.isSelect = true

    expect(key('Digit4').defaultPrevented).toBe(true)
    await flush()
    expect(mocks.applyBulkMeta).toHaveBeenCalledWith({
      itemType: 'media',
      itemIds: [7, 8],
      changes: [],
      presetChanges: [{field: 'rating', editType: 2, value: 4}],
    })
    expect(items.itemsOnPage.map((item) => item.rating)).toEqual([4, 4, 3])
    expect(player.playlist.map((item) => item.rating)).toEqual([4, 4])
    expect(items.selection).toEqual([7, 8])
    expect(library.hint.value).toBe('Rating 4  ★★★★☆ · Selected: 2')

    key('Digit0', {shiftKey: true})
    await flush()
    expect(mocks.applyBulkMeta).toHaveBeenLastCalledWith({
      itemType: 'media',
      itemIds: [7, 8],
      changes: [],
      presetChanges: [{field: 'rating', editType: 1}],
    })
    expect(items.itemsOnPage.map((item) => item.rating)).toEqual([0, 0, 3])
    expect(library.hint.value).toBe('Rating cleared · Selected: 2')
  })

  it('rates a single focused card and removes the hint automatically', async () => {
    const {items} = mount()
    items.focusForInspector({id: 8})
    await nextTick()
    key('Digit2')
    await flush()
    expect(mocks.updateEntity).toHaveBeenCalledWith('media', 8, {rating: 2})
    expect(library.hint.value).toBe('Rating 2  ★★☆☆☆')

    vi.useFakeTimers()
    try {
      key('Digit3', {shiftKey: true})
      await vi.advanceTimersByTimeAsync(0)
      expect(library.hint.value).toBe('Rating 3  ★★★☆☆')
      await vi.advanceTimersByTimeAsync(1800)
      expect(library.hint.value).toBe('')
    } finally {
      vi.useRealTimers()
    }
  })

  it('ignores unselected cards, tags, other pages and other modifiers', async () => {
    const {items} = mount()
    items.selected_last = 7
    key('Digit3', {shiftKey: true})

    items.selection = [7]
    key('Digit0')
    key('Digit3', {ctrlKey: true})
    key('Digit6', {shiftKey: true})
    key('Digit3', {shiftKey: true, ctrlKey: true})
    key('Digit3', {shiftKey: true, metaKey: true})
    key('Digit3', {shiftKey: true, altKey: true})
    key('Digit3', {shiftKey: true, repeat: true})

    items.type = 'tag'
    key('Digit3', {shiftKey: true})
    items.type = 'media'

    mocks.route.value = {path: '/settings', fullPath: '/settings'}
    key('Digit3', {shiftKey: true})
    await flush()
    expect(mocks.updateEntity).not.toHaveBeenCalled()
    expect(mocks.applyBulkMeta).not.toHaveBeenCalled()
  })

  it('ignores typing, dialogs, review mode and a locked app', async () => {
    const {items} = mount()
    items.selection = [7]
    const input = document.createElement('input')
    root.appendChild(input)
    key('Digit3', {shiftKey: true}, input)

    const overlay = document.createElement('div')
    overlay.className = 'v-overlay v-dialog v-overlay--active'
    document.body.appendChild(overlay)
    key('Digit3', {shiftKey: true})
    overlay.remove()

    const review = useReviewModeStore()
    review.active = true
    key('Digit3', {shiftKey: true})
    review.active = false

    useAppStore().isLocked = true
    key('Digit3', {shiftKey: true})
    await flush()
    expect(mocks.updateEntity).not.toHaveBeenCalled()
  })

  it('serializes quick changes so the last rating wins', async () => {
    const {items} = mount()
    items.selection = [7]
    let finish!: () => void
    mocks.updateEntity.mockReturnValueOnce(new Promise<void>((resolve) => { finish = resolve }))
    key('Digit2', {shiftKey: true})
    key('Digit5', {shiftKey: true})
    await flush()
    expect(mocks.updateEntity).toHaveBeenCalledTimes(1)
    finish()
    await flush()
    expect(mocks.updateEntity.mock.calls).toEqual([
      ['media', 7, {rating: 2}],
      ['media', 7, {rating: 5}],
    ])
    expect(items.itemsOnPage[0].rating).toBe(5)
    expect(library.hint.value).toBe('Rating 5  ★★★★★')
  })

  it('keeps the previous rating and reports a failed save', async () => {
    const {items} = mount()
    items.selection = [7]
    const error = new Error('failed')
    mocks.updateEntity.mockRejectedValueOnce(error)
    vi.spyOn(console, 'error').mockImplementation(() => {})
    key('Digit5', {shiftKey: true})
    await flush()
    expect(items.itemsOnPage[0].rating).toBe(1)
    expect(library.hint.value).toBe('')
    expect(mocks.notifyRequestError).toHaveBeenCalledWith(error)
  })
})
