import {describe, expect, it} from 'vitest'
import {findOverflowedIds, flattenForMoreMenu, visibleRowWidth} from './overflowActions'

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

describe('flattenForMoreMenu', () => {
  const run = () => {}

  it('lists a plain action as itself', () => {
    expect(flattenForMoreMenu([{id: 'a', icon: 'x', text: 'A', run}]))
      .toEqual([{id: 'a', icon: 'x', text: 'A', disabled: undefined, run}])
  })

  it('lists a dropdown action as its commands under its name', () => {
    expect(flattenForMoreMenu([{
      id: 'clips',
      icon: 'movie',
      text: 'Clips',
      menu: [{id: 'play', icon: 'play', text: 'Play', run}],
    }])).toEqual([{header: 'Clips'}, {id: 'play', icon: 'play', text: 'Play', run}])
  })

  it('keeps a dropdown that starts with its own section header as is', () => {
    const menu = [{header: 'Play'}, {id: 'play', icon: 'play', text: 'In order', run}]
    expect(flattenForMoreMenu([{id: 'clips', icon: 'movie', text: 'Clips', menu}])).toEqual(menu)
  })

  it('disables every command of a disabled dropdown action', () => {
    expect(flattenForMoreMenu([{
      id: 'clips',
      icon: 'movie',
      text: 'Clips',
      disabled: true,
      menu: [{id: 'play', icon: 'play', text: 'Play', run}],
    }])).toEqual([{header: 'Clips'}, {id: 'play', icon: 'play', text: 'Play', disabled: true, run}])
  })
})

describe('visibleRowWidth', () => {
  const items = [
    {id: 'a', top: 0, left: 10, right: 110},
    {id: 'b', top: 0, left: 114, right: 220},
    {id: 'c', top: 38, left: 10, right: 160},
  ]

  it('keeps the natural width when nothing is hidden', () => {
    expect(visibleRowWidth({top: 0, left: 10, right: 300}, items, new Set())).toBeNull()
  })

  it('ends at the last visible item', () => {
    expect(visibleRowWidth({top: 0, left: 10, right: 300}, items, new Set(['c']))).toBe(210)
  })

  it('collapses to nothing when every item is hidden', () => {
    expect(visibleRowWidth({top: 0, left: 10, right: 300}, items, new Set(['a', 'b', 'c']))).toBe(0)
  })
})
