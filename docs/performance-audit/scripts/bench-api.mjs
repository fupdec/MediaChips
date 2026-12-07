#!/usr/bin/env node
/**
 * HTTP API latency / RPS harness (Node or Rust backend).
 *
 *   node docs/performance-audit/scripts/bench-api.mjs \
 *     --base http://127.0.0.1:12421 --label node --out docs/performance-audit/raw/node-10k.json
 */
import fs from 'node:fs'
import path from 'node:path'
import { performance } from 'node:perf_hooks'
import { fileURLToPath } from 'node:url'

const DEFAULT_WARMUP = 20
const DEFAULT_REPS = 200

function parseArgs(argv) {
  const args = {
    base: 'http://127.0.0.1:12421',
    label: 'backend',
    out: '',
    warmup: DEFAULT_WARMUP,
    reps: DEFAULT_REPS,
    concurrency: 1,
    mediaTypeId: 1,
  }
  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i]
    if (a === '--base' && argv[i + 1]) args.base = argv[++i].replace(/\/$/, '')
    else if (a === '--label' && argv[i + 1]) args.label = argv[++i]
    else if (a === '--out' && argv[i + 1]) args.out = path.resolve(argv[++i])
    else if (a === '--warmup' && argv[i + 1]) args.warmup = Number(argv[++i])
    else if (a === '--reps' && argv[i + 1]) args.reps = Number(argv[++i])
    else if (a === '--concurrency' && argv[i + 1]) args.concurrency = Number(argv[++i])
    else if (a === '--media-type-id' && argv[i + 1]) args.mediaTypeId = Number(argv[++i])
  }
  return args
}

function percentile(sorted, p) {
  if (!sorted.length) return null
  const idx = Math.ceil((p / 100) * sorted.length) - 1
  return sorted[Math.max(0, Math.min(sorted.length - 1, idx))]
}

async function timedFetch(url, init) {
  const t0 = performance.now()
  const res = await fetch(url, init)
  const body = await res.arrayBuffer()
  const ms = performance.now() - t0
  return { status: res.status, ms, bytes: body.byteLength }
}

async function runSequential(url, init, warmup, reps) {
  for (let i = 0; i < warmup; i += 1) await timedFetch(url, init)
  const samples = []
  for (let i = 0; i < reps; i += 1) {
    const r = await timedFetch(url, init)
    samples.push(r.ms)
  }
  return samples
}

async function runConcurrent(url, init, warmup, reps, concurrency) {
  for (let i = 0; i < warmup; i += 1) await timedFetch(url, init)
  const samples = []
  let next = 0
  async function worker() {
    while (next < reps) {
      const i = next
      next += 1
      const r = await timedFetch(url, init)
      samples[i] = r.ms
    }
  }
  const workers = Array.from({ length: concurrency }, () => worker())
  await Promise.all(workers)
  return samples.filter(n => typeof n === 'number')
}

function summarize(samples) {
  const sorted = [...samples].sort((a, b) => a - b)
  const sum = sorted.reduce((a, b) => a + b, 0)
  return {
    count: sorted.length,
    p50: percentile(sorted, 50),
    p95: percentile(sorted, 95),
    p99: percentile(sorted, 99),
    mean: sorted.length ? sum / sorted.length : null,
    min: sorted[0] ?? null,
    max: sorted[sorted.length - 1] ?? null,
  }
}

const MEDIA_ITEMS_BODY = (mediaTypeId) => JSON.stringify({
  mediaTypeId,
  page: 1,
  limit: 60,
  sortBy: 'createdAt',
  sortDirection: 'desc',
  filters: [],
})

export async function benchApi(args) {
  const scenarios = [
    {
      id: 'ping',
      method: 'GET',
      path: '/api/ping',
    },
    {
      id: 'media-stats',
      method: 'GET',
      path: '/api/Media/get-stats',
    },
    {
      id: 'media-items-page1',
      method: 'POST',
      path: '/api/Media/items',
      body: MEDIA_ITEMS_BODY(args.mediaTypeId),
      headers: { 'content-type': 'application/json' },
    },
    {
      id: 'tag-count',
      method: 'GET',
      path: '/api/Tag/count',
    },
  ]

  const concurrencyLevels = args.concurrency > 1
    ? [args.concurrency]
    : [1, 4, 16]

  const results = {
    label: args.label,
    base: args.base,
    at: new Date().toISOString(),
    warmup: args.warmup,
    reps: args.reps,
    scenarios: {},
  }

  for (const sc of scenarios) {
    results.scenarios[sc.id] = {}
    const url = `${args.base}${sc.path}`
    const init = {
      method: sc.method,
      headers: sc.headers,
      body: sc.body,
    }
    for (const c of concurrencyLevels) {
      const samples = c === 1
        ? await runSequential(url, init, args.warmup, args.reps)
        : await runConcurrent(url, init, args.warmup, args.reps, c)
      const stats = summarize(samples)
      const durationSec = samples.reduce((a, b) => a + b, 0) / 1000
      results.scenarios[sc.id][`c${c}`] = {
        ...stats,
        rps: durationSec > 0 ? samples.length / (Math.max(...samples) / 1000) : null,
        rpsMean: stats.mean ? 1000 / stats.mean : null,
      }
    }
  }

  if (args.out) {
    fs.mkdirSync(path.dirname(args.out), { recursive: true })
    fs.writeFileSync(args.out, `${JSON.stringify(results, null, 2)}\n`)
  }
  return results
}

if (import.meta.url === `file://${process.argv[1]}` || process.argv[1]?.endsWith('bench-api.mjs')) {
  benchApi(parseArgs(process.argv.slice(2))).then((r) => {
    console.log(JSON.stringify(r, null, 2))
  }).catch((err) => {
    console.error(err)
    process.exit(1)
  })
}