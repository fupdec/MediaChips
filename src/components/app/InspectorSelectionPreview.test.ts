import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, reactive, type App} from 'vue'
import InspectorSelectionPreview from './InspectorSelectionPreview.vue'

const mocks = vi.hoisted(() => ({
  items: {} as any,
  app: {} as any,
}))

vi.mock('vue-i18n', () => ({
  useI18n: () => ({
    t: (key: string, params?: {count?: number}) => (
      params?.count != null ? `${key}:${params.count}` : key
    ),
  }),
}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({
  VIcon: {setup: (_: unknown, {slots}: any) => () => h('i', slots.default?.())},
}))
vi.mock('@/stores/items', () => ({useItemsStore: () => mocks.items}))
vi.mock('@/stores/app', () => ({useAppStore: () => mocks.app}))
vi.mock('@/utils/thumbSource', () => ({
  isThumbUnavailable: () => false,
  resolveMediaThumbDisplayUrl: (_path: string, _folder: string, id: number) => `/thumb/${id}.jpg`,
  resolveTagThumbDisplayUrl: ({tagId}: {tagId: number}) => `/tag/${tagId}.jpg`,
}))
vi.mock('@/services/fileService', () => ({
  buildLocalFileUrl: (filePath: string) => filePath,
}))

let app: App | null = null
let host: HTMLDivElement

function mount() {
  host = document.createElement('div')
  document.body.append(host)
  app = createApp(InspectorSelectionPreview)
  app.mount(host)
  return host
}

beforeEach(() => {
  mocks.app = reactive({
    mediaPath: '/media',
    dbPath: '/db',
    mediaTypes: [
      {id: 1, type: 'video'},
      {id: 2, type: 'audio'},
    ],
    meta: [{id: 9, imageAspectRatio: 5 / 8}],
  })
  mocks.items = reactive({
    type: 'media',
    view: 1,
    selection: [1, 2, 3, 4, 5],
    thumbRefreshKeys: {},
    meta: {id: 9, imageAspectRatio: 5 / 8},
    getItemById: (id: number) => ({id, name: `Card ${id}`, mediaTypeId: 1}),
  })
})

afterEach(() => {
  app?.unmount()
  app = null
  host?.remove()
})

it('piles whole sticker cards and badges the selection count', () => {
  const root = mount()
  expect(root.querySelector('.inspector-selection')?.getAttribute('aria-label')).toBe('originals.selected_count:5')
  expect(root.querySelector('.inspector-selection__stack--4')).toBeTruthy()
  expect(root.querySelectorAll('.inspector-selection__sticker')).toHaveLength(4)
  // Farthest first, so the first selected card is last in the DOM and sits on top.
  expect([...root.querySelectorAll('img.inspector-selection__img')].map((img) => img.getAttribute('src')))
    .toEqual(['/thumb/4.jpg', '/thumb/3.jpg', '/thumb/2.jpg', '/thumb/1.jpg'])
  expect(root.querySelector('.inspector-selection__count')?.textContent?.trim()).toBe('5')
})

it('stacks two stickers for a pair', async () => {
  mocks.items.selection = [8, 9]
  const root = mount()
  await nextTick()
  expect(root.querySelector('.inspector-selection__stack--2')).toBeTruthy()
  expect(root.querySelectorAll('.inspector-selection__sticker')).toHaveLength(2)
  expect(root.querySelector('.inspector-selection__count')?.textContent?.trim()).toBe('2')
})

it('sizes stickers like the matching cards', async () => {
  mocks.items.selection = [1, 2]
  mocks.items.getItemById = (id: number) => ({
    id,
    name: `Card ${id}`,
    mediaTypeId: id === 1 ? 1 : 2,
  })
  const mediaRoot = mount()
  const mediaStickers = [...mediaRoot.querySelectorAll<HTMLElement>('.inspector-selection__sticker')]
  const video = mediaStickers.find((el) => el.title === 'Card 1')
  const audio = mediaStickers.find((el) => el.title === 'Card 2')
  const ratio = (el: HTMLElement) => Number.parseFloat(el.style.aspectRatio)
  expect(ratio(video!)).toBeCloseTo(16 / 9)
  expect(ratio(audio!)).toBeCloseTo(1)
  app?.unmount()
  host.remove()

  mocks.items.type = 'tag'
  mocks.items.getItemById = (id: number) => ({id, name: `Tag ${id}`, metaId: 9})
  const tagRoot = mount()
  const tag = tagRoot.querySelector<HTMLElement>('.inspector-selection__sticker')
  expect(Number.parseFloat(tag!.style.aspectRatio)).toBeCloseTo(5 / 8)
})

it('falls back to an icon when a thumbnail fails to load', async () => {
  mocks.items.selection = [1, 2]
  const root = mount()
  root.querySelector('img.inspector-selection__img')!.dispatchEvent(new Event('error'))
  await nextTick()
  expect(root.querySelector('.inspector-selection__fallback')).toBeTruthy()
  expect(root.querySelectorAll('img.inspector-selection__img')).toHaveLength(1)
})
