import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, reactive, type App} from 'vue'
import InspectorSelectionPreview from './InspectorSelectionPreview.vue'

const mocks = vi.hoisted(() => ({
  items: {} as any,
  app: {} as any,
  showContextMenu: vi.fn(),
  getContextMenu: vi.fn(() => [{type: 'item', name: 'Edit'}]),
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
vi.mock('@/stores/contextMenu', () => ({useContextMenu: () => ({showContextMenu: mocks.showContextMenu})}))
vi.mock('@/composable/ItemContextMenu', () => ({default: () => ({getContextMenu: mocks.getContextMenu})}))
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
    selectionTrail: [1, 2, 3, 4, 5],
    selected_last: 5,
    thumbRefreshKeys: {},
    meta: {id: 9, imageAspectRatio: 5 / 8},
    getItemById: (id: number) => ({id, name: `Card ${id}`, mediaTypeId: 1}),
    selectedIds: new Set([1, 2, 3, 4, 5]),
    itemsOnPage: [],
    entities: [],
    isSelect: true,
  })
  mocks.showContextMenu.mockClear()
  mocks.getContextMenu.mockClear()
})

afterEach(() => {
  app?.unmount()
  app = null
  host?.remove()
})

it('piles whole sticker cards and badges the selection count', () => {
  const root = mount()
  expect(root.querySelector('.inspector-selection')?.getAttribute('aria-label')).toBe('originals.selected_count:5')
  expect(root.querySelector('.inspector-selection__stack--5')).toBeTruthy()
  expect(root.querySelectorAll('.inspector-selection__sticker')).toHaveLength(5)
  // Farthest first, so the last selected card is last in the DOM and sits on top.
  expect([...root.querySelectorAll('img.inspector-card-preview__img')].map((img) => img.getAttribute('src')))
    .toEqual(['/thumb/1.jpg', '/thumb/2.jpg', '/thumb/3.jpg', '/thumb/4.jpg', '/thumb/5.jpg'])
  expect(root.querySelector('.inspector-selection__caption')).toBeFalsy()
  expect(root.querySelector('.inspector-selection__sticker')?.classList.contains('item')).toBe(false)
  expect(root.querySelector('.video-preview-container img.thumb')).toBeTruthy()
  expect(root.querySelector('.inspector-selection__count')?.textContent?.trim()).toBe('5')
})

it('puts the last selected card on top of the pile', async () => {
  mocks.items.selection = [4, 2, 9]
  mocks.items.selectionTrail = [4, 9, 2]
  mocks.items.selected_last = 2
  const root = mount()
  await nextTick()
  expect([...root.querySelectorAll('img.inspector-card-preview__img')].map((img) => img.getAttribute('src')))
    .toEqual(['/thumb/4.jpg', '/thumb/9.jpg', '/thumb/2.jpg'])
})

it('keeps the last actually selected card on top when the selection array follows page order', async () => {
  mocks.items.selection = [2, 3, 4, 5]
  mocks.items.selectionTrail = [5, 4, 3, 2]
  mocks.items.selected_last = 2
  const root = mount()
  await nextTick()
  expect([...root.querySelectorAll('img.inspector-card-preview__img')].map((img) => img.getAttribute('src')))
    .toEqual(['/thumb/5.jpg', '/thumb/4.jpg', '/thumb/3.jpg', '/thumb/2.jpg'])
})

it('keeps earlier sticker positions when another card is selected', async () => {
  const width = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'clientWidth')
  Object.defineProperty(HTMLElement.prototype, 'clientWidth', {configurable: true, get: () => 344})
  try {
    mocks.items.selection = [1, 2]
    mocks.items.selectionTrail = [1, 2]
    mocks.items.selected_last = 2
    const root = mount()
    await nextTick()
    const before = [...root.querySelectorAll<HTMLElement>('.inspector-selection__sticker')].map((el) => ({
      title: el.title,
      left: el.style.left,
      top: el.style.top,
      rotate: el.style.transform,
    }))
    expect(before).toHaveLength(2)
    expect(before[0].left).toMatch(/px$/)
    for (const sticker of root.querySelectorAll('.inspector-selection__sticker')) {
      sticker.dispatchEvent(new Event('animationend'))
    }
    await nextTick()

    mocks.items.selection = [1, 2, 3]
    mocks.items.selectionTrail = [1, 2, 3]
    mocks.items.selected_last = 3
    await nextTick()
    const after = [...root.querySelectorAll<HTMLElement>('.inspector-selection__sticker')]
    expect(after).toHaveLength(3)
    expect(after[0].title).toBe(before[0].title)
    expect(after[0].style.left).toBe(before[0].left)
    expect(after[0].style.top).toBe(before[0].top)
    expect(after[0].style.transform).toBe(before[0].rotate)
    expect(after[1].style.left).toBe(before[1].left)
    expect(after[1].style.top).toBe(before[1].top)
    expect(after[2].style.transform).toBe('rotate(0deg)')
    expect(after[0].classList.contains('inspector-selection__sticker--appear')).toBe(false)
    expect(after[1].classList.contains('inspector-selection__sticker--appear')).toBe(false)
    expect(after[2].classList.contains('inspector-selection__sticker--appear')).toBe(true)
  } finally {
    if (width) Object.defineProperty(HTMLElement.prototype, 'clientWidth', width)
    else delete (HTMLElement.prototype as {clientWidth?: number}).clientWidth
  }
})

it('keeps pictures on the top ten stickers and fills the ones underneath', async () => {
  const ids = Array.from({length: 12}, (_, index) => index + 1)
  mocks.items.selection = ids
  mocks.items.selectionTrail = ids
  mocks.items.selected_last = 12
  const root = mount()
  await nextTick()
  const stickers = [...root.querySelectorAll<HTMLElement>('.inspector-selection__sticker')]
  expect(stickers).toHaveLength(12)
  expect(stickers.slice(0, 2).every((sticker) => sticker.querySelector('.inspector-selection__fill'))).toBe(true)
  expect(stickers.slice(0, 2).every((sticker) => !sticker.querySelector('img.inspector-card-preview__img'))).toBe(true)
  expect([...root.querySelectorAll('img.inspector-card-preview__img')].map((img) => img.getAttribute('src')))
    .toEqual(ids.slice(2).map((id) => `/thumb/${id}.jpg`))
  const opacity = stickers.map(sticker => Number(sticker.style.opacity))
  expect(opacity.slice(2)).toEqual(Array(10).fill(1))
  expect(opacity[0]).toBeGreaterThan(0)
  expect(opacity[0]).toBeLessThan(opacity[1])
  expect(opacity[1]).toBeLessThan(1)
  const fill = stickers[0].querySelector<HTMLElement>('.inspector-selection__fill')
  expect(fill?.style.background).toBeTruthy()
})

it('draws at most sixty stickers and still badges the full count', async () => {
  const ids = Array.from({length: 61}, (_, index) => index + 1)
  mocks.items.selection = ids
  mocks.items.selectionTrail = ids
  mocks.items.selected_last = 61
  const root = mount()
  await nextTick()
  expect(root.querySelector('.inspector-selection__stack--60')).toBeTruthy()
  expect(root.querySelectorAll('.inspector-selection__sticker')).toHaveLength(60)
  expect(root.querySelectorAll('.inspector-selection__fill')).toHaveLength(50)
  expect([...root.querySelectorAll('img.inspector-card-preview__img')].map((img) => img.getAttribute('src')))
    .toEqual(ids.slice(51).map((id) => `/thumb/${id}.jpg`))
  expect(root.querySelector('.inspector-selection__count')?.textContent?.trim()).toBe('61')
  const stickers = [...root.querySelectorAll<HTMLElement>('.inspector-selection__sticker')]
  const topSticker = stickers[stickers.length - 1]
  const count = root.querySelector<HTMLElement>('.inspector-selection__count')
  expect(Number(count?.style.zIndex)).toBeGreaterThan(Number(topSticker?.style.zIndex))
})

it('stacks two stickers for a pair', async () => {
  mocks.items.selection = [8, 9]
  mocks.items.selectionTrail = [8, 9]
  mocks.items.selected_last = 9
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
  const stickerRatio = (el: HTMLElement) => Number.parseFloat(el.style.aspectRatio)
  expect(stickerRatio(video!)).toBeCloseTo(16 / 9)
  expect(stickerRatio(audio!)).toBeCloseTo(1)
  expect(video!.querySelector('.inspector-selection__caption')).toBeFalsy()
  app?.unmount()
  host.remove()

  mocks.items.type = 'tag'
  mocks.items.selection = [1, 2]
  mocks.items.selected_last = 1
  mocks.items.getItemById = (id: number) => ({id, name: `Tag ${id}`, metaId: 9})
  const tagRoot = mount()
  const tag = [...tagRoot.querySelectorAll<HTMLElement>('.inspector-selection__sticker')]
    .find((el) => el.title === 'Tag 1')
  expect(Number.parseFloat(tag!.style.aspectRatio)).toBeCloseTo(5 / 8)
  expect(tag!.querySelector('.inspector-selection__caption')).toBeFalsy()
})

it('falls back to the card placeholder when a thumbnail fails to load', async () => {
  mocks.items.selection = [1, 2]
  mocks.items.selected_last = 2
  const root = mount()
  root.querySelector('img.inspector-card-preview__img')!.dispatchEvent(new Event('error'))
  await nextTick()
  expect(root.querySelector('.inspector-card-preview .media-thumb-placeholder')).toBeTruthy()
  expect(root.querySelectorAll('img.inspector-card-preview__img')).toHaveLength(1)
})

it('shows the file tile for sections that open files in the system app', () => {
  mocks.app.mediaTypes = [{id: 1, type: 'file', custom: true, imageAspectRatio: 1}]
  mocks.items.selection = [1, 2]
  mocks.items.selected_last = 2
  mocks.items.getItemById = (id: number) => ({id, name: `File ${id}`, path: `/files/${id}.dmg`, mediaTypeId: 1})
  const root = mount()
  expect(root.querySelectorAll('.media-thumb-placeholder--file')).toHaveLength(2)
  expect(root.querySelector('.media-thumb-placeholder--video')).toBeFalsy()
  expect(root.querySelector('img.inspector-card-preview__img')).toBeFalsy()
  const sticker = root.querySelector<HTMLElement>('.inspector-selection__sticker')
  expect(Number.parseFloat(sticker!.style.aspectRatio)).toBe(1)
})

it('opens the selection context menu from the sticker pile', () => {
  const root = mount()
  const stack = root.querySelector('.inspector-selection__stack') as HTMLElement
  stack.dispatchEvent(new MouseEvent('contextmenu', {bubbles: true, clientX: 24, clientY: 36}))
  expect(mocks.getContextMenu).toHaveBeenCalled()
  expect(mocks.showContextMenu.mock.calls[0]?.[0]).not.toHaveProperty('targetItemId')
  expect(mocks.showContextMenu).toHaveBeenCalledWith(expect.objectContaining({
    selectionCount: 5,
    x: 24,
    y: 36,
  }))
})

it('shows tag initials on the gradient tile when a sticker has no picture', async () => {
  mocks.items.type = 'tag'
  mocks.items.selection = [8, 9]
  mocks.items.selected_last = 9
  mocks.app.dbPath = ''
  mocks.items.getItemById = (id: number) => ({
    id,
    name: id === 8 ? 'Watch later' : 'Favorites',
    metaId: 9,
  })
  const root = mount()
  await nextTick()
  expect([...root.querySelectorAll('.tag-thumb-placeholder__initials')].map((el) => el.textContent))
    .toEqual(['WL', 'FA'])
  expect(root.querySelectorAll('img.inspector-card-preview__img')).toHaveLength(0)
})
