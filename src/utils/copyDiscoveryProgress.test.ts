import {describe, expect, it} from 'vitest'
import {copyDiscoveryProgress} from './copyDiscoveryProgress'

describe('copyDiscoveryProgress', () => {
  it('hides the bar when there are no jobs', () => {
    expect(copyDiscoveryProgress([])).toEqual({percent: null, indeterminate: false, showBar: false})
  })

  it('shows busy-without-% while scanning and no candidates exist yet', () => {
    expect(copyDiscoveryProgress([{state: 'discovering', done: 0, total: 0}])).toEqual({
      percent: null,
      indeterminate: true,
      showBar: true,
    })
  })

  it('does not fake 0% when paused before candidates exist', () => {
    expect(copyDiscoveryProgress([{state: 'paused', done: 0, total: 0}])).toEqual({
      percent: null,
      indeterminate: false,
      showBar: false,
    })
  })

  it('returns a real percent once totals are known', () => {
    expect(copyDiscoveryProgress([
      {state: 'verifying', done: 25, total: 100},
      {state: 'paused', done: 5, total: 10},
    ])).toEqual({percent: 27, indeterminate: false, showBar: true})
  })

  it('caps incomplete progress below 100%', () => {
    expect(copyDiscoveryProgress([{state: 'verifying', done: 100, total: 100}]).percent).toBe(99)
  })
})
