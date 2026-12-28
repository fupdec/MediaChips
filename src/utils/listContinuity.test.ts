import {describe, expect, it} from 'vitest'
import {isRemovalOrAppend} from './listContinuity'

describe('isRemovalOrAppend', () => {
  it('accepts removals, appends and a removal refilled from the next page', () => {
    expect(isRemovalOrAppend([1, 2, 3], [1, 3])).toBe(true)
    expect(isRemovalOrAppend([1, 2, 3], [1, 2, 3, 4])).toBe(true)
    expect(isRemovalOrAppend([1, 2, 3], [2, 3, 4])).toBe(true)
  })

  it('rejects reordered, inserted and replaced lists', () => {
    expect(isRemovalOrAppend([1, 2, 3], [3, 1])).toBe(false)
    expect(isRemovalOrAppend([1, 2, 3], [1, 4, 2, 3])).toBe(false)
    expect(isRemovalOrAppend([1, 2, 3], [4, 5])).toBe(false)
    expect(isRemovalOrAppend([], [1])).toBe(false)
  })
})
