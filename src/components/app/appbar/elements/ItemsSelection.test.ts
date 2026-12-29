import {beforeEach, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, reactive, ref} from 'vue'
import ItemsSelection from './ItemsSelection.vue'

const mocks = vi.hoisted(() => ({
  xs: {value: false} as {value: boolean},
  items: {} as any,
  dialogs: {bulkMarkIds: [] as number[]},
  showContextMenu: vi.fn(),
}))

vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: {
  setup: (_: unknown, {slots}: any) => () => h('button', slots.default?.()),
}}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: {render: () => null}}))
vi.mock('vuetify/lib/components/VChip/index.mjs', () => ({VChip: {
  setup: (_: unknown, {slots}: any) => () => h('span', slots.default?.()),
}}))
vi.mock('vuetify/lib/components/VTooltip/index.mjs', () => ({VTooltip: {render: () => null}}))
vi.mock('vuetify', () => ({useDisplay: () => ({xs: mocks.xs})}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('vue-router', () => ({useRoute: () => ({path: '/markers'})}))
vi.mock('@/stores/items', () => ({useItemsStore: () => mocks.items}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({meta: []})}))
vi.mock('@/stores/dialogs', () => ({useDialogsStore: () => mocks.dialogs}))
vi.mock('@/stores/contextMenu', () => ({useContextMenu: () => ({showContextMenu: mocks.showContextMenu})}))
vi.mock('@/stores/fsBrowseSelection', () => ({useFsBrowseSelection: () => ({selectedCount: 0})}))
vi.mock('@/composable/mixedGridSelection', () => ({selectAllMixedGridEntries: vi.fn()}))
vi.mock('@/composable/useSelectionFilesize', () => ({
  useSelectionFilesize: () => ({filesize: {value: null}, loading: {value: false}}),
}))
vi.mock('@/composable/ItemContextMenu', () => ({default: () => ({getContextMenu: () => []})}))
vi.mock('@/services/typedApi', () => ({typedApi: {}}))
vi.mock('@/services/bulkDeleteJob', () => ({runBulkDeleteJob: vi.fn()}))
vi.mock('@/components/app/appbar/AppBarButton.vue', () => ({default: {
  props: ['icon', 'text', 'action'],
  setup: (props: any) => () => h('button', {onClick: props.action}, props.text),
}}))

function mount() {
  const root = document.createElement('div')
  const app = createApp(ItemsSelection)
  app.mount(root)
  const children = () => [...root.firstElementChild!.children].map(el => el.textContent?.trim())
  return {root, app, children}
}

beforeEach(() => {
  vi.clearAllMocks()
  mocks.xs = ref(false)
  mocks.items = reactive({
    type: 'mark', selection: [] as number[], entities: [], environment: {},
    selectAllOnPage: vi.fn(), toggleSelectMode: vi.fn(),
  })
})

it('keeps the count first, also before anything is picked', async () => {
  const {app, children} = mount()
  expect(children().slice(0, 2)).toEqual(['0', 'appbar.buttons.unselect'])
  mocks.items.selection = [1, 2]
  await nextTick()
  expect(children().slice(0, 2)).toEqual(['2', 'appbar.buttons.unselect'])
  app.unmount()
})

it('opens the marker editor with a snapshot of the selection', () => {
  mocks.items.selection = [5, 7]
  const {root, app} = mount()
  Array.from(root.querySelectorAll('button')).find(button => button.textContent === 'context_menu.bulk_edit')!.click()
  mocks.items.selection.pop()
  expect(mocks.dialogs.bulkMarkIds).toEqual([5, 7])
  app.unmount()
})

it('moves "select visible" to the menu on phones', () => {
  const desktop = mount()
  expect(desktop.children()).toContain('appbar.buttons.selectVisible')
  desktop.app.unmount()

  mocks.xs = ref(true)
  const phone = mount()
  expect(phone.children()).not.toContain('appbar.buttons.selectVisible')
  phone.root.querySelector<HTMLElement>('button:last-of-type')!.click()
  const {content} = mocks.showContextMenu.mock.calls[0]![0]
  expect(content.map((entry: any) => entry.name ?? entry.type)).toEqual([
    'appbar.buttons.selectVisible',
    'appbar.buttons.selectAll',
    'divider',
    'common.delete',
  ])
  content[0].action()
  expect(mocks.items.selectAllOnPage).toHaveBeenCalledOnce()
  phone.app.unmount()
})

it('borrows tab space only while fitting commands and restores them when the header grows', async () => {
  const root = document.createElement('div')
  root.className = 'content-actions-preview'
  let resize = () => {}
  const observe = vi.fn()
  vi.stubGlobal('ResizeObserver', class {
    constructor(callback: () => void) { resize = callback }
    observe = observe
    disconnect() {}
  })
  const app = createApp(ItemsSelection)
  try {
    app.mount(root)
    const bar = root.firstElementChild!
    let room = 350
    Object.defineProperty(bar, 'clientWidth', {
      get: () => bar.hasAttribute('data-measuring') ? room : 300,
    })
    expect(observe).toHaveBeenCalledWith(root)
    resize()
    await nextTick()
    expect(root.textContent).not.toContain('appbar.buttons.selectVisible')
    expect(bar.hasAttribute('data-measuring')).toBe(false)
    room = 850
    resize()
    await nextTick()
    expect(root.textContent).toContain('appbar.buttons.selectVisible')
    expect(bar.hasAttribute('data-measuring')).toBe(false)
  } finally {
    app.unmount()
    vi.unstubAllGlobals()
  }
})
