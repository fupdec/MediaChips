import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {runBulkDeleteJob} from './bulkDeleteJob'

const mocks = vi.hoisted(() => ({get: vi.fn(), stop: vi.fn(), resume: vi.fn(), notify: vi.fn(), update: vi.fn(), close: vi.fn()}))
vi.mock('@/stores/settings', () => ({useSettingsStore: () => ({locale: 'en'})}))
vi.mock('@/stores/notifications', () => ({useNotificationsStore: () => ({setNotification: mocks.notify, updateNotification: mocks.update, closeNotification: mocks.close})}))
vi.mock('@/services/typedApi', () => ({typedApi: {getMediaDeleteJob: mocks.get, stopMediaDeleteJob: mocks.stop, resumeMediaDeleteJob: mocks.resume}}))

const ids = Array.from({length: 600}, (_, index) => index + 1)
const job = (status: string, doneIds: number[] = [], failedIds: number[] = []) => ({data: {
  id: 'j', kind: 'tag-delete', status, total: ids.length, processed: doneIds.length + failedIds.length, doneIds, failedIds,
  doneCount: doneIds.length, failedCount: failedIds.length, remaining: 0,
}}) as any
beforeEach(() => { vi.resetAllMocks(); vi.useFakeTimers(); mocks.notify.mockReturnValue(1); mocks.stop.mockResolvedValue({}) })
afterEach(() => { vi.useRealTimers() })

async function run(start: any) {
  const onSettled = vi.fn()
  const running = runBulkDeleteJob({ids, permanent: false, start: async () => start, onSettled})
  await vi.runAllTimersAsync()
  await running
  return onSettled
}

describe('runBulkDeleteJob', () => {
  it('shows progress for a large job, survives a dropped poll and closes the progress', async () => {
    mocks.get.mockRejectedValueOnce(new Error('blip')).mockResolvedValue(job('completed', ids))
    const onSettled = await run(job('running'))
    expect(onSettled).toHaveBeenCalledWith({doneIds: ids, failedIds: [], remainingIds: []})
    expect(mocks.update).toHaveBeenCalled()
    expect(mocks.close).toHaveBeenCalledWith(1)
  })

  it('stops on the server and reports what was not reached', async () => {
    mocks.get.mockImplementation(async () => {
      if (!mocks.stop.mock.calls.length) mocks.notify.mock.calls[0][0].actions[0].action()
      return job(mocks.stop.mock.calls.length && mocks.get.mock.calls.length > 1 ? 'stopped' : 'running', mocks.get.mock.calls.length > 1 ? [1, 2] : [])
    })
    const onSettled = await run(job('running'))
    expect(mocks.stop).toHaveBeenCalledWith('j')
    expect(onSettled.mock.calls[0][0]).toMatchObject({doneIds: [1, 2], remainingIds: ids.slice(2)})
    expect(mocks.notify.mock.calls.at(-1)![0].actions[0].id).toBe('delete-resume')
  })

  it('treats nothing as deleted when the server is gone', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {})
    mocks.get.mockRejectedValue(new Error('gone'))
    expect(await run(job('running'))).toHaveBeenCalledWith({doneIds: [], failedIds: ids, remainingIds: []})
    log.mockRestore()
  })

  it('does not bring back deleted ids when a continued run loses the server', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {})
    const onSettled = await run(job('stopped', [1, 2]))
    mocks.resume.mockRejectedValue(new Error('gone'))
    mocks.notify.mock.calls.at(-1)![0].actions[0].action()
    await vi.runAllTimersAsync()
    expect(onSettled).toHaveBeenLastCalledWith({doneIds: [1, 2], failedIds: ids.slice(2), remainingIds: []})
    log.mockRestore()
  })
})
