import {describe, expect, it} from 'vitest'
import {buildBulkFieldPreview, getBulkEditWarning, pickVisibleEntries} from './bulkEditPreview'

const genre = {key: 5, kind: 'meta', type: 'array'}
const items = [
  {tags: [{tagId: 1, metaId: 5}, {tagId: 2, metaId: 5}, {tagId: 9, metaId: 7}]},
  {tags: [{tagId: 1, metaId: 5}]},
  {tags: [{tagId: 3, metaId: 5, fromFolder: true}]},
]

describe('buildBulkFieldPreview', () => {
  it('counts current tags of the field, without inherited ones', () => {
    expect(buildBulkFieldPreview(genre, items, 0, [])).toEqual({
      entries: [
        {value: '1', before: 2, after: 2},
        {value: '2', before: 1, after: 1},
        {value: '', before: 1, after: 1},
      ],
      affected: 0,
    })
  })

  it('previews a rating shift within 0 to 5', () => {
    const rating = {key: 'rating', kind: 'preset', type: 'preset-rating'}
    expect(buildBulkFieldPreview(rating, [{rating: 5}, {rating: 4.5}, {rating: 0}], 5, 1)).toEqual({
      entries: [
        {value: '5', before: 1, after: 2},
        {value: '4.5', before: 1, after: 0},
        {value: '1', before: 0, after: 1},
        {value: '', before: 1, after: 0},
      ],
      affected: 2,
    })
  })

  it('previews adding, removing, replacing and clearing tags', () => {
    expect(buildBulkFieldPreview(genre, items, 3, [2])).toEqual({
      entries: [
        {value: '1', before: 2, after: 2},
        {value: '2', before: 1, after: 3},
        {value: '', before: 1, after: 0},
      ],
      affected: 2,
    })
    expect(buildBulkFieldPreview(genre, items, 4, [1])).toEqual({
      entries: [
        {value: '1', before: 2, after: 0},
        {value: '2', before: 1, after: 1},
        {value: '', before: 1, after: 2},
      ],
      affected: 2,
    })
    expect(buildBulkFieldPreview(genre, items, 2, [1])).toMatchObject({affected: 2})
    expect(buildBulkFieldPreview(genre, items, 1, [1])).toMatchObject({affected: 2})
  })

  it('does not count items that already hold the new value', () => {
    const field = {key: 6, kind: 'meta', type: 'number'}
    const rows = [{values: [{metaId: 6, value: '4'}]}, {values: []}]
    expect(buildBulkFieldPreview(field, rows, 2, 4)).toEqual({
      entries: [{value: '4', before: 1, after: 2}, {value: '', before: 1, after: 0}],
      affected: 1,
    })
  })

  it('treats cleared views as zero and an unset rating or favorite as empty', () => {
    const views = {key: 'views', kind: 'preset', type: 'number'}
    expect(buildBulkFieldPreview(views, [{views: 3}, {}], 1, 0)).toEqual({
      entries: [{value: '3', before: 1, after: 0}, {value: '0', before: 1, after: 2}],
      affected: 1,
    })
    const rating = {key: 'rating', kind: 'preset', type: 'preset-rating'}
    expect(buildBulkFieldPreview(rating, [{rating: 0}], 1, 0).affected).toBe(0)
    const favorite = {key: 'favorite', kind: 'preset', type: 'preset-favorite'}
    expect(buildBulkFieldPreview(favorite, [{favorite: true}, {favorite: false}], 2, 1).affected).toBe(1)
  })
})

describe('pickVisibleEntries', () => {
  it('keeps new values visible in a long list without reordering it', () => {
    const entries = [
      {value: 'a', before: 3, after: 3},
      {value: 'b', before: 2, after: 0},
      {value: 'c', before: 0, after: 3},
    ]
    expect(pickVisibleEntries(entries, 2).map((entry) => entry.value)).toEqual(['b', 'c'])
    expect(pickVisibleEntries(entries, 3)).toBe(entries)
  })
})

describe('getBulkEditWarning', () => {
  it('warns about modes without a value', () => {
    expect(getBulkEditWarning(genre, 3, [])).toBe('pick_tags')
    expect(getBulkEditWarning(genre, 4, [])).toBe('pick_tags')
    expect(getBulkEditWarning(genre, 2, [])).toBe('will_clear')
    expect(getBulkEditWarning(genre, 2, [1])).toBeNull()
    expect(getBulkEditWarning(genre, 0, [])).toBeNull()
    expect(getBulkEditWarning({key: 6, type: 'boolean'}, 2, 0)).toBeNull()
  })

  it('asks for a rating instead of treating an empty replace as a clear', () => {
    const rating = {key: 'rating', kind: 'preset', type: 'preset-rating'}
    for (const value of [true, [4], 5.5, 1.25]) {
      expect(getBulkEditWarning(rating, 2, value)).toBe('pick_rating')
    }
    expect(getBulkEditWarning(rating, 2, 0)).toBe('pick_rating')
    expect(getBulkEditWarning(rating, 2, null)).toBe('pick_rating')
    expect(getBulkEditWarning(rating, 2, 0.5)).toBeNull()
    expect(getBulkEditWarning(rating, 2, 4)).toBeNull()
    expect(getBulkEditWarning(rating, 1, 0)).toBeNull()
    expect(buildBulkFieldPreview(rating, [{rating: 5}, {rating: 4}], 2, 0).affected).toBe(0)
  })
})
