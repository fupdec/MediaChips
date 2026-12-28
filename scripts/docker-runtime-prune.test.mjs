import {readFileSync, readdirSync} from 'node:fs'
import {dirname, join} from 'node:path'
import {fileURLToPath} from 'node:url'
import {describe, expect, it} from 'vitest'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const read = (path) => readFileSync(join(root, path), 'utf8')

const removed = [...read('Dockerfile').matchAll(/^\s+(node_modules\/\S+)/gm)].map((match) => match[1])
const isRemoved = (path) => removed.some((entry) => path === entry || path.startsWith(`${entry}/`))

// Declaration files only: server packages list them, nothing loads them.
const TYPES_ONLY = /^node_modules\/(@types\/|undici-types$)/
// Guarded by FFMPEG_PATH / FFPROBE_PATH in the image.
const SYSTEM_BINARIES = new Set(['ffmpeg-static', 'ffprobe-static'])

function resolvePackage(packages, from, name) {
  for (let base = from; ; base = base.slice(0, Math.max(0, base.lastIndexOf('/node_modules/')))) {
    const path = `${base ? `${base}/` : ''}node_modules/${name}`
    if (packages[path]) return path
    if (!base) return null
  }
}

function sourceFiles(dir) {
  return readdirSync(join(root, dir), {withFileTypes: true}).flatMap((entry) => {
    const path = `${dir}/${entry.name}`
    // testUtils holds fixtures: only *.test.ts files import them.
    if (entry.isDirectory()) return ['node_modules', 'testUtils'].includes(entry.name) ? [] : sourceFiles(path)
    return entry.name.endsWith('.ts') && !entry.name.endsWith('.test.ts') ? [path] : []
  })
}

describe('Docker runtime prune list', () => {
  it('finds the list in the Dockerfile', () => {
    expect(removed).toContain('node_modules/vite')
  })

  it('keeps every dependency of the packages left in the image', () => {
    const {packages} = JSON.parse(read('package-lock.json'))
    const queue = Object.keys(JSON.parse(read('package.json')).dependencies)
      .map((name) => `node_modules/${name}`)
      .filter((path) => !isRemoved(path) && !packages[path].link)
      .map((path) => ({path, from: 'package.json'}))
    const seen = new Set()
    const broken = []
    while (queue.length) {
      const {path, from} = queue.pop()
      if (seen.has(path)) continue
      seen.add(path)
      if (isRemoved(path)) {
        if (!TYPES_ONLY.test(path)) broken.push(`${path} <- ${from}`)
        continue
      }
      const {dependencies, optionalDependencies, peerDependencies} = packages[path]
      for (const name of Object.keys({...dependencies, ...optionalDependencies, ...peerDependencies})) {
        const next = resolvePackage(packages, path, name)
        if (next) queue.push({path: next, from: path})
      }
    }
    expect(broken).toEqual([])
  })

  it('does not remove a package the server imports', () => {
    const broken = []
    const pluginServers = readdirSync(join(root, 'packages'))
      .filter((name) => name.startsWith('plugin-'))
      .map((name) => `packages/${name}/src/server`)
    for (const file of ['api', 'app', ...pluginServers].flatMap(sourceFiles)) {
      for (const [, name] of read(file).matchAll(/(?:from|import|require)\s*\(?\s*['"]((?:@[\w.-]+\/)?[\w.-]+)/g)) {
        if (isRemoved(`node_modules/${name}`) && !SYSTEM_BINARIES.has(name)) broken.push(`${name} <- ${file}`)
      }
    }
    expect(broken).toEqual([])
  })
})
