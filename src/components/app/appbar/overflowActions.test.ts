import {describe, expect, it} from 'vitest'
import {findOverflowedIds} from './overflowActions'

const row = {top: 0, left: 0, right: 300}

describe('findOverflowedIds', () => {
  it('returns nothing when every item is on the first line', () => {
    expect(findOverflowedIds(row, [
      {id: 'a', top: 0, left: 0, right: 100},
      {id: 'b', top: 0, left: 104, right: 200},
    ])).toEqual([])
  })

  it('returns items wrapped onto later lines', () => {
    expect(findOverflowedIds(row, [
      {id: 'a', top: 0, left: 0, right: 100},
      {id: 'b', top: 0, left: 104, right: 200},
      {id: 'c', top: 38, left: 0, right: 120},
      {id: 'd', top: 38, left: 124, right: 220},
    ])).toEqual(['c', 'd'])
  })

  it('treats an item wider than the row as overflowed', () => {
    expect(findOverflowedIds({top: 0, left: 0, right: 80}, [
      {id: 'a', top: 0, left: 0, right: 100},
    ])).toEqual(['a'])
  })

  it('ignores sub-pixel rounding', () => {
    expect(findOverflowedIds(row, [
      {id: 'a', top: 0.4, left: 0, right: 100},
      {id: 'b', top: 0, left: 104, right: 300.5},
    ])).toEqual([])
  })

  it('handles an empty row', () => {
    expect(findOverflowedIds(row, [])).toEqual([])
  })
})
