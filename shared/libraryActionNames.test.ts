import {describe, expect, it} from 'vitest'
import {cleanName, fillFolderTemplate, fillNameTemplate, plainWords, safeFileName, titleCase, type NameCard} from './libraryActionNames'

const card: NameCard = {id: 7, stem: 'clip', folder: 'Trips', rating: 4.5, date: '2024-05-06T10:00:00Z', width: 1920, height: 1080,
  tags: new Map([['people', ['Ada', 'Bob']]])}

describe('libraryActionNames', () => {
  it('fills placeholders and drops the empty ones', () => {
    expect(fillNameTemplate('{tags:People} - {date} - {name} {n:3}', card, 4)).toBe('Ada, Bob - 2024-05-06 - clip 005')
    expect(fillNameTemplate('{tags:Studio} - {name} [{resolution}]', {...card, width: null}, 0)).toBe('clip')
    expect(fillNameTemplate('{name} {unknown}', card, 0)).toBe('clip {unknown}')
  })
  it('never produces a path or a reserved name', () => {
    expect(fillNameTemplate('../{name}/x', card, 0)).toBe('clip x')
    expect(safeFileName('..')).toBe('')
    expect(safeFileName('con')).toBe('con_')
    expect(fillFolderTemplate('{tags:People}/../{year}//{tags:None}', card, 0)).toEqual(['Ada, Bob', '2024'])
  })
  it('tidies names', () => {
    expect(cleanName('My.home_video..2024.()')).toBe('My home video 2024')
    expect(titleCase('моё ВИДЕО-part one')).toBe('Моё Видео-Part One')
    expect(plainWords('  Ada_Lovelace (4K)')).toBe('ada lovelace 4k')
  })
})
