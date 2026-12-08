import {describe, expect, it} from 'vitest'
import {defaultThemePalette} from '@shared/recommendedThemePalettes'
import {paletteOptions} from '@/composable/useThemePalette'

describe('paletteOptions', () => {
  it('writes both light and dark primaries when target is both', () => {
    const keys = paletteOptions(defaultThemePalette, 'both').map(([key]) => key)
    expect(keys).toEqual(expect.arrayContaining([
      'appColorLightPrimary',
      'appColorDarkPrimary',
      'appColorLightHeader',
      'appColorDarkHeader',
    ]))
  })

  it('keeps a single-mode apply scoped to that mode', () => {
    const lightKeys = paletteOptions(defaultThemePalette, 'light').map(([key]) => key)
    const darkKeys = paletteOptions(defaultThemePalette, 'dark').map(([key]) => key)
    expect(lightKeys).toContain('appColorLightPrimary')
    expect(lightKeys).not.toContain('appColorDarkPrimary')
    expect(darkKeys).toContain('appColorDarkPrimary')
    expect(darkKeys).not.toContain('appColorLightPrimary')
  })
})

