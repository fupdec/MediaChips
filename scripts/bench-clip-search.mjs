/** node scripts/compile.mjs backend && node scripts/bench-clip-search.mjs --runs 3 */
import {execFileSync} from 'node:child_process'
import {mkdtempSync, rmSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {fileURLToPath} from 'node:url'
import {createRequire} from 'node:module'
import {performance} from 'node:perf_hooks'
import assert from 'node:assert/strict'
import {transpileModule, ModuleKind, ScriptTarget} from 'typescript'

const require = createRequire(import.meta.url)
const Database = require('better-sqlite3')
const after = require('../.backend-build/api/services/clipEmbeddingMath.js')
const {createClipSearchWorker} = require('../.backend-build/api/services/clipSearchWorkerRunner.js')
const baseline = 'bee4261d407a1dda098c844f4e4d896deb8a4de6'
const exports = {}
Function('exports', 'require', transpileModule(execFileSync('git', ['show', `${baseline}:api/services/clipEmbeddingMath.ts`], {
  cwd: fileURLToPath(new URL('../', import.meta.url)), encoding: 'utf8',
}), {compilerOptions: {module: ModuleKind.CommonJS, target: ScriptTarget.ES2022}}).outputText)(exports, require)
const before = exports
const offset = process.argv.indexOf('--runs')
const runs = offset < 0 ? 3 : Number(process.argv[offset + 1])
if (!Number.isInteger(runs) || runs < 3 || runs > 10) throw new Error('Use --runs 3..10')
let state = 123456789
function random() { state ^= state << 13; state ^= state >>> 17; state ^= state << 5; return (state >>> 0) / 4294967296 }
function vector() {
  const values = new Float32Array(512)
  let sum = 0
  for (let i = 0; i < values.length; i++) { values[i] = random() - 0.5; sum += values[i] ** 2 }
  const norm = Math.sqrt(sum)
  for (let i = 0; i < values.length; i++) values[i] /= norm
  return values
}
const cases = [{count: 50_000, tiles: 1, kind: 'text'}, {count: 10_000, tiles: 9, kind: 'text'}, {count: 2000, tiles: 9, kind: 'pairwise'}]
const output = []
for (const test of cases) {
  const root = mkdtempSync(join(tmpdir(), 'mc-clip-bench-'))
  const sqlite = new Database(join(root, 'db.sqlite'))
  sqlite.pragma('journal_mode = WAL')
  const db = {sqlite, path: root}
  const worker = createClipSearchWorker()
  try {
    sqlite.exec('CREATE TABLE media(id INTEGER PRIMARY KEY,mediaTypeId INTEGER); CREATE TABLE mediaClipEmbeddings(mediaId INTEGER PRIMARY KEY,embedding BLOB,dims INTEGER,model TEXT,updatedAt TEXT)')
    const data = Array.from({length: test.count}, (_, index) => ({id: index + 1, embeddings: Array.from({length: test.tiles}, vector)}))
    const query = vector(), seed = Array.from({length: 9}, vector)
    const insertMedia = sqlite.prepare('INSERT INTO media VALUES (?,1)')
    const insertVector = sqlite.prepare("INSERT INTO mediaClipEmbeddings VALUES (?,?,512,'benchmark','now')")
    sqlite.transaction(() => { for (const row of data) { insertMedia.run(row.id); insertVector.run(row.id, before.packFloat32Embeddings(row.embeddings)) } })()
    const load = () => sqlite.prepare("SELECT e.mediaId AS id,e.embedding,e.dims FROM mediaClipEmbeddings e JOIN media m ON m.id=e.mediaId WHERE e.model='benchmark'").all()
      .map(row => ({id: row.id, embeddings: before.unpackFloat32Embeddings(row.embedding, row.dims)}))
    const rank = (math, candidates) => test.kind === 'text' ? math.rankByMaxCosineSimilarityHits(query, candidates, 100)
      : math.rankByMaxPairwiseCosineSimilarityHits(seed, candidates, 100)
    const operation = test.kind === 'text' ? {kind: 'text', query, limit: 100} : {kind: 'pairwise', seed, limit: 100}
    const expected = rank(before, data)
    assert.deepEqual(rank(after, data), expected)
    const phases = []
    async function measure(name, work, count = runs) {
      const samples = []
      let result
      for (let i = 0; i < count; i++) {
        await new Promise(resolve => setImmediate(resolve))
        let last = performance.now(), lag = 0
        const timer = setInterval(() => { const now = performance.now(); lag = Math.max(lag, now - last - 5); last = now }, 5)
        const start = performance.now()
        try {
          result = await work()
          const elapsedMs = performance.now() - start
          await new Promise(resolve => setTimeout(resolve, 10))
          samples.push({elapsedMs: +elapsedMs.toFixed(2), maxTimerLagMs: +Math.max(0, lag).toFixed(2)})
        } finally { clearInterval(timer) }
      }
      phases.push({name, medianMs: [...samples].sort((a, b) => a.elapsedMs - b.elapsedMs)[Math.floor(samples.length / 2)].elapsedMs, samples})
      return result
    }
    assert.deepEqual(await measure('before: warm main-thread full sort', () => rank(before, data)), expected)
    assert.deepEqual(await measure('after: main-thread top-K only', () => rank(after, data)), expected)
    const coldBefore = await measure('before: cold main-thread load/unpack/full sort', () => rank(before, load()))
    assert.deepEqual(coldBefore, expected)
    const trim = hits => test.kind === 'text' ? hits.map(({tileCount: _tileCount, ...hit}) => hit) : hits
    const cold = await measure('after: cold worker load/unpack/top-K', async () => {
      await worker.terminate()
      return worker.run(db, 'benchmark', operation)
    })
    assert.deepEqual(trim(cold.hits), expected)
    const warm = await measure('after: warm resident worker top-K', () => worker.run(db, 'benchmark', operation))
    assert.deepEqual(trim(warm.hits), expected)
    assert.equal(warm.diagnostics.fullLoads, 1)
    assert.equal(warm.diagnostics.rowsRead, test.count)
    sqlite.prepare('UPDATE mediaClipEmbeddings SET embedding=? WHERE mediaId=?').run(before.packFloat32Embeddings([query]), test.count)
    const delta = await measure('after: one-row delta plus ranking', () => worker.run(db, 'benchmark', operation), 1)
    data[data.length - 1].embeddings = [query]
    assert.deepEqual(trim(delta.hits), rank(before, data))
    assert.equal(delta.diagnostics.fullLoads, 1)
    assert.equal(delta.diagnostics.rowsRead, test.count + 1)
    output.push({...test, dims: 512, limit: 100, phases, warmDiagnostics: warm.diagnostics, deltaDiagnostics: delta.diagnostics})
  } finally { await worker.terminate(); sqlite.close(); rmSync(root, {recursive: true, force: true}) }
}
console.log(JSON.stringify({node: process.version, baseline, runs, seed: 123456789,
  parity: 'exact IDs, scores, winning tiles/counts; cold/warm/delta matched full-sort baseline',
  method: 'synthetic file-backed libraries; model inference excluded; 5ms timer heartbeat; input allocation excluded; worker startup/DB load/IPC included in cold phase', cases: output}, null, 2))
