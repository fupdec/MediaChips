import {describe, expect, it} from 'vitest'
import {
  buildEntityFieldUpdate,
  isCompactPinnedField,
  isPinnedFieldVisible,
  isPinnedValueFilled,
  normalizeEntityFieldValue,
  pairHalves,
} from './pinnedMetaFields'

describe('isPinnedValueFilled', () => {
  it.each([
    [undefined, undefined, false],
    [null, 'string', false],
    ['', 'string', false],
    ['x', 'string', true],
    [false, 'boolean', true],
    [0, 'rating', false],
    [3, 'rating', true],
    ['0', 'number', false],
    ['12', 'number', true],
    [[], 'array', false],
    [[4], 'array', true],
  ] as const)('%j as %s -> %s', (value, type, filled) => {
    expect(isPinnedValueFilled(value as never, type)).toBe(filled)
  })
})

describe('isPinnedFieldVisible', () => {
  const field = {label: 'Studio', filled: false, dirty: false, toolbar: true, search: '', filter: 'all'} as const

  it('shows every field without the toolbar', () => {
    expect(isPinnedFieldVisible({...field, toolbar: false, search: 'zzz', filter: 'filled'})).toBe(true)
  })

  it('matches the search case-insensitively', () => {
    expect(isPinnedFieldVisible({...field, search: '  stu '})).toBe(true)
    expect(isPinnedFieldVisible({...field, search: 'cast'})).toBe(false)
    expect(isPinnedFieldVisible({...field, search: 'cast', dirty: true})).toBe(false)
  })

  it('filters by filled state but keeps edited fields', () => {
    expect(isPinnedFieldVisible({...field, filter: 'filled'})).toBe(false)
    expect(isPinnedFieldVisible({...field, filter: 'filled', dirty: true})).toBe(true)
    expect(isPinnedFieldVisible({...field, filter: 'empty'})).toBe(true)
    expect(isPinnedFieldVisible({...field, filter: 'empty', filled: true})).toBe(false)
  })
})

describe('two-column pairing', () => {
  it('treats short controls as compact', () => {
    expect(isCompactPinnedField('rating')).toBe(true)
    expect(isCompactPinnedField('rating', 10)).toBe(false)
    expect(isCompactPinnedField('date')).toBe(true)
    expect(isCompactPinnedField('string')).toBe(false)
    expect(isCompactPinnedField(undefined)).toBe(false)
  })

  it('pairs compact fields within runs and leaves an odd one full width', () => {
    expect([...pairHalves(['a', 'b', 'c'])]).toEqual(['a', 'b'])
    expect([...pairHalves(['a', null, 'b', 'c', null, 'd'])]).toEqual(['b', 'c'])
    expect(pairHalves([]).size).toBe(0)
  })
})

describe('entity field update', () => {
  it.each([
    ['rating', '', 0],
    ['views', '7', 7],
    ['views', 'abc', 0],
    ['favorite', true, 1],
    ['favorite', 0, 0],
    ['bookmark', '', null],
    ['color', '#fff', '#fff'],
    ['name', '  Clip  ', 'Clip'],
  ] as const)('normalizes %s=%j', (key, value, expected) => {
    expect(normalizeEntityFieldValue(key, value)).toEqual(expected)
  })

  it('keeps only the built-in fields of a media card', () => {
    expect(buildEntityFieldUpdate('media', {name: ' a ', rating: 4, color: '#f00', 12: 'meta', synonyms: 'x'}))
      .toEqual({name: 'a', rating: 4})
  })

  it('adds tag-only fields and serializes countries', () => {
    const update = buildEntityFieldUpdate('tag', {name: 'Ann', synonyms: '', favorite: false, country: []})
    expect(update).toEqual({name: 'Ann', synonyms: null, favorite: 0, country: null})
    expect(buildEntityFieldUpdate('tag', {country: ['France']}).country).toEqual(expect.any(String))
  })
})
