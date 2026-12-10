import {readFileSync} from 'node:fs'
import path from 'node:path'
import {describe, expect, it} from 'vitest'

/**
 * Windows sidebar chrome: the page scrolls under a transparent header. Caption buttons
 * use soft header-glass pills (not a solid slab / drag fill) so they match AppBar, while
 * the nearly-opaque surface still masks the main-scroll thumb under each glyph.
 */
describe('Windows caption chrome over scroll', () => {
  it('uses soft glass caption pills instead of an opaque caption strip', () => {
    const source = readFileSync(
      path.join(__dirname, 'SystemBar.vue'),
      'utf8',
    )
    expect(source).toMatch(
      /\.system-bar-custom\.system-bar-integrated[\s\S]*\.window-controls[\s\S]*--caption-glass-bg:\s*rgba\(var\(--v-theme-surface\),\s*0\.95\)/,
    )
    expect(source).toMatch(
      /\.system-bar-custom\.system-bar-integrated[\s\S]*\.window-controls[\s\S]*\.window-control-btn[\s\S]*background-color:\s*var\(--caption-glass-bg\)/,
    )
    expect(source).toMatch(
      /\.system-bar-custom\.system-bar-integrated[\s\S]*\.windows-caption-drag,\s*\n\s*\.window-controls[\s\S]*background:\s*transparent/,
    )
    expect(source).toMatch(
      /\.system-bar-custom\.system-bar-integrated[\s\S]*\.window-controls[\s\S]*z-index:\s*2600/,
    )
  })
})
