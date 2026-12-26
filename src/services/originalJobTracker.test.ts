import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import type {OriginalItem, OriginalJob} from '@shared/originalOperations'
import {originalItemName, originalJobProgress, resumeOriginalJobs, trackOriginalJob} from './originalJobTracker'

const mocks = vi.hoisted(() => ({
  app: {dbPath: 'a'}, notify: vi.fn(), api: {job: vi.fn(), jobs: vi.fn(), cancel: vi.fn(async () => {})},
  tasks: {setTask: vi.fn(() => 'task'), updateTask: vi.fn(), removeTask: vi.fn()},
}))
vi.mock('@/services/typedApi/originalOperations', () => ({originalOperationsApi: mocks.api}))
vi.mock('@/services/electronBridge', () => ({isElectron: () => true}))
vi.mock('@/services/shellService', () => ({openPath: vi.fn(async () => {})}))
vi.mock('@/services/notificationService', () => ({setNotification: mocks.notify}))
vi.mock('@/services/lazyTranslate', () => ({translateLazy: async (key: string) => `t:${key}`}))
vi.mock('@/stores/app', () => ({useAppStore: () => mocks.app}))
vi.mock('@/stores/tasks', () => ({useTasksStore: () => mocks.tasks}))

const item = (patch: Partial<OriginalItem> = {}): OriginalItem => ({id: 'i', kind: 'download', mediaId: 1, conflict: 'fail',
  target: {key: '/out/clip.mp4'}, state: 'pending', phase: 'pending', bytes: 0, total: 0, ...patch})
const job = (id: string, state: OriginalJob['state'], items = [item()]): OriginalJob => ({id, state, createdAt: '', items})

beforeEach(() => { vi.useFakeTimers(); vi.clearAllMocks(); mocks.app.dbPath = 'a' })
afterEach(() => { vi.useRealTimers() })

it('follows a job once and reports the result', async () => {
  mocks.api.job.mockResolvedValueOnce({data: job('1', 'running', [item({state: 'running', bytes: 5, total: 10})])})
    .mockResolvedValueOnce({data: job('1', 'completed', [item({state: 'completed'})])})
  trackOriginalJob(job('1', 'queued')); trackOriginalJob(job('1', 'queued'))
  await vi.advanceTimersByTimeAsync(1000)
  expect(mocks.tasks.updateTask).toHaveBeenLastCalledWith('task', expect.objectContaining({progress: 50}))
  await vi.advanceTimersByTimeAsync(1000)
  expect(mocks.tasks.setTask).toHaveBeenCalledTimes(1)
  expect(mocks.tasks.removeTask).toHaveBeenCalledWith('task')
  expect(mocks.notify).toHaveBeenCalledTimes(1)
  expect(mocks.notify).toHaveBeenCalledWith(expect.objectContaining({type: 'success', title: 't:originals.download', context: ['clip.mp4']}))
})

it('reports the reason of a failure', async () => {
  mocks.api.job.mockResolvedValueOnce({data: job('2', 'failed', [item({state: 'failed', error: 'no_space'})])})
  trackOriginalJob(job('2', 'queued'))
  await vi.advanceTimersByTimeAsync(1000)
  expect(mocks.notify).toHaveBeenCalledWith(expect.objectContaining({type: 'error', text: 't:originals.errors.no_space'}))
})

it('stops the server job from the task without another message', async () => {
  mocks.api.job.mockResolvedValueOnce({data: job('3', 'failed', [item({state: 'failed', error: 'cancelled'})])})
  trackOriginalJob(job('3', 'running'))
  await vi.advanceTimersByTimeAsync(0)
  mocks.tasks.updateTask.mock.calls[0][1].action()
  expect(mocks.api.cancel).toHaveBeenCalledWith('3')
  await vi.advanceTimersByTimeAsync(1000)
  expect(mocks.notify).not.toHaveBeenCalled()
})

it('drops the task silently after a library switch', async () => {
  trackOriginalJob(job('4', 'running'))
  await vi.advanceTimersByTimeAsync(0)
  mocks.app.dbPath = 'b'
  await vi.advanceTimersByTimeAsync(1000)
  expect(mocks.tasks.removeTask).toHaveBeenCalledWith('task')
  expect(mocks.api.job).not.toHaveBeenCalled()
  expect(mocks.notify).not.toHaveBeenCalled()
})

it('does not keep an abandoned upload among running tasks', async () => {
  const waiting = job('5', 'awaiting_upload', [item({kind: 'upload'})])
  mocks.api.job.mockResolvedValue({data: waiting})
  trackOriginalJob(waiting)
  await vi.advanceTimersByTimeAsync(65_000)
  expect(mocks.tasks.removeTask).toHaveBeenCalledWith('task')
  expect(mocks.notify).not.toHaveBeenCalled()
})

it('resumes only jobs that still run', async () => {
  mocks.api.jobs.mockResolvedValueOnce({data: [job('6', 'completed'), job('7', 'running'), job('8', 'awaiting_upload')]})
  mocks.api.job.mockResolvedValue({data: job('7', 'completed', [item({state: 'completed'})])})
  await resumeOriginalJobs()
  await vi.advanceTimersByTimeAsync(1000)
  expect(mocks.tasks.setTask).toHaveBeenCalledTimes(1)
})

it('names files and never shows opaque cloud ids', () => {
  expect(originalItemName(item({target: {key: 'C:\\out\\a.mp4'}}))).toBe('a.mp4')
  expect(originalItemName(item({target: {connectionId: 'google-drive', key: 'opaque', name: 'b.mp4'}}))).toBe('b.mp4')
  expect(originalItemName(item({target: undefined, source: {connectionId: 'google-drive', key: 'opaque'}}))).toBe('')
  expect(originalJobProgress(job('x', 'running', [item({state: 'completed'}), item({bytes: 1, total: 2})]))).toBe(75)
})
