import {describe, expect, it} from 'vitest'
import {normalizeCategoryKind} from './categoryKind'

describe('normalizeCategoryKind', () => {
  it('keeps known kinds', () => {
    expect(normalizeCategoryKind('person')).toBe('person')
    expect(normalizeCategoryKind('generic')).toBe('generic')
  })

  it('falls back to generic for missing or unknown values', () => {
    expect(normalizeCategoryKind(undefined)).toBe('generic')
    expect(normalizeCategoryKind(null)).toBe('generic')
    expect(normalizeCategoryKind('place')).toBe('generic')
  })
})
