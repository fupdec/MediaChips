import {describe, expect, it} from 'vitest'
import {
  resolveSelectionBarMode,
  selectionBarIconOnly,
  selectionBarMinimal,
  selectionBarShowsHotkeys,
} from './selectionBarLayout'

describe('selectionBarLayout', () => {
  it('drops hotkeys first, then labels, then secondary commands', () => {
    expect(resolveSelectionBarMode(900)).toBe('full')
    expect(resolveSelectionBarMode(700)).toBe('no-hotkeys')
    expect(resolveSelectionBarMode(500)).toBe('icons')
    expect(resolveSelectionBarMode(360)).toBe('minimal')
    expect(selectionBarShowsHotkeys('full')).toBe(true)
    expect(selectionBarShowsHotkeys('no-hotkeys')).toBe(false)
    expect(selectionBarIconOnly('icons')).toBe(true)
    expect(selectionBarMinimal('minimal')).toBe(true)
  })
})
