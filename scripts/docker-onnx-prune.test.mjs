import {readFileSync} from 'node:fs'
import {dirname, join, posix} from 'node:path'
import {fileURLToPath} from 'node:url'
import {describe, expect, it} from 'vitest'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const read = (path) => readFileSync(join(root, path), 'utf8')
const entry = (name) => posix.join('node_modules', name, JSON.parse(read(`node_modules/${name}/package.json`)).main)

// A missing entry does not stop the server: it only breaks CLIP and translation on first use.
describe('Docker ONNX prune', () => {
  const dockerfile = read('Dockerfile')

  it('keeps the onnxruntime-web files Node resolves', () => {
    const kept = [...dockerfile.matchAll(/! -path (node_modules\/onnxruntime-web\/\S+)/g)].map((match) => match[1])
    expect(kept).toEqual(['node_modules/onnxruntime-web/package.json', entry('onnxruntime-web')])
  })

  it('removes only the browser bundle of transformers', () => {
    expect(dockerfile).toMatch(/^\s+node_modules\/@xenova\/transformers\/dist \\$/m)
    expect(entry('@xenova/transformers')).toBe('node_modules/@xenova/transformers/src/transformers.js')
  })
})
