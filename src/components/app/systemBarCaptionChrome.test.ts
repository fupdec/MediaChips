import {readFileSync} from 'node:fs'
import path from 'node:path'
import {describe, expect, it} from 'vitest'

/**
 * Windows sidebar chrome: the page scrolls under a transparent header, so the fixed
 * caption strip must paint an opaque fill — otherwise the main-scroll thumb shows
 * through the close button at scrollTop 0.
 */
describe('Windows caption chrome over scroll', () => {
  it('masks the scroll thumb under integrated caption controls', () => {
    const source = readFileSync(
      path.join(__dirname, 'SystemBar.vue'),
      'utf8',
    )
    expect(source).toMatch(
      /\.system-bar-custom\.system-bar-integrated[\s\S]*\.window-controls[\s\S]*background:\s*rgb\(var\(--v-theme-background\)\)/,
    )
    expect(source).toMatch(
      /\.system-bar-custom\.system-bar-integrated[\s\S]*\.window-controls[\s\S]*z-index:\s*2600/,
    )
  })
})
