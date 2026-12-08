import {describe, expect, it} from 'vitest'
import {
  buildReviewTagSlots,
  buildReviewTagSlotsFromSuggestions,
  composeReviewTagSlots,
  favoriteTagCandidates,
  findReviewTagSlot,
  suggestionsToCandidates,
} from './reviewModeTags'

describe('buildReviewTagSlots', () => {
  it('uses favorite tags sorted by views then name', () => {
    const slots = buildReviewTagSlots([
      {id: 1, metaId: 2, name: 'Beta', favorite: 1, views: 1},
      {id: 2, metaId: 2, name: 'Alpha', favorite: true, views: 9},
      {id: 3, metaId: 2, name: 'Skip', favorite: 0, views: 99},
      {id: 4, metaId: 2, name: 'Gamma', favorite: '1', views: 9},
    ])
    expect(slots.map((s) => s.name)).toEqual(['Alpha', 'Gamma', 'Beta'])
    expect(slots[0]).toMatchObject({key: 'KeyQ', label: 'Q', tagId: 2, source: 'top'})
    expect(slots[1].label).toBe('W')
  })

  it('caps at nine slots', () => {
    const tags = Array.from({length: 12}, (_, i) => ({
      id: i + 1,
      metaId: 1,
      name: `T${i}`,
      favorite: 1,
      views: i,
    }))
    expect(buildReviewTagSlots(tags)).toHaveLength(9)
  })
})

describe('buildReviewTagSlotsFromSuggestions', () => {
  it('preserves suggestion order and maps Q–O keys', () => {
    const slots = buildReviewTagSlotsFromSuggestions([
      {tagId: 5, metaId: 1, name: 'First', count: 4},
      {tagId: 6, metaId: 1, name: 'Second', count: 2},
    ])
    expect(slots).toEqual([
      {
        key: 'KeyQ',
        label: 'Q',
        tagId: 5,
        metaId: 1,
        name: 'First',
        color: null,
        source: 'similar',
      },
      {
        key: 'KeyW',
        label: 'W',
        tagId: 6,
        metaId: 1,
        name: 'Second',
        color: null,
        source: 'similar',
      },
    ])
  })

  it('skips invalid rows, dedupes by tagId, and caps at nine', () => {
    const colorByTagId = new Map<number, string | null | undefined>([[2, '#abc']])
    const slots = buildReviewTagSlotsFromSuggestions([
      {tagId: 0, metaId: 1, name: 'Bad'},
      {tagId: 1, metaId: 1, name: 'One'},
      {tagId: 1, metaId: 1, name: 'One again'},
      {tagId: 2, metaId: 1, name: 'Two'},
      ...Array.from({length: 10}, (_, i) => ({
        tagId: i + 10,
        metaId: 1,
        name: `Extra${i}`,
      })),
    ], {colorByTagId})
    expect(slots).toHaveLength(9)
    expect(slots[0]).toMatchObject({tagId: 1, name: 'One', color: null})
    expect(slots[1]).toMatchObject({tagId: 2, name: 'Two', color: '#abc'})
    expect(slots[8].label).toBe('O')
  })
})

describe('composeReviewTagSlots', () => {
  it('puts focus tags first and fills the rest without duplicates', () => {
    const slots = composeReviewTagSlots({
      focus: [
        {tagId: 1, metaId: 2, name: 'Focus', color: '#f00', source: 'focus'},
      ],
      fill: [
        {tagId: 1, metaId: 2, name: 'Focus again', source: 'similar'},
        {tagId: 3, metaId: 2, name: 'Similar', source: 'similar'},
      ],
    })
    expect(slots.map((slot) => ({tagId: slot.tagId, source: slot.source, label: slot.label}))).toEqual([
      {tagId: 1, source: 'focus', label: 'Q'},
      {tagId: 3, source: 'similar', label: 'W'},
    ])
  })
})

describe('favoriteTagCandidates / suggestionsToCandidates', () => {
  it('marks sources for composition', () => {
    expect(favoriteTagCandidates([
      {id: 9, metaId: 1, name: 'Top', favorite: 1, views: 3},
    ])[0]?.source).toBe('top')
    expect(suggestionsToCandidates([
      {tagId: 8, metaId: 1, name: 'Sim'},
    ])[0]?.source).toBe('similar')
  })
})

describe('findReviewTagSlot', () => {
  it('finds by key code', () => {
    const slots = buildReviewTagSlots([
      {id: 10, metaId: 1, name: 'A', favorite: 1},
    ])
    expect(findReviewTagSlot(slots, 'KeyQ')?.tagId).toBe(10)
    expect(findReviewTagSlot(slots, 'KeyZ')).toBeNull()
  })
})
