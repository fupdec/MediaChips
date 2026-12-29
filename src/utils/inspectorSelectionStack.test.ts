import {describe, expect, it} from 'vitest'
import {inspectorSelectionStack} from './inspectorSelectionStack'

describe('inspectorSelectionStack', () => {
  it('shows every selected card while the pile is small', () => {
    expect(inspectorSelectionStack(2)).toEqual({visible: 2, extra: 0})
    expect(inspectorSelectionStack(4)).toEqual({visible: 4, extra: 0})
  })

  it('caps the pile and counts the cards underneath', () => {
    expect(inspectorSelectionStack(5)).toEqual({visible: 4, extra: 1})
    expect(inspectorSelectionStack(12)).toEqual({visible: 4, extra: 8})
  })

  it('treats invalid counts as empty', () => {
    expect(inspectorSelectionStack(0)).toEqual({visible: 0, extra: 0})
    expect(inspectorSelectionStack(-3)).toEqual({visible: 0, extra: 0})
    expect(inspectorSelectionStack(Number.NaN)).toEqual({visible: 0, extra: 0})
  })
})
