import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, reactive} from 'vue'
import DialogMediaAdding from './DialogMediaAdding.vue'

const mocks = vi.hoisted(() => ({
  frame: {props: {} as {buttons: Array<{text: string, disabled: boolean}>, closeDisabled: boolean}, close: () => {}},
  confirm: {open: false, accept: () => {}, cancel: () => {}},
  remote: {total: 0, busy: false},
  stores: {} as Record<string, never>,
}))
const empty = vi.hoisted(() => () => ({default: {render: () => null}}))
const plain = vi.hoisted(() => async (...names: string[]) => {
  const {h: create} = await vi.importActual<typeof import('vue')>('vue')
  return Object.fromEntries(names.map((name) => [name, {
    render(this: {$slots: {default?: () => never}}) { return create('div', this.$slots.default?.()) },
  }]))
})
vi.mock('vuetify/lib/components/VAlert/index.mjs', () => plain('VAlert'))
vi.mock('vuetify/lib/components/VBtn/index.mjs', () => plain('VBtn'))
vi.mock('vuetify/lib/components/VCheckbox/index.mjs', () => plain('VCheckbox'))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => plain('VIcon'))
vi.mock('vuetify/lib/components/VTabs/index.mjs', () => plain('VTab', 'VTabs'))
vi.mock('vuetify', () => ({useLayout: () => ({mainRect: {value: {top: 0}}})}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/components/elements/AppDialog.vue', async () => {
  const {defineComponent, h: create} = await vi.importActual<typeof import('vue')>('vue')
  return {default: defineComponent({
    props: ['modelValue', 'buttons', 'closeDisabled'],
    emits: ['close', 'open'],
    setup: (props, {slots, emit}) => () => {
      mocks.frame.props = props as never
      mocks.frame.close = () => emit('close')
      // Reading them here makes the frame follow their changes.
      void [props.buttons, props.closeDisabled]
      return props.modelValue ? create('div', slots.default?.()) : null
    },
  })}
})
vi.mock('@/components/dialogs/DialogConfirm.vue', async () => {
  const {defineComponent, onUnmounted} = await vi.importActual<typeof import('vue')>('vue')
  return {default: defineComponent({
    emits: ['confirm', 'close'],
    setup: (_props, {emit}) => {
      mocks.confirm = {open: true, accept: () => emit('confirm'), cancel: () => emit('close')}
      onUnmounted(() => { mocks.confirm.open = false })
      return () => null
    },
  })}
})
vi.mock('@/components/dialogs/SourcesPanel.vue', () => ({default: {
  setup: (_props: object, {expose}: {expose: (value: object) => void}) => {
    expose({
      get totalSelectionCount() { return mocks.remote.total },
      get busy() { return mocks.remote.busy },
      selectionCount: 0, canSubmit: false, refresh: () => {},
    })
    return () => null
  },
}}))
vi.mock('@/components/dialogs/WebVideoImport.vue', empty)
vi.mock('@/components/dialogs/MediaFolderBrowser.vue', empty)
vi.mock('@/components/dialogs/FilePreviewButton.vue', empty)
vi.mock('@/components/dialogs/MediaImportTypes.vue', empty)
vi.mock('@/components/dialogs/MediaImportOptions.vue', empty)
vi.mock('@/components/app/appbar/AppBarButton.vue', empty)
vi.mock('@/stores/tasks', () => ({useTasksStore: () => mocks.stores.tasks}))
vi.mock('@/stores/app', () => ({useAppStore: () => mocks.stores.app}))
vi.mock('@/composable/useHeavyTaskLock', () => ({useHeavyTaskLock: () => ({blocked: {value: false}})}))
vi.mock('@/composable/AddingMedia', () => ({useMediaAdding: () => ({})}))
vi.mock('@/services/typedApi', () => ({typedApi: {listBrowsePlaces: async () => ({data: {places: [], container: false}})}}))
vi.mock('@/services/electronDialogService', () => ({showOpenDialog: vi.fn()}))

let app: ReturnType<typeof createApp>
let state: {open: boolean}
let adding: {paths: string}

async function open(initialPaths = '') {
  adding = reactive({paths: '', active: false, media_type_ids: [], excluded: ''}) as never
  mocks.stores.tasks = {mediaAdding: adding} as never
  mocks.stores.app = {isElectron: true, mediaTypes: []} as never
  state = reactive({open: true})
  app = createApp({render: () => h(DialogMediaAdding, {
    modelValue: state.open, initialPaths, hideActivator: true, 'onUpdate:modelValue': (value: boolean) => { state.open = value },
  })})
  app.mount(document.body.appendChild(document.createElement('div')))
  await nextTick()
}
async function close() {
  mocks.frame.close()
  await nextTick()
}

beforeEach(() => {
  localStorage.clear()
  mocks.remote = {total: 0, busy: false}
  mocks.confirm.open = false
})
afterEach(() => {
  app.unmount()
  document.body.innerHTML = ''
})

it('has one action in the header', async () => {
  await open()
  expect(mocks.frame.props.buttons.map((button) => button.text)).toEqual(['common.add'])
  expect(mocks.frame.props.buttons[0].disabled).toBe(true)
  adding.paths = '/a.mp4'
  await nextTick()
  expect(mocks.frame.props.buttons[0].disabled).toBe(false)
})

it('closes at once when nothing was picked here', async () => {
  await open('/dropped.mp4')
  expect(adding.paths).toBe('/dropped.mp4')
  await close()
  expect(mocks.confirm.open).toBe(false)
  expect(state.open).toBe(false)
})

it('asks before losing the selection', async () => {
  await open()
  adding.paths = '/a.mp4'
  await close()
  expect(mocks.confirm.open).toBe(true)
  mocks.confirm.cancel()
  await nextTick()
  expect(state.open).toBe(true)
  expect(adding.paths).toBe('/a.mp4')

  await close()
  mocks.confirm.accept()
  await nextTick()
  expect(state.open).toBe(false)
  expect(mocks.confirm.open).toBe(false)
})

it('counts a selection left on another tab', async () => {
  mocks.remote.total = 2
  await open()
  await close()
  expect(mocks.confirm.open).toBe(true)
  expect(state.open).toBe(true)
})
