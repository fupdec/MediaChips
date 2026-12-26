import {readdirSync, readFileSync, statSync} from 'node:fs'
import {join, relative} from 'node:path'
import {describe, expect, it} from 'vitest'

const srcRoot = join(__dirname, '..', '..')

function collectStyleSources(dir: string, out: string[] = []): string[] {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name)
    if (statSync(path).isDirectory()) collectStyleSources(path, out)
    else if (/\.(vue|scss|css)$/.test(name)) out.push(path)
  }
  return out
}

describe('backdrop-filter declarations', () => {
  // The CSS minifier (Lightning CSS) treats `-webkit-backdrop-filter` and `backdrop-filter` as one
  // property and keeps only the last declaration. Written after the standard one, the prefixed form
  // wins, and Chromium/Electron (which ignore the prefix) lose the blur in the production build.
  // Write only `backdrop-filter`: the minifier adds the prefix itself where the targets need it.
  it('never spells out the -webkit- prefix by hand', () => {
    const offenders = collectStyleSources(srcRoot).flatMap((file) =>
      readFileSync(file, 'utf8')
        .split('\n')
        .map((line, i) => ({line, at: `${relative(srcRoot, file)}:${i + 1}`}))
        .filter(({line}) => /-webkit-backdrop-filter\s*:/.test(line))
        .map(({at}) => at))
    expect(offenders).toEqual([])
  })
})

describe('popup menus', () => {
  // VSelect/VAutocomplete render VSheet > VList: a solid inner list hides the frosted sheet.
  it('keeps lists nested in a menu panel transparent', () => {
    const app = readFileSync(join(__dirname, 'app.scss'), 'utf8')
    expect(app).toMatch(/\.v-menu > \.v-overlay__content > \.v-sheet \.v-list \{\s*background: transparent;/)
  })

  // Safari before 18 ignores var() in -webkit-backdrop-filter, leaving a see-through panel without a blur.
  it('never puts a variable into a menu backdrop-filter', () => {
    for (const file of ['app.scss', 'picker-panel.scss']) {
      expect(readFileSync(join(__dirname, file), 'utf8')).not.toMatch(/backdrop-filter:\s*var\(/)
    }
  })

  it('is solid unless the blur is supported', () => {
    const app = readFileSync(join(__dirname, 'app.scss'), 'utf8')
    expect(app).toMatch(/:root \{\s*--menu-surface-opacity: 1;/)
    const glass = app.indexOf('--menu-surface-opacity: 0.85')
    expect(app.lastIndexOf('@supports (backdrop-filter', glass)).toBeGreaterThan(-1)
    expect(app.indexOf('@media (prefers-reduced-transparency: reduce)')).toBeGreaterThan(glass)
  })
})
