import {describe, expect, it} from 'vitest'
import {
  buildMediaValueRows,
  buildTagRows,
  buildTagValueRows,
  normalizePresetValue,
} from './bulkMetaEditRows'

describe('bulkMetaEditRows', () => {
  it('builds media and tag link rows', () => {
    expect(buildTagRows('media', [1], 9, [2, 3])).toEqual([
      {mediaId: 1, metaId: 9, tagId: 2},
      {mediaId: 1, metaId: 9, tagId: 3},
    ])
    expect(buildTagRows('tag', [1], 9, [2])).toEqual([
      {parentTagId: 1, metaId: 9, tagId: 2},
    ])
  })

  it('builds value rows and normalizes presets', () => {
    expect(buildMediaValueRows([1], 5, 12)).toEqual([{mediaId: 1, metaId: 5, value: '12'}])
    expect(buildTagValueRows([1], 5, null)).toEqual([{tagId: 1, metaId: 5, value: ''}])
    expect(normalizePresetValue('favorite', 1, true)).toBe(false)
    expect(normalizePresetValue('favorite', 2, '1')).toBe(true)
    expect(normalizePresetValue('rating', 2, '4')).toBe(4)
    expect(normalizePresetValue('rating', 2, '4.5')).toBe(4.5)
    expect(normalizePresetValue('rating', 1, '')).toBe(0)
  })

  it('rejects an empty rating replace without banning a zero from clear', () => {
    for (const value of [true, [4], 5.5, 1.25]) {
      expect(() => normalizePresetValue('rating', 2, value)).toThrow()
    }
    expect(() => normalizePresetValue('rating', 2, '')).toThrow(/non-zero rating/)
    expect(() => normalizePresetValue('rating', 2, 0)).toThrow(/non-zero rating/)
    expect(() => normalizePresetValue('rating', 2, 'nope')).toThrow(/non-zero rating/)
    expect(normalizePresetValue('views', 2, '')).toBe(0)
  })
})
