#!/usr/bin/env node
import {spawn, spawnSync} from 'child_process'
import {createConnection} from 'net'
import {dirname, join} from 'path'
import {fileURLToPath} from 'url'
import chokidar from 'chokidar'
import {ensurePreferredNodeOrExit} from './resolve-node.mjs'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
ensurePreferredNodeOrExit(root)

// `--win-ui` previews the Windows window chrome on macOS/Linux: frameless window (no traffic
// lights) with the custom SystemBar, the same as main.ts does for MEDIA_CHIPS_WIN_UI=1.
if (process.argv.includes('--win-ui')) {
  process.env.MEDIA_CHIPS_WIN_UI = '1'
  console.log('[electron-dev] Windows UI preview: MEDIA_CHIPS_WIN_UI=1')
}
// `--linux-ui` previews the Linux window chrome on macOS/Windows: OS-framed window and a Linux
// user agent, so the renderer takes its Linux branches (see electron/linuxUiPreview.ts).
if (process.argv.includes('--linux-ui')) {
  process.env.MEDIA_CHIPS_LINUX_UI = '1'
  console.log('[electron-dev] Linux UI preview: MEDIA_CHIPS_LINUX_UI=1')
}

const vitePort = Number(process.env.VITE_DEV_SERVER_PORT || 3000)
/** Exit code electron/windowChromeIpc.ts uses to ask for a relaunch (keep in sync with it). */
const DEV_RELAUNCH_EXIT_CODE = 75
const watchPaths = [
  'main.ts',
  'electron/**/*.ts',
  'app/**/*.ts',
  'api/**/*.ts',
  'shared/**/*.ts',
]

let viteProc = null
let electronProc = null
let rebuildTimer = null
let rebuildInFlight = false
let restartPending = false
let shuttingDown = false
const pendingChanges = new Set()

function runSync(command, args) {
  const result = spawnSync(command, args, {
    cwd: root,
    stdio: 'inherit',
    shell: true,
  })

  if (result.status !== 0) {
    process.exit(result.status ?? 1)
  }
}

function waitForPort(port, timeoutMs = 60000) {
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
        if (Date.now() - startedAt > timeoutMs) {
          reject(new Error(`Vite dev server did not start on port ${port}`))
          return
        }
        setTimeout(tryConnect, 200)
      })
    }

    tryConnect()
  })
}

function killProcess(proc, signal = 'SIGTERM') {
  if (!proc || proc.killed || proc.exitCode != null) return
  proc.kill(signal)
}

function startVite() {
  viteProc = spawn('npm', ['run', 'dev'], {
    cwd: root,
    stdio: 'inherit',
    shell: true,
    env: {
      ...process.env,
      VITE_DEV_SERVER_PORT: String(vitePort),
    },
  })
}

function startElectron() {
  killProcess(electronProc)
  const electronArgs = ['.']
  // Optional CDP for reproducible desktop memory scrolls (scripts/bench-desktop-scroll-memory.mjs).
  const cdpPort = Number(process.env.MEDIA_CHIPS_CDP_PORT || 0)
  if (Number.isFinite(cdpPort) && cdpPort > 0) {
    electronArgs.push(`--remote-debugging-port=${cdpPort}`)
    console.log(`[electron-dev] CDP enabled on port ${cdpPort}`)
  }
  electronProc = spawn('npx', ['electron', ...electronArgs], {
    cwd: root,
    stdio: 'inherit',
    shell: true,
    env: {
      ...process.env,
      NODE_ENV: 'development',
      MEDIA_CHIPS_VITE_DEV: '1',
      MEDIA_CHIPS_DEV_LAUNCHER: '1',
      VITE_DEV_SERVER_PORT: String(vitePort),
    },
  })

  electronProc.on('exit', (code, signal) => {
    electronProc = null
    if (shuttingDown || restartPending) return
    // The app asked to be relaunched (electron/windowChromeIpc.ts): start it again, keep Vite.
    if (code === DEV_RELAUNCH_EXIT_CODE) {
      console.log('[electron-dev] relaunch requested by the app, restarting electron...')
      startElectron()
      return
    }
    if (signal === 'SIGTERM' || signal === 'SIGINT') return
    cleanup(code ?? 0)
  })
}

function classifyChange(filePath) {
  if (filePath === 'main.ts') return 'main'
  if (filePath.startsWith('electron/')) return 'electron'
  if (
    filePath.startsWith('shared/')
    || filePath.startsWith('app/')
    || filePath.startsWith('api/')
  ) {
    return 'backend'
  }
  return null
}

function resolveIncrementalBuildScripts(changedPaths) {
  const groups = new Set()

  for (const filePath of changedPaths) {
    const group = classifyChange(filePath)
    if (group) groups.add(group)
  }

  const sequential = []
  const parallel = []

  // Unified backend emit — no source-tree copy-back in electron-dev.
  if (groups.has('backend')) sequential.push('backend')
  if (groups.has('main')) parallel.push('main')
  if (groups.has('electron')) parallel.push('electron')

  return {sequential, parallel}
}

function runCompileTarget(target) {
  runSync('node', ['scripts/compile.mjs', target])
}

function runCompileParallel(targets) {
  if (!targets.length) return

  if (targets.length === 1) {
    runCompileTarget(targets[0])
    return
  }

  runSync('node', ['scripts/compile.mjs', '--parallel', ...targets])
}

async function rebuildBackend(changedPaths = []) {
  if (rebuildInFlight) return
  rebuildInFlight = true
  restartPending = true

  try {
    const {sequential, parallel} = changedPaths.length
      ? resolveIncrementalBuildScripts(changedPaths)
      : {
        sequential: ['backend'],
        parallel: ['electron', 'main'],
      }

    const label = changedPaths.length
      ? changedPaths.join(', ')
      : 'full backend'

    console.log(`\n[electron-dev] rebuilding (${label})...`)
    killProcess(electronProc)
    await new Promise((resolve) => setTimeout(resolve, 300))

    for (const target of sequential) {
      runCompileTarget(target)
    }
    runCompileParallel(parallel)

    if (!shuttingDown) {
      console.log('[electron-dev] restarting electron...')
      restartPending = false
      startElectron()
    }
  } finally {
    rebuildInFlight = false
    restartPending = false
  }
}

function scheduleBackendRebuild(filePath) {
  if (shuttingDown) return
  pendingChanges.add(filePath)
  clearTimeout(rebuildTimer)
  rebuildTimer = setTimeout(() => {
    const changes = [...pendingChanges]
    pendingChanges.clear()
    rebuildBackend(changes).catch((error) => {
      console.error('[electron-dev] rebuild failed:', error)
    })
  }, 1000)
}

function startBackendWatcher() {
  const watcher = chokidar.watch(watchPaths, {
    cwd: root,
    ignoreInitial: true,
  })

  watcher.on('all', (event, filePath) => {
    if (!filePath || shuttingDown) return
    console.log(`[electron-dev] ${event} ${filePath}`)
    scheduleBackendRebuild(filePath)
  })

  return watcher
}

function cleanup(code = 0) {
  if (shuttingDown) return
  shuttingDown = true

  clearTimeout(rebuildTimer)
  killProcess(electronProc)
  killProcess(viteProc)

  setTimeout(() => process.exit(code), 100)
}

async function main() {
  console.log('[electron-dev] initial backend build (no copy-back)...')
  // backend → .backend-build only; electron/main still copy into place for the entrypoints.
  runSync('node', ['scripts/compile.mjs', 'backend'])
  runSync('node', ['scripts/compile.mjs', '--parallel', 'electron', 'main'])
  runSync('node', ['scripts/ensure-electron-native.mjs'])
  runSync('node', ['scripts/ensure-mpv-addon.mjs'])

  console.log(`[electron-dev] starting Vite on port ${vitePort}...`)
  startVite()
  await waitForPort(vitePort)

  startElectron()
  startBackendWatcher()

  process.on('SIGINT', () => cleanup(0))
  process.on('SIGTERM', () => cleanup(0))
}

main().catch((error) => {
  console.error('[electron-dev] failed:', error)
  cleanup(1)
})
