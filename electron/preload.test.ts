import { build } from 'esbuild'
import { expect, it } from 'vitest'

it('bundles preload without runtime dependencies outside Electron', async () => {
  const result = await build({
    entryPoints: ['electron/preload.ts'],
    bundle: true,
    platform: 'node',
    external: ['electron'],
    metafile: true,
    write: false,
  })
  const imports = Object.values(result.metafile.outputs).flatMap(output => output.imports)
  expect([...new Set(imports.map(entry => entry.path))]).toEqual(['electron'])
})
