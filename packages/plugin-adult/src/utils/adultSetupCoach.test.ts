import {describe, expect, it} from 'vitest'
import {
  gateAdultSetupFindScenes,
  hasTpdbApiKey,
  readTpdbApiKeyForUi,
  resolveVideoMediaTypeId,
} from './adultSetupCoach'

describe('hasTpdbApiKey', () => {
  it('rejects empty or whitespace', () => {
    expect(hasTpdbApiKey('')).toBe(false)
    expect(hasTpdbApiKey('   ')).toBe(false)
    expect(hasTpdbApiKey(null)).toBe(false)
    expect(hasTpdbApiKey(undefined)).toBe(false)
  })

  it('accepts a non-empty key', () => {
    expect(hasTpdbApiKey('abc')).toBe(true)
    expect(hasTpdbApiKey('  abc  ')).toBe(true)
  })
})

describe('readTpdbApiKeyForUi', () => {
  it('prefers the settings mirror when set', () => {
    expect(readTpdbApiKeyForUi(' from-settings ', 'from-config')).toBe('from-settings')
  })

  it('falls back to global config for a fresh library', () => {
    expect(readTpdbApiKeyForUi('', 'global-key')).toBe('global-key')
    expect(readTpdbApiKeyForUi('  ', 'global-key')).toBe('global-key')
    expect(readTpdbApiKeyForUi(null, 'global-key')).toBe('global-key')
  })

  it('returns empty when neither source has a key', () => {
    expect(readTpdbApiKeyForUi('', '')).toBe('')
    expect(readTpdbApiKeyForUi(null, undefined)).toBe('')
  })
})

describe('resolveVideoMediaTypeId', () => {
  it('prefers the first video media type', () => {
    expect(resolveVideoMediaTypeId([
      {id: 1, type: 'image', name: 'Images'},
      {id: 2, type: 'video', name: 'Videos'},
      {id: 3, type: 'video', name: 'Clips'},
    ])).toBe(2)
  })

  it('returns null when there is no video type', () => {
    expect(resolveVideoMediaTypeId([{id: 1, type: 'image', name: 'Images'}])).toBeNull()
    expect(resolveVideoMediaTypeId([])).toBeNull()
    expect(resolveVideoMediaTypeId(null)).toBeNull()
  })
})

describe('gateAdultSetupFindScenes', () => {
  it('requires an API key first', () => {
    expect(gateAdultSetupFindScenes({
      apiKey: '',
      mediaTypeId: 1,
      videoCount: 10,
    })).toBe('no_api_key')
  })

  it('requires a video media type', () => {
    expect(gateAdultSetupFindScenes({
      apiKey: 'k',
      mediaTypeId: null,
      videoCount: 10,
    })).toBe('no_media_type')
  })

  it('requires at least one video', () => {
    expect(gateAdultSetupFindScenes({
      apiKey: 'k',
      mediaTypeId: 1,
      videoCount: 0,
    })).toBe('no_videos')
  })

  it('allows start when key, type and videos are present', () => {
    expect(gateAdultSetupFindScenes({
      apiKey: 'k',
      mediaTypeId: 1,
      videoCount: 3,
    })).toBe('started')
  })
})
