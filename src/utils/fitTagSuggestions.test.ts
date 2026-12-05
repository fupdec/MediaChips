import {expect, it} from 'vitest'
import {fitTagSuggestions} from './fitTagSuggestions'

it('uses all available room and does not reserve a More button when all tags fit', () => {
  expect(fitTagSuggestions(418, [100, 100, 100, 100], () => 80)).toBe(4)
})
it('reserves space for More only when needed', () => {
  expect(fitTagSuggestions(300, [80, 90, 100, 110], () => 50)).toBe(2)
})
it('handles a narrow row and empty suggestions', () => {
  expect(fitTagSuggestions(40, [100, 100], () => 50)).toBe(0)
  expect(fitTagSuggestions(400, [], () => 50)).toBe(0)
})
it('recalculates for the actual widths and the hidden-count badge', () => {
  expect(fitTagSuggestions(286, [180, 40, 40], () => 50)).toBe(3)
  expect(fitTagSuggestions(250, [180, 40, 40], () => 50)).toBe(1)
})
