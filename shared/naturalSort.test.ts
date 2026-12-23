import {describe, expect, it} from 'vitest'
import {naturalSortKey} from './naturalSort'

describe('natural file sorting', () => {
  it('handles embedded numbers, leading zeroes, case and numbers beyond safe integers', () => {
    const key = (value: string) => naturalSortKey(value)!
    expect(key('Clip2-part9') < key('clip2-part10')).toBe(true)
    expect(key('clip02')).toBe(key('CLIP2'))
    expect(key('clip9007199254740992') < key('clip9007199254740993')).toBe(true)
    expect(key('file9') < key('file10')).toBe(true)
    expect(naturalSortKey(null)).toBeNull()
  })
})
