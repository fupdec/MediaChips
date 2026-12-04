#!/usr/bin/env node
/**
 * Builds the website demo from the current code, ready to upload: dist-demo/.
 *
 *   npm run demo:build -- --profile <data folder or app_storage/<id> library folder> [--only-roots <dir,dir>]
 *   MEDIA_CHIPS_DEMO_PROFILE=<folder> npm run demo:build
 *   npm run demo:build                       (no profile: the synthetic library of create-demo-profile.mjs)
 *
 * 1. builds the regular UI and the backend from this checkout,
 * 2. records every screen of a copy of the demo library (scripts/record-demo-fixtures.mjs),
 * 3. builds the demo UI (MEDIA_CHIPS_DEMO=1) with that data.
 * Recording runs on the code being built, so the demo always matches the latest version of the app.
 */
import {spawnSync} from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import {fileURLToPath} from 'node:url'
import {parseArgs} from 'node:util'

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..')
const {values} = parseArgs({
  options: {
    profile: {type: 'string', default: process.env.MEDIA_CHIPS_DEMO_PROFILE || ''},
    'only-roots': {type: 'string', default: process.env.MEDIA_CHIPS_DEMO_ONLY_ROOTS || ''},
    'video-height': {type: 'string', default: '720'},
    import: {type: 'string', default: process.env.MEDIA_CHIPS_DEMO_IMPORT || ''},
    // Tags, ratings and markers for the Pexels samples; `--seed none` records the library as it is.
    seed: {type: 'string', default: process.env.MEDIA_CHIPS_DEMO_SEED || 'scripts/demo-library-seed.json'},
    pages: {type: 'string', default: '40'},
    port: {type: 'string', default: '12339'},
  },
})

if (!values.profile) {
  console.warn('No --profile / MEDIA_CHIPS_DEMO_PROFILE: recording the synthetic library (scripts/create-demo-profile.mjs).')
}

function run(label, command, args, env = {}) {
  console.log(`\n==> ${label}`)
  const result = spawnSync(command, args, {
    cwd: root,
    stdio: 'inherit',
    shell: process.platform === 'win32',
    env: {...process.env, ...env},
  })
  if (result.status !== 0) {
    console.error(`\n${label} failed.`)
    process.exit(result.status ?? 1)
  }
}

function folderSize(dir) {
  let bytes = 0
  for (const entry of fs.readdirSync(dir, {withFileTypes: true})) {
    const full = path.join(dir, entry.name)
    bytes += entry.isDirectory() ? folderSize(full) : fs.statSync(full).size
  }
  return bytes
}

run('1/3 Build the app UI from this checkout', 'npm', ['run', 'build:app'])
if (values.profile) {
  run('2/3 Record the demo library on this version', 'node', [
    'scripts/record-demo-fixtures.mjs',
    '--profile', path.resolve(values.profile),
    '--pages', values.pages,
    '--port', values.port,
    '--video-height', values['video-height'],
    ...(values.seed && values.seed !== 'none' ? ['--seed', values.seed] : []),
    ...(values['only-roots'] ? ['--only-roots', values['only-roots']] : []),
    ...(values.import ? ['--import', values.import] : []),
  ])
} else {
  run('2/3 Record the synthetic demo library on this version', 'node', ['scripts/create-demo-profile.mjs', '--record'])
}
run('3/3 Build the demo UI', 'npx', ['vite', 'build'], {MEDIA_CHIPS_DEMO: '1'})

const out = path.join(root, 'dist-demo')
console.log(`\nDemo ready: ${path.relative(root, out)}/ (${(folderSize(out) / 1e6).toFixed(1)} MB)`)
console.log('Check it:  npm run demo:preview  ->  http://localhost:4173')
console.log('Upload the folder to the root of its own domain (SPA fallback to index.html, HTTP Range on).')
