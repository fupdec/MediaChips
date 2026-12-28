import {createApp, defineComponent, h, nextTick, reactive, type App} from 'vue'
import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import DialogLibraryActions from './DialogLibraryActions.vue'
import {libraryActionsApi} from '@/services/typedApi/libraryActions'
import {typedApi} from '@/services/typedApi'

const dialogs = reactive({libraryActions: true})
const openMediaList = vi.fn()
const reloadItems = vi.fn()
const {stub, button} = await vi.hoisted(async () => {
  const {h} = await import('vue')
  return {
    stub: {render: () => null},
    button: {props: ['disabled'], setup: (props: any, {slots}: any) => () => h('button', {'data-apply': '', disabled: props.disabled}, slots.default?.())},
  }
})
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({VBtn: button}))
vi.mock('vuetify/lib/components/VBtnToggle/index.mjs', () => ({VBtnToggle: stub}))
vi.mock('vuetify/lib/components/VCheckbox/index.mjs', () => ({VCheckbox: stub}))
vi.mock('vuetify/lib/components/VChip/index.mjs', () => ({VChip: stub}))
vi.mock('vuetify/lib/components/VChipGroup/index.mjs', () => ({VChipGroup: stub}))
vi.mock('vuetify/lib/components/VDatePicker/index.mjs', () => ({VDatePicker: stub}))
vi.mock('vuetify/lib/components/VDialog/index.mjs', () => ({VDialog: stub}))
vi.mock('vuetify/lib/components/VList/index.mjs', () => ({VList: stub, VListItem: stub}))
vi.mock('vuetify/lib/components/VTextField/index.mjs', () => ({VTextField: stub}))
vi.mock('vuetify/lib/components/VGrid/index.mjs', () => ({VSpacer: stub}))
vi.mock('vue-i18n', async (original) => ({...await original<object>(), useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/stores/dialogs', () => ({useDialogsStore: () => dialogs}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({mediaTypes: [{id: 1, name: 'Videos', type: 'video'}]})}))
vi.mock('@/stores/items', () => ({useItemsStore: () => ({type: 'media', environment: {media_type_id: 1}, selection: [3, 4]})}))
vi.mock('@/composable/itemsPageCommands', () => ({useItemsPageCommands: () => ({reloadItems})}))
vi.mock('@/composable/useMetaAssignment', () => ({useMetaAssignment: () => ({fetchPinnedMetaForMediaType: async () => []})}))
vi.mock('@/utils/openMediaList', () => ({useOpenMediaList: () => ({openMediaList})}))
vi.mock('@/services/typedApi', () => ({typedApi: {getPlaylists: vi.fn(), getSetting: vi.fn(), putSetting: vi.fn()}}))
vi.mock('@/services/typedApi/libraryActions', () => ({libraryActionsApi: {preview: vi.fn(), apply: vi.fn()}}))
vi.mock('@/services/bulkDeleteJob', () => ({runBulkDeleteJob: vi.fn()}))
vi.mock('@/services/originalJobTracker', () => ({trackOriginalJob: vi.fn()}))
vi.mock('@/services/playlistAddMedia', () => ({addMediaToPlaylist: vi.fn(), notifyPlaylistAdd: vi.fn()}))
vi.mock('@/services/formatUtils', () => ({
  getFilterObject: (filter: object) => ({...filter}), getListCond: () => [], getReadableDuration: String, getReadableFileSize: String,
}))
vi.mock('@/components/app/FilterRow.vue', () => ({default: {render: () => null}}))
vi.mock('@/components/dialogs/filters/FiltersAdd.vue', () => ({default: {render: () => null}}))
vi.mock('@/components/dialogs/LibraryActionStepRow.vue', () => ({default: {props: ['draft'], render: () => null}}))
vi.mock('@/components/elements/AppDialog.vue', () => ({default: defineComponent((_, {slots}) => () => h('main', slots.default?.()))}))
vi.mock('@/components/dialogs/LibraryActionPresetMenu.vue', () => ({default: defineComponent({
  props: ['items'], emits: ['pick'],
  setup: (props, {emit}) => () => (props.items as Array<{key: string}>).map((item) => h('button', {'data-key': item.key, onClick: () => emit('pick', item)})),
})}))

let app: App | undefined
let host: HTMLElement
const flush = async () => { await vi.advanceTimersByTimeAsync(500); await nextTick() }
const click = async (key: string) => { host.querySelector<HTMLElement>(`[data-key="${key}"]`)!.click(); await flush() }
const applyButton = () => host.querySelector<HTMLButtonElement>('button[data-apply]')!
const lastRequest = () => vi.mocked(libraryActionsApi.preview).mock.calls.at(-1)![0]

beforeEach(async () => {
  vi.useFakeTimers()
  vi.clearAllMocks()
  dialogs.libraryActions = true
  vi.mocked(typedApi.getPlaylists).mockResolvedValue({data: []} as never)
  vi.mocked(typedApi.getSetting).mockResolvedValue({data: {value: '[]'}} as never)
  vi.mocked(libraryActionsApi.preview).mockResolvedValue({id: 'p1', matched: 2, total: 2, skipped: {}, items: [{id: 3, name: 'three'}]})
  host = document.createElement('div')
  app = createApp(DialogLibraryActions)
  app.mount(host)
  await flush()
})
afterEach(() => { app?.unmount(); app = undefined; vi.useRealTimers() })

it('previews every change and applies exactly the previewed action', async () => {
  expect(lastRequest()).toMatchObject({scope: {mediaTypeId: 1, ids: [3, 4], filters: []}, steps: []})
  await click('rating|=|0')
  await click('rating-5')
  expect(lastRequest()).toMatchObject({
    scope: {filters: [{param: 'rating', cond: '=', val: 0}]}, steps: [{kind: 'field', field: 'rating', editType: 2, value: 5}],
  })
  vi.mocked(libraryActionsApi.apply).mockResolvedValue({kind: 'applied', updated: 2})
  applyButton().click()
  await flush()
  expect(libraryActionsApi.apply).toHaveBeenCalledWith('p1')
  expect(reloadItems).toHaveBeenCalled()
  expect(host.textContent).toContain('library_actions.done')
})

it('does not apply while the preview is out of date or an action lacks a value', async () => {
  host.querySelector<HTMLElement>('[data-key="rating-5"]')!.click()
  await nextTick()
  expect(applyButton().disabled).toBe(true)
  await flush()
  expect(applyButton().disabled).toBe(false)
  await click('move')
  expect(lastRequest().steps).toEqual([])
  expect(host.textContent).toContain('library_actions.incomplete')
  expect(applyButton().disabled).toBe(true)
})

it('opens the found cards when there is nothing to change', async () => {
  vi.mocked(libraryActionsApi.apply).mockResolvedValue({kind: 'cards', action: 'show', ids: [3]})
  applyButton().click()
  await flush()
  expect(openMediaList).toHaveBeenCalledWith(expect.objectContaining({mediaTypeId: 1, ids: [3]}))
  expect(dialogs.libraryActions).toBe(false)
})
