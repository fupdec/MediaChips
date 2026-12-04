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

  it('refuses writes that need a real backend and reports unrecorded reads as misses', () => {
    expect(index.resolve({method: 'POST', url: '/api/Task/addMediaBulk', body: {}})).toEqual({kind: 'blocked'})
    expect(index.resolve({method: 'DELETE', url: '/api/cloud-accounts/3'})).toEqual({kind: 'blocked'})
    expect(index.resolve({method: 'POST', url: '/api/switch-database', body: {}})).toEqual({kind: 'blocked'})
    expect(index.resolve({url: '/api/unknown'})).toEqual({kind: 'miss'})
  })

  it('accepts other writes in memory', () => {
    expect(index.resolve({method: 'PUT', url: '/api/Media/7', body: '{"rating":3}'}))
      .toEqual({kind: 'accepted', status: 200, data: {id: 7, rating: 3}})
    expect(index.resolve({method: 'DELETE', url: '/api/Mark/2'})).toEqual({kind: 'accepted', status: 200, data: {}})
    const created = index.resolve({method: 'POST', url: '/api/Tag', body: {name: 'New'}})
    expect(created).toMatchObject({kind: 'accepted', data: {name: 'New'}})
  })
})

describe('demo edits', () => {
  it('lay accepted field updates over later answers that hold the same record', () => {
    const index = createDemoFixtureIndex({
      version: 1,
      entries: [entry({
        method: 'POST',
        url: '/api/media/items',
        body: '{"page":1}',
        data: {results: [{id: 5, rating: 1, favorite: 0, name: 'a'}, {id: 6, rating: 2, favorite: 0}], tag: {id: 5, name: 'x'}},
      })],
    })
    index.resolve({method: 'PUT', url: '/api/Media/5', body: {rating: 5, favorite: 1}})
    expect(index.resolve({method: 'POST', url: '/api/media/items', body: {page: 1}})).toEqual({
      kind: 'hit',
      status: 200,
      // The tag with id 5 has no rating field, so it is not the edited record.
      data: {results: [{id: 5, rating: 5, favorite: 1, name: 'a'}, {id: 6, rating: 2, favorite: 0}], tag: {id: 5, name: 'x'}},
    })
  })

  it('lists still fall back to the recorded answer for another filter', () => {
    const index = createDemoFixtureIndex({
      version: 1,
      entries: [entry({method: 'POST', url: '/api/media/items', body: '{"page":1}', data: {page: 1}})],
    })
    expect(index.resolve({method: 'POST', url: '/api/media/items', body: {page: 1, tags: [3]}}))
      .toEqual({kind: 'hit', status: 200, data: {page: 1}})
  })
})

describe('infinite lists', () => {
  const list = (page: number, ids: number[]) => entry({
    method: 'POST', url: '/api/media/items', body: JSON.stringify({mediaTypeId: 1, page}), data: {items: ids.map((id) => ({id})), page},
  })

  it('serves recorded later pages and ends the list after the last one', () => {
    const index = createDemoFixtureIndex({version: 1, entries: [list(1, [1, 2]), list(2, [3])]})
    expect(index.resolve({method: 'POST', url: '/api/media/items', body: {mediaTypeId: 1, page: 2}}))
      .toEqual({kind: 'hit', status: 200, data: {items: [{id: 3}], page: 2}})
    // Not page 1 again: that would append the same cards forever.
    expect(index.resolve({method: 'POST', url: '/api/media/items', body: {mediaTypeId: 1, page: 3}}))
      .toEqual({kind: 'hit', status: 200, data: {items: [], page: 1}})
  })
})

describe('app config in the demo', () => {
  const config = entry({url: '/api/config', data: {seenFeatureHints: '', language: 'en'}})

  it('keeps config changes for later reads and in the store', () => {
    let saved: Record<string, unknown> | null = null
    const index = createDemoFixtureIndex({version: 1, entries: [config]}, {
      configStore: {load: () => ({language: 'de'}), save: (patch) => { saved = patch }},
    })
    expect(index.resolve({method: 'GET', url: '/api/config'}))
      .toEqual({kind: 'hit', status: 200, data: {seenFeatureHints: '', language: 'de'}})
    expect(index.resolve({method: 'POST', url: '/api/update-config', body: '{"seenFeatureHints":"tags"}'}).kind).toBe('accepted')
    expect(saved).toEqual({language: 'de', seenFeatureHints: 'tags'})
    expect(index.resolve({method: 'GET', url: '/api/config'}))
      .toEqual({kind: 'hit', status: 200, data: {seenFeatureHints: 'tags', language: 'de'}})
  })

  it('refuses library and license changes', () => {
    const index = createDemoFixtureIndex({version: 1, entries: [config]})
    expect(index.resolve({method: 'POST', url: '/api/update-config', body: {databases: []}})).toEqual({kind: 'blocked'})
    expect(index.resolve({method: 'POST', url: '/api/update-config', body: {registration: 'x'}})).toEqual({kind: 'blocked'})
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
