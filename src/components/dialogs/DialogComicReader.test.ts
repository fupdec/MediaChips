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

  it('explains why a comic cannot be opened', async () => {
    api.details.mockRejectedValue({response: {data: {code: 'comic_encrypted'}}})
    await mountReader()
    expect(host.textContent).toContain('comics.errors.encrypted')
  })
})
