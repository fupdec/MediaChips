import {beforeEach, describe, expect, it, vi} from 'vitest'
import type {DeviceDownloadStatus} from '@shared/electron/ipc'
import {cancelDeviceDownload, deviceDownloadJobs, forgetDeviceDownload, listenDeviceDownloads, startDeviceDownload} from './deviceDownloads'

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(), on: vi.fn(), notify: vi.fn(), openPath: vi.fn(async () => {}),
  tasks: {setTask: vi.fn(() => 'task'), updateTask: vi.fn(), removeTask: vi.fn()},
}))
vi.mock('@/services/electronBridge', () => ({getElectronAPI: () => ({invoke: mocks.invoke, on: mocks.on})}))
vi.mock('@/services/shellService', () => ({openPath: mocks.openPath}))
vi.mock('@/services/notificationService', () => ({setNotification: mocks.notify}))
vi.mock('@/services/lazyTranslate', () => ({translateLazy: async (key: string) => key}))
vi.mock('@/stores/app', () => ({useAppStore: () => ({dbPath: 'lib'})}))
vi.mock('@/stores/tasks', () => ({useTasksStore: () => mocks.tasks}))

const base: DeviceDownloadStatus = {id: 'a', source: {library: 'lib', mediaId: 1, copyId: 'c'}, createdAt: '2026-01-01T00:00:00.000Z', name: 'clip.mp4', filePath: '/d/clip.mp4', state: 'running', received: 0, total: null}
let emit: (patch?: Partial<DeviceDownloadStatus>) => Promise<void>
beforeEach(() => {
  vi.clearAllMocks()
  listenDeviceDownloads()
  const listener = mocks.on.mock.calls[0][1]
  emit = async patch => { listener({...base, ...patch}); await new Promise(resolve => setTimeout(resolve)) }
})

describe('device downloads', () => {
  it('shows one stoppable task and offers the folder when done', async () => {
    await emit()
    await emit({received: 50, total: 100})
    expect(mocks.tasks.setTask).toHaveBeenCalledTimes(1)
    expect(mocks.tasks.updateTask).toHaveBeenLastCalledWith('task', expect.objectContaining({progress: 50}))
    const [task] = mocks.tasks.setTask.mock.calls[0] as unknown as [{action: () => void}]
    task.action()
    expect(mocks.invoke).toHaveBeenCalledWith('deviceDownload:cancel', 'a')
    await emit({state: 'completed'})
    expect(mocks.tasks.removeTask).toHaveBeenCalledWith('task')
    const [notification] = mocks.notify.mock.calls[0]
    expect(notification).toMatchObject({type: 'success', filePath: '/d/clip.mp4'})
    notification.actions[0].action()
    expect(mocks.openPath).toHaveBeenCalledWith('/d/clip.mp4', true)
  })

  it('explains a failure and stays quiet after a stop', async () => {
    await emit(); await emit({state: 'cancelled'})
    expect(mocks.notify).not.toHaveBeenCalled()
    await emit(); await emit({state: 'failed', error: 'no_space'})
    expect(mocks.notify).toHaveBeenLastCalledWith(expect.objectContaining({type: 'error', text: 'originals.errors.no_space'}))
    await emit(); await emit({state: 'failed', error: 'download_failed'})
    expect(mocks.notify).toHaveBeenLastCalledWith(expect.objectContaining({text: 'copies.errors.download_failed'}))
  })

  it('lists downloads of a card like server operations and keeps them after a restart', async () => {
    await emit({id: 'h', received: 5, total: 10})
    await emit({id: 'other', source: {library: 'other', mediaId: 1, copyId: 'c'}})
    expect(deviceDownloadJobs([1]).find(job => job.id === 'h')).toMatchObject({state: 'running', items: [{kind: 'download', target: {key: '/d/clip.mp4'}, bytes: 5, total: 10}]})
    expect(deviceDownloadJobs([1]).some(job => job.id === 'other')).toBe(false)
    expect(deviceDownloadJobs([2])).toEqual([])
    await cancelDeviceDownload('h')
    expect(mocks.invoke).toHaveBeenCalledWith('deviceDownload:cancel', 'h')

    vi.resetModules()
    const restarted = await import('./deviceDownloads')
    expect(restarted.deviceDownloadJobs([1]).find(job => job.id === 'h')?.state).toBe('interrupted')

    await emit({id: 'h', state: 'cancelled'})
    expect(deviceDownloadJobs([1]).find(job => job.id === 'h')).toMatchObject({state: 'failed', items: [{error: 'cancelled'}]})
    forgetDeviceDownload('h')
    expect(deviceDownloadJobs([1]).some(job => job.id === 'h')).toBe(false)
  })

  it('accepts a closed save dialog and rejects a refused address', async () => {
    mocks.invoke.mockResolvedValueOnce({canceled: true})
    await expect(startDeviceDownload({url: 'u', name: 'n', mediaId: 1, copyId: 'c'})).resolves.toBe(false)
    mocks.invoke.mockResolvedValueOnce({error: 'invalid_url'})
    await expect(startDeviceDownload({url: 'u', name: 'n', mediaId: 1, copyId: 'c'})).rejects.toThrow('invalid_url')
  })
})
