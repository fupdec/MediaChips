import {describe, expect, it} from 'vitest'
import {joinMenuGroups, normalizeMenuDividers} from './menuDividers'

const item = (name: string) => ({type: 'item', name})
const divider = {type: 'divider'}

describe('normalizeMenuDividers', () => {
  it('drops leading, trailing and repeated dividers', () => {
    expect(normalizeMenuDividers([divider, item('a'), divider, divider, item('b'), divider]))
      .toEqual([item('a'), divider, item('b')])
  })

  it('cleans submenus without touching the original entries', () => {
    const source = {type: 'menu', name: 'm', menu: [divider, item('a'), divider]}
    expect(normalizeMenuDividers([source])).toEqual([{type: 'menu', name: 'm', menu: [item('a')]}])
    expect(source.menu).toHaveLength(3)
  })

  it('returns an empty menu for dividers only', () => {
    expect(normalizeMenuDividers([divider, divider])).toEqual([])
  })
})

describe('joinMenuGroups', () => {
  it('puts one divider between non-empty groups only', () => {
    expect(joinMenuGroups([[item('a')], [], [item('b'), item('c')], []]))
      .toEqual([item('a'), divider, item('b'), item('c')])
  })
})
