/** Synthetic temporary previews and in-memory SQLite only. No models, user library or media files. */
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {createRequire} from 'node:module'
import {fileURLToPath} from 'node:url'
import {performance} from 'node:perf_hooks'
import {createHash} from 'node:crypto'
import assert from 'node:assert/strict'
import ts from 'typescript'

const require = createRequire(import.meta.url)
const Database = require('better-sqlite3')
const root = fileURLToPath(new URL('../', import.meta.url))
const args = process.argv.slice(2)
const opt = (name, fallback) => args.includes(`--${name}`) ? args[args.indexOf(`--${name}`) + 1] : fallback
const runs = Number(opt('runs', '5'))
const counts = opt('counts', '10000,50000').split(',').map(Number)
assert.ok(Number.isInteger(runs) && runs > 0 && runs <= 10)
assert.ok(counts.every(n => Number.isInteger(n) && n >= 100 && n <= 100000))
const cache = new Map()
function load(file, text = fs.readFileSync(path.join(root, file), 'utf8')) {
  if (cache.has(file)) return cache.get(file)
  const exports = {}
  cache.set(file, exports)
  const code = ts.transpileModule(text, {compilerOptions: {module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, esModuleInterop: true}}).outputText
  new Function('exports', 'require', code)(exports, id => id.startsWith('.')
    ? load(path.join(path.dirname(file), id) + '.ts') : require(id))
  return exports
}
const frozen = fs.readFileSync(path.join(root, 'api/services/testFixtures/clipBackfillCounts.baseline.txt'), 'utf8')
const baseline = load('api/services/baseline.ts', frozen).computeClipEmbeddingBackfillStatus
const {createClipBackfillCounter} = load('api/services/clipBackfillCounts.ts')
const model = 'benchmark-model'
const median = values => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)]
const results = []
for (const count of counts) {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-clip-status-bench-'))
  const connections = []
  try {
    for (const directory of ['videos/grids', 'videos/thumbs', 'images/thumbs']) fs.mkdirSync(path.join(folder, 'media', directory), {recursive: true})
    const filename = (directory, id) => path.join(folder, 'media', directory, `${id}.jpg`)
    for (let id = 1; id <= count; id++) {
      fs.writeFileSync(filename(id % 2 ? 'videos/thumbs' : 'images/thumbs', id), '')
      if (id % 4 === 1) fs.writeFileSync(filename('videos/grids', id), '')
    }
    const dbs = {}
    for (const variant of ['before', 'after']) {
      const sqlite = new Database(':memory:')
      connections.push(sqlite)
      sqlite.exec(`CREATE TABLE mediaTypes(id INTEGER PRIMARY KEY,type TEXT); INSERT INTO mediaTypes VALUES(1,'video'),(2,'image');
        CREATE TABLE media(id INTEGER PRIMARY KEY,path TEXT UNIQUE,name TEXT,mediaTypeId INTEGER);
        CREATE TABLE mediaClipEmbeddings(mediaId INTEGER PRIMARY KEY,embedding BLOB,dims INTEGER,model TEXT,updatedAt TEXT);`)
      const insert = sqlite.prepare("INSERT INTO media VALUES(?,?,'media',?)")
      const vector = sqlite.prepare("INSERT INTO mediaClipEmbeddings VALUES(?,zeroblob(?),3,?,'now')")
      sqlite.transaction(() => {
        for (let id = 1; id <= count; id++) {
          insert.run(id, `/${id}`, id % 2 ? 1 : 2)
          if (id % 3) vector.run(id, (id % 4 === 1 ? 9 : 1) * 12, model)
        }
      })()
      dbs[variant] = {sqlite, path: folder}
    }
    const update = (db, id, vectors) => db.sqlite.prepare(`INSERT INTO mediaClipEmbeddings VALUES(?,zeroblob(?),3,?,'now')
      ON CONFLICT(mediaId) DO UPDATE SET embedding=excluded.embedding`).run(id, vectors * 12, model)
    let counter = createClipBackfillCounter()
    const status = variant => variant === 'before' ? baseline(dbs.before, model) : counter.get(dbs.after, model)
    for (const scenario of ['cold', 'one-embedding', '100-embeddings', 'preview-grid']) {
      assert.deepEqual(await status('after'), await status('before'))
      if (scenario === 'preview-grid') {
        for (const db of Object.values(dbs)) update(db, 3, 1)
        await status('after')
      }
      const samples = {before: [], after: []}
      for (let run = 0; run <= runs; run++) {
        if (scenario === 'preview-grid') {
          const file = filename('videos/grids', 3)
          if (run % 2) fs.rmSync(file, {force: true})
          else fs.writeFileSync(file, '')
        }
        const outputs = {}
        for (const variant of run % 2 ? ['after', 'before'] : ['before', 'after']) {
          if (scenario === 'cold' && variant === 'after') counter = createClipBackfillCounter()
          const start = performance.now()
          if (scenario === 'one-embedding') update(dbs[variant], 1, run % 2 ? 9 : 0)
          if (scenario === '100-embeddings') dbs[variant].sqlite.transaction(() => {
            for (let id = 1; id <= 100; id++) update(dbs[variant], id, run % 2 ? 9 : 0)
          })()
          outputs[variant] = await status(variant)
          const elapsed = performance.now() - start
          if (run) samples[variant].push(elapsed)
        }
        assert.deepEqual(outputs.after, outputs.before)
      }
      results.push({count, scenario, beforeMedianMs: median(samples.before), afterMedianMs: median(samples.after), samples})
      console.log(JSON.stringify(results.at(-1)))
    }
    // Separate instrumentation avoids including spy overhead in the timed results.
    const io = {before: {directoryListings: 0, mediaRowsRead: 0}, after: {directoryListings: 0, mediaRowsRead: 0}}
    const originalReaddir = fs.promises.readdir
    let observed = 'before'
    fs.promises.readdir = async (...args) => {
      io[observed].directoryListings++
      return originalReaddir.apply(fs.promises, args)
    }
    try {
      for (const variant of ['before', 'after']) {
        const sqlite = dbs[variant].sqlite
        const prepare = sqlite.prepare.bind(sqlite)
        sqlite.prepare = sql => {
          const statement = prepare(sql)
          if (/FROM media m\b/.test(sql)) {
            const all = statement.all.bind(statement)
            statement.all = (...args) => {
              const rows = all(...args)
              io[variant].mediaRowsRead += rows.length
              return rows
            }
          }
          return statement
        }
        observed = variant
        update(dbs[variant], 1, 0)
        await status(variant)
      }
    } finally { fs.promises.readdir = originalReaddir }
    assert.deepEqual(io.after, {directoryListings: 0, mediaRowsRead: 1})
    assert.deepEqual(io.before, {directoryListings: 3, mediaRowsRead: count})
    results.push({count, scenario: 'one-embedding-io', io})
  } finally {
    for (const sqlite of connections) sqlite.close()
    fs.rmSync(folder, {recursive: true, force: true})
  }
}
const output = {date: new Date().toISOString(), node: process.version, runs, warmupPairs: 1,
  baselineSHA256: createHash('sha256').update(frozen).digest('hex'),
  method: 'Synthetic empty JPG previews and separate in-memory SQLite connections per variant; no inference/media. Alternating order, full counter parity, excluded setup/transpilation and one paired warm-up. Embedding scenarios include writes; preview mutation precedes both timings. Cold means an empty counter, with OS/SQLite caches and TEMP tracking warm. Before executes the frozen full scanner used on embedding-cache invalidation. I/O counters measured separately.', results}
const destination = opt('out', 'docs/clip-status-benchmark.json')
fs.mkdirSync(path.dirname(destination), {recursive: true})
fs.writeFileSync(destination, JSON.stringify(output, null, 2) + '\n')
