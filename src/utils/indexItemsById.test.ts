import {describe, expect, it} from 'vitest'
import {indexItemsById} from './indexItemsById'

describe('indexItemsById', () => {
  it('matches numeric IDs and preserves the first duplicate and object identity', () => {
    const first = {id: '12'}
    const items = [first, {id: 12}, {id: 7}, {id: 'invalid'}]
    const index = indexItemsById(items)
    expect(index.get(12)).toBe(first)
    expect(index.get(7)).toBe(items[2])
    expect(index.has(NaN)).toBe(false)
    expect(index.get(99)).toBeUndefined()
    expect(indexItemsById([]).size).toBe(0)
  })
})
