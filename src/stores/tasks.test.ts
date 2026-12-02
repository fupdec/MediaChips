import {beforeEach, describe, expect, it, vi} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'
import {useTasksStore} from './tasks'
import {useNotificationsStore} from './notifications'

describe('tasks store heavy task leases', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('refuses a conflicting task and names the running one', async () => {
    const store = useTasksStore()
    const token = store.acquireHeavyTask('mediaAdding')
    expect(token).toBeTruthy()

    expect(store.acquireHeavyTask('videoImages')).toBeNull()
    await vi.dynamicImportSettled()
    const notification = useNotificationsStore().notifications.at(-1)
    expect(notification?.type).toBe('warning')
    expect(notification?.text).toContain('Adding media')
  })

  it('allows tasks on different resources side by side', () => {
    const store = useTasksStore()
    expect(store.acquireHeavyTask('videoImages')).toBeTruthy()
    expect(store.acquireHeavyTask('scraperBatch')).toBeTruthy()
    expect(store.heavyConflict('faceDetection')).toBeNull()
    expect(store.heavyConflict('autoChapters')).toBe('videoImages')
  })

  it('lets queued work of the same kind ignore itself', () => {
    const store = useTasksStore()
    const previews = store.acquireHeavyTask('videoImages')
    expect(store.heavyConflict('moving', {ignoreSameKind: true})).toBe('videoImages')
    store.releaseHeavyTask(previews)

    store.acquireHeavyTask('moving')
    expect(store.heavyConflict('moving')).toBe('moving')
    expect(store.heavyConflict('moving', {ignoreSameKind: true})).toBeNull()
  })

  it('frees the slot on release and ignores unknown tokens', () => {
    const store = useTasksStore()
    const token = store.acquireHeavyTask('faceDetection')
    store.releaseHeavyTask('heavy_unknown')
    store.releaseHeavyTask(null)
    expect(store.heavyConflict('faceDetection')).toBe('faceDetection')
    store.releaseHeavyTask(token)
    expect(store.heavyConflict('faceDetection')).toBeNull()
    expect(store.acquireHeavyTask('faceDetection')).toBeTruthy()
  })

  it('stays silent when asked not to notify', async () => {
    const store = useTasksStore()
    store.acquireHeavyTask('moving')
    const before = useNotificationsStore().notifications.length
    expect(store.acquireHeavyTask('findMissing', {notify: false})).toBeNull()
    await vi.dynamicImportSettled()
    expect(useNotificationsStore().notifications.length).toBe(before)
  })
})
