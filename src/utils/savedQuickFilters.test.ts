import {describe, expect, it} from 'vitest'
import {emptyQuickFilter} from './quickFilters'
import {
  consumePendingSavedQuickRestore,
  describeSavedQuickFilter,
  finishSavedQuickRestore,
  restoreSavedQuickFilter,
  serializeQuickFilterForSave,
} from './savedQuickFilters'

describe('savedQuickFilters UI', () => {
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
