import {describe, expect, it} from 'vitest'
import {contextMenuRetargetsSelection} from './cardClickSelection'

describe('contextMenuRetargetsSelection', () => {
  it('retargets the menu when the clicked card is outside the selection', () => {
    expect(contextMenuRetargetsSelection(true, false)).toBe(true)
    expect(contextMenuRetargetsSelection(true, true)).toBe(false)
    expect(contextMenuRetargetsSelection(false, false)).toBe(false)
  })
})
