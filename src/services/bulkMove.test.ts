import {describe, expect, it, vi} from 'vitest'
import type {OriginalItem, OriginalJob, OriginalOperation} from '@shared/originalOperations'
import {createBulkMove, groupMoveErrors, runBulkMove, type BulkMoveApi} from './bulkMove'

/** A server where the listed files fail; every job is finished by the first poll. */
function fakeServer(errors: Record<number, string> = {}) {
  const jobs = new Map<string, OriginalJob>()
  const settle = (job: OriginalJob) => {
    let halted = false
    for (const item of job.items) {
      if (halted || item.state === 'completed') continue
      const error = errors[item.mediaId!]
      item.state = error ? 'failed' : 'completed'
      item.error = error
      if (error === 'no_space') halted = true
    }
    job.state = job.items.every(item => item.state === 'completed') ? 'completed' : 'failed'
  }
  const api = {
    sources: vi.fn(async (ids: number[]) => ({data: {items: ids.map(id => id === 9404
      ? {mediaId: id, error: 'not_found'}
      : {mediaId: id, info: {provider: 'local' as const, path: `/a/${id}.mp4`, name: `${id}.mp4`, source: {key: `/a/${id}.mp4`}, writable: true}})}})),
    create: vi.fn(async (operations: OriginalOperation[]) => {
      const items = operations.map((operation, index) => ({...operation, id: String(index), state: 'pending', phase: 'pending', bytes: 0, total: 10}) as OriginalItem)
      const job: OriginalJob = {id: `job${jobs.size}`, state: 'queued', createdAt: '', items}
      jobs.set(job.id, job)
      return {data: structuredClone(job)}
    }),
    retry: vi.fn(async (id: string) => { const job = jobs.get(id)!; job.state = 'queued'; return {data: structuredClone(job)} }),
    job: vi.fn(async (id: string) => { const job = jobs.get(id)!; if (job.state === 'queued') settle(job); return {data: structuredClone(job)} }),
    cancel: vi.fn(async (_id: string) => undefined),
  } satisfies BulkMoveApi
  return {api, errors}
}
const wait = async () => {}
const requests = (ids: number[]) => ids.map(id => ({id, folder: '/b/'}))
const range = (count: number) => Array.from({length: count}, (_, index) => index + 1)

describe('runBulkMove', () => {
  it('moves a large selection in several jobs', async () => {
    const {api} = fakeServer()
    const moved: number[] = []
    const result = await runBulkMove(createBulkMove(requests(range(450))), {api, wait, onMoved: ids => moved.push(...ids)})
    expect(api.create.mock.calls.map(([items]) => items.length)).toEqual([200, 200, 50])
    expect(api.create.mock.calls[0][0][0].target).toEqual({connectionId: undefined, key: '/b/1.mp4'})
    expect(moved).toHaveLength(450)
    expect(result).toMatchObject({failed: [], remainingIds: [], stopped: false, lost: false, totalBytes: 4500})
  })

  it('moves the rest when single files fail and retries only those on the same job', async () => {
    const {api, errors} = fakeServer({2: 'conflict'})
    const state = createBulkMove(requests([1, 2, 3, 9404]))
    const first = await runBulkMove(state, {api, wait})
    expect(first.movedIds).toEqual([1, 3])
    expect(groupMoveErrors(first.failed).map(entry => entry.error).sort()).toEqual(['conflict', 'not_found'])
    delete errors[2]
    const second = await runBulkMove(state, {api, wait, conflict: 'keep-both'})
    expect(second.movedIds).toEqual([1, 3, 2])
    expect(api.create).toHaveBeenCalledTimes(1)
    expect(api.retry).toHaveBeenCalledWith('job0', 'keep-both')
  })

  it('does not start further jobs after a problem that affects every file', async () => {
    const {api} = fakeServer({1: 'no_space'})
    const result = await runBulkMove(createBulkMove(requests(range(250))), {api, wait})
    expect(api.create).toHaveBeenCalledTimes(1)
    expect(result.failed).toHaveLength(1)
    expect(result.remainingIds).toHaveLength(249)
  })

  it('stops, cancels the running job and reports what was not reached', async () => {
    const {api} = fakeServer()
    let stop = false
    const result = await runBulkMove(createBulkMove(requests(range(250))), {api, wait, shouldStop: () => stop, onProgress: () => { stop = true }})
    expect(api.cancel).toHaveBeenCalledWith('job0')
    expect(result.stopped).toBe(true)
    expect(result.remainingIds).toHaveLength(50)
  })

  it('tolerates dropped polls but reports a server that is gone', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {})
    const {api} = fakeServer()
    api.job.mockRejectedValueOnce(new Error('blip'))
    expect((await runBulkMove(createBulkMove(requests([1])), {api, wait})).movedIds).toEqual([1])
    api.job.mockRejectedValue(new Error('gone'))
    expect(await runBulkMove(createBulkMove(requests([1])), {api, wait})).toMatchObject({lost: true, movedIds: []})
    log.mockRestore()
  })
})
