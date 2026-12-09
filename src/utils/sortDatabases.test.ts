import {describe, expect, it} from 'vitest'
import {sortDatabases} from './sortDatabases'

describe('sortDatabases', () => {
  const entries = [
    {id: 'a', name: 'Library 10', active: false, createdAt: 1},
    {id: 'b', name: 'Library 2', active: false, createdAt: 3},
    {id: 'c', name: 'Active', active: true, createdAt: 2},
    {id: 'd', name: 'Unknown', active: false, createdAt: 4},
  ]
  const ids = (field: string, direction: 'asc' | 'desc') =>
    sortDatabases(entries, field, direction, {a: 30, b: 10}, 'en').map(item => item.id)

  it('sorts names naturally and keeps the active library first without mutating the source', () => {
    expect(ids('name', 'asc')).toEqual(['c', 'b', 'a', 'd'])
    expect(ids('name', 'desc')).toEqual(['c', 'd', 'a', 'b'])
    expect(entries.map(item => item.id)).toEqual(['a', 'b', 'c', 'd'])
  })

  it('sorts creation dates in both directions', () => {
    expect(ids('date', 'asc')).toEqual(['c', 'a', 'b', 'd'])
    expect(ids('date', 'desc')).toEqual(['c', 'd', 'b', 'a'])
  })

  it('sorts sizes and keeps missing sizes last in both directions', () => {
    expect(ids('size', 'asc')).toEqual(['c', 'b', 'a', 'd'])
    expect(ids('size', 'desc')).toEqual(['c', 'a', 'b', 'd'])
  })
})
