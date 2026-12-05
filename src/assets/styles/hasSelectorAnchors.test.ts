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

/** Elements that hold the whole page or the whole items grid. */
const PAGE_CONTAINERS = [
  'html', 'body', '#app', '.v-application', '.v-main', '.app-main-layout',
  '.main-scroll', '.main-scroll-inner', '.items-page-grid', '.items-virtual-grid',
]

describe(':has() anchors', () => {
  // Vuetify ships a `:is(... :has(...) > :not(...))` rule that makes Chrome invalidate the whole subtree of
  // every :has() anchor whenever something inside it changes. Anchored on a page container, that turns each
  // inserted grid row into a style recalc of thousands of elements. Toggle a class on the container instead.
  it('never anchors :has() on a page-wide container', () => {
    const anchored = new RegExp(
      `(^|[\\s,>~+(])(${PAGE_CONTAINERS.map((s) => s.replace(/[.#]/g, '\\$&')).join('|')})(?![\\w-])[^\\s,{]*:has\\(`,
    )
    const offenders = collectStyleSources(srcRoot).flatMap((file) =>
      readFileSync(file, 'utf8')
        .split('\n')
        .map((line, i) => ({line, at: `${relative(srcRoot, file)}:${i + 1}`}))
        .filter(({line}) => anchored.test(line))
        .map(({at}) => at))
    expect(offenders).toEqual([])
  })
})
