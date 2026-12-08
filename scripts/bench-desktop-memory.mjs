#!/usr/bin/env node
/**
 * Sample real process RSS for a running MediaChips desktop / API stack (macOS).
 *
 * Unlike scripts/bench-long-scroll.mjs (JS heap in headless Chromium), this reads
 * OS RSS via `ps` for the Electron tree + API child (and optional standalone server).
 *
 *   node scripts/bench-desktop-memory.mjs
 *   node scripts/bench-desktop-memory.mjs --label idle-home
 *   node scripts/bench-desktop-memory.mjs --watch 5 --count 6 --label after-scroll
 *   node scripts/bench-desktop-memory.mjs --out docs/desktop-memory.json
 *   node scripts/bench-desktop-memory.mjs --include-dev-tools   # vite / nodemon too
 *
 * For a fixed scroll depth (comparable runs), use:
 *   MEDIA_CHIPS_CDP_PORT=9222 npm run electron
 *   node scripts/bench-desktop-scroll-memory.mjs --count 600
 *
 * Notes:
 * - RSS is resident set size from `ps` (KB→MB). It is not Activity Monitor "Memory"
 *   (which leans on phys_footprint) and does not include GPU IOSurface separately.
 * - Cursor / other Electron apps are excluded by path heuristics.
 * - Darwin only for sampling; classification helpers are platform-agnostic.
 */
import {spawnSync} from 'node:child_process'
import {writeFileSync, mkdirSync, existsSync, readFileSync} from 'node:fs'
import {dirname, join, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const repoMarker = resolve(root)

const EXCLUDE_COMMAND_RE = /(?:\/Cursor\.app\/|cursor-agent|\/Code\.app\/|\/Visual Studio Code\.app\/)/i
const MEDIA_CHIPS_APP_RE = /\/MediaChips\.app\//i
const REPO_SERVER_RE = /(?:\.backend-build\/app\/server\.js|[/\\]app\/server\.js)\b/
// No trailing \b: packaged paths continue with ".app/…".
const ELECTRON_HELPER_RE = /\bElectron Helper(?: \(([^)]+)\))?/i
const ELECTRON_MAIN_RE = /(?:\/Electron\.app\/Contents\/MacOS\/Electron\b|\/electron[/\\]dist[/\\]Electron\b|\belectron\s+\.)/i

export function parsePsLines(text) {
  const rows = []
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim()
    if (!line) continue
    const m = /^(\d+)\s+(\d+)\s+(\d+)\s+(.*)$/.exec(line)
    if (!m) continue
    rows.push({
      pid: Number(m[1]),
      ppid: Number(m[2]),
      rssKb: Number(m[3]),
      command: m[4],
    })
  }
  return rows
}

export function classifyCommand(command) {
  // Watchers / shells mention server.js in argv — classify them before the API match.
  if (/\bnodemon\b/.test(command)) return 'nodemon'
  if (/^sh\s+-c\b/.test(command) || /\bscripts\/run-server\.mjs\b/.test(command)) return 'shell'
  if (REPO_SERVER_RE.test(command)) return 'api'
  const helper = ELECTRON_HELPER_RE.exec(command)
  if (helper) {
    const kind = (helper[1] || '').toLowerCase()
    if (kind.includes('renderer')) return 'renderer'
    if (kind.includes('gpu')) return 'gpu'
    if (kind.includes('plugin')) return 'plugin'
    return 'utility'
  }
  if (/MediaChips Helper/i.test(command)) {
    if (/Renderer/i.test(command)) return 'renderer'
    if (/GPU/i.test(command)) return 'gpu'
    return 'utility'
  }
  if (MEDIA_CHIPS_APP_RE.test(command) && /MacOS\/MediaChips\b/i.test(command)) return 'main'
  if (ELECTRON_MAIN_RE.test(command)) return 'main'
  if (/\/vite\b|\.bin\/vite\b/.test(command)) return 'vite'
  if (/sass-embedded|dart-sass/.test(command)) return 'vite'
  return 'other'
}

export function isMediaChipsCandidate(row, options = {}) {
  const command = row.command || ''
  if (EXCLUDE_COMMAND_RE.test(command)) return false
  if (MEDIA_CHIPS_APP_RE.test(command)) return true
  // Standalone `node .backend-build/app/server.js` often has a relative argv0 with no abs path.
  if (REPO_SERVER_RE.test(command) || /scripts\/run-server\.mjs\b/.test(command)) return true
  const inRepo = command.includes(options.repoMarker || repoMarker)
  if (!inRepo) return false
  const role = classifyCommand(command)
  if (role === 'api' || role === 'main') return true
  if (options.includeDevTools && (role === 'vite' || role === 'nodemon')) return true
  // Dev Electron helpers live under node_modules/electron (repo path in the binary path).
  if (role === 'renderer' || role === 'gpu' || role === 'utility' || role === 'plugin') {
    return /\/node_modules\/electron\/|Electron Helper|MediaChips Helper/i.test(command)
  }
  return false
}

/** Keep processes that match MediaChips, then close the tree under those roots (and their ancestors' MediaChips children). */
export function selectMediaChipsProcesses(rows, options = {}) {
  const includeDevTools = Boolean(options.includeDevTools)
  const marker = options.repoMarker || repoMarker
  const seeds = rows.filter((row) => isMediaChipsCandidate(row, {repoMarker: marker, includeDevTools}))
  if (!seeds.length) return []

  const selected = new Map()
  const queue = []
  for (const seed of seeds) {
    selected.set(seed.pid, seed)
    queue.push(seed.pid)
  }

  // Children of selected pids (helpers / API child).
  const childrenOf = new Map()
  for (const row of rows) {
    if (!childrenOf.has(row.ppid)) childrenOf.set(row.ppid, [])
    childrenOf.get(row.ppid).push(row)
  }
  while (queue.length) {
    const pid = queue.shift()
    for (const child of childrenOf.get(pid) || []) {
      if (selected.has(child.pid)) continue
      if (EXCLUDE_COMMAND_RE.test(child.command)) continue
      selected.set(child.pid, child)
      queue.push(child.pid)
    }
  }

  // Standalone API under nodemon/sh without Electron: already seeded via server.js path.
  return [...selected.values()].map((row) => ({
    ...row,
    role: classifyCommand(row.command),
    rssMb: Math.round((row.rssKb / 1024) * 10) / 10,
  })).sort((a, b) => b.rssKb - a.rssKb || a.pid - b.pid)
}

export function summarizeMemorySnapshot(processes, options = {}) {
  const byRole = {}
  for (const proc of processes) {
    const role = proc.role || 'other'
    if (!byRole[role]) byRole[role] = {count: 0, rssMb: 0, pids: []}
    byRole[role].count += 1
    byRole[role].rssMb = Math.round((byRole[role].rssMb + proc.rssMb) * 10) / 10
    byRole[role].pids.push(proc.pid)
  }
  const totalRssMb = Math.round(processes.reduce((sum, p) => sum + p.rssMb, 0) * 10) / 10
  // Product memory: Electron tree + API. Exclude vite/nodemon/shell wrappers.
  const desktopRoles = ['main', 'renderer', 'gpu', 'utility', 'plugin', 'api']
  const desktopRssMb = Math.round(
    processes
      .filter((p) => desktopRoles.includes(p.role))
      .reduce((sum, p) => sum + p.rssMb, 0) * 10,
  ) / 10
  return {
    at: options.at || new Date().toISOString(),
    label: options.label || null,
    processCount: processes.length,
    totalRssMb,
    desktopRssMb,
    apiRssMb: byRole.api?.rssMb || 0,
    byRole,
    processes: processes.map((p) => ({
      pid: p.pid,
      ppid: p.ppid,
      role: p.role,
      rssMb: p.rssMb,
      command: truncateCommand(p.command, 160),
    })),
  }
}

export function truncateCommand(command, max = 160) {
  if (!command || command.length <= max) return command || ''
  return `${command.slice(0, max - 1)}…`
}

export function formatSnapshotTable(snapshot) {
  const lines = []
  lines.push(`MediaChips memory @ ${snapshot.at}${snapshot.label ? ` [${snapshot.label}]` : ''}`)
  lines.push(`desktop RSS (main+helpers+api): ${snapshot.desktopRssMb} MB`)
  lines.push(`listed total RSS: ${snapshot.totalRssMb} MB (${snapshot.processCount} processes)`)
  lines.push('')
  lines.push('by role:')
  const roles = Object.keys(snapshot.byRole).sort((a, b) => snapshot.byRole[b].rssMb - snapshot.byRole[a].rssMb)
  for (const role of roles) {
    const info = snapshot.byRole[role]
    lines.push(`  ${role.padEnd(10)} ${String(info.rssMb).padStart(7)} MB  ×${info.count}  pids=${info.pids.join(',')}`)
  }
  lines.push('')
  lines.push('top processes:')
  for (const proc of snapshot.processes.slice(0, 12)) {
    lines.push(`  ${String(proc.rssMb).padStart(7)} MB  pid=${proc.pid}  ${proc.role.padEnd(9)}  ${proc.command}`)
  }
  return lines.join('\n')
}

export function listProcessRowsDarwin() {
  const out = spawnSync('ps', ['-axo', 'pid=,ppid=,rss=,command='], {encoding: 'utf8'})
  if (out.status !== 0) {
    throw new Error(out.stderr?.trim() || 'ps failed')
  }
  return parsePsLines(out.stdout)
}

function parseArgs(argv) {
  const args = argv.slice(2)
  const opt = (name, fallback) => {
    const index = args.indexOf(`--${name}`)
    return index >= 0 ? args[index + 1] : fallback
  }
  const has = (name) => args.includes(`--${name}`)
  return {
    label: opt('label', '') || null,
    watchSec: Number(opt('watch', '0')) || 0,
    count: Number(opt('count', '1')) || 1,
    out: opt('out', ''),
    includeDevTools: has('include-dev-tools'),
    json: has('json'),
    help: has('help') || has('h'),
  }
}

export function sampleDesktopMemoryRss(options = {}) {
  const rows = listProcessRowsDarwin()
  const processes = selectMediaChipsProcesses(rows, {
    repoMarker,
    includeDevTools: options.includeDevTools,
  })
  return summarizeMemorySnapshot(processes, {label: options.label, at: options.at})
}

function takeSnapshot(options) {
  return sampleDesktopMemoryRss(options)
}

function appendSnapshotFile(path, snapshot) {
  const dir = dirname(path)
  if (!existsSync(dir)) mkdirSync(dir, {recursive: true})
  let existing = []
  if (existsSync(path)) {
    try {
      const parsed = JSON.parse(readFileSync(path, 'utf8'))
      existing = Array.isArray(parsed) ? parsed : parsed.snapshots || []
    } catch {
      existing = []
    }
  }
  existing.push(snapshot)
  writeFileSync(path, `${JSON.stringify({
    method: 'macOS ps RSS (KB→MB); desktopRssMb = main+renderer+gpu+utility+plugin+api; excludes Cursor; GPU IOSurface / phys_footprint not included',
    repo: repoMarker,
    snapshots: existing,
  }, null, 2)}\n`)
}

async function sleep(ms) {
  await new Promise((resolveSleep) => setTimeout(resolveSleep, ms))
}

async function main() {
  const options = parseArgs(process.argv)
  if (options.help) {
    console.log(`Usage:
  node scripts/bench-desktop-memory.mjs [--label NAME] [--watch SEC] [--count N]
                                        [--out PATH] [--include-dev-tools] [--json]

Samples MediaChips Electron helpers + API (and optional vite/nodemon) via ps RSS.`)
    process.exit(0)
  }
  if (process.platform !== 'darwin') {
    console.error('RSS sampling is implemented for macOS (darwin) only.')
    process.exit(1)
  }

  const snapshots = []
  const runs = Math.max(1, options.watchSec > 0 ? options.count : 1)
  for (let i = 0; i < runs; i++) {
    const snapshot = takeSnapshot(options)
    snapshots.push(snapshot)
    if (options.json) {
      console.log(JSON.stringify(snapshot, null, 2))
    } else {
      if (i > 0) console.log('')
      console.log(formatSnapshotTable(snapshot))
      if (!snapshot.processCount) {
        console.log('\nNo MediaChips processes found. Start `npm run electron` or the API server, then retry.')
      }
    }
    if (options.out) appendSnapshotFile(resolve(options.out), snapshot)
    if (i + 1 < runs) await sleep(options.watchSec * 1000)
  }

  if (snapshots.length > 1 && !options.json) {
    const values = snapshots.map((s) => s.desktopRssMb)
    const min = Math.min(...values)
    const max = Math.max(...values)
    console.log(`\nwatch summary desktopRssMb: min=${min} max=${max} last=${values[values.length - 1]} (${snapshots.length} samples)`)
  }
}

const isDirectRun = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)
if (isDirectRun) {
  main().catch((err) => {
    console.error(err?.stack || err)
    process.exit(1)
  })
}
