import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createApp, nextTick, reactive} from 'vue'
import DialogMediaAddingProcess from './DialogMediaAddingProcess.vue'

const mocks = vi.hoisted(() => ({
  streamFaceDetection: vi.fn(),
  updateMediaPath: vi.fn(),
  parseTagsForAddedMedia: vi.fn(),
  applyImportPathAutoTags: vi.fn(),
  frame: {props: {} as Record<string, unknown>, close: () => {}},
  stores: {} as Record<string, never>,
}))

/** Vuetify components reduced to their default slot. */
const plain = vi.hoisted(() => async (...names: string[]) => {
  const {h} = await vi.importActual<typeof import('vue')>('vue')
  return Object.fromEntries(names.map((name) => [name, {
    render(this: {$slots: {default?: (props: object) => unknown[]}}) { return h('div', this.$slots.default?.({value: 0}) as never) },
  }]))
})
vi.mock('vuetify/lib/components/VBadge/index.mjs', () => plain('VBadge'))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => plain('VBtn'))
vi.mock('vuetify/lib/components/VCard/index.mjs', () => plain('VCard', 'VCardText', 'VCardActions'))
vi.mock('vuetify/lib/components/VCheckbox/index.mjs', () => plain('VCheckbox'))
vi.mock('vuetify/lib/components/VChip/index.mjs', () => plain('VChip'))
vi.mock('vuetify/lib/components/VExpansionPanel/index.mjs', () => plain('VExpansionPanel', 'VExpansionPanels', 'VExpansionPanelText', 'VExpansionPanelTitle'))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => plain('VIcon'))
vi.mock('vuetify/lib/components/VProgressLinear/index.mjs', () => plain('VProgressLinear'))
vi.mock('vuetify/lib/components/VTabs/index.mjs', () => plain('VTab', 'VTabs', 'VTabsWindow', 'VTabsWindowItem'))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/components/elements/AppDialog.vue', async () => {
  const {defineComponent, h} = await vi.importActual<typeof import('vue')>('vue')
  return {default: defineComponent({
    props: ['modelValue', 'title', 'subtitle', 'icon', 'size', 'buttons', 'cardClass'],
    emits: ['close'],
    setup: (props, {slots, emit}) => () => {
      mocks.frame.close = () => emit('close')
      return props.modelValue ? h('div', [slots.toolbar?.(), slots.default?.()]) : null
    },
  })}
})
vi.mock('@/components/dialogs/MediaAddingFileList.vue', () => ({default: {render: () => null}}))
vi.mock('@/components/dialogs/DuplicatePathRow.vue', () => ({default: {render: () => null}}))
vi.mock('@/components/dialogs/MediaAddingEnhance.vue', () => ({default: {render: () => null}}))
vi.mock('@/services/typedApi', () => ({typedApi: {streamFaceDetection: mocks.streamFaceDetection, updateMediaPath: mocks.updateMediaPath}}))
vi.mock('@/services/notificationService', () => ({setNotification: vi.fn()}))
vi.mock('@/stores/app', () => ({useAppStore: () => mocks.stores.app}))
vi.mock('@/stores/tasks', () => ({useTasksStore: () => mocks.stores.tasks}))
vi.mock('@/stores/items', () => ({useItemsStore: () => ({})}))
vi.mock('@/stores/dialogs', () => ({useDialogsStore: () => ({confirm: {}})}))
vi.mock('@/stores/settings', () => ({useSettingsStore: () => ({})}))
vi.mock('@/stores/operations', () => ({useOperationsStore: () => ({})}))
vi.mock('@/composable/itemsListSync', () => ({useItemsListSync: () => ({getItemsFromDb: vi.fn()})}))
vi.mock('@/composable/appShell', () => ({useAppShell: () => ({})}))
vi.mock('@/composable/AddingMedia', () => ({useMediaAdding: () => ({parseTagsForAddedMedia: mocks.parseTagsForAddedMedia})}))
vi.mock('@/composable/useDuplicateFileDeletion', async () => {
  const {ref} = await vi.importActual<typeof import('vue')>('vue')
  return {useDuplicateFileDeletion: () => ({deletingDuplicates: ref(false), deleteDuplicates: vi.fn()})}
})
vi.mock('@/composable/useHeavyTaskLock', async () => {
  const {ref} = await vi.importActual<typeof import('vue')>('vue')
  return {useHeavyTaskLock: () => ({blocked: ref(false)})}
})
vi.mock('@/composable/useMediaAddingModelStatus', async () => {
  const {ref} = await vi.importActual<typeof import('vue')>('vue')
  return {useMediaAddingModelStatus: () => ({
    missingModels: ref({faceDetect: false, faceEmbed: false, clip: false}), refreshModels: vi.fn(),
  })}
})
vi.mock('@/services/importPathAutoTag', () => ({
  applyImportPathAutoTags: mocks.applyImportPathAutoTags,
  acceptSuggestedTagsAndAssign: vi.fn(),
  applyNeighborSuggestionsToMedia: vi.fn(),
}))
vi.mock('@mediachips/plugin-adult/composables/useAutoSceneScrapeBatch', () => ({useAutoSceneScrapeBatch: () => ({})}))

type Task = Record<string, unknown> & {status: string, dialogProcess: boolean, finished: boolean}
let task: Task
let app: ReturnType<typeof createApp>
const removeTask = vi.fn()

function open(values: Record<string, unknown> = {}) {
  task = reactive({
    dialogProcess: true, active: false, finished: true, stopped: false, status: 'done', processed: '', progress: 100,
    added: [], addedTotal: 0, addedMedia: [], errors: [], duplicates: [], suggestedTags: [], remoteImport: null,
    addedMediaType: 'video', notificationTaskId: null, ...values,
  }) as Task
  mocks.stores.app = reactive({dbPath: '/one', localhost: ''}) as never
  mocks.stores.tasks = reactive({
    mediaAdding: task, removeTask, updateTask: vi.fn(), setTask: () => 'enhance',
    acquireHeavyTask: async () => 'token', releaseHeavyTask: vi.fn(),
  }) as never
  app = createApp(DialogMediaAddingProcess)
  app.config.warnHandler = () => {}
  app.mount(document.body.appendChild(document.createElement('div')))
}
const state = () => (app._instance as unknown as {setupState: Record<string, unknown>}).setupState
const flush = async () => { await nextTick(); await new Promise((resolve) => setTimeout(resolve)) }

beforeEach(() => {
  vi.clearAllMocks()
  vi.spyOn(console, 'error').mockImplementation(() => {})
})
afterEach(() => {
  app.unmount()
  document.body.innerHTML = ''
})

const added = {added: ['/a.mp4'], addedMedia: [{path: '/a.mp4', mediaId: 1}]}
const enhance = () => (state().runSmartLibraryWizard as () => Promise<void>)()
const select = (values: Record<string, boolean>) => Object.assign(state().smartWizard as object, {
  pathTags: false, grids: false, clip: false, ...values,
})

/** Starts an enhancement that looks for faces until it is finished or aborted by the test. */
async function startFaces() {
  let finish = () => {}
  let signal: AbortSignal | undefined
  mocks.streamFaceDetection.mockImplementation((_body, options: {signal: AbortSignal}) => new Promise<void>((resolve, reject) => {
    signal = options.signal
    finish = resolve
    signal.addEventListener('abort', () => reject(Object.assign(new Error('stop'), {name: 'AbortError'})))
  }))
  select({faces: true})
  void enhance()
  await flush()
  return {finish: () => finish(), aborted: () => signal!.aborted}
}

it('opens the errors when nothing was added and sums up the result', async () => {
  open({errors: ['a', 'b'], duplicates: [{path: '/x', duplicate: {parameter: 'path', path: '/x'}}]})
  await flush()
  expect(state().activeResult).toBe('errors')
  expect(document.body.textContent).toContain('common.existing: 1 · common.errors: 2')
})

it('chooses the tab when the run ends, unless the user has picked one', async () => {
  open({finished: false, active: true, errors: ['a']})
  await flush()
  expect(state().activeResult).toBe('added')
  task.finished = true
  await flush()
  expect(state().activeResult).toBe('errors')

  task.finished = false
  await flush()
  ;(state().keepPickedResult as () => void)()
  task.finished = true
  await flush()
  expect(state().activeResult).toBe('added')
})

it('goes on with the enhancement after closing', async () => {
  open(added)
  const faces = await startFaces()
  mocks.frame.close()
  await flush()
  expect(task.dialogProcess).toBe(false)
  expect(faces.aborted()).toBe(false)
  expect(state().smartWizardRunning).toBe(true)
  faces.finish()
  await flush()
  expect(state().smartWizardRunning).toBe(false)
})

it('does not carry the result over to a newer run', async () => {
  open(added)
  const faces = await startFaces()
  Object.assign(task, {finished: false, active: true})
  faces.finish()
  await flush()
  expect(state().smartWizardSummary).toBeNull()
  expect(state().smartWizard).toMatchObject({pathTags: true, faces: false})
})

it('tags remote files by their readable names even after a stopped import', async () => {
  open({...added, stopped: true, remoteImport: {skipped: 0, skippedPaths: []}})
  mocks.parseTagsForAddedMedia.mockResolvedValue(2)
  await enhance()
  expect(mocks.applyImportPathAutoTags).not.toHaveBeenCalled()
  const [items, options] = mocks.parseTagsForAddedMedia.mock.calls[0]
  expect(items).toEqual(added.addedMedia)
  expect(options.shouldStop()).toBe(false)
  expect(state().smartWizardSummaryLines).toEqual(['media.adding.reparse_tags_added'])
})

it('stops background work when the library is switched', async () => {
  open(added)
  const faces = await startFaces()
  ;(mocks.stores.app as {dbPath: string}).dbPath = '/two'
  expect(faces.aborted()).toBe(true)
  await flush()
  expect(removeTask).toHaveBeenCalledWith('enhance')
})

it('offers video steps for a mixed import and runs them only for the videos', async () => {
  open({
    added: ['/a.mp4', '/b.jpg'], addedMediaType: 'image',
    addedMedia: [{path: '/a.mp4', mediaId: 1, mediaType: 'video'}, {path: '/b.jpg', mediaId: 2, mediaType: 'image'}],
  })
  expect(state().enhanceSteps).toContain('faces')
  const faces = await startFaces()
  expect(mocks.streamFaceDetection.mock.calls[0][0]).toMatchObject({mediaIds: [1], paths: ['/a.mp4']})
  faces.finish()
  await flush()
})

it('takes relinked files off the list and keeps those that failed', async () => {
  const moved = (path: string, id: number) => ({path, duplicate: {id, path: `/old${path}`, parameter: 'content_hash', reason: 'moved'}})
  open({duplicates: [moved('/a', 1), moved('/b', 2)]})
  mocks.updateMediaPath.mockResolvedValueOnce({}).mockRejectedValueOnce(new Error('changed'))
  await (state().applyMovedFileRelinks as (confirmed: boolean) => Promise<void>)(false)
  expect((task.duplicates as Array<{path: string}>).map(entry => entry.path)).toEqual(['/b'])
})
