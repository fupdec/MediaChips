import {describe, expect, it} from 'vitest'
import {
  compactTagLookupName,
  getTagLookupNames,
  getTagLookupTerms,
  normalizeTagLookupName,
  tagMatchesLookupName,
} from './tagLookupName'

describe('tagLookupName', () => {
  it('normalizes and compacts names', () => {
    expect(normalizeTagLookupName('  Alice ')).toBe('alice')
    expect(compactTagLookupName('Studio Name')).toBe('studioname')
  })

  it('collects unique lookup names and ordered terms', () => {
    const tag = {name: 'StudioName', synonyms: 'Studio Name, SN, studio name'}
    expect(getTagLookupNames(tag)).toEqual(['studioname', 'studio name', 'sn'])
    expect(getTagLookupTerms(tag)).toEqual(['studioname', 'studio name', 'sn', 'studio name'])
  })

  it('matches with optional compact equality', () => {
    const tag = {name: 'StudioName', synonyms: null}
    expect(tagMatchesLookupName(tag, 'studioname')).toBe(true)
    expect(tagMatchesLookupName(tag, 'Studio Name')).toBe(true)
    expect(tagMatchesLookupName(tag, 'Studio Name', {compact: false})).toBe(false)
    expect(tagMatchesLookupName(tag, 'other')).toBe(false)
  })
})


describe('primary name lookup fast path', () => {
  it('does not read synonyms for exact or compact primary-name matches', () => {
    let reads = 0
    const tag = {
      name: '  Studio Name  ',
      get synonyms() { reads++; return 'SN, Another Name' },
    }
    expect(tagMatchesLookupName(tag, 'STUDIO NAME')).toBe(true)
    expect(tagMatchesLookupName(tag, 'studioname')).toBe(true)
    expect(tagMatchesLookupName(tag, 'studio name', {compact: false})).toBe(true)
    expect(reads).toBe(0)
    expect(tagMatchesLookupName(tag, 'studioname', {compact: false})).toBe(false)
    expect(tagMatchesLookupName(tag, 'SN')).toBe(true)
    expect(tagMatchesLookupName(tag, 'AnotherName')).toBe(true)
  })

  it('matches the existing name-list semantics for Unicode, whitespace and empty terms', () => {
    const tags = [
      {name: ' École du Cinéma ', synonyms: 'Кино, Cinema Club, , кино'},
      {name: '', synonyms: ' A B , ab, '},
      {name: null, synonyms: null},
      {name: 'A\tB', synonyms: 'a b, A\nB'},
    ]
    for (const tag of tags) {
      for (const query of ['', '  ', 'ÉCOLE DU CINÉMA', 'écoleducinéma', 'КИНО', 'CinemaClub', 'A B', 'ab', 'missing']) {
        for (const compact of [true, false]) {
          const normalized = normalizeTagLookupName(query)
          const names = getTagLookupNames(tag)
          const expected = Boolean(normalized) && (names.includes(normalized)
            || (compact && names.some(name => compactTagLookupName(name) === compactTagLookupName(query))))
          expect(tagMatchesLookupName(tag, query, {compact})).toBe(expected)
        }
      }
    }
  })
})
