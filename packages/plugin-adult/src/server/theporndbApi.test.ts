import {describe, expect, it} from 'vitest'
import {alignFingerprintGroups, flattenFingerprintMatches} from './theporndbApi'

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
