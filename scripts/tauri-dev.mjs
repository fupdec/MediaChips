#!/usr/bin/env node
// Dev orchestration for the Tauri shell.
//
// The shell itself spawns and supervises the Rust backend (src-tauri/src/backend.rs
// -> target/debug/mc-backend.exe, host mode, port from config.json / 12321), so
// this script only builds that executable and starts the Vite dev server
// (port 3000). Tauri runs this as its `beforeDevCommand`, polls the dev URL
// (http://localhost:3000) and opens the window; the window navigates to Vite once
// the backend answers /api/ping. Vite proxies /api -> the Rust profile port
// (~/Library/Application Support/MediaChipsRust/config.json on macOS).
import {spawn} from 'child_process'
import {readFileSync} from 'fs'
import {homedir} from 'os'
import {createConnection} from 'net'
import {dirname, join} from 'path'
import {fileURLToPath} from 'url'

const DEFAULT_API_PORT = 12321
const RUST_DATA_DIR_NAME = 'MediaChipsRust'

/** Same layout as `backend::resolve_data_dir` — read the port mc-backend will use. */
function rustProfileDir() {
  const fromEnv = process.env.MEDIA_CHIPS_DATA_DIR?.trim()
  if (fromEnv) return fromEnv
  if (process.platform === 'win32') {
    const appData = process.env.APPDATA || join(homedir(), 'AppData', 'Roaming')
    return join(appData, RUST_DATA_DIR_NAME)
  }
  if (process.platform === 'darwin') {
    return join(homedir(), 'Library', 'Application Support', RUST_DATA_DIR_NAME)
  }
  const xdg = process.env.XDG_CONFIG_HOME || join(homedir(), '.config')
  return join(xdg, RUST_DATA_DIR_NAME)
}

function readRustListenPort() {
  try {
    const raw = readFileSync(join(rustProfileDir(), 'config.json'), 'utf8')
    const port = Number(JSON.parse(raw)?.port)
    if (Number.isInteger(port) && port >= 1 && port <= 65535) return port
  } catch {
    // no profile yet — backend falls back to the fixed port
  }
  return DEFAULT_API_PORT
}

function resolveMcApiTarget() {
  if (process.env.MC_API_TARGET?.trim()) return process.env.MC_API_TARGET.trim()
  const port = readRustListenPort()
  return `http://localhost:${port}`
}

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const vitePort = Number(process.env.VITE_DEV_SERVER_PORT || 3000)

let backendProc = null
let viteProc = null
let shuttingDown = false

function spawnProc(command, args, extraEnv = {}) {
  return spawn(command, args, {
    cwd: root,
    stdio: 'inherit',
    shell: true,
    env: {...process.env, ...extraEnv},
  })
}

function killProcess(proc, signal = 'SIGTERM') {
  if (!proc || proc.killed || proc.exitCode != null) return
  proc.kill(signal)
}

function waitForPort(port, timeoutMs = 120000) {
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
          reject(new Error(`Port ${port} did not come up within ${timeoutMs}ms`))
          return
        }
        setTimeout(tryConnect, 250)
      })
    }
    tryConnect()
  })
}

function cleanup(code = 0) {
  if (shuttingDown) return
  shuttingDown = true
  killProcess(viteProc)
  killProcess(backendProc)
  setTimeout(() => process.exit(code), 150)
}

async function main() {
  console.log('[tauri-dev] building Rust backend (cargo build -p mc-backend)...')
  const buildCode = await new Promise((resolve) => {
    backendProc = spawnProc('cargo', ['build', '-p', 'mc-backend'])
    backendProc.on('exit', (code) => {
      backendProc = null
      resolve(code ?? 1)
    })
  })
  if (buildCode !== 0) {
    console.error(`[tauri-dev] backend build failed (code ${buildCode})`)
    cleanup(buildCode)
    return
  }

  const mcApiTarget = resolveMcApiTarget()
  console.log(`[tauri-dev] starting Vite dev server (port ${vitePort}, API -> ${mcApiTarget})...`)
  viteProc = spawnProc('npm', ['run', 'dev'], {
    VITE_DEV_SERVER_PORT: String(vitePort),
    MC_API_TARGET: mcApiTarget,
  })
  viteProc.on('exit', (code) => {
    viteProc = null
    if (!shuttingDown) {
      console.error(`[tauri-dev] vite exited (code ${code})`)
      cleanup(code ?? 1)
    }
  })

  await waitForPort(vitePort)
  console.log(`[tauri-dev] Vite is up on ${vitePort}; Tauri will open the window.`)
  // Stay alive so Tauri keeps both servers running for the session.
}

process.on('SIGINT', () => cleanup(0))
process.on('SIGTERM', () => cleanup(0))

main().catch((error) => {
  console.error('[tauri-dev] failed:', error)
  cleanup(1)
})
