import { describe, expect, it, vi } from 'vitest'
import { getMediaTypeName } from './mediaTypeI18n'

describe('getMediaTypeName', () => {
  it('maps aliases to media.type_names keys', () => {
    const t = vi.fn((key: string, fallback?: string) => `${key}:${fallback}`)
    expect(getMediaTypeName({ id: 1, custom: false, type: 'movies', name: 'Movies' }, t)).toBe('media.type_names.video:Movies')
    expect(getMediaTypeName({ id: 1, custom: false, type: 'photos', name: 'Photos' }, t)).toBe('media.type_names.image:Photos')
    expect(getMediaTypeName({ id: 1, custom: false, type: 'music', name: 'Audio' }, t)).toBe('media.type_names.audio:Audio')
  })

  it('falls back to name when type is unknown or missing', () => {
    const t = vi.fn((key: string, _fallback?: string) => key)
    expect(getMediaTypeName({ id: 1, custom: false, type: 'custom', name: 'Custom' }, t)).toBe('Custom')
    expect(getMediaTypeName(null, t)).toBe('')
    expect(t).not.toHaveBeenCalled()
  })
})

it('preserves custom names even for a known kind', () => {
  expect(getMediaTypeName({id: 7, type: 'video', custom: true, name: 'Movies'}, () => 'Videos')).toBe('Movies')
})
