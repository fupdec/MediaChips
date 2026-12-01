import {describe, expect, it} from 'vitest'
import {buildSuggestionQuery, gridTileRect} from '@/utils/tagImageSuggestions'

describe('buildSuggestionQuery', () => {
  it('prefers the tag name', () => {
    expect(buildSuggestionQuery('  Beach ', 'sea, sand')).toBe('Beach')
  })

  it('falls back to the first synonym', () => {
    expect(buildSuggestionQuery('', ' , sea, sand')).toBe('sea')
    expect(buildSuggestionQuery(null, null)).toBe('')
  })
})

describe('gridTileRect', () => {
  it('maps tile indexes onto a 3x3 sheet', () => {
    expect(gridTileRect(900, 600, 0)).toEqual({x: 0, y: 0, width: 300, height: 200})
    expect(gridTileRect(900, 600, 5)).toEqual({x: 600, y: 200, width: 300, height: 200})
    expect(gridTileRect(900, 600, 8)).toEqual({x: 600, y: 400, width: 300, height: 200})
  })

  it('rejects indexes outside the sheet and empty sheets', () => {
    expect(gridTileRect(900, 600, 9)).toBeNull()
    expect(gridTileRect(900, 600, -1)).toBeNull()
    expect(gridTileRect(900, 600, null)).toBeNull()
    expect(gridTileRect(0, 600, 1)).toBeNull()
  })
})
