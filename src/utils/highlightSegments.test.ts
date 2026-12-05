import {describe, expect, it} from 'vitest'
import {splitHighlightSegments} from './highlightSegments'

describe('splitHighlightSegments', () => {
  it('returns the whole text unmarked without a query', () => {
    expect(splitHighlightSegments('Blonde', '  ')).toEqual([{text: 'Blonde', match: false}])
  })

  it('returns nothing for empty text', () => {
    expect(splitHighlightSegments('', 'a')).toEqual([])
  })

  it('marks a case-insensitive match and keeps original casing', () => {
    expect(splitHighlightSegments('Big Blonde', 'BLO')).toEqual([
      {text: 'Big ', match: false},
      {text: 'Blo', match: true},
      {text: 'nde', match: false},
    ])
  })

  it('marks every occurrence, including at the edges', () => {
    expect(splitHighlightSegments('anna', 'a')).toEqual([
      {text: 'a', match: true},
      {text: 'nn', match: false},
      {text: 'a', match: true},
    ])
  })

  it('trims the query', () => {
    expect(splitHighlightSegments('Tag', ' tag ')).toEqual([{text: 'Tag', match: true}])
  })

  it('leaves text unmarked when the query is not found', () => {
    expect(splitHighlightSegments('Outdoor', 'xyz')).toEqual([{text: 'Outdoor', match: false}])
  })

  it('skips highlighting when lower-casing changes the length', () => {
    expect(splitHighlightSegments('İstanbul', 'stan')).toEqual([{text: 'İstanbul', match: false}])
  })
})
