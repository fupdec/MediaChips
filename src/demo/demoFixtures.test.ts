import {describe, expect, it} from 'vitest'
import {
  canonicalDemoBody,
  createDemoFixtureIndex,
  isDemoApiPath,
  isDemoFixtureSet,
  normalizeDemoPath,
  normalizeDemoQuery,
  type DemoFixtureEntry,
} from './demoFixtures'

function entry(partial: Partial<DemoFixtureEntry> & Pick<DemoFixtureEntry, 'url'>): DemoFixtureEntry {
  return {method: 'GET', body: null, status: 200, data: null, ...partial}
}

describe('demo request normalization', () => {
  it('ignores origin, case and trailing slashes in the path', () => {
    expect(normalizeDemoPath('http://localhost:12321/api/Media/Items/')).toBe('/api/media/items')
    expect(normalizeDemoPath('/api/config?x=1')).toBe('/api/config')
  })

  it('drops tokens and cache busters and sorts the query', () => {
    expect(normalizeDemoQuery('/api/x?token=abc&b=2&_t=9&a=1&cv=4')).toBe('a=1&b=2')
  })

  it('gives the same body key whatever the key order or encoding', () => {
    expect(canonicalDemoBody('{"b":1,"a":{"d":2,"c":3}}')).toBe(canonicalDemoBody({a: {c: 3, d: 2}, b: 1}))
    expect(canonicalDemoBody(undefined)).toBe('')
    expect(canonicalDemoBody('')).toBe('')
    expect(canonicalDemoBody(new Blob(['x']))).toBe('')
  })

  it('recognises API paths only', () => {
    expect(isDemoApiPath('/api/ping')).toBe(true)
    expect(isDemoApiPath('/API')).toBe(true)
    expect(isDemoApiPath('/apiary')).toBe(false)
    expect(isDemoApiPath('/demo/fixtures.json')).toBe(false)
  })
})

describe('createDemoFixtureIndex', () => {
  const index = createDemoFixtureIndex({
    version: 1,
    entries: [
      entry({url: '/api/config', data: {port: 12321}}),
      entry({method: 'POST', url: '/api/media/items', body: '{"page":1,"limit":60}', data: {page: 1}}),
      entry({method: 'POST', url: '/api/media/items', body: '{"page":2,"limit":60}', data: {page: 2}}),
      entry({url: '/api/tags?category=1', data: ['first']}),
      entry({url: '/api/tags?category=1', data: ['latest']}),
    ],
  })

  it('answers the request with the same body first', () => {
    expect(index.resolve({method: 'post', url: 'http://h/api/Media/items', body: {limit: 60, page: 2}}))
      .toEqual({kind: 'hit', status: 200, data: {page: 2}})
  })

  it('falls back to any recording of the route for an unrecorded body', () => {
    expect(index.resolve({method: 'POST', url: '/api/media/items', body: {page: 9}}))
      .toEqual({kind: 'hit', status: 200, data: {page: 1}})
  })

  it('prefers the latest recording of the same request', () => {
    expect(index.resolve({url: '/api/tags?token=t&category=1'})).toEqual({kind: 'hit', status: 200, data: ['latest']})
  })

  it('returns a copy so the UI cannot change the recording', () => {
    const first = index.resolve({url: '/api/config'})
    if (first.kind !== 'hit') throw new Error('expected a hit')
    ;(first.data as {port: number}).port = 1
    expect(index.resolve({url: '/api/config'})).toEqual({kind: 'hit', status: 200, data: {port: 12321}})
  })

  it('refuses unrecorded writes and reports unrecorded reads as misses', () => {
    expect(index.resolve({method: 'DELETE', url: '/api/media/5'})).toEqual({kind: 'blocked'})
    expect(index.resolve({method: 'PUT', url: '/api/config', body: {}})).toEqual({kind: 'blocked'})
    expect(index.resolve({url: '/api/unknown'})).toEqual({kind: 'miss'})
  })
})

describe('isDemoFixtureSet', () => {
  it('accepts only the current format', () => {
    expect(isDemoFixtureSet({version: 1, entries: []})).toBe(true)
    expect(isDemoFixtureSet({version: 2, entries: []})).toBe(false)
    expect(isDemoFixtureSet({version: 1})).toBe(false)
    expect(isDemoFixtureSet(null)).toBe(false)
  })
})
