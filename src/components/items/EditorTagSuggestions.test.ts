import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, reactive, type App} from 'vue'
import EditorTagSuggestions from './EditorTagSuggestions.vue'
import {typedApi} from '@/services/typedApi'
import {loadMediaThumbUrl} from '@/utils/mediaThumbLoader'
import {checkFileExists} from '@/services/fileService'

const {renderStub, renderTooltip, renderMenu, renderPreview} = await vi.hoisted(async () => {
  const {h} = await import('vue')
  return {renderPreview: (props: any, emit: any) => h('button', {'data-preview-host': props.previewHost, 'data-inline': String(props.inlinePlayback !== undefined), 'data-active': String(props.previewActive), 'data-available': String(props.isFileExists), onClick: () => emit('play')}, [h('img', {src: props.thumbUrl})]), renderMenu: (children: unknown) => h('div', children as any), renderTooltip: (disabled: boolean, children: unknown) => h('div', {'data-tooltip-disabled': String(disabled)}, children as any), renderStub: (tag: string) => ({
    inheritAttrs: false,
    setup: (_: unknown, {attrs, slots}: any) => () => h(tag, attrs, slots.default?.()),
  })}
})
vi.mock('vuetify/directives', () => ({Tooltip: {}}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: renderStub('i')}))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: renderStub('button')}))
vi.mock('vuetify/lib/components/VChip/index.mjs', () => ({VChip: renderStub('button')}))
vi.mock('vuetify/lib/components/VCard/index.mjs', () => ({VCard: renderStub('div')}))
vi.mock('vuetify/lib/components/VList/index.mjs', () => ({VList: renderStub('div'), VListItem: renderStub('button'), VListItemTitle: renderStub('div')}))
vi.mock('vuetify/lib/components/VTooltip/index.mjs', () => ({VTooltip: {
  props: {disabled: Boolean},
  setup: (props: {disabled: boolean}, {slots}: any) => () => renderTooltip(props.disabled, slots.activator?.({props: {}})),
}}))
vi.mock('vuetify/lib/components/VMenu/index.mjs', () => ({VMenu: {
  props: {modelValue: Boolean},
  emits: ['update:modelValue'],
  setup: (props: {modelValue: boolean}, {slots, emit}: any) => () => renderMenu([slots.activator?.({props: {onClick: () => emit('update:modelValue', !props.modelValue)}}), props.modelValue ? slots.default?.() : null]),
}}))

const catalog = vi.hoisted(() => new Map<number, {metaId: number; favorite?: number; color?: string}>())
vi.mock('@/utils/mediaThumbLoader', () => ({loadMediaThumbUrl: vi.fn((_path: string, _folder: string, id: number) => `/thumbs/${id}.jpg`)}))
vi.mock('@/services/typedApi', () => ({typedApi: {suggestTagsFromSimilar: vi.fn(), getMediaBasics: vi.fn()}}))
vi.mock('@/services/fileService', () => ({checkFileExists: vi.fn()}))
vi.mock('@/components/items/ItemPreviewVideo.vue', () => ({default: {
  props: ['media', 'isFileExists', 'previewActive', 'previewHost', 'inlinePlayback', 'thumbUrl'],
  emits: ['play', 'update-big-preview'],
  setup: (props: any, {emit}: any) => () => renderPreview(props, emit),
}}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({
  dbPath: '/test-library', mediaPath: '/test-library/media', localhost: '', getMetaById: (id: number) => ({color: true, icon: id === 5 ? 'tag-outline' : 'account-outline'}), getTagById: (id: number) => catalog.get(id),
})}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))

let rowWidth = 300
let resizeCallbacks: Array<() => void> = []
let app: App | undefined
let host: HTMLDivElement
const adds = vi.fn()
const flush = async () => { await Promise.resolve(); await nextTick(); await nextTick() }
const suggestion = (tagId: number, metaId = 5) => ({tagId, metaId, name: `Tag ${tagId}`, count: 2, neighborIds: [20, 21]})

function mount() {
  const props = reactive({mediaId: 1, metaIds: [5], selected: [] as string[]})
  host = document.createElement('div')
  document.body.append(host)
  app = createApp({render: () => h(EditorTagSuggestions, {...props, onAdd: adds})})
  app.mount(host)
  return props
}

beforeEach(() => {
  rowWidth = 300
  resizeCallbacks = []
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(function (this: HTMLElement) { return this.classList.contains('tag-suggestions__items') ? rowWidth : 0 })
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    return {width: this.hasAttribute('data-measure-chip') ? 70 : 60} as DOMRect
  })
  vi.stubGlobal('ResizeObserver', class {
    constructor(callback: () => void) { resizeCallbacks.push(callback) }
    observe() {}
    disconnect() {}
  })
  catalog.clear()
  for (let id = 1; id <= 6; id++) catalog.set(id, {metaId: 5})
  adds.mockReset()
  vi.mocked(typedApi.suggestTagsFromSimilar).mockReset()
  vi.mocked(typedApi.getMediaBasics).mockReset().mockResolvedValue({data: {items: []}} as never)
  vi.mocked(checkFileExists).mockReset().mockResolvedValue(true)
})
afterEach(() => { app?.unmount(); host?.remove(); vi.restoreAllMocks(); vi.unstubAllGlobals() })

it('shows three suggestions, prioritizes favorites and adds only on click', async () => {
  catalog.set(4, {metaId: 5, favorite: 1, color: '#638a55'})
  vi.mocked(typedApi.suggestTagsFromSimilar).mockResolvedValue({data: {suggestions: [1, 2, 3, 4, 5].map(id => suggestion(id))}} as never)
  const props = mount()
  await flush()
  expect(host.textContent).toContain('tag_suggestions.more')
  const chips = [...host.querySelectorAll<HTMLButtonElement>('.tag-suggestions__items > .tag-suggestions__chip')]
  expect(chips.map(chip => chip.querySelector('.tag-suggestions__name')?.textContent)).toEqual(['Tag 4', 'Tag 1', 'Tag 2'])
  expect(chips[0].style.getPropertyValue('--suggestion-color')).toBe('#638a55')
  expect(adds).not.toHaveBeenCalled()
  chips[0].click()
  expect(adds.mock.calls[0][0]).toMatchObject({tagId: 4, metaId: 5})
  props.selected = ['5:4']
  await flush()
  expect(host.textContent).not.toContain('Tag 4')
  expect(typedApi.suggestTagsFromSimilar).toHaveBeenCalledWith({seedId: 1, method: 'clip', apply: false})
})

it('hides assigned, unknown and unavailable-category tags', async () => {
  vi.mocked(typedApi.suggestTagsFromSimilar).mockResolvedValue({data: {suggestions: [suggestion(1), suggestion(99), suggestion(2, 7)]}} as never)
  const props = mount()
  props.selected = ['5:1']
  await flush()
  expect(host.querySelector('.tag-suggestions')).toBeNull()
})

it('ignores a late response after moving to another video', async () => {
  let resolveFirst!: (value: never) => void
  vi.mocked(typedApi.suggestTagsFromSimilar)
    .mockImplementationOnce(() => new Promise(resolve => { resolveFirst = resolve }))
    .mockResolvedValueOnce({data: {suggestions: [suggestion(2)]}} as never)
  const props = mount()
  props.mediaId = 2
  await flush()
  resolveFirst({data: {suggestions: [suggestion(1)]}} as never)
  await flush()
  expect(host.textContent).toContain('Tag 2')
  expect(host.textContent).not.toContain('Tag 1')
})

it('leaves the editor quiet on a failed optional request', async () => {
  vi.mocked(typedApi.suggestTagsFromSimilar).mockRejectedValue(new Error('offline'))
  mount()
  await flush()
  expect(host.querySelector('.tag-suggestions')).toBeNull()
  expect(adds).not.toHaveBeenCalled()
})

it('opens the explanation on click without a hover tooltip', async () => {
  vi.mocked(typedApi.suggestTagsFromSimilar).mockResolvedValue({data: {suggestions: [suggestion(1)]}} as never)
  mount()
  await flush()
  expect(host.querySelector('[data-tooltip-disabled]')).toBeNull()
  host.querySelector<HTMLButtonElement>('[aria-label="tag_suggestions.title"]')!.click()
  await flush()
  expect(host.querySelector('.tag-suggestions-help')).not.toBeNull()
  expect(host.querySelector('[data-tooltip-disabled]')).toBeNull()
})

it('shows existing thumbnail previews for contributing videos and handles missing images', async () => {
  vi.mocked(typedApi.suggestTagsFromSimilar).mockResolvedValue({data: {
    suggestions: [suggestion(1)], neighbors: [{id: 20, name: 'Forest'}, {id: 21, name: 'Garden'}],
  }} as never)
  mount()
  await flush()
  expect(host.querySelector('img')).toBeNull()
  host.querySelector<HTMLButtonElement>('[aria-label="tag_suggestions.title"]')!.click()
  await flush()
  expect([...host.querySelectorAll('img')].map(img => img.getAttribute('src'))).toEqual(['/thumbs/20.jpg', '/thumbs/21.jpg'])
  expect(loadMediaThumbUrl).toHaveBeenCalledWith('/test-library/media', 'videos', 20, {maxEdge: 240})
  host.querySelector('img')!.dispatchEvent(new Event('error'))
  await flush()
  expect(host.querySelectorAll('img')).toHaveLength(1)
  expect(host.querySelector('.tag-suggestions-help__placeholder')).not.toBeNull()
  expect(host.textContent).toContain('Forest')
})

it('shows only the tags supported by each thumbnail, not tags from other neighbors', async () => {
  vi.mocked(typedApi.suggestTagsFromSimilar).mockResolvedValue({data: {
    suggestions: [
      {...suggestion(1), neighborIds: [20]},
      {...suggestion(2), neighborIds: [21]},
    ],
    neighbors: [{id: 20, name: 'Forest'}, {id: 21, name: 'Garden'}],
  }} as never)
  mount()
  await flush()
  host.querySelector<HTMLButtonElement>('[aria-label="tag_suggestions.title"]')!.click()
  await flush()
  const rows = [...host.querySelectorAll('.tag-suggestions-help__videos li')]
  expect(rows).toHaveLength(2)
  expect(rows[0].textContent).toContain('Tag 1')
  expect(rows[0].textContent).not.toContain('Tag 2')
  expect(rows[1].textContent).toContain('Tag 2')
  expect(rows[1].textContent).not.toContain('Tag 1')
  expect(host.querySelector('.tag-suggestions-help__section')?.textContent).toContain('tag_suggestions.similar_videos')
})

it('shows category icons and colored tags in both the strip and the More menu', async () => {
  rowWidth = 288
  catalog.set(4, {metaId: 7, color: '#e07030'})
  vi.mocked(typedApi.suggestTagsFromSimilar).mockResolvedValue({data: {suggestions: [suggestion(1), suggestion(2), suggestion(3), suggestion(4, 7)]}} as never)
  const props = mount()
  props.metaIds = [5, 7]
  await flush()
  expect(host.querySelector('.tag-suggestions__chip i')?.getAttribute('icon')).toBe('mdi-tag-outline')
  host.querySelector<HTMLButtonElement>('.tag-suggestions__more')!.click()
  await flush()
  const menuTag = host.querySelector<HTMLElement>('.tag-suggestions-menu__tag')!
  expect(menuTag.textContent).toContain('Tag 4')
  expect(menuTag.style.getPropertyValue('--suggestion-color')).toBe('#e07030')
  expect(menuTag.querySelector('i')?.getAttribute('icon')).toBe('mdi-account-outline')
  menuTag.closest('button')!.click()
  expect(adds.mock.calls[0][0]).toMatchObject({tagId: 4, metaId: 7})
})

it('loads playback details only when opened and keeps card preview behavior without editing the form', async () => {
  vi.mocked(typedApi.suggestTagsFromSimilar).mockResolvedValue({data: {
    suggestions: [suggestion(1)], neighbors: [{id: 20, name: 'Forest'}],
  }} as never)
  vi.mocked(typedApi.getMediaBasics).mockResolvedValue({data: {items: [{id: 20, name: 'Forest', path: '/forest.mp4', mediaTypeId: 1}]}} as never)
  mount()
  await flush()
  expect(typedApi.getMediaBasics).not.toHaveBeenCalled()
  host.querySelector<HTMLButtonElement>('[aria-label="tag_suggestions.title"]')!.click()
  await flush()
  const preview = host.querySelector<HTMLButtonElement>('[data-preview-host="compact"]')!
  expect(preview).not.toBeNull()
  expect(preview.getAttribute('data-inline')).toBe('true')
  expect(preview.getAttribute('data-active')).toBe('true')
  await vi.waitFor(() => expect(preview.getAttribute('data-available')).toBe('true'))
  preview.click()
  await flush()
  expect(host.querySelector('.tag-suggestions-help')).toBeNull()
  expect(host.querySelector('.tag-suggestions')).not.toBeNull()
  expect(adds).not.toHaveBeenCalled()
})

it('limits source tags to one short row with a count of the hidden tags', async () => {
  vi.mocked(typedApi.suggestTagsFromSimilar).mockResolvedValue({data: {
    suggestions: [1, 2, 3, 4, 5].map(id => suggestion(id)), neighbors: [{id: 20, name: 'Forest'}],
  }} as never)
  mount()
  await flush()
  host.querySelector<HTMLButtonElement>('[aria-label="tag_suggestions.title"]')!.click()
  await flush()
  expect(host.querySelectorAll('.tag-suggestions-help__tag')).toHaveLength(2)
  expect(host.querySelector('.tag-suggestions-help__hidden-tags')?.textContent).toBe('+3')
})

it('shows all fitting chips and moves overflow to More when the row resizes', async () => {
  rowWidth = 500
  vi.mocked(typedApi.suggestTagsFromSimilar).mockResolvedValue({data: {suggestions: [1, 2, 3, 4, 5].map(id => suggestion(id))}} as never)
  mount()
  await flush()
  await flush()
  expect(host.querySelectorAll('.tag-suggestions__items > .tag-suggestions__chip')).toHaveLength(5)
  expect(host.querySelector('button.tag-suggestions__more')).toBeNull()
  rowWidth = 300
  resizeCallbacks.forEach(callback => callback())
  await flush()
  expect(host.querySelectorAll('.tag-suggestions__items > .tag-suggestions__chip')).toHaveLength(3)
  expect(host.querySelector('button.tag-suggestions__more .tag-suggestions__count')?.textContent).toBe('2')
  rowWidth = 500
  resizeCallbacks.forEach(callback => callback())
  await flush()
  expect(host.querySelector('button.tag-suggestions__more')).toBeNull()
})
