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
