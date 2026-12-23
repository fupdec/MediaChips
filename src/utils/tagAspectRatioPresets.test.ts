import {describe, expect, it} from 'vitest'
import {aspectRatioPresets} from './tagAspectRatioPresets'

describe('tag card aspect ratios', () => {
  it('uses the ratio advertised by every preset', () => {
    for (const preset of aspectRatioPresets) {
      const [width, height] = preset.label.split(':').map(Number)
      expect(preset.value).toBe(width / height)
    }
  })
})
