#!/usr/bin/env node
// Dev orchestration for the Tauri shell.
//
// The shell itself spawns and supervises the Rust backend (src-tauri/src/backend.rs
// -> target/debug/mc-backend.exe, host mode, port from config.json / 12321), so
// this script only builds that executable and starts the Vite dev server
// (port 3000). Tauri runs this as its `beforeDevCommand`, polls the dev URL
// (http://localhost:3000) and opens the window; the window navigates to Vite once
// the backend answers /api/ping. Vite proxies /api -> http://localhost:12321.
import {spawn} from 'child_process'
import {createConnection} from 'net'
import {dirname, join} from 'path'
import {fileURLToPath} from 'url'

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

  console.log(`[tauri-dev] starting Vite dev server (port ${vitePort})...`)
  viteProc = spawnProc('npm', ['run', 'dev'], {VITE_DEV_SERVER_PORT: String(vitePort)})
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
