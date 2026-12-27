import {describe, expect, it} from 'vitest'
import {
  assertSavedQuickFilterWrite,
  emptySavedQuickFilter,
  parseSavedQuickFilter,
  serializeSavedQuickFilter,
} from './savedQuickFilters'

describe('savedQuickFilters', () => {
  it('stores relative dates as day counts and drops computed timestamps', () => {
    const json = serializeSavedQuickFilter({
      ...emptySavedQuickFilter(),
      favorite: true,
      unwatched: true,
      addedDays: 7,
    })
    expect(JSON.parse(json!)).toMatchObject({favorite: true, unwatched: true, addedDays: 7})
    expect(json).not.toMatch(/\d{4}-\d{2}-\d{2}/)
  })

  it('treats a missing or damaged payload as an empty quick filter', () => {
    expect(parseSavedQuickFilter(null)).toEqual(emptySavedQuickFilter())
    expect(parseSavedQuickFilter('{nope')).toEqual(emptySavedQuickFilter())
    expect(parseSavedQuickFilter('[]')).toEqual(emptySavedQuickFilter())
  })

  it('keeps media-only fields off tag views and ignores unknown keys', () => {
    const parsed = parseSavedQuickFilter(JSON.stringify({
      text: 'north',
      unwatched: true,
      durationMin: 60,
      extra: true,
    }), 'tag')
    expect(parsed).toMatchObject({text: 'north', unwatched: false, durationMin: null, scope: 'name'})
  })

  it('validates types and bounds without dropping an active zero upper bound', () => {
    for (const value of [{favorite: 1}, {ratingMin: true}, {scope: 'bad'}, {durationMin: 9, durationMax: 8}]) {
      expect(() => assertSavedQuickFilterWrite(JSON.stringify(value))).toThrow()
    }
    expect(() => assertSavedQuickFilterWrite('{"unwatched":true}', 'tag')).toThrow()
    expect(parseSavedQuickFilter(assertSavedQuickFilterWrite('{"durationMax":0}')).durationMax).toBe(0)
  })

  it('rejects an invalid write and accepts a normalized payload', () => {
    expect(() => assertSavedQuickFilterWrite('{')).toThrow(/JSON/)
    expect(() => assertSavedQuickFilterWrite(JSON.stringify({mood: true}))).toThrow(/Unknown/)
    expect(assertSavedQuickFilterWrite(null)).toBeNull()
    expect(JSON.parse(assertSavedQuickFilterWrite(JSON.stringify({favorite: true, addedDays: 30}))!))
      .toMatchObject({favorite: true, addedDays: 30})
  })
})
