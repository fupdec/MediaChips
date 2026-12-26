import {expect, it} from 'vitest'
import {splitNumberedTitle} from './numberedTitle'

it('reserves the episode number and preserves the original title', () => {
  const title = 'Экспедиция 2025 — серия 12 — финальный монтаж.mp4'
  const parts = splitNumberedTitle(title)
  expect(parts?.number).toBe('12')
  expect(Object.values(parts!).join('')).toBe(title)
  expect(splitNumberedTitle('Экспедиция.mp4')).toBeNull()
})
