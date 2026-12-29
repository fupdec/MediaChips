import {describe, expect, it} from 'vitest'
import {cloneFilters, filtersEqual, findFilterIndex} from '@/utils/filterClone'
import type {FilterObject} from '@/types/common'

describe('filterClone', () => {
  it('clones filter rows without sharing nested values', () => {
    const filters: FilterObject[] = [
      {id: 1, param: 'name', type: 'string', cond: 'includes', val: ['foo'], note: null, active: true, lock: false, removed: false},
      {id: 2, param: 'rating', type: 'number', cond: 'more', val: {min: 1}, note: null, active: true, lock: false, removed: false},
    ]

    const cloned = cloneFilters(filters)
    expect(cloned).toEqual(filters)
    expect(cloned).not.toBe(filters)
    expect(cloned[0].val).not.toBe(filters[0].val)
    expect(cloned[1].val).not.toBe(filters[1].val)

    ;(cloned[0].val as string[]).push('bar')
    expect(filters[0].val).toEqual(['foo'])
  })

  it('compares filters by value', () => {
    const left: FilterObject[] = [
      {id: 1, param: 'name', type: 'string', cond: 'includes', val: ['a'], note: null, active: true, lock: false, removed: false},
    ]
    const right: FilterObject[] = [
      {id: 1, param: 'name', type: 'string', cond: 'includes', val: ['a'], note: null, active: true, lock: false, removed: false},
    ]

    expect(filtersEqual(left, right)).toBe(true)
    expect(filtersEqual(left, cloneFilters(right))).toBe(true)
    expect(filtersEqual(left, [{...left[0], val: ['b']}]))
  })

  it('finds a filter row in a list sorted differently', () => {
    const row = (patch: Partial<FilterObject>): FilterObject => ({
      id: null, param: 'name', type: 'string', cond: 'includes', val: 'a', note: null, active: true, lock: false, ...patch,
    })
    const inactive = row({id: 1, active: false})
    const active = row({id: 2})
    expect(findFilterIndex([active, inactive], active)).toBe(0)
    expect(findFilterIndex([inactive, active], active)).toBe(1)

    // The panel adds a clientKey to unsaved rows that the store copy does not have.
    const unsaved = row({param: 5, val: [7]})
    expect(findFilterIndex([active, row({param: 5, val: [7], clientKey: 'k'})], unsaved)).toBe(1)
    expect(findFilterIndex([row({clientKey: 'a'}), row({clientKey: 'b'})], row({clientKey: 'b'}))).toBe(1)
    expect(findFilterIndex([inactive], unsaved)).toBe(-1)
  })
})
