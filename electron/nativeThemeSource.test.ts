import {describe, expect, it} from 'vitest'
import {applyNativeThemeSource, parseNativeThemeSource} from './nativeThemeSource'

describe('parseNativeThemeSource', () => {
  it('accepts system / light / dark only', () => {
    expect(parseNativeThemeSource('system')).toBe('system')
    expect(parseNativeThemeSource('light')).toBe('light')
    expect(parseNativeThemeSource('dark')).toBe('dark')
    expect(parseNativeThemeSource('auto')).toBeNull()
    expect(parseNativeThemeSource(1)).toBeNull()
  })
})

describe('applyNativeThemeSource', () => {
  it('writes a valid source onto nativeTheme', () => {
    const theme = {themeSource: 'system' as const}
    expect(applyNativeThemeSource('dark', theme)).toBe('dark')
    expect(theme.themeSource).toBe('dark')
  })

  it('leaves nativeTheme alone on junk input', () => {
    const theme = {themeSource: 'light' as const}
    expect(applyNativeThemeSource('nope', theme)).toBeNull()
    expect(theme.themeSource).toBe('light')
  })
})
