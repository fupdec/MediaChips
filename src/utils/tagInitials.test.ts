import {describe, expect, it} from 'vitest'
import {getTagInitials} from './tagInitials'

describe('getTagInitials', () => {
  it.each([
    ['Favorites', 'FA'],
    ['  Watch   later  ', 'WL'],
    ['one two three', 'OT'],
    ['Я', 'Я'],
    ['😀 Smile', '😀S'],
    ['', '?'],
    [null, '?'],
    [undefined, '?'],
  ])('returns initials for %s', (name, expected) => {
    expect(getTagInitials(name)).toBe(expected)
  })
})
