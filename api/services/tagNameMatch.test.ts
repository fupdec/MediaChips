/** @vitest-environment node */
import {describe, expect, it} from 'vitest'
import {boundedEditDistance, matchTagsByName, phoneticNameKey} from './tagNameMatch'

const tags = [
  {id: 1, name: 'Ada Lovelace', synonyms: 'Countess of Lovelace, Ada King'},
  {id: 2, name: 'Velicity Stone', synonyms: null},
  {id: 3, name: 'Море', synonyms: ''},
  {id: 4, name: 'on', synonyms: null},
]
const names = (matches: Array<{name: string}>) => matches.map((match) => match.name)

describe('tagNameMatch', () => {
  it('gives the same key to spellings that sound alike', () => {
    expect(phoneticNameKey('велисити вон')).toBe(phoneticNameKey('Velicity Von'))
    expect(phoneticNameKey('  Zoë--Quinn ')).toBe(phoneticNameKey('zoe kuin'))
  })
  it('measures the distance only up to the limit', () => {
    expect(boundedEditDistance('stone', 'stoen', 2)).toBe(1)
    expect(boundedEditDistance('stone', 'river', 2)).toBe(3)
  })
  it('finds a tag by another alphabet, a typo or a synonym', () => {
    expect(names(matchTagsByName(tags, 'велисити стоун'))).toEqual(['Velicity Stone'])
    expect(names(matchTagsByName(tags, 'velosity stone'))).toEqual(['Velicity Stone'])
    expect(names(matchTagsByName(tags, 'ада кинг'))).toEqual(['Ada Lovelace'])
    expect(matchTagsByName(tags, 'горы')).toEqual([])
    expect(matchTagsByName(tags, ' ')).toEqual([])
  })
})
