import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, type App, type VNode} from 'vue'
import type {FileAvailabilityEvent} from '@shared/fileAvailability'
import SettingsFileAvailability from './SettingsFileAvailability.vue'

const mocks = vi.hoisted(() => ({
  stream: vi.fn(),
  acquire: vi.fn(),
  release: vi.fn(),
  remove: vi.fn(),
  confirm: vi.fn(),
  trash: vi.fn(),
  restoreListener: null as null | ((library: string | null, ids: number[]) => void),
}))

vi.mock('@/services/missingMediaService', () => ({
  confirmMissingMediaTrash: mocks.confirm,
  trashMissingCards: mocks.trash,
  onMissingMediaRestored: (listener: (library: string | null, ids: number[]) => void) => {
    mocks.restoreListener = listener
    return () => { mocks.restoreListener = null }
  },
}))

vi.mock('vuetify/lib/components/VBtn/index.mjs', () => ({
  VBtn: {setup: (_props: unknown, {slots}: {slots: {default?: () => VNode[]}}) => () => h('button', slots.default?.())},
}))
vi.mock('vuetify/lib/components/VAlert/index.mjs', () => ({
  VAlert: {setup: (_props: unknown, {slots}: {slots: {default?: () => VNode[]}}) => () => h('div', slots.default?.())},
}))
vi.mock('vuetify/lib/components/VProgressLinear/index.mjs', () => ({VProgressLinear: {render: () => h('div')}}))
vi.mock('vuetify/lib/components/VIcon/index.mjs', () => ({VIcon: {render: () => h('span')}}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/services/typedApi', () => ({typedApi: {streamFileAvailability: mocks.stream}}))
vi.mock('@/stores/tasks', () => ({
  useTasksStore: () => ({
    acquireHeavyTask: mocks.acquire,
    releaseHeavyTask: mocks.release,
    setTask: () => 'task',
    updateTask: vi.fn(),
    removeTask: mocks.remove,
  }),
}))
vi.mock('@/composable/useHeavyTaskLock', () => ({useHeavyTaskLock: () => ({blocked: false})}))
vi.mock('@/components/app/HeavyTaskBlockedHint.vue', () => ({__esModule: true, default: {render: () => null}}))
vi.mock('./SettingsHealthTask.vue', () => ({
  __esModule: true,
  default: {setup: (_props: unknown, {slots}: {slots: {default?: () => VNode[]}}) => () => h('div', slots.default?.())},
}))
vi.mock('./SettingsHealthSectionHeader.vue', () => ({__esModule: true, default: {render: () => h('div')}}))

const counts = {total: 1, processed: 1, available: 0, availableCopies: 0, missing: 1, remote: 0}

describe('file availability settings', () => {
  let root: HTMLDivElement
  let app: App
  const restore = vi.fn()

  beforeEach(() => {
    vi.clearAllMocks()
    mocks.acquire.mockResolvedValue('token')
    root = document.createElement('div')
    app = createApp({render: () => h(SettingsFileAvailability, {onRestore: restore})})
    app.component('VBtn', {
      setup: (_props, {slots}) => () => h('button', slots.default?.()),
    })
    for (const name of ['VAlert', 'VProgressLinear', 'VIcon']) {
      app.component(name, {setup: (_props, {slots}) => () => h('div', slots.default?.())})
    }
    app.mount(root)
  })

  afterEach(() => app.unmount())

  const start = () => root.querySelector<HTMLButtonElement>('[data-testid="check-file-availability"]')!.click()
  const button = (text: string) => [...root.querySelectorAll('button')].find(item => item.textContent === text)

  it('runs only on request and offers a single action to restore missing folders', async () => {
    mocks.stream.mockImplementation(async (_options: unknown, onEvent: (event: FileAvailabilityEvent) => void) => {
      onEvent({
        type: 'complete', ...counts, missing: 2,
        folders: [
          {folder: '/media/archive', count: 1, paths: ['/media/archive/a.mp4'], canRestore: true},
          {folder: '/media/photos', count: 1, paths: ['/media/photos/b.jpg'], canRestore: true},
        ],
        folderCount: 2, stopped: false, restore: {folder: '/media'},
      })
    })
    expect(mocks.stream).not.toHaveBeenCalled()
    start()
    await vi.waitFor(() => expect(root.textContent).toContain('archive'))
    const buttons = [...root.querySelectorAll('button')].filter(item => item.textContent === 'maintenanceView.restorePaths')
    expect(buttons).toHaveLength(1)
    expect(root.querySelector('.availability__folders')?.textContent).not.toContain('maintenanceView.restorePaths')
    expect(root.querySelector('.availability__files')?.textContent).toContain('a.mp4')
    buttons[0]!.click()
    expect(restore).toHaveBeenCalledWith('/media')
    expect(mocks.release).toHaveBeenCalledWith('token')
    expect(mocks.remove).toHaveBeenCalledWith('task')
  })

  it('opens restoration without choosing a folder when missing files have no common parent', async () => {
    mocks.stream.mockImplementation(async (_options: unknown, onEvent: (event: FileAvailabilityEvent) => void) => {
      onEvent({
        type: 'complete', ...counts, missing: 2,
        folders: [
          {folder: '/media/archive', count: 1, paths: ['/media/archive/a.mp4'], canRestore: true},
          {folder: '/other/photos', count: 1, paths: ['/other/photos/b.jpg'], canRestore: true},
        ],
        folderCount: 2, stopped: false, restore: {folder: ''},
      })
    })
    start()
    await vi.waitFor(() => expect(button('maintenanceView.restorePaths')).toBeDefined())
    button('maintenanceView.restorePaths')!.click()
    expect(restore).toHaveBeenCalledWith('')
  })

  it('hides restoration when missing files have no restorable folder', async () => {
    mocks.stream.mockImplementation(async (_options: unknown, onEvent: (event: FileAvailabilityEvent) => void) => {
      onEvent({
        type: 'complete', ...counts,
        folders: [{folder: '', count: 1, paths: [''], canRestore: false}],
        folderCount: 1, stopped: false,
      })
    })
    start()
    await vi.waitFor(() => expect(root.textContent).toContain('fileAvailability.noPath'))
    expect(button('maintenanceView.restorePaths')).toBeUndefined()
  })

  it('warns about disconnected drives and moves only selected missing cards to Trash', async () => {
    const cards = [
      {id: 1, path: '/media/a.mp4'},
      {id: 2, path: '/media/b.mp4'},
      {id: 3, path: '/Volumes/External/c.mp4', disconnectedDrive: '/Volumes/External'},
    ]
    mocks.stream.mockImplementation(async (_options: unknown, onEvent: (event: FileAvailabilityEvent) => void) => {
      onEvent({
        type: 'complete', ...counts, total: 3, processed: 3, missing: 3,
        folders: [
          {folder: '/media', count: 2, paths: ['/media/a.mp4', '/media/b.mp4'], canRestore: true},
          {folder: '/Volumes/External', count: 1, paths: ['/Volumes/External/c.mp4'], canRestore: true},
        ],
        folderCount: 2, stopped: false,
        missingCards: cards,
        disconnectedDrives: [{drive: '/Volumes/External', count: 1}],
        library: 'lib',
      })
    })
    mocks.confirm.mockResolvedValue(true)
    mocks.trash.mockResolvedValue({
      trashed: [
        {id: 1, path: '/media/a.mp4', deletedAt: '2026'},
        {id: 2, path: '/media/b.mp4', deletedAt: '2026'},
      ],
      skipped: [],
    })
    start()
    await vi.waitFor(() => expect(root.querySelector('[data-testid="missing-media-trash"]')).not.toBeNull())
    expect(root.querySelector('[data-testid="disconnected-drives-warning"]')?.textContent).toContain('missingMedia.drivesWarning')

    const all = root.querySelector<HTMLInputElement>('[data-testid="select-all-missing"]')!
    all.checked = true
    all.dispatchEvent(new Event('change'))
    await nextTick()
    const boxes = [...root.querySelectorAll<HTMLInputElement>('.missing-trash__list input')]
    expect(boxes.map(box => box.checked)).toEqual([true, true, false])

    root.querySelector<HTMLButtonElement>('[data-testid="trash-selected-missing"]')!.click()
    await vi.waitFor(() => expect(mocks.trash).toHaveBeenCalledWith('lib', cards.slice(0, 2), []))
    await vi.waitFor(() => expect(root.querySelectorAll('.missing-trash__list input')).toHaveLength(1))

    await vi.waitFor(() => expect(mocks.restoreListener).not.toBeNull())
    mocks.restoreListener!('lib', [1, 2])
    await nextTick()
    expect(root.querySelectorAll('.missing-trash__list input')).toHaveLength(3)
  })

  it('cancels a running check and releases the task', async () => {
    mocks.stream.mockImplementation(({signal}: {signal: AbortSignal}) => new Promise((_resolve, reject) => {
      signal.addEventListener('abort', () => reject(new DOMException('Aborted', 'AbortError')))
    }))
    start()
    await vi.waitFor(() => expect(mocks.stream).toHaveBeenCalled())
    await nextTick()
    button('common.stop')!.click()
    await vi.waitFor(() => expect(root.textContent).toContain('maintenanceView.searchStopped'))
    expect(mocks.release).toHaveBeenCalledWith('token')
    expect(mocks.remove).toHaveBeenCalledWith('task')
  })

  it('shows an error when the stream ends without a report', async () => {
    mocks.stream.mockResolvedValue(undefined)
    start()
    await vi.waitFor(() => expect(root.textContent).toContain('fileAvailability.failed'))
    expect(root.textContent).not.toContain('fileAvailability.allAvailable')
    expect(mocks.release).toHaveBeenCalledWith('token')
  })
})
