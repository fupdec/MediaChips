import {readFileSync} from 'node:fs'
import path from 'node:path'
import {describe, expect, it} from 'vitest'

/**
 * Vuetify dialogs add `html.v-overlay-scroll-blocked { position: fixed }`.
 * Root overflow is already locked, so we undo that fixed positioning — it still
 * helps even with an opaque sidebar, and the HTML player opts out via scrollStrategy.
 */
describe('overlay scroll-block override', () => {
  it('keeps html static while a dialog scrim is open', () => {
    const scss = readFileSync(
      path.join(__dirname, 'app-preloader.scss'),
      'utf8',
    )
    expect(scss).toMatch(/html\.v-overlay-scroll-blocked\s*\{[^}]*position:\s*static\s*!important/s)
  })

  it('disables Vuetify scroll lock on the in-app HTML player dialog', () => {
    const source = readFileSync(
      path.join(__dirname, '../../composable/usePlayerSession.ts'),
      'utf8',
    )
    expect(source).toMatch(/scrollStrategy:\s*'none'/)
  })

  it('closes the playing HTML player on a double-click outside the dialog', () => {
    const source = readFileSync(
      path.join(__dirname, '../../composable/usePlayerSession.ts'),
      'utf8',
    )
    expect(source).toMatch(/'onClick:outside':\s*onPlayerClickOutside/)
    expect(source).toMatch(/shouldCloseHtmlPlayerOnOutsideClick/)
    expect(source).toMatch(/closeAfterShake\.request\(\)/)
  })
})
