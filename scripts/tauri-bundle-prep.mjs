#!/usr/bin/env node
// Stage everything the packaged Tauri app needs besides the shell itself
// (replaces electron-builder's files/asarUnpack/extraResources):
//
//   src-tauri/binaries/mc-backend-<host triple>[.exe]  → Tauri externalBin sidecar
//   src-tauri/bundle-resources/                        → bundled as <resources>/backend
//     dist/                                  SPA served by the backend
//     api/db/migrations-drizzle/             sqlite migrations
//     app/configs/default-settings.ts        settings defaults
//     chip-recipes/                          local chip recipe catalog
//     models/                                bundled models (minus clip / face-api, like extraResources)
//     node_modules/ffmpeg-static, ffprobe-static, onnxruntime-node, @node-llama-cpp
//                                            native binaries only (no .node addons)
//
// The bundle mirrors the repo layout, so mc-backend resolves every resource the
// same way as in a dev checkout (project_root() falls back to
// MEDIA_CHIPS_RESOURCES_PATH). Run after `vite build`.

import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const tauriDir = path.join(root, 'src-tauri')
const stage = path.join(tauriDir, 'bundle-resources')
const binDir = path.join(tauriDir, 'binaries')
const isWin = process.platform === 'win32'
const exe = isWin ? '.exe' : ''
const plat = isWin ? 'win32' : process.platform
const arch = process.arch === 'arm64' ? 'arm64' : 'x64'

function log(msg) {
  console.log(`[tauri-bundle-prep] ${msg}`)
}

function hostTriple() {
  const out = execFileSync('rustc', ['-vV'], { encoding: 'utf8' })
  const line = out.split('\n').find((l) => l.startsWith('host:'))
  if (!line) throw new Error('could not read the rustc host triple')
  return line.slice('host:'.length).trim()
}

function copy(src, dest, filter = () => true) {
  const from = path.join(root, src)
  if (!fs.existsSync(from)) return false
  fs.cpSync(from, path.join(stage, dest ?? src), {
    recursive: true,
    filter: (p) => filter(p.replaceAll('\\', '/')),
  })
  return true
}

function required(src, dest, filter) {
  if (!copy(src, dest, filter)) throw new Error(`missing required resource: ${src}`)
}

// 1. Backend sidecar (release).
log('building mc-backend (release)')
execFileSync('cargo', ['build', '--release', '-p', 'mc-backend'], { cwd: root, stdio: 'inherit' })
const triple = hostTriple()
fs.mkdirSync(binDir, { recursive: true })
fs.copyFileSync(
  path.join(root, 'target', 'release', `mc-backend${exe}`),
  path.join(binDir, `mc-backend-${triple}${exe}`),
)
log(`sidecar → src-tauri/binaries/mc-backend-${triple}${exe}`)

// 2. Resources.
fs.rmSync(stage, { recursive: true, force: true })
fs.mkdirSync(stage, { recursive: true })

if (!fs.existsSync(path.join(root, 'dist', 'index.html'))) {
  throw new Error('dist/index.html missing — run `vite build` first')
}
required('dist')
required('api/db/migrations-drizzle')
required('app/configs/default-settings.ts')
copy('chip-recipes')
copy('models', 'models', (p) => !/\/(clip-vit-base-patch32|face-api)(\/|$)/.test(p))

required(`node_modules/ffmpeg-static/ffmpeg${exe}`)
required(`node_modules/ffprobe-static/bin/${plat}/${arch}/ffprobe${exe}`)

const nativeLib = (p) => fs.statSync(p).isDirectory() || /\.(dll|so|dylib)(\.\d+)*$/.test(p)
const ortDir = `node_modules/onnxruntime-node/bin/napi-v3/${plat}/${arch}`
if (!copy(ortDir, ortDir, nativeLib)) log(`warning: ${ortDir} not found (CLIP/faces/embeddings disabled)`)

if (isWin && arch === 'x64') {
  for (const variant of ['win-x64-vulkan', 'win-x64']) {
    const dir = `node_modules/@node-llama-cpp/${variant}/bins/${variant}`
    if (!copy(dir, dir, nativeLib)) log(`warning: ${dir} not found (local AI may be unavailable)`)
  }
}

let total = 0
const walk = (d) => {
  for (const e of fs.readdirSync(d, { withFileTypes: true })) {
    const p = path.join(d, e.name)
    if (e.isDirectory()) walk(p)
    else total += fs.statSync(p).size
  }
}
walk(stage)
log(`resources staged in src-tauri/bundle-resources (${(total / 1048576).toFixed(1)} MiB)`)
