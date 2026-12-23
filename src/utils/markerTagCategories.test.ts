import {describe, expect, it} from 'vitest'
import {filterMarkerCategories} from './markerTagCategories'

describe('marker tag categories', () => {
  it('defaults to all categories for unset or invalid preferences', () => {
    for (const value of ['null', '', '{}']) {
      expect(filterMarkerCategories([1, 2], value)).toEqual([1, 2])
    }
  })
  it('filters selected categories in catalog order and ignores deleted categories', () => {
    expect(filterMarkerCategories([1, 2, 3], '[3,1,99,1,"2",-1]')).toEqual([1, 3])
  })
  it('allows hiding every category', () => {
    expect(filterMarkerCategories([1, 2], '[]')).toEqual([])
  })
})
