import {describe, expect, it} from 'vitest'
import {categoryImageRatio} from './categoryImageRatio'

describe('categoryImageRatio', () => {
  it.each([9 / 16, 1, 16 / 9])('preserves the configured ratio %s', (imageAspectRatio) => {
    expect(categoryImageRatio({imageAspectRatio})).toBe(imageAspectRatio)
  })

  it('uses the widget default for missing or invalid settings', () => {
    expect(categoryImageRatio(null)).toBe(3 / 4)
    for (const imageAspectRatio of [null, 0, -1, Infinity, NaN]) {
      expect(categoryImageRatio({imageAspectRatio})).toBe(3 / 4)
    }
  })
})
