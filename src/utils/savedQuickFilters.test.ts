import {describe, expect, it} from 'vitest'
import {buildQuickFilterRows, emptyQuickFilter} from './quickFilters'
import {
  consumePendingSavedQuickRestore,
  describeSavedQuickFilter,
  finishSavedQuickRestore,
  restoreSavedQuickFilter,
  serializeQuickFilterForSave,
} from './savedQuickFilters'

describe('savedQuickFilters UI', () => {
  it('recomputes the cutoff on the next day while preserving both duration bounds', () => {
    const json = serializeQuickFilterForSave({
      ...emptyQuickFilter(), addedDays: 7, durationMin: 4, durationMax: 20,
    }, 'media')
    const quick = restoreSavedQuickFilter(json, 'media')
    finishSavedQuickRestore()
    const values = (day: number) => buildQuickFilterRows(quick, 'media', new Date(2026, 11, day)).map(row => row.val)
    expect(values(27)).toEqual(['2026-12-20', 4, 20])
    expect(values(28)).toEqual(['2026-12-21', 4, 20])
  })

  it('serializes only active conditions', () => {
    expect(serializeQuickFilterForSave(emptyQuickFilter(), 'media')).toBeNull()
    expect(JSON.parse(serializeQuickFilterForSave({
      ...emptyQuickFilter(),
      favorite: true,
      addedDays: 30,
    }, 'media')!)).toMatchObject({favorite: true, addedDays: 30})
  })

  it('survives the LayoutItems reset until the apply finishes', () => {
    const restored = restoreSavedQuickFilter(JSON.stringify({favorite: true, unwatched: true}), 'media')
    expect(consumePendingSavedQuickRestore()).toEqual(restored)
    restoreSavedQuickFilter(JSON.stringify({favorite: true}), 'media')
    finishSavedQuickRestore()
    expect(consumePendingSavedQuickRestore()).toBeNull()
  })

  it('describes stored day counts without turning them into calendar dates', () => {
    expect(describeSavedQuickFilter(
      JSON.stringify({favorite: true, addedDays: 7, unwatched: true}),
      'media',
      {
        search: (text) => text,
        rating: (value) => `★ ≥ ${value}`,
        favorite: 'Favorites',
        unwatched: 'Unwatched',
        added: (days) => `${days}d`,
        durationMin: (seconds) => `>${seconds}`,
        durationMax: (seconds) => `<${seconds}`,
        blocked: 'blocked',
      },
      true,
    )).toEqual(['Favorites', 'Unwatched', '7d', 'blocked'])
  })
})
