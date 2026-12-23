import {readFileSync} from 'node:fs'
import {describe, expect, it} from 'vitest'

describe('macOS mpv compositing initialization', () => {
  it('selects layer-backed rendering before accessing the OpenGL context or attaching the view', () => {
    // A source contract guards the AppKit initialization order on non-macOS CI too.
    // Actual visibility of Chromium overlays still needs an Electron/macOS smoke test.
    const source = readFileSync('native/mpv-view/src/mpv_view.mm', 'utf8')
    const init = source.slice(source.indexOf('@implementation MPVGLView'))
    const layer = init.indexOf('self.wantsLayer = YES;')
    const context = init.indexOf('self.openGLContext')
    const attach = init.indexOf('[clip_ addSubview:glView_]')
    expect(layer).toBeGreaterThanOrEqual(0)
    expect(context).toBeGreaterThan(layer)
    expect(attach).toBeGreaterThan(context)
  })
})
