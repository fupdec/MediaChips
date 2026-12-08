import {beforeEach, describe, expect, it, vi} from 'vitest'
import {
  GLOBAL_SEARCH_RECENT_LIMIT,
  loadRecentQueries,
  rememberRecentQuery,
  sanitizeRecentQueries,
} from './globalSearchRecent'

describe('sanitizeRecentQueries', () => {
  it('drops blanks, short strings and duplicates (case-insensitive)', () => {
    expect(sanitizeRecentQueries(['  Rain  ', 'rain', 'a', '', null, 'Neon city'])).toEqual([
      'Rain',
      'Neon city',
    ])
  })

  it('respects the limit', () => {
    const input = Array.from({length: 12}, (_, i) => `query ${i}`)
    expect(sanitizeRecentQueries(input, 3)).toEqual(['query 0', 'query 1', 'query 2'])
  })
})

describe('rememberRecentQuery / loadRecentQueries', () => {
  beforeEach(() => {
    const store = new Map<string, string>()
    vi.stubGlobal('localStorage', {
      getItem: (key: string) => store.get(key) ?? null,
      setItem: (key: string, value: string) => { store.set(key, value) },
      removeItem: (key: string) => { store.delete(key) },
    })
  })

  it('persists newest-first and reloads', () => {
    expect(rememberRecentQuery('portrait')).toEqual(['portrait'])
    expect(rememberRecentQuery('neon')).toEqual(['neon', 'portrait'])
    expect(rememberRecentQuery('portrait')).toEqual(['portrait', 'neon'])
    expect(loadRecentQueries()).toEqual(['portrait', 'neon'])
  })

  it('ignores too-short queries', () => {
    expect(rememberRecentQuery('x', ['kept'])).toEqual(['kept'])
  })

  it('caps stored history', () => {
    let list: string[] = []
    for (let i = 0; i < GLOBAL_SEARCH_RECENT_LIMIT + 3; i += 1) {
      list = rememberRecentQuery(`q${i}`, list)
    }
    expect(list).toHaveLength(GLOBAL_SEARCH_RECENT_LIMIT)
    expect(list[0]).toBe(`q${GLOBAL_SEARCH_RECENT_LIMIT + 2}`)
  })
})
