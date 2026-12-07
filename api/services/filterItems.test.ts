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

  it('merges non-adjacent rows without changing first-seen order or values', () => {
    const parsed = parseItemsFromDb([
      {id: 2, name: 'First', tag_tags: '10^2', tag_values: 'original^3'},
      {id: 1, name: 'Second'},
      {id: 2, name: 'Ignored', tag_tags: '10^2,11^2', tag_values: 'replacement^3,new^4'},
      {id: '2', name: 'String ID'},
    ])

    expect(parsed.map(({id, name}) => ({id, name}))).toEqual([
      {id: 2, name: 'First'},
      {id: 1, name: 'Second'},
      {id: '2', name: 'String ID'},
    ])
    expect(parsed[0].tags).toEqual([{tagId: 10, metaId: 2}, {tagId: 11, metaId: 2}])
    expect(parsed[0].values).toEqual([{value: 'original', metaId: 3}, {value: 'new', metaId: 4}])
    expect(parsed[0]).not.toHaveProperty('tag_tags')
    expect(parsed[0]).not.toHaveProperty('tag_values')
  })

  it('parses a large tag list and merges duplicates at its end', () => {
    const rows = Array.from({length: 20_000}, (_, id) => ({id, tag_tags: '10^2'}))
    const parsed = parseItemsFromDb([...rows, {id: 0, tag_tags: '11^2'}])

    expect(parsed).toHaveLength(rows.length)
    expect(parsed.map(row => row.id)).toEqual(rows.map(row => row.id))
    expect(parsed[0].tags).toEqual([{tagId: 10, metaId: 2}, {tagId: 11, metaId: 2}])
    expect(parsed[parsed.length - 1].tags).toEqual([{tagId: 10, metaId: 2}])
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

  it.each([
    {join: 'and' as const, rating: 1, reads: 0, ids: []},
    {join: 'or' as const, rating: 5, reads: 0, ids: [1]},
    {join: 'and' as const, rating: 5, reads: 1, ids: [1]},
    {join: 'or' as const, rating: 1, reads: 1, ids: [1]},
  ])('short-circuits $join filters only when rating $rating decides the result', ({join, rating, reads, ids}) => {
    let nameReads = 0
    const row = item({id: 1, rating})
    Object.defineProperty(row, 'name', {get: () => {
      nameReads += 1
      return 'Match'
    }})

    const result = filterItems([
      {param: 'rating', type: 'rating', cond: '>=', val: 4, active: true},
      {param: 'name', type: 'string', cond: 'like', val: 'match', active: true},
    ], 'media', [row], 'id', 'asc', false, 'filesize', null, join)

    expect(result.map(entry => entry.id)).toEqual(ids)
    expect(nameReads).toBe(reads)
  })

  it.each(['and', 'or'] as const)('keeps every item without active conditions in %s mode', (join) => {
    const rows = [item({id: 1}), item({id: 2})]
    const result = filterItems([
      {param: 'rating', type: 'rating', cond: '>', val: 100, active: false},
      {param: 'name', type: 'string', val: 'missing', active: true},
    ], 'media', rows, 'id', 'asc', false, 'filesize', null, join)

    expect(result).toEqual(rows)
  })

  it('normalizes reusable conditions without mutating the caller filters', () => {
    const filters = [
      Object.freeze({param: 'name', type: 'string', cond: 'like', val: '  MATCH  ', active: true}),
      Object.freeze({param: 'ext', type: 'select', cond: 'in', val: ' MP4, .MKV ', active: true}),
      Object.freeze({param: ' 3 ', type: 'string', cond: 'like', val: ' VALUE ', active: true}),
    ]
    const rows = [
      item({id: 1, name: 'Match one', ext: 'MP4', values: [{metaId: 3, value: 'Value'}]}),
      item({id: 2, name: 'Match two', ext: '.mkv', values: [{metaId: 3, value: 'Value'}]}),
      item({id: 3, name: 'Match three', ext: '.avi', values: [{metaId: 3, value: 'Value'}]}),
    ]

    for (let run = 0; run < 2; run++) {
      expect(filterItems(filters, 'media', rows, 'id', 'asc', false).map(row => row.id)).toEqual([1, 2])
    }
    expect(filters.map(filter => filter.val)).toEqual(['  MATCH  ', ' MP4, .MKV ', ' VALUE '])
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
