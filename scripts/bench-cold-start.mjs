#!/usr/bin/env node
/**
 * Cold-start phase timeline for Electron → API → renderer.
 *
 *   node scripts/bench-cold-start.mjs --runs 3
 *   node scripts/bench-cold-start.mjs --parse /tmp/cold-start.log
 *
 * Requires a prepared backend build (scripts/compile.mjs backend/main/electron)
 * and, for Vite UI, a running `npm run dev` (or pass --no-vite to load packaged renderer).
 *
 * Captures `[startup] … (+Nms)` lines on one shared clock. Does not claim packaged-asar
 * timings when run against `npx electron .` + Vite.
 */
import {spawn, spawnSync} from 'node:child_process'
import {createConnection} from 'node:net'
import {mkdirSync, readFileSync, writeFileSync, existsSync} from 'node:fs'
import {dirname, join} from 'node:path'
import {fileURLToPath} from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const args = process.argv.slice(2)
const opt = (name, fallback) => {
  const index = args.indexOf(`--${name}`)
  return index >= 0 ? args[index + 1] : fallback
}
const has = (name) => args.includes(`--${name}`)
const runs = Number(opt('runs', '3'))
const outDir = opt('out', join(root, 'docs'))
const vitePort = Number(opt('vite-port', process.env.VITE_DEV_SERVER_PORT || '3000'))
const readyPhase = opt('ready-phase', 'isAppReady')
const timeoutMs = Number(opt('timeout-ms', '120000'))
const parseOnlyPath = opt('parse', '')
const useVite = !has('no-vite')

const STARTUP_RE = /^\[startup\] (.+?) \(\+(\d+)ms(?:, wait (\d+)ms)?\)$/

function parseStartupLines(text) {
  const marks = []
  for (const line of text.split(/\r?\n/)) {
    const trimmed = line.trim()
    const match = STARTUP_RE.exec(trimmed)
    if (!match) continue
    marks.push({
      phase: match[1],
      offsetMs: Number(match[2]),
      waitMs: match[3] != null ? Number(match[3]) : null,
      raw: trimmed,
    })
  }
  return marks
}

/** Strip "(123ms…)" suffixes so get-file/full-api marks aggregate across runs. */
function normalizePhaseName(phase) {
  return phase.replace(/\s*\(\d+ms[^)]*\)\s*$/u, '').trim()
}

function summarizeMarks(marks) {
  const byPhase = new Map()
  for (const mark of marks) {
    const phase = normalizePhaseName(mark.phase)
    const normalized = {...mark, phase}
    if (!byPhase.has(phase)) byPhase.set(phase, normalized)
  }
  return [...byPhase.values()].sort((a, b) => a.offsetMs - b.offsetMs)
}

function median(values) {
  if (!values.length) return null
  const sorted = [...values].sort((a, b) => a - b)
  const mid = Math.floor(sorted.length / 2)
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2
}

function waitForPort(port, timeout = 5000) {
  return new Promise((resolve, reject) => {
    const startedAt = Date.now()
    const tryConnect = () => {
      const socket = createConnection({port, host: '127.0.0.1'})
      socket.once('connect', () => {
        socket.end()
        resolve()
      })
      socket.once('error', () => {
        socket.destroy()
        if (Date.now() - startedAt > timeout) {
          reject(new Error(`Nothing listening on 127.0.0.1:${port}`))
          return
        }
        setTimeout(tryConnect, 150)
      })
    }
    tryConnect()
  })
}

function ensureCompiled() {
  const backend = join(root, '.backend-build', 'app', 'server.js')
  const mainJs = join(root, 'main.js')
  if (!existsSync(backend) || !existsSync(mainJs)) {
    console.log('[bench-cold-start] compiling backend/main/electron…')
    const result = spawnSync('node', ['scripts/compile.mjs', '--parallel', 'backend', 'main', 'electron'], {
      cwd: root,
      stdio: 'inherit',
    })
    if (result.status !== 0) process.exit(result.status ?? 1)
  }
  // API child runs under Electron's Node ABI; unit tests may have rebuilt SQLite for system Node.
  console.log('[bench-cold-start] ensuring Electron native modules…')
  const native = spawnSync(process.execPath, ['scripts/ensure-electron-native.mjs'], {
    cwd: root,
    stdio: 'inherit',
  })
  if (native.status !== 0) process.exit(native.status ?? 1)
}

function runOnce(runIndex) {
  return new Promise(async (resolve, reject) => {
    const chunks = []
    let settled = false
    let child = null
    let timer = null

    const finish = (error) => {
      if (settled) return
      settled = true
      if (timer) clearTimeout(timer)
      if (child && child.exitCode == null && !child.killed) {
        try {
          child.kill('SIGTERM')
        } catch {
          // ignore
        }
      }
      if (error) reject(error)
      else {
        const text = chunks.join('')
        resolve({
          run: runIndex,
          text,
          marks: summarizeMarks(parseStartupLines(text)),
        })
      }
    }

    try {
      if (useVite) await waitForPort(vitePort, 5000)
    } catch (error) {
      finish(new Error(
        `Vite UI is required on port ${vitePort} (${error.message}). Start \`npm run dev\` or pass --no-vite.`,
      ))
      return
    }

    const env = {
      ...process.env,
      NODE_ENV: useVite ? 'development' : (process.env.NODE_ENV || 'production'),
      MEDIA_CHIPS_DEV_LAUNCHER: '1',
      MEDIA_CHIPS_DISABLE_UPDATER: '1',
    }
    if (useVite) {
      env.MEDIA_CHIPS_VITE_DEV = '1'
      env.VITE_DEV_SERVER_PORT = String(vitePort)
    }

    child = spawn('npx', ['electron', '.'], {
      cwd: root,
      env,
      stdio: ['ignore', 'pipe', 'pipe'],
      shell: true,
    })

    const onData = (buf) => {
      const text = buf.toString('utf8')
      chunks.push(text)
      process.stdout.write(text)
      if (text.includes(`[startup] ${readyPhase} (`)) {
        // Give trailing marks a moment to flush.
        setTimeout(() => finish(), 400)
      }
    }
    child.stdout.on('data', onData)
    child.stderr.on('data', onData)
    child.on('error', (error) => finish(error))
    child.on('exit', () => finish())

    timer = setTimeout(() => {
      finish(new Error(`Timed out after ${timeoutMs}ms waiting for [startup] ${readyPhase}`))
    }, timeoutMs)
  })
}

function buildReport(results) {
  const phaseNames = []
  const seen = new Set()
  for (const result of results) {
    for (const mark of result.marks) {
      if (seen.has(mark.phase)) continue
      seen.add(mark.phase)
      phaseNames.push(mark.phase)
    }
  }

  const phases = phaseNames.map((phase) => {
    const offsets = results
      .map((result) => result.marks.find((mark) => mark.phase === phase)?.offsetMs)
      .filter((value) => typeof value === 'number')
    return {
      phase,
      samplesMs: offsets,
      medianMs: median(offsets),
      minMs: offsets.length ? Math.min(...offsets) : null,
      maxMs: offsets.length ? Math.max(...offsets) : null,
    }
  })

  return {
    measuredAt: new Date().toISOString(),
    readyPhase,
    useVite,
    vitePort: useVite ? vitePort : null,
    runs: results.length,
    phases,
    runsDetail: results.map((result) => ({
      run: result.run,
      marks: result.marks,
    })),
  }
}

mkdirSync(outDir, {recursive: true})

if (parseOnlyPath) {
  const text = readFileSync(parseOnlyPath, 'utf8')
  const report = buildReport([{run: 1, text, marks: summarizeMarks(parseStartupLines(text))}])
  const outPath = join(outDir, 'cold-start-benchmark.json')
  writeFileSync(outPath, `${JSON.stringify(report, null, 2)}\n`)
  console.log(`[bench-cold-start] wrote ${outPath}`)
  process.exit(0)
}

ensureCompiled()
const results = []
for (let run = 1; run <= runs; run++) {
  console.log(`\n[bench-cold-start] run ${run}/${runs}`)
  results.push(await runOnce(run))
}

const report = buildReport(results)
const outPath = join(outDir, 'cold-start-benchmark.json')
writeFileSync(outPath, `${JSON.stringify(report, null, 2)}\n`)
console.log(`\n[bench-cold-start] medians:`)
for (const phase of report.phases) {
  if (phase.medianMs == null) continue
  console.log(`  ${phase.phase}: ${phase.medianMs}ms`)
}
console.log(`[bench-cold-start] wrote ${outPath}`)
