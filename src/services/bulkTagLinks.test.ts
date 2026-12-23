import {describe, expect, it, vi} from 'vitest'
import {linkTagsInBatches} from './bulkTagLinks'

const links = (count: number) => Array.from({length: count}, (_, index) => ({mediaId: index + 1}))
const rejected = () => Object.assign(new Error('constraint'), {response: {status: 500}})

describe('linkTagsInBatches', () => {
  it('sends batches and reports only created links', async () => {
    const post = vi.fn(async (batch: Array<{mediaId: number}>) => ({data: batch.filter(link => link.mediaId % 2)}))
    const onProgress = vi.fn()
    const result = await linkTagsInBatches(links(1200), post, {onProgress})
    expect(post.mock.calls.map(([batch]) => batch.length)).toEqual([500, 500, 200])
    expect(result).toMatchObject({failed: [], error: null, stopped: false})
    expect(result.added).toHaveLength(600)
    expect(onProgress.mock.calls.map(([done]) => done)).toEqual([500, 1000, 1200])
  })

  it('saves everything but the bad link of a rejected batch', async () => {
    const post = vi.fn(async (batch: Array<{mediaId: number}>) => {
      if (batch.some(link => link.mediaId === 137)) throw rejected()
      return {data: batch}
    })
    const result = await linkTagsInBatches(links(500), post)
    expect(result.failed).toEqual([{mediaId: 137}])
    expect(result.added).toHaveLength(499)
    expect(post.mock.calls.length).toBeLessThan(25)
  })

  it('does not hammer a server that is down or rejects everything', async () => {
    const down = vi.fn(async () => { throw new Error('Network Error') })
    expect((await linkTagsInBatches(links(500), down)).failed).toHaveLength(500)
    expect(down).toHaveBeenCalledTimes(1)
    const refusing = vi.fn(async () => { throw rejected() })
    expect((await linkTagsInBatches(links(500), refusing)).failed).toHaveLength(500)
    expect(refusing.mock.calls.length).toBeLessThan(100)
  })

  it('stops before the next batch', async () => {
    let stop = false
    const post = vi.fn(async (batch: Array<{mediaId: number}>) => { stop = true; return {data: batch} })
    const result = await linkTagsInBatches(links(1000), post, {shouldStop: () => stop})
    expect(result.stopped).toBe(true)
    expect(result.added).toHaveLength(500)
  })
})
