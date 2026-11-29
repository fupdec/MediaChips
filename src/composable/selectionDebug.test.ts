import {describe, expect, it} from 'vitest'
import {describeSelectionChange} from './selectionDebug'

describe('describeSelectionChange', () => {
  it('returns null when membership is unchanged', () => {
    expect(describeSelectionChange({before: [1, 2], after: [2, 1]})).toBeNull()
  })

  it('flags a full reset', () => {
    const info = describeSelectionChange({before: [1, 2, 3], after: []})
    expect(info).toMatchObject({from: 3, to: 0, removed: 3, added: 0, cleared: true})
  })

  it('reports partial removal and additions', () => {
    const info = describeSelectionChange({before: [1, 2, 3], after: [3, 4]})
    expect(info).toMatchObject({removed: 2, added: 1, cleared: false, removedSample: [1, 2]})
  })
})
