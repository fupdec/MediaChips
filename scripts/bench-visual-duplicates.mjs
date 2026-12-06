/**
 * Run `node scripts/compile.mjs backend` first, then:
 * node scripts/bench-visual-duplicates.mjs --count 500 --runs 3
 * Synthetic fingerprints and a temporary SQLite file only; never opens a user library.
 */
import {createRequire} from 'node:module'
import {performance} from 'node:perf_hooks'
import {mkdtempSync, rmSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import assert from 'node:assert/strict'

const require = createRequire(import.meta.url)
const Database = require('better-sqlite3')
const {clusterVisualMatches} = require('../.backend-build/api/services/visualHashSimilarity.js')
const {findVisualNearDuplicateClusters} = require('../.backend-build/api/services/visualHashBackfill.js')
const {clearVisualDuplicateCache} = require('../.backend-build/api/services/visualDuplicateCache.js')
const count = Number(process.argv[process.argv.indexOf('--count') + 1]) || 500
const runs = Number(process.argv[process.argv.indexOf('--runs') + 1]) || 3
if (!Number.isInteger(count) || count < 2 || count > 10_000 || !Number.isInteger(runs) || runs < 1 || runs > 10) {
  throw new Error('Use --count 2..10000 and --runs 1..10')
}
let seed = 123456789
function random() { seed ^= seed << 13; seed ^= seed >>> 17; seed ^= seed << 5; return seed >>> 0 }
const hash = () => random().toString(16).padStart(8, '0') + random().toString(16).padStart(8, '0')
const rows = Array.from({length: count}, (_, index) => ({
  id: index + 1, visualHash: hash(), visualHashThumbnail: hash(), visualHashTiles: Array.from({length: 9}, hash).join(':'),
}))
// Include both a strong match and a weak thumbnail-only match in the parity check.
if (count >= 4) {
  Object.assign(rows[1], rows[0], {id: 2})
  rows[3].visualHashThumbnail = rows[2].visualHashThumbnail
}
const root = mkdtempSync(join(tmpdir(), 'mc-visual-bench-'))
const sqlite = new Database(join(root, 'db.sqlite'))
const db = {sqlite, path: root}
const results = []
async function measure(name, work, sampleRuns = runs) {
  const samples = []
  let output
  for (let run = 0; run < sampleRuns; run++) {
    await new Promise(resolve => setImmediate(resolve))
    let ticks = 0, maxTimerLagMs = 0, last = performance.now()
    const timer = setInterval(() => {
      const now = performance.now()
      maxTimerLagMs = Math.max(maxTimerLagMs, now - last - 5)
      last = now
      ticks += 1
    }, 5)
    const start = performance.now()
    try {
      output = await work()
      const elapsedMs = performance.now() - start
      // Let the heartbeat observe a final synchronous block before stopping it.
      await new Promise(resolve => setTimeout(resolve, 10))
      samples.push({elapsedMs: +elapsedMs.toFixed(2), maxTimerLagMs: +Math.max(0, maxTimerLagMs).toFixed(2), ticksDuringMeasurementAndDrain: ticks})
    } finally { clearInterval(timer) }
  }
  const median = [...samples].sort((a, b) => a.elapsedMs - b.elapsedMs)[Math.floor(samples.length / 2)]
  results.push({name, medianElapsedMs: median.elapsedMs, samples})
  return output
}
try {
  sqlite.exec(`CREATE TABLE mediaTypes(id INTEGER PRIMARY KEY, type TEXT);
    INSERT INTO mediaTypes VALUES (1, 'video');
    CREATE TABLE media(id INTEGER PRIMARY KEY, visualHash TEXT, visualHashThumbnail TEXT, visualHashTiles TEXT, mediaTypeId INTEGER, deletedAt TEXT)`)
  const insert = sqlite.prepare('INSERT INTO media(id, visualHash, visualHashThumbnail, visualHashTiles, mediaTypeId) VALUES (@id, @visualHash, @visualHashThumbnail, @visualHashTiles, 1)')
  sqlite.transaction(() => { for (const row of rows) insert.run(row) })()
  const original = await measure('before: synchronous clustering', () => clusterVisualMatches(sqlite.prepare('SELECT id, visualHash, visualHashThumbnail, visualHashTiles FROM media ORDER BY id').all()))
  const cold = await measure('after: cold cache and new worker', async () => {
    clearVisualDuplicateCache()
    return findVisualNearDuplicateClusters(db, 1)
  })
  assert.deepEqual(cold, original)
  const warm = await measure('after: warm cache', () => findVisualNearDuplicateClusters(db, 1))
  assert.deepEqual(warm, original)
  sqlite.prepare('UPDATE media SET visualHash = ?, visualHashTiles = NULL, visualHashThumbnail = NULL WHERE id = 2').run('0000000000000000')
  const invalidated = await measure('after: changed fingerprint (first request misses)', () => findVisualNearDuplicateClusters(db, 1), 1)
  assert.deepEqual(invalidated, clusterVisualMatches(sqlite.prepare('SELECT id, visualHash, visualHashThumbnail, visualHashTiles FROM media ORDER BY id').all()))
  console.log(JSON.stringify({node: process.version, count, runs, seed: 123456789, distribution: 'random 64-bit fingerprints, 9 tiles + thumbnail, with strong and weak match fixtures', parity: 'passed before/after and after invalidation', results}, null, 2))
} finally {
  clearVisualDuplicateCache()
  sqlite.close()
  rmSync(root, {recursive: true, force: true})
}
