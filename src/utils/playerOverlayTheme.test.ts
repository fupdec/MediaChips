import {describe, expect, it} from 'vitest'
import {resolvePlayerOverlayTheme} from './playerOverlayTheme'

describe('resolvePlayerOverlayTheme', () => {
  it('keeps overlays dark over video in the embedded and separate player', () => {
    expect(resolvePlayerOverlayTheme({standalone: false, appDark: false})).toBe('dark')
    expect(resolvePlayerOverlayTheme({standalone: false, appDark: true})).toBe('dark')
    expect(resolvePlayerOverlayTheme({standalone: true, appDark: false})).toBe('dark')
    expect(resolvePlayerOverlayTheme({standalone: true, appDark: true})).toBe('dark')
  })
})
