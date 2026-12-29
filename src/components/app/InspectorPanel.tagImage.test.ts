import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createApp, nextTick, reactive, type App} from 'vue'
import InspectorPanel from './InspectorPanel.vue'

const mocks = vi.hoisted(() => ({
  items: {} as any,
  app: {} as any,
  dialogs: {} as any,
  shown: {value: {multi: false, id: 4 as number | null, list: 'tag'}},
  checkFileExists: vi.fn(async () => true),
  getTagAssignmentCounts: vi.fn(async () => ({data: {media: 0, tags: 0}})),
  enrollTagFaces: vi.fn(async () => ({data: {}})),
  refreshTagThumbDisplay: vi.fn(),
  getItemsFromDb: vi.fn(),
}))

const {h, stub} = await vi.hoisted(async () => {
  const vue = await import('vue')
  return {
    h: vue.h,
    stub: (tag: string) => ({
      setup: (_: unknown, {slots, attrs}: any) => () => vue.h(tag, attrs, slots.default?.()),
    }),
  }
})

vi.mock('vue-i18n', () => ({
  useI18n: () => ({t: (key: string) => key}),
}))
vi.mock('vuetify/lib/components/VNavigationDrawer/index.mjs', () => ({VNavigationDrawer: stub('aside')}))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: stub('button')}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: stub('i')}))
vi.mock('vuetify/lib/components/VTooltip/index.mjs', () => ({
  VTooltip: {setup: (_: unknown, {slots}: any) => () => slots.activator?.({props: {}}) ?? null},
}))
vi.mock('vuetify/lib/components/VChip/index.mjs', () => ({VChip: stub('span')}))
vi.mock('vuetify/lib/components/VHotkey/index.mjs', () => ({VHotkey: stub('kbd')}))
vi.mock('vuetify/directives', () => ({Tooltip: {}}))
vi.mock('@/components/app/InspectorCardPreview.vue', () => ({
  default: {
    name: 'InspectorCardPreview',
    props: ['src', 'kind'],
    setup: (props: {src?: string | null}) => () => h('img', {class: 'inspector-card-preview', src: props.src || ''}),
  },
}))
vi.mock('@/stores/items', () => ({useItemsStore: () => mocks.items}))
vi.mock('@/stores/app', () => ({useAppStore: () => mocks.app}))
vi.mock('@/stores/dialogs', () => ({useDialogsStore: () => mocks.dialogs}))
vi.mock('@/composable/useInspectorVisibility', () => ({
  useInspectorVisibility: () => ({inspectorOpen: {value: true}, toggleInspector: vi.fn()}),
  useInspectorAutoOpen: () => undefined,
}))
vi.mock('@/composable/useInspectorItemGuard', () => ({
  useInspectorItemGuard: () => ({
    shown: mocks.shown,
    askOpen: {value: false},
    keepEditing: vi.fn(),
    discard: vi.fn(),
  }),
}))
vi.mock('@/composable/useFoldersBrowserFocus', () => ({
  useFoldersBrowserFocus: () => ({focused: {value: null}}),
}))
vi.mock('@/composable/itemsListSync', () => ({
  useItemsListSync: () => ({getItemsFromDb: mocks.getItemsFromDb}),
}))
vi.mock('@/services/fileService', () => ({
  checkFileExists: mocks.checkFileExists,
  buildLocalFileUrl: (filePath: string) => filePath,
}))
vi.mock('@/services/typedApi', () => ({
  typedApi: {
    getTagAssignmentCounts: mocks.getTagAssignmentCounts,
    enrollTagFaces: mocks.enrollTagFaces,
    taskCreateThumbForVideo: vi.fn(),
  },
}))
vi.mock('@/utils/tagThumbRefresh', () => ({
  refreshTagThumbDisplay: mocks.refreshTagThumbDisplay,
}))
vi.mock('@/utils/thumbSource', () => ({
  isThumbUnavailable: () => false,
  resolveMediaThumbDisplayUrl: (_path: string, _folder: string, id: number) => `/thumb/${id}.jpg`,
  resolveTagThumbDisplayUrl: ({tagId}: {tagId: number}) => `/tag/${tagId}_main.jpg`,
}))
vi.mock('@/components/dialogs/DialogImageEditing.vue', () => ({
  default: {
    name: 'DialogImageEditing',
    props: ['image', 'imagePath', 'tagSlot', 'suggestQuery', 'options', 'minWidth', 'minHeight'],
    emits: ['edited'],
    setup(props: Record<string, unknown>, {emit}: {emit: (event: string) => void}) {
      return () => h('button', {
        class: 'dialog-image-editing',
        'data-image': String(props.image || ''),
        'data-path': String(props.imagePath || ''),
        'data-slot': props.tagSlot ? JSON.stringify(props.tagSlot) : '',
        'data-query': String(props.suggestQuery || ''),
        onClick: () => emit('edited'),
      })
    },
  },
}))
vi.mock('@/components/app/appBarChunks', () => ({
  loadNotifications: async () => ({name: 'Notifications', setup: () => () => h('div')}),
}))
vi.mock('@/components/items/EditPinnedMetaValues.vue', () => ({
  default: {
    name: 'EditPinnedMetaValues',
    setup: () => () => h('div', {class: 'edit-pinned'}),
  },
}))
vi.mock('@/components/dialogs/DialogUnsaved.vue', () => ({
  default: {template: '<div />'},
}))
vi.mock('@/components/app/InspectorBulkEditor.vue', () => ({
  default: {template: '<div />'},
}))
vi.mock('@/components/app/InspectorSelectionPreview.vue', () => ({
  default: {template: '<div />'},
}))
vi.mock('@/components/items/MediaOriginalsButton.vue', () => ({
  default: {template: '<div />'},
}))
vi.mock('@/components/items/MediaCatalogSourceInfo.vue', () => ({
  default: {template: '<div />'},
}))

let app: App | null = null
let host: HTMLDivElement

function mount() {
  host = document.createElement('div')
  document.body.append(host)
  app = createApp(InspectorPanel)
  app.mount(host)
  return host
}

async function flush() {
  await nextTick()
  await Promise.resolve()
  await nextTick()
}

async function waitForEditor(root: HTMLElement) {
  await vi.waitFor(() => {
    expect(root.querySelector('.dialog-image-editing')).toBeTruthy()
  })
}

beforeEach(() => {
  mocks.app = reactive({
    mediaPath: '/media',
    dbPath: '/db',
    mediaTypes: [
      {id: 1, type: 'video'},
      {id: 2, type: 'image'},
    ],
  })
  mocks.items = reactive({
    type: 'tag',
    view: 1,
    meta: {id: 9, imageAspectRatio: 5 / 8},
    selection: [4],
    selected_last: 4,
    isSelect: false,
    thumbRefreshKeys: {},
    itemsOnPage: [{id: 4, name: 'Ada', synonyms: 'Lovelace', metaId: 9}],
    entities: [],
    refreshThumb: vi.fn(),
  })
  mocks.dialogs = {bulkEditingItems: false, editMedia: vi.fn(), editTag: vi.fn()}
  mocks.shown.value = {multi: false, id: 4, list: 'tag'}
  mocks.checkFileExists.mockClear()
  mocks.checkFileExists.mockResolvedValue(true)
  mocks.getTagAssignmentCounts.mockClear()
  mocks.enrollTagFaces.mockClear()
  mocks.refreshTagThumbDisplay.mockClear()
  mocks.getItemsFromDb.mockClear()
})

afterEach(() => {
  app?.unmount()
  app = null
  host?.remove()
})

it('shows the tag image editor on the inspector preview', async () => {
  const root = mount()
  await flush()
  await waitForEditor(root)

  const overlay = root.querySelector('.inspector-panel__thumb-overlay')
  const editor = root.querySelector('.dialog-image-editing')
  expect(overlay).toBeTruthy()
  expect(editor).toBeTruthy()
  expect(editor?.getAttribute('data-path')).toContain('4_main.jpg')
  expect(editor?.getAttribute('data-slot')).toBe(JSON.stringify({tagId: 4, slot: 'main'}))
  expect(editor?.getAttribute('data-query')).toBe('Ada')
  expect(root.querySelector('[aria-label="image.create_thumb_random"]')).toBeNull()
  expect(root.querySelector('.inspector-panel__media-info')).toBeNull()
})

it('keeps the tag image editor when the card has no picture yet', async () => {
  mocks.checkFileExists.mockResolvedValue(false)
  const root = mount()
  await flush()
  await waitForEditor(root)

  const editor = root.querySelector('.dialog-image-editing')
  expect(editor).toBeTruthy()
  expect(editor?.getAttribute('data-image')).toBe('')
})

it('refreshes the tag picture after the editor saves', async () => {
  const root = mount()
  await flush()
  await waitForEditor(root)

  root.querySelector<HTMLButtonElement>('.dialog-image-editing')?.click()
  await flush()

  expect(mocks.refreshTagThumbDisplay).toHaveBeenCalledWith(mocks.items, '/db', 9, 4)
  expect(mocks.getItemsFromDb).toHaveBeenCalledWith({ids: [4], type: 'tag'})
  expect(mocks.enrollTagFaces).toHaveBeenCalledWith({tagId: 4, force: true})
})

it('still shows video thumbnail controls and skips them for image cards', async () => {
  mocks.items.type = 'media'
  mocks.items.meta = null
  mocks.items.itemsOnPage = [{id: 4, name: 'Clip', mediaTypeId: 1, path: '/media/clip.mp4'}]
  mocks.shown.value = {multi: false, id: 4, list: 'media'}

  const videoRoot = mount()
  await flush()
  await waitForEditor(videoRoot)
  expect(videoRoot.querySelector('.inspector-panel__thumb-overlay-actions')?.textContent).toContain('mdi-dice-5-outline')
  expect(videoRoot.querySelector('.dialog-image-editing')?.getAttribute('data-slot')).toBe('')
  app?.unmount()
  host.remove()

  mocks.items.itemsOnPage = [{id: 4, name: 'Photo', mediaTypeId: 2, path: '/media/photo.jpg'}]
  const imageRoot = mount()
  await flush()
  expect(imageRoot.querySelector('.inspector-panel__thumb-overlay')).toBeNull()
})
