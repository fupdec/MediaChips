import {describe, expect, it, vi} from 'vitest'
import {selectionBarHidesSecondary, selectionOverflowDelete, selectionOverflowLead} from './selectionBarMenu'

describe('selectionBarMenu', () => {
  it('moves select commands into the menu with full labels on a narrow bar', () => {
    expect(selectionBarHidesSecondary('icons', false)).toBe(false)
    expect(selectionBarHidesSecondary('minimal', false)).toBe(true)
    expect(selectionBarHidesSecondary('full', true)).toBe(true)

    const lead = selectionOverflowLead({
      hideSecondary: true,
      selectVisible: 'Select visible',
      selectAll: 'Select all',
      onSelectVisible: vi.fn(),
      onSelectAll: vi.fn(),
    })
    expect(lead.map((entry) => entry.type === 'item' ? entry.name : entry.type)).toEqual([
      'Select visible',
      'Select all',
      'divider',
    ])
    expect(selectionOverflowLead({
      hideSecondary: false,
      selectVisible: 'Select visible',
      selectAll: 'Select all',
      onSelectVisible: vi.fn(),
      onSelectAll: vi.fn(),
    })).toEqual([])
  })

  it('adds delete as a separate group only when the bar hid it', () => {
    const action = vi.fn()
    expect(selectionOverflowDelete({
      hideDelete: true,
      alreadyListed: false,
      name: 'Delete',
      disabled: false,
      action,
    }).map((entry) => entry.type)).toEqual(['divider', 'item'])
    expect(selectionOverflowDelete({
      hideDelete: true,
      alreadyListed: true,
      name: 'Delete',
      disabled: false,
      action,
    })).toEqual([])
  })
})
