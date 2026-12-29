import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createApp, nextTick} from 'vue'
import ContextMenu from './ContextMenu.vue'

const {h, xs, contextMenu, settings, stage, loadMedia} = await vi.hoisted(async () => {
  const vue = await import('vue')
  return {
    h: vue.h,
    xs: vue.ref(false),
    contextMenu: vue.reactive({show: false, content: [{type: 'item', name: 'Edit'}], x: 400, y: 100,
      targetItemId: 1 as number | null, targetNestedTagId: null, detailMedia: null as any, anchorRect: null as any, tagMeta: null, selectionCount: 0}),
    settings: vue.reactive({contextMenuCardPreview: '1'}),
    stage: {open: vi.fn(), close: vi.fn(), finish: vi.fn(), openBackdrop: vi.fn(), fitShadow: vi.fn()},
    loadMedia: vi.fn().mockResolvedValue(null),
  }
})
vi.mock('vuetify', () => ({useDisplay: () => ({xs})}))
vi.mock('@/stores/contextMenu', () => ({useContextMenu: () => contextMenu}))
vi.mock('@/stores/settings', () => ({useSettingsStore: () => settings}))
const items = vi.hoisted(() => ({itemsOnPage: [], entities: [], isSelect: false, selection: [] as number[]}))
vi.mock('@/stores/items', () => ({useItemsStore: () => items}))
vi.mock('@/composable/selectionThumb', () => ({selectionThumbSrc: (id: number) => `/thumbs/${id}.jpg`}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({})}))
vi.mock('./contextMenuStage', () => ({createContextMenuStage: () => stage}))
vi.mock('./ContextMenuDetailCard.vue', () => ({default: {render: () => h('div', 'Details')}}))
vi.mock('@/components/elements/ContextMenuNested.vue', () => ({default: {render: () => null}}))
vi.mock('@/services/mediaHoverCache', () => ({loadMediaForHover: loadMedia}))
vi.mock('@/services/tagHoverCache', () => ({loadTagForHover: vi.fn(), loadPinnedChildMetaForHover: vi.fn()}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
const {stub} = vi.hoisted(() => ({stub: (tag: string) => ({
  setup: (_: unknown, {slots, attrs}: any) => () => h(tag, attrs, slots.default?.()),
})}))
vi.mock('vuetify/lib/components/VList/index.mjs', () => ({
  VList: stub('div'), VListItem: stub('button'), VListItemTitle: stub('span'), VListSubheader: stub('div'),
}))
vi.mock('vuetify/lib/components/VBottomSheet/index.mjs', () => ({VBottomSheet: stub('div')}))
vi.mock('vuetify/lib/components/VCard/index.mjs', () => ({VCard: stub('div')}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: stub('i')}))

let cleanup: (() => void) | undefined
let frames: FrameRequestCallback[] = []
beforeEach(() => {
  vi.clearAllMocks()
  items.isSelect = false
  items.selection = []
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(220)
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockReturnValue(240)
  frames = []
  settings.contextMenuCardPreview = '1'
  Object.assign(contextMenu, {show: false, targetItemId: 1, targetNestedTagId: null, detailMedia: null, anchorRect: null})
  vi.stubGlobal('requestAnimationFrame', (callback: FrameRequestCallback) => { frames.push(callback); return frames.length })
})
afterEach(() => { cleanup?.(); vi.unstubAllGlobals(); vi.restoreAllMocks() })

function mount(withGridCard = true) {
  const host = document.createElement('div')
  document.body.append(host)
  const card = document.createElement('div')
  if (withGridCard) {
    card.className = 'item item--context-target'
    card.innerHTML = '<div class="item_wrapper"></div>'
    card.getBoundingClientRect = () => ({left: 100, top: 100, right: 300, bottom: 250, width: 200, height: 150, x: 100, y: 100, toJSON() { return {} }})
    document.body.append(card)
  }
  const app = createApp(ContextMenu)
  app.mount(host)
  cleanup = () => { app.unmount(); host.remove(); card.remove() }
}

async function flush() {
  for (let i = 0; i < 5; i++) {
    await nextTick()
    for (const callback of frames.splice(0)) callback(0)
  }
}

describe('context menu card preview preference', () => {
  it('requests stickers for selected cards missing from the grid, excluding the lifted card', async () => {
    items.isSelect = true
    items.selection = [2, 1, 3]
    mount()
    contextMenu.show = true
    await flush()
    expect(stage.open.mock.calls[0]?.[3]?.others).toEqual(['/thumbs/3.jpg', '/thumbs/2.jpg'])
  })

  it('opens a plain menu without lifting or blurring when disabled', async () => {
    settings.contextMenuCardPreview = '0'
    mount()
    contextMenu.show = true
    await flush()
    expect(document.querySelector('.app-context-menu')).not.toBeNull()
    expect(stage.open).not.toHaveBeenCalled()
    expect(stage.openBackdrop).not.toHaveBeenCalled()
    expect(document.querySelector('.context-menu-detail')).toBeNull()
    expect(loadMedia).not.toHaveBeenCalled()
  })

  it('preserves the card preview when enabled and removes it when the preference changes', async () => {
    mount()
    contextMenu.show = true
    await flush()
    expect(stage.open).toHaveBeenCalledOnce()
    stage.close.mockClear()
    settings.contextMenuCardPreview = '0'
    await flush()
    expect(stage.close).toHaveBeenCalled()
    expect(stage.open).toHaveBeenCalledOnce()
    expect(contextMenu.show).toBe(true)
    settings.contextMenuCardPreview = '1'
    await flush()
    expect(stage.open).toHaveBeenCalledTimes(2)
  })

  it('also disables standalone previews for search results and tag chips', async () => {
    settings.contextMenuCardPreview = '0'
    contextMenu.detailMedia = {id: 1, mediaTypeId: 1, name: 'Result'}
    contextMenu.anchorRect = {left: 100, top: 100, width: 200, height: 30}
    mount(false)
    contextMenu.show = true
    await flush()
    expect(loadMedia).not.toHaveBeenCalled()
    expect(stage.openBackdrop).not.toHaveBeenCalled()
    expect(document.querySelector('.context-menu-detail')).toBeNull()
  })

  it('cancels an in-flight enlargement when the preview is disabled', async () => {
    mount()
    contextMenu.show = true
    await nextTick()
    await nextTick()
    settings.contextMenuCardPreview = '0'
    await flush()
    expect(stage.open).not.toHaveBeenCalled()
    expect(stage.openBackdrop).not.toHaveBeenCalled()
  })
})
