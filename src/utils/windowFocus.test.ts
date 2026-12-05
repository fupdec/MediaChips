import {expect, it} from 'vitest'
import {syncWindowBackgroundClass, WINDOW_BACKGROUND_CLASS} from './windowFocus'

it('marks the root while the window is in the background and clears it on focus', () => {
  const root = document.createElement('html')
  syncWindowBackgroundClass(false, root)
  expect(root.classList.contains(WINDOW_BACKGROUND_CLASS)).toBe(true)
  syncWindowBackgroundClass(true, root)
  expect(root.classList.contains(WINDOW_BACKGROUND_CLASS)).toBe(false)
})
