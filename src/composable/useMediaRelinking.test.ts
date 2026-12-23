import {beforeEach, describe, expect, it, vi} from 'vitest'
import type {MediaRelinkEvent} from '@shared/mediaRelink'
import {useMediaRelinking} from './useMediaRelinking'

const mocks = vi.hoisted(() => ({
  stream: vi.fn(), acquireHeavyTask: vi.fn(async () => 'lease'), releaseHeavyTask: vi.fn(), setTask: vi.fn((_task: {action?: unknown}) => 'relink-task'), updateTask: vi.fn(),
}))
vi.mock('vue-i18n', () => ({useI18n: () => ({t: (key: string) => key})}))
vi.mock('@/stores/tasks', () => ({useTasksStore: () => mocks}))
vi.mock('@/services/ndjsonStream', () => ({postApiNdjsonStream: mocks.stream}))

const matches = [{id: 1, oldPath: '/old', newPath: '/new', confirmedOriginal: true}]
beforeEach(() => vi.clearAllMocks())

describe('file relinking task', () => {
  it('shows progress and only succeeds after the server commits', async () => {
    mocks.stream.mockImplementation(async (_path, _options, onEvent: (event: MediaRelinkEvent) => void) => {
      onEvent({type: 'progress', processed: 0, total: 1, path: '/new'})
      onEvent({type: 'progress', processed: 1, total: 1, path: '/new'})
      onEvent({type: 'done', updated: 1})
    })
    const task = useMediaRelinking()
    await expect(task.relink(matches)).resolves.toEqual({updated: 1})
    expect(task.processed.value).toBe(1)
    expect(task.currentPath.value).toBe('/new')
    expect(mocks.updateTask).toHaveBeenCalledWith('relink-task', expect.objectContaining({progress: 100}))
    expect(mocks.updateTask).toHaveBeenLastCalledWith('relink-task', {done: true, action: undefined, color: 'success'})
  })

  it('does not report success for a truncated stream or a server error', async () => {
    const task = useMediaRelinking()
    mocks.stream.mockResolvedValueOnce(undefined)
    await expect(task.relink(matches)).rejects.toThrow('media.relink.failed')
    mocks.stream.mockImplementationOnce(async (_path, _options, onEvent) => {
      onEvent({type: 'error', message: 'File changed'})
    })
    await expect(task.relink(matches)).rejects.toThrow('File changed')
    expect(mocks.updateTask).toHaveBeenLastCalledWith('relink-task', expect.objectContaining({color: 'warning', done: true}))
  })

  it('wires the task stop action to the request abort signal', async () => {
    const task = useMediaRelinking()
    mocks.stream.mockImplementationOnce(async (_path, options) => {
      const action = mocks.setTask.mock.calls[0][0]?.action as () => void
      action()
      expect(options.signal.aborted).toBe(true)
      throw new DOMException('Aborted', 'AbortError')
    })
    await expect(task.relink(matches)).rejects.toMatchObject({name: 'AbortError'})
  })
})
