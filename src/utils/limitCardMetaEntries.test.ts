import {describe, expect, it} from 'vitest'
import {limitCardMetaEntries} from './limitCardMetaEntries'

const limit = (entries: string[], total = 12) => limitCardMetaEntries(entries, total, 3, entry => entry)

describe('limitCardMetaEntries', () => {
  it('leaves room for later categories and scalar metadata after many tags', () => {
    const entries = [...Array<string>(30).fill('tags'), 'date', 'studio', 'performer']
    expect(limit(entries)).toEqual(['tags', 'tags', 'tags', 'date', 'studio', 'performer'])
    expect(entries.length - limit(entries).length).toBe(27)
  })

  it('enforces the total budget across categories', () => {
    expect(limit(['a', 'a', 'a', 'a', 'b', 'b', 'c'], 5)).toEqual(['a', 'a', 'a', 'b', 'b'])
  })

  it('preserves order and does not hide values below both limits', () => {
    expect(limit(['a', 'b', 'a', 'c'])).toEqual(['a', 'b', 'a', 'c'])
  })

  it('returns no entries when preset fields exhaust the budget', () => {
    expect(limit(['a', 'b'], 0)).toEqual([])
  })
})
