import {createPinia, setActivePinia, type Pinia} from 'pinia'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createApp, type App} from 'vue'
import type {ComicDetails} from '@shared/comics'
import {useDialogsStore} from '@/stores/dialogs'
import DialogComicReader from './DialogComicReader.vue'

const api = vi.hoisted(() => ({details: vi.fn(), saveProgress: vi.fn(), saveView: vi.fn()}))
const stub = vi.hoisted(() => (names: string[]) => Object.fromEntries(names.map((name) => [name, {template: '<div><slot/></div>'}])))
vi.mock('vuetify/lib/components/VDialog/index.mjs', () => ({
  VDialog: {template: '<div class="v-overlay v-overlay--active"><slot/></div>'},
}))
vi.mock('vuetify/directives', () => ({Tooltip: {}}))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => stub(['VBtn']))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => stub(['VIcon']))
vi.mock('vuetify/lib/components/VMenu/index.mjs', () => stub(['VMenu']))
vi.mock('vuetify/lib/components/VSlider/index.mjs', () => stub(['VSlider']))
vi.mock('vuetify/lib/components/VDivider/index.mjs', () => stub(['VDivider']))
vi.mock('vuetify/lib/components/VProgressCircular/index.mjs', () => stub(['VProgressCircular']))
vi.mock('vuetify/lib/components/VList/index.mjs', () => stub(['VList', 'VListItem', 'VListSubheader']))
// Their import chains reach real Vuetify components with CSS.
const progress = vi.hoisted(() => vi.fn())
vi.mock('@/utils/openComic', () => ({applyComicProgress: progress}))
vi.mock('@/stores/items', () => ({
  useItemsStore: () => ({updateItem: vi.fn(), countViewNumber: vi.fn(), navigationItems: [], entities: []}),
}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/services/typedApi/mediaComics', () => ({
  mediaComicsApi: api,
  comicPageUrl: (_comic: unknown, page: number, maxEdge?: number) => `/page/${page}${maxEdge ? '?small' : ''}`,
}))

const comic = (patch: Partial<ComicDetails> = {}): ComicDetails => ({
  mediaId: 1, format: 'zip', pageCount: 5, coverPage: 0, title: null, series: 'Saga', number: '1', volume: null, year: null,
  publisher: null, writer: null, artist: null, genre: null, language: null, summary: null, direction: 'ltr', layout: null,
  currentPage: 0, finished: false, readAt: null, version: 'v', ...patch,
})

let pinia: Pinia
let app: App | null = null
let host: HTMLElement

const flush = async () => { for (let i = 0; i < 10; i += 1) await Promise.resolve() }

async function mountReader() {
  useDialogsStore().openComicReader({id: 1, name: 'Book', path: '/book.cbz'})
  host = document.body.appendChild(document.createElement('div'))
  app = createApp(DialogComicReader)
  app.use(pinia)
  app.config.warnHandler = () => {}
  app.mount(host)
  await flush()
}

async function open(patch: Partial<ComicDetails> = {}) {
  api.details.mockResolvedValue({data: comic(patch)})
  await mountReader()
}

function unmount() {
  app?.unmount()
  app = null
}

const shown = () => [...host.querySelectorAll('.comic-reader__spread img')].map((image) => image.getAttribute('src'))
async function press(key: string) {
  document.body.dispatchEvent(new KeyboardEvent('keydown', {key, cancelable: true, bubbles: true}))
  await flush()
}

beforeEach(() => {
  vi.useFakeTimers({toFake: ['setTimeout', 'clearTimeout']})
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} })
  Element.prototype.scrollTo = vi.fn() as never
  pinia = createPinia()
  setActivePinia(pinia)
  api.saveProgress.mockImplementation(async (mediaId: number, body: {page: number; finished: boolean}) => ({
    data: {mediaId, currentPage: body.page, finished: body.finished, readAt: 'now'},
  }))
  api.saveView.mockResolvedValue({})
})
afterEach(() => {
  unmount()
  host.remove()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.clearAllMocks()
})

describe('DialogComicReader', () => {
  it('continues from the saved page and saves once after quick turns', async () => {
    await open({currentPage: 2})
    expect(shown()).toEqual(['/page/2'])
    await press('ArrowRight')
    await press('ArrowLeft')
    await press('ArrowLeft')
    expect(shown()).toEqual(['/page/1'])
    expect(api.saveProgress).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(1000)
    expect(api.saveProgress.mock.calls).toEqual([[1, {page: 1, finished: false}]])
    expect(progress).toHaveBeenCalledWith(expect.objectContaining({currentPage: 1}), 5)
  })

  it('does not save anything when a comic is only opened', async () => {
    await open({currentPage: 2})
    unmount()
    expect(api.saveProgress).not.toHaveBeenCalled()
  })

  it('turns two pages at a time and follows right-to-left reading', async () => {
    await open({layout: 'double', direction: 'rtl', currentPage: 1})
    expect(shown()).toEqual(['/page/1', '/page/2'])
    await press('ArrowLeft')
    expect(shown()).toEqual(['/page/3', '/page/4'])
  })

  it('anchors the turn at the actual seam of unequal pages and excludes the margins', async () => {
    await open({layout: 'double', currentPage: 1})
    const images = host.querySelectorAll<HTMLImageElement>('.comic-reader__spread img')
    images.forEach((img, index) => {
      const width = index ? 400 : 320
      Object.defineProperties(img, {naturalWidth: {value: width}, naturalHeight: {value: 600}})
      img.getBoundingClientRect = () => new DOMRect(index ? 460 : 140, 80, width, 600)
      img.dispatchEvent(new Event('load'))
    })
    host.querySelector<HTMLElement>('.comic-reader__stage')!.getBoundingClientRect = () => new DOMRect(0, 0, 1000, 760)
    await flush()
    vi.stubGlobal('requestAnimationFrame', vi.fn())
    await press('PageDown')
    const leaf = host.querySelector<HTMLElement>('.comic-reader__leaf')!
    expect(leaf.style.left).toBe('460px')
    expect(leaf.style.top).toBe('80px')
    expect(leaf.style.height).toBe('600px')
    expect(leaf.style.width).toBe('800px')
    expect(host.querySelector<HTMLElement>('.comic-reader__still')!.style.width).toBe('320px')
    expect(leaf.querySelector('img')!.getAttribute('src')).toContain('/page/2')
  })

  it('marks the comic as read on the last page and saves it when closed at once', async () => {
    await open({currentPage: 3})
    await press('ArrowRight')
    unmount()
    expect(api.saveProgress).toHaveBeenCalledWith(1, {page: 4, finished: true})
  })

  it('starts a finished comic again and shows the end after its last page', async () => {
    await open({currentPage: 4, finished: true})
    expect(shown()).toEqual(['/page/0'])
    await press('End')
    expect(Boolean(host.querySelector('.comic-reader__end'))).toBe(false)
    await press('ArrowRight')
    expect(Boolean(host.querySelector('.comic-reader__end'))).toBe(true)
  })

  it.each(['ltr', 'rtl'] as const)('turns the outgoing leaf in %s order and clears it', async (direction) => {
    await open({direction})
    const image = host.querySelector('img')!
    Object.defineProperties(image, {naturalWidth: {value: 400}, naturalHeight: {value: 600}})
    image.dispatchEvent(new Event('load'))
    const rect = () => new DOMRect(0, 0, 400, 600)
    image.getBoundingClientRect = rect
    host.querySelector<HTMLElement>('.comic-reader__stage')!.getBoundingClientRect = rect
    await flush()
    const frame = vi.fn()
    vi.stubGlobal('requestAnimationFrame', frame)
    await press('PageDown')
    const leaf = host.querySelector<HTMLElement>('.comic-reader__leaf')!
    expect(leaf.style.left).toBe(direction === 'rtl' ? '400px' : '0px')
    expect(leaf.style.width).toBe('800px')
    expect(host.querySelector('.comic-reader__still')).toBeNull()
    expect(leaf.classList.contains('comic-reader__leaf--right')).toBe(direction === 'rtl')
    expect(leaf.querySelector('img')!.getAttribute('src')).toContain('/page/0')
    expect(shown()).toEqual(['/page/1'])
    const moving = leaf.querySelector<HTMLElement>('.comic-reader__layer:last-child .comic-reader__panel')!
    expect(moving.style.transform).toContain('translate(800px, 0px)')
    frame.mock.calls.at(-1)![0](performance.now() + 300)
    await flush()
    expect(moving.style.transform).toContain('rotate(')
    expect(moving.querySelector('img')!.getAttribute('src')).toContain('/page/0')
    frame.mock.calls.at(-1)![0](performance.now() + 500)
    await flush()
    expect(host.querySelector('.comic-reader__leaf')).toBeNull()
  })

  it.each(['mouse', 'touch'])('uses the correct corner during a %s drag', async (pointerType) => {
    await open()
    const image = host.querySelector('img')!
    Object.defineProperties(image, {naturalWidth: {value: 400}, naturalHeight: {value: 600}})
    image.dispatchEvent(new Event('load'))
    const stage = host.querySelector<HTMLElement>('.comic-reader__stage')!
    image.getBoundingClientRect = stage.getBoundingClientRect = () => new DOMRect(0, 0, 400, 600)
    await flush()
    const move = async (type: string, clientX: number, clientY: number) => {
      const event = new MouseEvent(type, {clientX, clientY})
      stage.dispatchEvent(Object.assign(event, {pointerType, pointerId: 1, isPrimary: true}))
      await flush()
    }
    await move('pointerdown', 350, 100)
    await move('pointermove', 150, 100)
    const back = host.querySelector<HTMLElement>('.comic-reader__layer:last-child .comic-reader__panel')!
    const initial = back.style.transform
    expect(initial.includes('rotate(-')).toBe(pointerType === 'mouse')
    await move('pointermove', 150, 160)
    expect(back.style.transform === initial).toBe(pointerType === 'touch')
  })

  it('follows the drag, springs back on a short pull and completes a fast swipe sooner', async () => {
    await open()
    const image = host.querySelector('img')!
    Object.defineProperties(image, {naturalWidth: {value: 400}, naturalHeight: {value: 600}})
    image.dispatchEvent(new Event('load'))
    const stage = host.querySelector<HTMLElement>('.comic-reader__stage')!
    image.getBoundingClientRect = stage.getBoundingClientRect = () => new DOMRect(0, 0, 400, 600)
    await flush()
    const frame = vi.fn()
    vi.stubGlobal('requestAnimationFrame', frame)
    const pointer = async (type: string, x: number) => {
      const event = new MouseEvent(type, {clientX: x})
      stage.dispatchEvent(Object.assign(event, {pointerType: 'mouse', pointerId: 1}))
      await flush()
    }
    await pointer('pointerdown', 300)
    await pointer('pointermove', 270)
    expect(host.querySelector('.comic-reader__under')).toBeTruthy()
    await pointer('pointerup', 270)
    frame.mock.calls.at(-1)![0](performance.now() + 300)
    await flush()
    expect(shown()).toEqual(['/page/0'])
    expect(host.querySelector('.comic-reader__leaf')).toBeNull()
    await pointer('pointerdown', 300)
    await pointer('pointermove', 150)
    await pointer('pointerup', 150)
    frame.mock.calls.at(-1)![0](performance.now() + 200)
    await flush()
    expect(shown()).toEqual(['/page/1'])
    expect(host.querySelector('.comic-reader__leaf')).toBeNull()
  })

  it('pairs the first pages on demand in double mode', async () => {
    await open({layout: 'double'})
    expect(shown()).toEqual(['/page/0'])
    host.querySelector<HTMLElement>('[title="comics.separate_cover"]')!.click()
    await flush()
    expect(shown()).toEqual(['/page/0', '/page/1'])
    await press('ArrowRight')
    expect(shown()).toEqual(['/page/2', '/page/3'])
  })

  it('jumps by page number and rejects out-of-range entries', async () => {
    await open()
    const input = host.querySelector('input')!
    for (const value of ['3', '99', '1.5', '']) {
      input.value = value
      input.dispatchEvent(new Event('change'))
      await flush()
      expect(shown()).toEqual(['/page/2'])
      expect(input.value).toBe('3')
    }
  })

  it('magnifies without turning the page and restores controls', async () => {
    await open()
    await press('ArrowRight')
    const toggle = () => document.body.dispatchEvent(new KeyboardEvent('keydown', {code: 'KeyM', bubbles: true}))
    toggle()
    await flush()
    const image = host.querySelector('img')!
    image.dispatchEvent(new MouseEvent('pointermove', {bubbles: true}))
    image.click()
    await flush()
    expect(host.querySelector('.comic-reader__lens')).toBeTruthy()
    expect(host.querySelector('header')!.style.display).not.toBe('none')
    expect(shown()).toEqual(['/page/1'])
    toggle()
    await flush()
    expect(host.querySelector('.comic-reader__lens')).toBeNull()
  })

  it('turns once per horizontal trackpad gesture and leaves wide pages scrollable', async () => {
    await open({direction: 'rtl'})
    const stage = host.querySelector<HTMLElement>('.comic-reader__stage')!
    const wheel = (deltaX: number) => stage.dispatchEvent(new WheelEvent('wheel', {deltaX, cancelable: true}))
    Object.defineProperty(stage, 'scrollWidth', {configurable: true, value: 1500})
    expect(wheel(-90)).toBe(true)
    Object.defineProperty(stage, 'scrollWidth', {value: 0})
    expect(wheel(-35)).toBe(false)
    await flush()
    expect(shown()).toEqual(['/page/0'])
    wheel(-35)
    wheel(-90)
    await flush()
    expect(shown()).toEqual(['/page/1'])
  })

  it.each(['x', 'y'])('accepts another %s swipe during momentum and a quick reversal', async axis => {
    await open()
    const stage = host.querySelector<HTMLElement>('.comic-reader__stage')!
    let time = 0
    const swipe = async (sign: number) => {
      for (const value of [1, 6, 20, 42, 32, 17, 8, 4, 2, 1]) {
        const delta = value * sign
        const event = new WheelEvent('wheel', axis === 'x' ? {deltaX: delta, deltaY: 1} : {deltaY: delta})
        Object.defineProperty(event, 'timeStamp', {value: time += 12})
        stage.dispatchEvent(event)
      }
      await flush()
    }
    await swipe(1)
    expect(shown()).toEqual(['/page/1'])
    await swipe(1)
    expect(shown()).toEqual(['/page/2'])
    await swipe(-1)
    expect(shown()).toEqual(['/page/1'])
  })

  it('turns the outgoing right page over the last single page', async () => {
    await open({layout: 'double', currentPage: 1, pageCount: 4})
    const images = host.querySelectorAll<HTMLImageElement>('.comic-reader__spread img')
    images.forEach((img, index) => {
      Object.defineProperties(img, {naturalWidth: {value: 400}, naturalHeight: {value: 600}})
      img.getBoundingClientRect = () => new DOMRect(index * 400, 0, 400, 600)
      img.dispatchEvent(new Event('load'))
    })
    host.querySelector<HTMLElement>('.comic-reader__stage')!.getBoundingClientRect = () => new DOMRect(0, 0, 800, 600)
    await flush()
    const frame = vi.fn()
    vi.stubGlobal('requestAnimationFrame', frame)
    await press('PageDown')
    expect(shown()).toEqual(['/page/3'])
    const leaf = host.querySelector<HTMLElement>('.comic-reader__leaf')!
    expect(leaf.style.left).toBe('400px')
    expect(leaf.parentElement!.style.opacity).toBe('1')
    expect(leaf.querySelector('img')!.getAttribute('src')).toContain('/page/2')
    expect(host.querySelector('.comic-reader__still')!.getAttribute('src')).toContain('/page/1')
    const front = leaf.querySelector<HTMLElement>('.comic-reader__panel')!
    const initial = front.style.clipPath
    frame.mock.calls.at(-1)![0](performance.now() + 200)
    await flush()
    expect(front.style.clipPath).not.toBe(initial)
  })

  it('closes a spread with the full cover over both original pages', async () => {
    await open({layout: 'double', currentPage: 1})
    const images = host.querySelectorAll<HTMLImageElement>('.comic-reader__spread img')
    images.forEach((img, index) => {
      Object.defineProperties(img, {naturalWidth: {value: 400}, naturalHeight: {value: 600}})
      img.getBoundingClientRect = () => new DOMRect(index * 400, 0, 400, 600)
      img.dispatchEvent(new Event('load'))
    })
    host.querySelector<HTMLElement>('.comic-reader__stage')!.getBoundingClientRect = () => new DOMRect(0, 0, 800, 600)
    await flush()
    const frame = vi.fn()
    vi.stubGlobal('requestAnimationFrame', frame)
    await press('PageUp')
    expect(shown()).toEqual(['/page/0'])
    expect(host.querySelectorAll('.comic-reader__under img')).toHaveLength(2)
    const leaf = host.querySelector<HTMLElement>('.comic-reader__leaf')!
    expect(leaf.style.left).toBe('200px')
    expect(leaf.parentElement!.style.opacity).toBe('0')
    expect(leaf.querySelector('img')!.getAttribute('src')).toContain('/page/0')
    frame.mock.calls.at(-1)![0](performance.now() + 300)
    await flush()
    expect(leaf.parentElement!.style.opacity).toBe('1')
  })

  it('turns with a left-button swipe without counting the following click', async () => {
    await open()
    const stage = host.querySelector<HTMLElement>('.comic-reader__stage')!
    for (const type of ['pointerdown', 'pointerup', 'click']) {
      const event = new MouseEvent(type, {clientX: type === 'pointerdown' ? 250 : 100})
      stage.dispatchEvent(Object.assign(event, {pointerType: 'mouse', pointerId: 1}))
    }
    await flush()
    expect(shown()).toEqual(['/page/1'])
  })

  it('pans overflowing pages without turning on release', async () => {
    await open()
    const stage = host.querySelector<HTMLElement>('.comic-reader__stage')!
    Object.defineProperty(stage, 'scrollWidth', {value: 1500})
    stage.setPointerCapture = vi.fn()
    for (const type of ['pointerdown', 'pointermove', 'pointerup', 'click']) {
      const event = new MouseEvent(type, {buttons: 1, clientX: type === 'pointerdown' ? 200 : 100})
      stage.dispatchEvent(Object.assign(event, {pointerType: 'mouse', pointerId: 1}))
    }
    await flush()
    expect(stage.scrollLeft).toBe(100)
    expect(shown()).toEqual(['/page/0'])
  })

  it('explains why a comic cannot be opened', async () => {
    api.details.mockRejectedValue({response: {data: {code: 'comic_encrypted'}}})
    await mountReader()
    expect(host.textContent).toContain('comics.errors.encrypted')
  })
})
