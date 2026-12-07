#!/usr/bin/env node
/**
 * Production Tauri package → same `release/` folder as Electron (`directories.output`).
 *
 * Tauri always writes under `target/<profile>/bundle/`; this wrapper runs the
 * build (platform configs) and then copies the installable artifacts into
 * `release/` with Rust-specific names so they sit next to Electron builds
 * without overwriting them:
 *
 *   release/mac-arm64-rust/MediaChips Rust.app
 *   release/mac-x64-rust/MediaChips Rust.app
 *   release/*.dmg / *.exe / … (when those targets are enabled)
 *
 * Usage: `npm run tauri:build` (optionally after `npm run build && npm run tauri:prep`).
 * Extra CLI args are forwarded to `tauri build`.
 */
import {spawnSync} from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import {fileURLToPath} from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const releaseDir = path.join(root, 'release')
const isWin = process.platform === 'win32'
const isMac = process.platform === 'darwin'
const arch = process.arch === 'arm64' ? 'arm64' : 'x64'
const profile = process.argv.includes('--debug') ? 'debug' : 'release'
const forwardArgs = process.argv.slice(2)

function log(msg) {
  console.log(`[tauri-build] ${msg}`)
}

function run(command, args, opts = {}) {
  const result = spawnSync(command, args, {
    cwd: root,
    stdio: 'inherit',
    env: process.env,
    shell: opts.shell ?? false,
    ...opts,
  })
  if (result.status !== 0) {
    process.exit(result.status ?? 1)
  }
}

function rmrf(p) {
  fs.rmSync(p, {recursive: true, force: true})
}

function copyTree(src, dest) {
  fs.mkdirSync(path.dirname(dest), {recursive: true})
  rmrf(dest)
  fs.cpSync(src, dest, {recursive: true})
}

function publishFile(src, destName) {
  const dest = path.join(releaseDir, destName)
  fs.mkdirSync(releaseDir, {recursive: true})
  rmrf(dest)
  fs.copyFileSync(src, dest)
  return dest
}

function findApps(dir) {
  if (!fs.existsSync(dir)) return []
  return fs.readdirSync(dir)
    .filter((name) => name.endsWith('.app'))
    .map((name) => path.join(dir, name))
}

function publishMac(bundleRoot) {
  const macosDir = path.join(bundleRoot, 'macos')
  const apps = findApps(macosDir)
  if (apps.length === 0) {
    log(`warning: no .app under ${path.relative(root, macosDir)}`)
    return []
  }
  const outDir = path.join(releaseDir, `mac-${arch}-rust`)
  fs.mkdirSync(outDir, {recursive: true})
  const published = []
  for (const app of apps) {
    const dest = path.join(outDir, path.basename(app))
    log(`publish ${path.relative(root, app)} → ${path.relative(root, dest)}`)
    copyTree(app, dest)
    published.push(dest)
  }

  const dmgDir = path.join(bundleRoot, 'dmg')
  if (fs.existsSync(dmgDir)) {
    for (const name of fs.readdirSync(dmgDir)) {
      if (!name.endsWith('.dmg')) continue
      const src = path.join(dmgDir, name)
      // Sit next to Electron's `MediaChips.v….Mac.arm64.dmg`, marked as Rust.
      const finalName = /(?:^|[.-])Rust(?:[.-]|$)/i.test(name)
        ? name
        : name.replace(/\.dmg$/i, '.Rust.dmg')
      log(`publish ${name} → release/${finalName}`)
      published.push(publishFile(src, finalName))
    }
  }
  return published
}

function publishWindows(bundleRoot) {
  const published = []
  for (const kind of ['nsis', 'msi', 'nsis-web']) {
    const dir = path.join(bundleRoot, kind)
    if (!fs.existsSync(dir)) continue
    for (const name of fs.readdirSync(dir)) {
      if (!/\.(exe|msi)$/i.test(name)) continue
      const src = path.join(dir, name)
      const base = path.basename(name, path.extname(name))
      const ext = path.extname(name)
      const destName = /rust/i.test(base) ? name : `${base}.Rust${ext}`
      log(`publish ${name} → release/${destName}`)
      published.push(publishFile(src, destName))
    }
  }
  return published
}

function publishLinux(bundleRoot) {
  const published = []
  for (const kind of ['appimage', 'deb', 'rpm']) {
    const dir = path.join(bundleRoot, kind)
    if (!fs.existsSync(dir)) continue
    for (const name of fs.readdirSync(dir)) {
      const src = path.join(dir, name)
      if (!fs.statSync(src).isFile()) continue
      const destName = /rust/i.test(name) ? name : name.replace(/(\.[^.]+)$/, '.Rust$1')
      log(`publish ${name} → release/${destName}`)
      published.push(publishFile(src, destName))
    }
  }
  return published
}

function publishExistingBundle() {
  const bundleRoot = path.join(root, 'target', profile, 'bundle')
  if (!fs.existsSync(bundleRoot)) {
    console.error(`[tauri-build] missing bundle dir: ${path.relative(root, bundleRoot)}`)
    process.exit(1)
  }

  fs.mkdirSync(releaseDir, {recursive: true})
  let published = []
  if (isMac) published = publishMac(bundleRoot)
  else if (isWin) published = publishWindows(bundleRoot)
  else published = publishLinux(bundleRoot)

  if (published.length === 0) {
    console.error('[tauri-build] build finished but nothing was copied into release/')
    process.exit(1)
  }

  log(`done — ${published.length} artifact(s) in release/:`)
  for (const p of published) {
    log(`  ${path.relative(root, p)}`)
  }
}

function main() {
  const publishOnly = forwardArgs.includes('--publish-only')
  const args = forwardArgs.filter((a) => a !== '--publish-only')

  if (!publishOnly) {
    const tauriArgs = [
      'tauri',
      'build',
      '--config',
      'src-tauri/tauri.bundle.conf.json',
    ]
    if (isMac) {
      tauriArgs.push('--config', 'src-tauri/tauri.macos.conf.json')
    }
    tauriArgs.push(...args)

    log(`running: npx ${tauriArgs.join(' ')}`)
    run('npx', tauriArgs, {shell: isWin})
  }

  publishExistingBundle()
}

const isDirectRun = process.argv[1]
  && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)

if (isDirectRun) {
  main()
}
