import {describe, expect, it} from 'vitest'
import {
  isMultiSelectionDrag,
  selectionDragIds,
  sessionFocusTagsFromIds,
} from './selectionCardDrag'

describe('isMultiSelectionDrag', () => {
  it('is true only when the dragged card belongs to a multi-selection', () => {
    expect(isMultiSelectionDrag(2, [1, 2, 3])).toBe(true)
    expect(isMultiSelectionDrag(4, [1, 2, 3])).toBe(false)
    expect(isMultiSelectionDrag(2, [2])).toBe(false)
  })
})

describe('selectionDragIds', () => {
  it('keeps a lone card or an unselected card on its own', () => {
    expect(selectionDragIds(4, [4])).toEqual([4])
    expect(selectionDragIds(9, [1, 2, 3])).toEqual([9])
  })

  it('carries the whole selection with the last selected card last', () => {
    expect(selectionDragIds(2, [1, 2, 3], 2, [1, 3, 2])).toEqual([1, 3, 2])
  })
})

describe('sessionFocusTagsFromIds', () => {
  it('builds tray tags and fills a missing name', () => {
    expect(sessionFocusTagsFromIds(
      [1, 2, 3],
      (id) => {
        if (id === 1) return {id, name: 'Outdoor', metaId: 9, color: '#111'}
        if (id === 2) return {id, name: '', metaId: 9}
        return {id, name: 'Night', metaId: 9}
      },
      9,
      'tag',
    )).toEqual([
      {tagId: 1, metaId: 9, name: 'Outdoor', icon: 'tag', color: '#111'},
      {tagId: 2, metaId: 9, name: 'Tag 2', icon: 'tag', color: null},
      {tagId: 3, metaId: 9, name: 'Night', icon: 'tag', color: null},
    ])
  })
})
