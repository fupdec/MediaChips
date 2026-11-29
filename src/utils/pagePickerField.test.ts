import {describe, expect, it} from 'vitest'
import {highlightPickerMatch, pickerOption} from './pagePickerField'

describe('highlightPickerMatch', () => {
  it('returns the whole text when there is no query', () => {
    expect(highlightPickerMatch('Name', '  ')).toEqual([{text: 'Name', match: false}])
  })

  it('marks every case-insensitive occurrence', () => {
    expect(highlightPickerMatch('Banana', 'AN')).toEqual([
      {text: 'B', match: false},
      {text: 'an', match: true},
      {text: 'an', match: true},
      {text: 'a', match: false},
    ])
  })

  it('returns plain text when nothing matches', () => {
    expect(highlightPickerMatch('Name', 'zz')).toEqual([{text: 'Name', match: false}])
  })
})

describe('pickerOption', () => {
  it('builds a selectable option', () => {
    expect(pickerOption('name', 'Name', 'tag')).toEqual({kind: 'option', value: 'name', title: 'Name', icon: 'tag'})
  })
})
