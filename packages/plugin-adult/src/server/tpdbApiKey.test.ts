import {describe, expect, it} from 'vitest'
import {cleanTpdbApiKey, pickTpdbApiKey} from './tpdbApiKey'
import {buildTpdbPerformersPath} from './theporndbApi'

describe('pickTpdbApiKey', () => {
  it('prefers global config over database settings and environment', () => {
    expect(pickTpdbApiKey('config-key', 'db-key', 'env-key')).toEqual({
      key: 'config-key',
      source: 'settings',
    })
  })

  it('uses global config when the database has no key', () => {
    expect(pickTpdbApiKey('config-key', '', 'env-key')).toEqual({
      key: 'config-key',
      source: 'settings',
    })
  })

  it('falls back to database settings over environment', () => {
    expect(pickTpdbApiKey('', 'settings-key', 'env-key')).toEqual({
      key: 'settings-key',
      source: 'settings',
    })
  })

  it('falls back to environment when config and settings are empty', () => {
    expect(pickTpdbApiKey('  ', null, 'env-key')).toEqual({
      key: 'env-key',
      source: 'env',
    })
  })

  it('returns empty when no source is set', () => {
    expect(pickTpdbApiKey(null, null, '')).toEqual({
      key: '',
      source: null,
    })
  })
})

describe('buildTpdbPerformersPath', () => {
  it('builds query string for performer search', () => {
    expect(buildTpdbPerformersPath({
      q: 'jane',
      gender: 'Female',
      page: 2,
      perPage: 24,
    })).toBe('/performers?q=jane&gender=Female&page=2&per_page=24')
  })

  it('omits empty params', () => {
    expect(buildTpdbPerformersPath({})).toBe('/performers')
  })
})

describe('toTpdbError', () => {
  it('maps upstream 401/403 to an actionable message', async () => {
    const {AxiosError} = await import('axios')
    const {toTpdbError} = await import('./theporndbApi')
    const err = new AxiosError('Request failed with status code 401', 'ERR_BAD_REQUEST', undefined, undefined, {status: 401} as never)
    expect(toTpdbError(err).message).toContain('rejected the API key (HTTP 401)')
  })
})

describe('cleanTpdbApiKey', () => {
  it('strips quotes and Bearer prefix', () => {
    expect(cleanTpdbApiKey(' "Bearer abc123" ')).toBe('abc123')
    expect(cleanTpdbApiKey('bearer abc123')).toBe('abc123')
    expect(cleanTpdbApiKey(null)).toBe('')
  })
})
