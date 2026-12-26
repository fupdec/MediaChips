import {expect, it} from 'vitest'
import {tapOnlyStartsClip} from './reviewTileTap'

it.each([
  ['first tap shows the clip', 'touch', false, false, true],
  ['second tap plays the video', 'touch', true, false, false],
  ['a tap plays at once when there are no clips', 'touch', false, true, false],
  ['a mouse click follows hover', 'mouse', false, false, false],
  ['a hovering pen follows hover', 'pen', false, false, false],
])('%s', (_name, pointerType, clipOn, clipsUnavailable, expected) => {
  expect(tapOnlyStartsClip({pointerType, clipOn, clipsUnavailable})).toBe(expected)
})
