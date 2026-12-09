import {describe, expect, it} from 'vitest'
import {historyTagAction} from './historyTagAction'

describe('historyTagAction', () => {
  it.each([null, false, undefined])('recognizes assignment changes from/to %s', empty => {
    expect(historyTagAction({field: 'tag:1:2', before: empty, after: true})).toBe('added')
    expect(historyTagAction({field: 'tag:1:2', before: true, after: empty})).toBe('removed')
  })

  it('leaves other boolean fields and unchanged or unexpected values to the normal comparison', () => {
    expect(historyTagAction({field: 'favorite', before: false, after: true})).toBeNull()
    expect(historyTagAction({field: 'tag:1:2', before: true, after: true})).toBeNull()
    expect(historyTagAction({field: 'tag:1:2', before: null, after: null})).toBeNull()
    expect(historyTagAction({field: 'tag:1:2', before: 'old', after: 'new'})).toBeNull()
  })
})
