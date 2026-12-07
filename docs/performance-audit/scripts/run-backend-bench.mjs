#!/usr/bin/env node
/**
 * Start Node + Rust backends on isolated profiles, run bench-api, capture RSS, stop.
 */
import { spawn } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { setupAuditProfile } from './setup-audit-profile.mjs'
import { benchApi } from './bench-api.mjs'
import { sampleProcessMemory } from './bench-process.mjs'

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '../../..')
const rustBin = process.env.MC_RUST_BACKEND_BIN
  || path.resolve(root, '../mediaChips-audit-rust/target/release/mc-backend')

function waitForHttp(url, timeoutMs = 120_000) {
  const started = Date.now()
  return new Promise((resolve, reject) => {
    const tick = async () => {
      try {
        const res = await fetch(url)
        if (res.ok) return resolve()
      } catch {
        // retry
      }
      if (Date.now() - started > timeoutMs) {
        reject(new Error(`Timeout waiting for ${url}`))
        return
      }
      setTimeout(tick, 500)
    }
    tick()
  })
}

function spawnLogged(cmd, args, env, logPath) {
  const child = spawn(cmd, args, {
    env: { ...process.env, ...env },
    stdio: ['ignore', 'pipe', 'pipe'],
  })
  const log = fs.createWriteStream(logPath)
  child.stdout.pipe(log)
  child.stderr.pipe(log)
  return child
}

async function main() {
  const fixture = process.argv[2] || '/tmp/mc-audit/media-10000.sqlite'
  const countLabel = path.basename(fixture).replace('media-', '').replace('.sqlite', '')
  const nodeProfile = `/tmp/mc-audit-node-${countLabel}`
  const rustProfile = `/tmp/mc-audit-rust-${countLabel}`
  const nodePort = 12521
  const rustPort = 12522

  setupAuditProfile({ profile: nodeProfile, fixture, libId: 'benchlib', port: nodePort })
  setupAuditProfile({ profile: rustProfile, fixture, libId: 'benchlib', port: rustPort })

  const nodeLog = `/tmp/mc-bench-node-${countLabel}.log`
  const rustLog = `/tmp/mc-bench-rust-${countLabel}.log`

  const nodeChild = spawnLogged(
    'node',
    [path.join(root, '.backend-build/app/server.js')],
    {
      MEDIA_CHIPS_DATA_DIR: nodeProfile,
      MEDIA_CHIPS_SLOW_REQUEST_MS: '0',
    },
    nodeLog,
  )

  const rustChild = spawnLogged(rustBin, [], {
    MEDIA_CHIPS_DATA_DIR: rustProfile,
    MEDIA_CHIPS_DESKTOP: '1',
    MC_BACKEND_PORT: String(rustPort),
  }, rustLog)

  const cleanup = () => {
    nodeChild.kill('SIGTERM')
    rustChild.kill('SIGTERM')
  }
  process.on('SIGINT', cleanup)
  process.on('exit', cleanup)

  await waitForHttp(`http://127.0.0.1:${nodePort}/api/health`)
  await waitForHttp(`http://127.0.0.1:${rustPort}/api/health`)

  await waitForHttp(`http://127.0.0.1:${nodePort}/api/ping`)
  await waitForHttp(`http://127.0.0.1:${rustPort}/api/ping`)

  const rawDir = path.join(root, 'docs/performance-audit/raw')
  fs.mkdirSync(rawDir, { recursive: true })

  const nodeMem = sampleProcessMemory(nodeChild.pid)
  const rustMem = sampleProcessMemory(rustChild.pid)

  const nodeBench = await benchApi({
    base: `http://127.0.0.1:${nodePort}`,
    label: `node-${countLabel}`,
    out: path.join(rawDir, `node-${countLabel}.json`),
    warmup: 20,
    reps: 120,
    concurrency: 1,
    mediaTypeId: 1,
  })

  const rustBench = await benchApi({
    base: `http://127.0.0.1:${rustPort}`,
    label: `rust-${countLabel}`,
    out: path.join(rawDir, `rust-${countLabel}.json`),
    warmup: 20,
    reps: 120,
    concurrency: 1,
    mediaTypeId: 1,
  })

  const summary = {
    fixture,
    at: new Date().toISOString(),
    node: { memory: nodeMem, bench: nodeBench },
    rust: { memory: rustMem, bench: rustBench },
    masterSha: process.env.MC_AUDIT_MASTER_SHA || 'd146a999d9e7c78e22adcc0fc49f1c4fc07853db',
    rustSha: process.env.MC_AUDIT_RUST_SHA || 'f93051bcd13636f44fc028433ccc586f3579037e',
  }
  const outPath = path.join(rawDir, `summary-${countLabel}.json`)
  fs.writeFileSync(outPath, `${JSON.stringify(summary, null, 2)}\n`)
  console.log(JSON.stringify({ outPath, nodeMem, rustMem }, null, 2))
  cleanup()
}

main().catch((err) => {
  console.error(err)
  process.exit(1)
})