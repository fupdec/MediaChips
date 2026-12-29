import {describe, expect, it} from 'vitest'
import {
  inspectorSelectionPileIds,
  inspectorSelectionStack,
  inspectorSelectionStickerHasPicture,
  inspectorStickerAppearIds,
  inspectorStickerFillGradient,
} from './inspectorSelectionStack'

describe('inspectorSelectionStack', () => {
  it('shows every selected card while the pile is small', () => {
    expect(inspectorSelectionStack(2)).toEqual({visible: 2, extra: 0})
    expect(inspectorSelectionStack(60)).toEqual({visible: 60, extra: 0})
  })

  it('caps the pile and counts the cards underneath', () => {
    expect(inspectorSelectionStack(61)).toEqual({visible: 60, extra: 1})
    expect(inspectorSelectionStack(64)).toEqual({visible: 60, extra: 4})
  })

  it('treats invalid counts as empty', () => {
    expect(inspectorSelectionStack(0)).toEqual({visible: 0, extra: 0})
    expect(inspectorSelectionStack(-3)).toEqual({visible: 0, extra: 0})
    expect(inspectorSelectionStack(Number.NaN)).toEqual({visible: 0, extra: 0})
  })
})

describe('inspectorSelectionPileIds', () => {
  it('puts the last selected card on top and keeps the most recent ones underneath', () => {
    expect(inspectorSelectionPileIds([1, 2, 3, 4, 5], 5)).toEqual([1, 2, 3, 4, 5])
    expect(inspectorSelectionPileIds([1, 2, 3, 4, 5], 2)).toEqual([1, 3, 4, 5, 2])
    expect(inspectorSelectionPileIds(Array.from({length: 61}, (_, index) => index + 1), 61))
      .toEqual(Array.from({length: 60}, (_, index) => index + 2))
  })

  it('falls back to selection order when the last selected id is missing', () => {
    expect(inspectorSelectionPileIds([8, 9], null)).toEqual([8, 9])
    expect(inspectorSelectionPileIds([8, 9], 3)).toEqual([8, 9])
  })

  it('follows the order cards were actually selected, not the selection array', () => {
    expect(inspectorSelectionPileIds([1, 2, 3, 4, 5], 1, 4, [5, 4, 3, 2, 1])).toEqual([4, 3, 2, 1])
    expect(inspectorSelectionPileIds([2, 3, 4, 5], 2, 4, [5, 4, 3, 2])).toEqual([5, 4, 3, 2])
    expect(inspectorSelectionPileIds(
      Array.from({length: 61}, (_, index) => index + 1),
      1,
      60,
      Array.from({length: 61}, (_, index) => 61 - index),
    )).toEqual(Array.from({length: 60}, (_, index) => 60 - index))
  })
})

describe('inspectorSelectionStickerHasPicture', () => {
  it('keeps pictures on the top ten stickers only', () => {
    expect(inspectorSelectionStickerHasPicture(0, 8)).toBe(true)
    expect(inspectorSelectionStickerHasPicture(0, 12)).toBe(false)
    expect(inspectorSelectionStickerHasPicture(1, 12)).toBe(false)
    expect(inspectorSelectionStickerHasPicture(2, 12)).toBe(true)
    expect(inspectorSelectionStickerHasPicture(11, 12)).toBe(true)
  })
})

describe('inspectorStickerFillGradient', () => {
  it('keeps a three-color gradient stable for the same card', () => {
    expect(inspectorStickerFillGradient(12)).toBe(inspectorStickerFillGradient(12))
    expect(inspectorStickerFillGradient(12)).not.toBe(inspectorStickerFillGradient(13))
    const gradient = inspectorStickerFillGradient(12)
    expect(gradient).toMatch(/^linear-gradient\(\d+deg, hsl\(/)
    const stops = [...gradient.matchAll(/hsl\((\d+) ([\d.]+)% ([\d.]+)%\)/g)]
    expect(stops).toHaveLength(3)
    expect(new Set(stops.map(stop => stop[1])).size).toBe(3)
    expect(Number(stops[0][3]) - Number(stops[2][3])).toBeGreaterThanOrEqual(16)
    for (const stop of stops) {
      expect(Number(stop[2])).toBeGreaterThanOrEqual(14)
      expect(Number(stop[2])).toBeLessThanOrEqual(26)
      expect(Number(stop[3])).toBeGreaterThanOrEqual(36)
      expect(Number(stop[3])).toBeLessThanOrEqual(68)
    }
  })
})

describe('inspectorStickerAppearIds', () => {
  it('fades in every card that was not already in the pile', () => {
    expect(inspectorStickerAppearIds([], [1, 2])).toEqual([1, 2])
    expect(inspectorStickerAppearIds([1, 2], [1, 2, 3, 4])).toEqual([3, 4])
  })

  it('does not fade a card that was already in the pile', () => {
    expect(inspectorStickerAppearIds([1, 2, 3], [1, 2, 3])).toEqual([])
    expect(inspectorStickerAppearIds([1, 2, 3], [1, 2])).toEqual([])
    expect(inspectorStickerAppearIds([1, 2], [])).toEqual([])
  })
})
