import axios from 'axios'
import {describe, expect, it, vi} from 'vitest'
import {alignFingerprintGroups, flattenFingerprintMatches, fetchTpdbPerformer} from './theporndbApi'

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
