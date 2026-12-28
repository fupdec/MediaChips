import {createApp, nextTick} from 'vue'
import {expect, it, vi} from 'vitest'
import WidgetTagSpotlight from './WidgetTagSpotlight.vue'

vi.mock('vuetify/lib/components/VChip/index.mjs', () => ({VChip: 'span'}))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: 'span'}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: 'span'}))
vi.mock('vuetify/lib/components/VImg/index.mjs', () => ({VImg: 'span'}))
vi.mock('vuetify/lib/components/VProgressCircular/index.mjs', () => ({VProgressCircular: 'span'}))
vi.mock('vuetify/lib/directives/index.mjs', () => ({Tooltip: {}}))
const mocks = vi.hoisted(() => ({show: vi.fn(), hide: vi.fn(), menu: vi.fn()}))
vi.mock('@/services/hoverService', () => ({showHoverImage: mocks.show, hideHoverImage: mocks.hide}))
vi.mock('@/stores/contextMenu', () => ({useContextMenu: () => ({showContextMenu: mocks.menu})}))
vi.mock('@/composable/ItemContextMenu', () => ({default: () => ({getContextMenu: () => []})}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({
  meta: [],
  getTagById: () => undefined,
  getMetaById: (id: number) => id === 8 ? {imageAspectRatio: 1.5} : null,
})}))
vi.mock('@/stores/items', () => ({useItemsStore: () => ({})}))
vi.mock('@/stores/settings', () => ({useSettingsStore: () => ({})}))
vi.mock('@/stores/dialogs', () => ({useDialogsStore: () => ({})}))
vi.mock('@/composable/appShell', () => ({useAppShell: () => ({})}))
vi.mock('vue-router', () => ({useRouter: () => ({})}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/services/typedApi', () => ({typedApi: {
  getHomeTagSpotlight: async () => ({data: {
    tag: {id: 1, name: 'Main', metaId: 2},
    cooccurring: [{id: 7, name: 'Related', metaId: 8}],
  }}),
}}))
vi.mock('./WidgetMediaCard.vue', () => ({default: {}}))
vi.mock('./HomeCardSkeleton.vue', () => ({default: {}}))

it('switches from the related tag preview to a menu card anchored to its chip', async () => {
  const root = document.createElement('div')
  const app = createApp(WidgetTagSpotlight)
  app.mount(root)
  try {
    await Promise.resolve()
    await nextTick()
    const chip = root.querySelector<HTMLElement>('.widget-tag-spotlight__related .d-flex > span')!
    chip.getBoundingClientRect = () => new DOMRect(12, 20, 60, 24)
    chip.dispatchEvent(new MouseEvent('mouseenter'))
    expect(mocks.show).toHaveBeenCalledWith(expect.any(MouseEvent), 8, 7, 'tag', {
      label: 'Related', imageAspectRatio: 1.5,
    })
    chip.dispatchEvent(new MouseEvent('contextmenu'))
    expect(mocks.hide).toHaveBeenCalledBefore(mocks.menu)
    expect(mocks.menu).toHaveBeenCalledWith(expect.objectContaining({
      tagMeta: {id: 7, metaId: 8, name: 'Related'},
      targetNestedTagId: 7,
      anchorRect: {left: 12, top: 20, width: 60, height: 24},
    }))
  } finally {
    app.unmount()
  }
})
