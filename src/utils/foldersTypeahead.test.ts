import {describe, expect, it} from 'vitest'
import {
  createTypeaheadState,
  findTypeaheadMatch,
  pushTypeaheadChar,
  typeaheadChar,
  TYPEAHEAD_RESET_MS,
} from './foldersTypeahead'

describe('typeaheadChar', () => {
  it('accepts letters of any alphabet and ignores modified keys', () => {
    expect(typeaheadChar({key: 'a'}, false)).toBe('a')
    expect(typeaheadChar({key: 'ф'}, false)).toBe('ф')
    expect(typeaheadChar({key: 'a', metaKey: true}, false)).toBeNull()
    expect(typeaheadChar({key: 'Enter'}, false)).toBeNull()
  })

  it('treats Space as typing only while a word is in progress', () => {
    expect(typeaheadChar({key: ' '}, false)).toBeNull()
    expect(typeaheadChar({key: ' '}, true)).toBe(' ')
  })
})

describe('pushTypeaheadChar', () => {
  it('appends within the window and restarts after a pause', () => {
    let s = pushTypeaheadChar(createTypeaheadState(), 'a', 1000)
    s = pushTypeaheadChar(s, 'b', 1200)
    expect(s.buffer).toBe('ab')
    s = pushTypeaheadChar(s, 'c', 1200 + TYPEAHEAD_RESET_MS + 1)
    expect(s.buffer).toBe('c')
  })
})

describe('findTypeaheadMatch', () => {
  const names = ['Alpha', 'alps', 'Beta', 'Gamma', 'Apple']

  it('finds the first prefix match from the current entry, case-insensitively', () => {
    expect(findTypeaheadMatch(names, 'b', -1)).toBe(2)
    expect(findTypeaheadMatch(names, 'AL', 0)).toBe(0)
    expect(findTypeaheadMatch(names, 'alp', 0)).toBe(0)
    expect(findTypeaheadMatch(names, 'alps', 0)).toBe(1)
  })

  it('wraps around', () => {
    expect(findTypeaheadMatch(names, 'a', 3)).toBe(4)
    expect(findTypeaheadMatch(names, 'g', 4)).toBe(3)
  })

  it('cycles through entries on a repeated letter', () => {
    expect(findTypeaheadMatch(names, 'aa', 0)).toBe(1)
    expect(findTypeaheadMatch(names, 'aaa', 1)).toBe(4)
    expect(findTypeaheadMatch(names, 'aaaa', 4)).toBe(0)
  })

  it('returns -1 when nothing matches', () => {
    expect(findTypeaheadMatch(names, 'z', 0)).toBe(-1)
    expect(findTypeaheadMatch([], 'a', 0)).toBe(-1)
  })
})
