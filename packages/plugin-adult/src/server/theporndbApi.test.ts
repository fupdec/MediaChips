import axios, {AxiosError} from 'axios'
import {describe, expect, it, vi} from 'vitest'
import {
  alignFingerprintGroups,
  flattenFingerprintMatches,
  fetchTpdbPerformer,
  isTpdbRateLimited,
  searchTpdbScenes,
  toTpdbError,
  tpdbRetryAfterMs,
} from './theporndbApi'

describe('theporndbApi helpers', () => {
  it('flattens nested fingerprint matches and deduplicates scenes', () => {
    const scenes = flattenFingerprintMatches([
      [
        {id: '1', title: 'Scene A'},
        {id: '2', title: 'Scene B'},
      ],
      [
        {id: '2', title: 'Scene B duplicate'},
        {id: '3', title: 'Scene C'},
      ],
    ])

    expect(scenes.map((scene) => scene.id)).toEqual(['1', '2', '3'])
  })
})

describe('alignFingerprintGroups', () => {
  const scene = (id: string) => ({id, title: id})

  it('keeps one scene list per requested file, in order', () => {
    const r = alignFingerprintGroups([[scene('a')], [], [scene('b'), scene('b'), scene('c')]], 3)
    expect(r?.map((group) => group.map((s) => s.id))).toEqual([['a'], [], ['b', 'c']])
  })

  it('refuses to guess when the counts differ', () => {
    expect(alignFingerprintGroups([[scene('a')]], 2)).toBeNull()
    expect(alignFingerprintGroups(null, 1)).toBeNull()
    expect(alignFingerprintGroups(undefined, 0)).toBeNull()
  })
})

describe('fetchTpdbPerformer', () => {
  it('loads the full profile without limiting posters to the search preview', async () => {
    const posters = Array.from({length: 23}, (_, id) => ({id, url: `https://example.com/${id}.jpg`}))
    const performer = {id: 'performer-id', name: 'Performer', posters}
    const get = vi.spyOn(axios, 'get').mockResolvedValue({data: {data: performer}})
    try {
      const result = await fetchTpdbPerformer('performer/id', {apiKey: 'test-key'})
      expect(get).toHaveBeenCalledWith(
        'https://api.theporndb.net/performers/performer%2Fid',
        expect.any(Object),
      )
      expect(result.data).toEqual([performer])
      expect(result.data[0].posters).toHaveLength(23)
    } finally {
      get.mockRestore()
    }
  })
})

describe('toTpdbError rate limits', () => {
  it('maps upstream 429 to a rate-limit message', () => {
    const err = new AxiosError('Request failed with status code 429', 'ERR_BAD_REQUEST', undefined, undefined, {status: 429} as never)
    const mapped = toTpdbError(err)
    expect(mapped.message).toMatch(/rate limit/i)
    expect((mapped as Error & {code?: string}).code).toBe('rate_limited')
  })
})

describe('isTpdbRateLimited', () => {
  it('detects HTTP 429 and GraphQL Too Many Attempts', () => {
    const err429 = new AxiosError('Request failed with status code 429', 'ERR_BAD_REQUEST', undefined, undefined, {status: 429} as never)
    expect(isTpdbRateLimited(err429)).toBe(true)
    expect(isTpdbRateLimited(new Error('Too Many Attempts.'))).toBe(true)
    expect(isTpdbRateLimited(new Error('network down'))).toBe(false)
  })
})

describe('tpdbRetryAfterMs', () => {
  it('honours Retry-After and otherwise waits out the per-minute window', () => {
    const err = new AxiosError('429', 'ERR_BAD_REQUEST', undefined, undefined, {
      status: 429,
      headers: {'retry-after': '3'},
    } as never)
    expect(tpdbRetryAfterMs(err, 0)).toBe(3000)
    expect(tpdbRetryAfterMs(new Error('Too Many Attempts.'), 0)).toBe(65_000)
    expect(tpdbRetryAfterMs(new Error('Too Many Attempts.'), 2)).toBe(105_000)
  })
})

describe('searchTpdbScenes retries', () => {
  it('retries GraphQL Too Many Attempts then succeeds', async () => {
    const post = vi.spyOn(axios, 'post')
      .mockResolvedValueOnce({data: {errors: [{message: 'Too Many Attempts.'}]}})
      .mockResolvedValueOnce({data: {data: {searchScene: [{id: '1', title: 'A'}]}}})
    try {
      const scenes = await searchTpdbScenes('query', {limit: 1}, {apiKey: 'test-key'})
      expect(scenes).toEqual([{id: '1', title: 'A'}])
      expect(post).toHaveBeenCalledTimes(2)
    } finally {
      post.mockRestore()
    }
  })
})
