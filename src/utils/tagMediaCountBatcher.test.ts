import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'

vi.mock('@/services/typedApi', () => ({typedApi: {}}))

import {
  queueTagMediaCount,
  resetTagMediaCountBatcher,
  setTagMediaCountsFetcher,
  TAG_MEDIA_COUNT_BATCH_SIZE,
} from './tagMediaCountBatcher'

describe('tagMediaCountBatcher', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    resetTagMediaCountBatcher()
    vi.useRealTimers()
  })

  it('answers all cards of a window with one request and shares duplicate ids', async () => {
    const fetcher = vi.fn(async (ids: number[]) =>
      Object.fromEntries(ids.map((id) => [String(id), {count: id * 10}])))
    setTagMediaCountsFetcher(fetcher)

    const results = Promise.all([queueTagMediaCount(1), queueTagMediaCount(2), queueTagMediaCount(1)])
    await vi.runAllTimersAsync()

    expect(await results).toEqual([10, 20, 10])
    expect(fetcher).toHaveBeenCalledTimes(1)
    expect(fetcher).toHaveBeenCalledWith([1, 2])
  })

  it('treats a tag missing from the answer as zero', async () => {
    setTagMediaCountsFetcher(async () => ({}))
    const result = queueTagMediaCount(7)
    await vi.runAllTimersAsync()
    expect(await result).toBe(0)
  })

  it('splits large windows into server-sized chunks', async () => {
    const fetcher = vi.fn(async (ids: number[]) =>
      Object.fromEntries(ids.map((id) => [String(id), {count: 1}])))
    setTagMediaCountsFetcher(fetcher)

    const ids = Array.from({length: TAG_MEDIA_COUNT_BATCH_SIZE + 5}, (_, i) => i + 1)
    const results = Promise.all(ids.map(queueTagMediaCount))
    await vi.runAllTimersAsync()

    expect((await results).length).toBe(ids.length)
    expect(fetcher.mock.calls.map(([chunk]) => chunk.length)).toEqual([TAG_MEDIA_COUNT_BATCH_SIZE, 5])
  })

  it('rejects the cards of a failed request and starts fresh afterwards', async () => {
    setTagMediaCountsFetcher(vi.fn()
      .mockRejectedValueOnce(new Error('offline'))
      .mockResolvedValueOnce({3: {count: 4}}))

    const failed = queueTagMediaCount(3)
    const failedAssertion = expect(failed).rejects.toThrow('offline')
    await vi.runAllTimersAsync()
    await failedAssertion

    const retried = queueTagMediaCount(3)
    await vi.runAllTimersAsync()
    expect(await retried).toBe(4)
  })
})
