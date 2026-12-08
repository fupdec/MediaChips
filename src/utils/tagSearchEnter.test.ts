import {describe, expect, it} from 'vitest'
import {resolveTagSearchEnter} from './tagSearchEnter'

describe('resolveTagSearchEnter', () => {
  it('opens the only matching tag instead of creating', () => {
    const tag = {id: 1, name: 'Beach'}
    expect(resolveTagSearchEnter({matchedTags: [tag], canCreate: true})).toEqual({
      type: 'open',
      tag,
    })
  })

  it('does nothing when several tags match', () => {
    expect(resolveTagSearchEnter({
      matchedTags: [{id: 1}, {id: 2}],
      canCreate: true,
    })).toEqual({type: 'noop'})
  })

  it('creates only when nothing matches and create is allowed', () => {
    expect(resolveTagSearchEnter({matchedTags: [], canCreate: true})).toEqual({type: 'create'})
    expect(resolveTagSearchEnter({matchedTags: [], canCreate: false})).toEqual({type: 'noop'})
  })
})
