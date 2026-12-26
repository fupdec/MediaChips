import {beforeEach, describe, expect, it, vi} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'
import {useTasksStore} from './tasks'
import {useNotificationsStore} from './notifications'

const api = vi.hoisted(() => ({
  acquire: vi.fn(),
  renew: vi.fn(async () => ({})),
  release: vi.fn(async () => ({})),
  releaseOnUnload: vi.fn(),
}))

vi.mock('@/services/typedApi/heavyTasks', () => ({heavyTasksApi: api}))

let serverTokens = 0

describe('tasks store heavy task leases', () => {
  beforeEach(() => {
    // The renewal timer and the unload listener outlive a store.
    useTasksStore(createPinia()).stopHeavyLeaseRenewal()
    setActivePinia(createPinia())
    vi.clearAllMocks()
    api.acquire.mockImplementation(async () => ({data: {token: `server-${++serverTokens}`, ttlMs: 180_000}}))
  })

  it('refuses a conflicting task and names the running one', async () => {
    const store = useTasksStore()
    const token = await store.acquireHeavyTask('mediaAdding')
    expect(token).toBeTruthy()

    expect(await store.acquireHeavyTask('videoImages')).toBeNull()
    await vi.dynamicImportSettled()
    const notification = useNotificationsStore().notifications.at(-1)
    expect(notification?.type).toBe('warning')
    expect(notification?.text).toContain('Adding media')
    expect(api.acquire).toHaveBeenCalledTimes(1)
  })

  it('allows tasks on different resources side by side', async () => {
    const store = useTasksStore()
    expect(await store.acquireHeavyTask('videoImages')).toBeTruthy()
    expect(await store.acquireHeavyTask('scraperBatch')).toBeTruthy()
    expect(store.heavyConflict('faceDetection')).toBeNull()
    expect(store.heavyConflict('autoChapters')).toBe('videoImages')
  })

  it('lets queued work of the same kind ignore itself', async () => {
    const store = useTasksStore()
    const previews = await store.acquireHeavyTask('videoImages')
    expect(store.heavyConflict('moving', {ignoreSameKind: true})).toBe('videoImages')
    store.releaseHeavyTask(previews)

    await store.acquireHeavyTask('moving')
    expect(store.heavyConflict('moving')).toBe('moving')
    expect(store.heavyConflict('moving', {ignoreSameKind: true})).toBeNull()
  })

  it('frees the local slot and the server lease on release', async () => {
    const store = useTasksStore()
    const token = await store.acquireHeavyTask('faceDetection')
    store.releaseHeavyTask('heavy_unknown')
    store.releaseHeavyTask(null)
    expect(store.heavyConflict('faceDetection')).toBe('faceDetection')
    store.releaseHeavyTask(token)
    expect(store.heavyConflict('faceDetection')).toBeNull()
    await vi.dynamicImportSettled()
    expect(api.release).toHaveBeenCalledWith(`server-${serverTokens}`)
  })

  it('gives the server leases back when the page goes away', async () => {
    const store = useTasksStore()
    const token = await store.acquireHeavyTask('moving')
    window.dispatchEvent(new Event('pagehide'))
    expect(api.releaseOnUnload.mock.calls).toEqual([[`server-${serverTokens}`]])

    store.releaseHeavyTask(token)
    window.dispatchEvent(new Event('pagehide'))
    expect(api.releaseOnUnload).toHaveBeenCalledTimes(1)
  })

  it('stays silent when asked not to notify', async () => {
    const store = useTasksStore()
    await store.acquireHeavyTask('moving')
    const before = useNotificationsStore().notifications.length
    expect(await store.acquireHeavyTask('findMissing', {notify: false})).toBeNull()
    await vi.dynamicImportSettled()
    expect(useNotificationsStore().notifications.length).toBe(before)
  })

  it('gives up the slot when the server says another client runs a conflicting task', async () => {
    api.acquire.mockRejectedValueOnce({response: {status: 409, data: {code: 'heavy_task_busy', kind: 'videoImages', blockedBy: 'mediaAdding'}}})
    const store = useTasksStore()
    expect(await store.acquireHeavyTask('videoImages')).toBeNull()
    expect(store.heavy).toEqual([])
    expect(store.remoteHeavy).toEqual(['mediaAdding'])
    expect(store.isRemoteHeavyKind('mediaAdding')).toBe(true)
    expect(store.heavyConflict('remoteImport')).toBe('mediaAdding')
    await vi.dynamicImportSettled()
    expect(useNotificationsStore().notifications.at(-1)?.text).toContain('another device')
  })

  it('keeps the local lock when the server cannot be asked', async () => {
    api.acquire.mockRejectedValueOnce(new Error('Network Error'))
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const store = useTasksStore()
    const token = await store.acquireHeavyTask('videoImages')
    expect(token).toBeTruthy()
    expect(store.heavy[0]).toMatchObject({kind: 'videoImages', serverToken: null})
    store.releaseHeavyTask(token)
    await vi.dynamicImportSettled()
    expect(api.release).not.toHaveBeenCalled()
    warn.mockRestore()
  })

  it('blocks a start that conflicts with a task of another client known from the poll', async () => {
    const store = useTasksStore()
    store.remoteHeavy = ['libraryReset']
    expect(await store.acquireHeavyTask('markClipsExport', {notify: false})).toBeNull()
    expect(api.acquire).not.toHaveBeenCalled()
  })
})
