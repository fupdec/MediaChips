import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createApp, reactive} from 'vue'
import type {BackgroundTaskSnapshot} from '@shared/backgroundTasks'
import {startedHere, useBackgroundTasksSync} from './useBackgroundTasksSync'
import {backgroundTasksApi} from '@/services/typedApi/backgroundTasks'

const putSetting = vi.hoisted(() => vi.fn())
vi.mock('@/services/typedApi', () => ({typedApi: {putSetting}}))
vi.mock('@/services/notificationService', () => ({setNotification: vi.fn()}))

const stores = vi.hoisted(() => ({app: {dbPath: 'a'}, tasks: {
  list: [] as Array<{id: string}>, heavy: [] as Array<{kind: string}>, setTask: vi.fn(), updateTask: vi.fn(), removeTask: vi.fn(),
}}))
vi.mock('@/stores/app', () => ({useAppStore: () => stores.app}))
vi.mock('@/stores/tasks', () => ({useTasksStore: () => stores.tasks}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/services/formatUtils', () => ({getReadableFileSize: String}))
vi.mock('@/services/typedApi/backgroundTasks', () => ({backgroundTasksApi: {list: vi.fn()}}))
vi.mock('@/services/videoUpscaleJobs', () => ({isUpscaleTaskFollowedHere: () => false}))

const cleanups: Array<() => void> = []
beforeEach(() => {
  vi.useFakeTimers()
  vi.resetAllMocks()
  stores.app = reactive({dbPath: 'a'})
  stores.tasks.list = []
  stores.tasks.heavy = []
  stores.tasks.setTask.mockImplementation(() => {
    const id = `ui-${stores.tasks.list.length}`
    stores.tasks.list.push({id})
    return id
  })
  Object.defineProperty(document, 'hidden', {configurable: true, value: false})
})
afterEach(() => { cleanups.splice(0).forEach(fn => fn()); vi.useRealTimers() })
function setup() {
  const app = createApp({setup() { useBackgroundTasksSync(); return () => null }})
  app.mount(document.createElement('div'))
  cleanups.push(() => app.unmount())
}
function response(id?: string) {
  const tasks: BackgroundTaskSnapshot[] = id ? [{id, kind: 'nasAssets', processed: 2, total: 10,
    unit: 'items', runningMs: 3000}] : []
  return {data: {tasks}}
}
function deferred() {
  let resolve!: (value: ReturnType<typeof response>) => void
  const promise = new Promise<ReturnType<typeof response>>(done => { resolve = done })
  return {promise, resolve}
}
async function flush(ms = 0) { await vi.advanceTimersByTimeAsync(ms) }

describe('background task polling lifecycle', () => {
  it('disables automatic NAS processing from the mirrored task', async () => {
    vi.mocked(backgroundTasksApi.list).mockResolvedValue(response('nasAssets') as never)
    setup()
    await flush()
    const task = stores.tasks.setTask.mock.calls[0][0]
    expect(task.actionLabel).toBe('background_tasks.nasStop')
    await task.action()
    expect(putSetting).toHaveBeenCalledWith('nasAutoAssets', '0')
  })

  it('does not recreate tasks from a response received after disposal', async () => {
    const old = deferred()
    vi.mocked(backgroundTasksApi.list).mockReturnValueOnce(old.promise as never)
    setup()
    const signal = vi.mocked(backgroundTasksApi.list).mock.calls[0][0]
    cleanups.pop()!()
    expect(signal?.aborted).toBe(true)
    old.resolve(response('old'))
    await flush(20_000)
    expect(stores.tasks.setTask).not.toHaveBeenCalled()
    expect(backgroundTasksApi.list).toHaveBeenCalledTimes(1)
    expect(vi.getTimerCount()).toBe(0)
  })

  it('starts a fresh poll immediately on library change and ignores the old response', async () => {
    const old = deferred()
    vi.mocked(backgroundTasksApi.list).mockReturnValueOnce(old.promise as never)
      .mockResolvedValue(response('new') as never)
    setup()
    const signal = vi.mocked(backgroundTasksApi.list).mock.calls[0][0]
    stores.app.dbPath = 'b'
    expect(signal?.aborted).toBe(true)
    expect(backgroundTasksApi.list).toHaveBeenCalledTimes(2)
    await flush()
    old.resolve(response('old'))
    await flush()
    expect(stores.tasks.setTask).toHaveBeenCalledTimes(1)
    await flush(2000)
    expect(backgroundTasksApi.list).toHaveBeenCalledTimes(3)
    expect(stores.tasks.updateTask).toHaveBeenCalledTimes(1)
  })

  it('ignores an old response after switching A -> B -> A', async () => {
    const first = deferred(), second = deferred(), third = deferred()
    vi.mocked(backgroundTasksApi.list).mockReturnValueOnce(first.promise as never)
      .mockReturnValueOnce(second.promise as never).mockReturnValueOnce(third.promise as never)
    setup()
    stores.app.dbPath = 'b'
    stores.app.dbPath = 'a'
    third.resolve(response('current'))
    await flush()
    first.resolve(response('stale-a'))
    second.resolve(response('stale-b'))
    await flush()
    expect(stores.tasks.setTask).toHaveBeenCalledTimes(1)
    expect(stores.tasks.updateTask).not.toHaveBeenCalled()
    expect(stores.tasks.removeTask).not.toHaveBeenCalled()
  })

  it('removes mirrored tasks and replaces an idle timer when switching libraries', async () => {
    vi.mocked(backgroundTasksApi.list).mockResolvedValueOnce(response('old') as never)
      .mockResolvedValue(response() as never)
    setup()
    await flush()
    stores.app.dbPath = 'b'
    await flush()
    expect(stores.tasks.removeTask).toHaveBeenCalledExactlyOnceWith('ui-0')
    await flush(2000)
    expect(backgroundTasksApi.list).toHaveBeenCalledTimes(2)
    await flush(6000)
    expect(backgroundTasksApi.list).toHaveBeenCalledTimes(3)
  })

  it('recovers from a failed poll without overlapping requests', async () => {
    vi.mocked(backgroundTasksApi.list).mockRejectedValueOnce(new Error('timeout'))
      .mockResolvedValue(response() as never)
    setup()
    await flush(7999)
    expect(backgroundTasksApi.list).toHaveBeenCalledTimes(1)
    await flush(1)
    expect(backgroundTasksApi.list).toHaveBeenCalledTimes(2)
  })

  it('skips network requests while the document is hidden', async () => {
    Object.defineProperty(document, 'hidden', {configurable: true, value: true})
    vi.mocked(backgroundTasksApi.list).mockResolvedValue(response() as never)
    setup()
    await flush(8000)
    expect(backgroundTasksApi.list).not.toHaveBeenCalled()
    Object.defineProperty(document, 'hidden', {configurable: true, value: false})
    await flush(8000)
    expect(backgroundTasksApi.list).toHaveBeenCalledTimes(1)
  })
})

describe('startedHere', () => {
  it('hides the server copy of a backup this tab runs, but not one from another window', () => {
    expect(startedHere({kind: 'libraryBackup', id: 'libraryBackup'}, ['libraryBackup'])).toBe(true)
    expect(startedHere({kind: 'libraryBackup', id: 'libraryBackup'}, ['mediaAdding'])).toBe(false)
    expect(startedHere({kind: 'copyDiscovery', id: 'copyDiscovery'}, ['libraryBackup'])).toBe(false)
  })

  it('hides an upscale job this page already shows with its own buttons', () => {
    const followed = (id: string) => id === 'videoUpscale:a'
    expect(startedHere({kind: 'videoUpscale', id: 'videoUpscale:a'}, [], followed)).toBe(true)
    expect(startedHere({kind: 'videoUpscale', id: 'videoUpscale:b'}, [], followed)).toBe(false)
  })
})
