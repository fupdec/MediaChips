import {describe, expect, it} from 'vitest'
import {filterItems, parseItemsFromDb} from './filterItems'

// Date filters use the local day of timestamps; pin the zone for stable results.
process.env.TZ = 'UTC'
import type {ParsedItem} from '../../app/types/items'

function item(partial: Partial<ParsedItem> & {id: number}): ParsedItem {
  return {
    path: `/m${partial.id}.mp4`,
    name: `m${partial.id}.mp4`,
    basename: `m${partial.id}`,
    ext: 'mp4',
    filesize: 100,
    tags: [],
    values: [],
    key: String(partial.id),
    ...partial,
  } as ParsedItem
}

describe('filterItems', () => {
  it('parses concatenated tag/value rows from DB', () => {
    const parsed = parseItemsFromDb([
      {
        id: 1,
        media_tags: '10^2,11^2',
        media_values: 'hello^3',
      } as never,
    ])
    expect(parsed[0].tags).toEqual([
      {tagId: 10, metaId: 2},
      {tagId: 11, metaId: 2},
    ])
    expect(parsed[0].values).toEqual([{value: 'hello', metaId: 3}])
  })

  it('filters by rating and sorts ascending', () => {
    const items = [
      item({id: 1, rating: 2}),
      item({id: 2, rating: 5}),
      item({id: 3, rating: 4}),
    ]
    const filtered = filterItems(
      [{param: 'rating', type: 'rating', cond: '>=', val: 4, active: true}],
      'media',
      items,
      'rating',
      'asc',
      false,
    )
    expect(filtered.map((row) => row.id)).toEqual([3, 2])
  })

  it('matches tag array filters', () => {
    const items = [
      item({id: 1, tags: [{tagId: 10, metaId: 2}]}),
      item({id: 2, tags: [{tagId: 11, metaId: 2}]}),
    ]
    const filtered = filterItems(
      [{param: 2, type: 'array', cond: 'in', val: [10], active: true}],
      'media',
      items,
      'id',
      'asc',
      false,
    )
    expect(filtered.map((row) => row.id)).toEqual([1])
  })

  it('ORs filter rows when filtersJoin is or', () => {
    const items = [
      item({id: 1, rating: 5, favorite: true}),
      item({id: 2, rating: 1, favorite: false}),
      item({id: 3, rating: 1, favorite: true}),
    ]
    const filtered = filterItems(
      [
        {param: 'rating', type: 'rating', cond: '>=', val: 5, active: true},
        {param: 'favorite', type: 'boolean', cond: '=', val: true, active: true},
      ],
      'media',
      items,
      'id',
      'asc',
      false,
      'filesize',
      null,
      'or',
    )
    expect(filtered.map((row) => row.id)).toEqual([1, 3])
  })
})

it.each(['=', 'equal', '!==', 'not equal'])('compares calendar dates with %s in the fallback filter', (cond) => {
  const items = [
    item({id: 1, createdAt: '2026-12-04T00:00:00Z'}),
    item({id: 2, createdAt: '2026-12-04T14:30:00Z'}),
    item({id: 3, createdAt: '2026-12-04T23:59:59.999Z'}),
    item({id: 4, createdAt: '2026-12-03T23:59:59Z'}),
    item({id: 5, createdAt: '2026-12-05T00:00:00Z'}),
    item({id: 6, createdAt: ''}),
  ]
  const result = filterItems(
    [{param: 'createdAt', type: 'date', cond, val: '2026-12-04', active: true}],
    'media', items, 'id', 'asc', false,
  )
  expect(result.map(row => row.id)).toEqual(cond === '=' || cond === 'equal' ? [1, 2, 3] : [4, 5])
})

it.each([
  ['>', [5]],
  ['>=', [2, 5]],
  ['<', [4]],
  ['<=', [2, 4]],
])('compares calendar dates as whole days with %s in the fallback filter', (cond, expected) => {
  const items = [
    item({id: 2, createdAt: '2026-12-04T20:07:00Z'}),
    item({id: 4, createdAt: '2026-12-03T23:59:59Z'}),
    item({id: 5, createdAt: '2026-12-05T00:00:00Z'}),
  ]
  const result = filterItems(
    [{param: 'createdAt', type: 'date', cond, val: '2026-12-04', active: true}],
    'media', items, 'id', 'asc', false,
  )
  expect(result.map(row => row.id)).toEqual(expected)
})

it('uses the local day of timestamps in the fallback date filter', () => {
  const previous = process.env.TZ
  process.env.TZ = 'America/New_York'
  try {
    const items = [
      item({id: 1, createdAt: '2026-12-05T02:00:00.000Z'}),
      item({id: 2, createdAt: '2026-12-04T03:00:00.000Z'}),
      item({id: 3, createdAt: '2026-12-04'}),
    ]
    const result = filterItems(
      [{param: 'createdAt', type: 'date', cond: '=', val: '2026-12-04', active: true}],
      'media', items, 'id', 'asc', false,
    )
    expect(result.map(row => row.id)).toEqual([1, 3])
  } finally {
    process.env.TZ = previous
  }
})

it('reads zone-less SQLite timestamps as UTC in the fallback date filter', () => {
  const previous = process.env.TZ
  process.env.TZ = 'America/New_York'
  try {
    // 02:00 UTC on Dec 5 is still Dec 4 in New York; SQLite's date(x, 'localtime') agrees.
    const items = [
      item({id: 1, updatedAt: '2026-12-05 02:00:00'}),
      item({id: 2, updatedAt: '2026-12-05 12:00:00'}),
    ]
    const result = filterItems(
      [{param: 'updatedAt', type: 'date', cond: '=', val: '2026-12-04', active: true}],
      'media', items, 'id', 'asc', false,
    )
    expect(result.map(row => row.id)).toEqual([1])
  } finally {
    process.env.TZ = previous
  }
})
