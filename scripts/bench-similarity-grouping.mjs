/**
 * node scripts/bench-similarity-grouping.mjs --runs 5
 * Loads the frozen pre-index source from git and the current source, transpiling both identically.
 * Synthetic in-memory items only; no database, media or runtime dependency is changed.
 */
import {execFileSync} from 'node:child_process'
import {readFileSync} from 'node:fs'
import {createRequire} from 'node:module'
import {fileURLToPath} from 'node:url'
import {performance} from 'node:perf_hooks'
import assert from 'node:assert/strict'
import {transpileModule, ModuleKind, ScriptTarget} from 'typescript'

const root = fileURLToPath(new URL('../', import.meta.url))
const require = createRequire(import.meta.url)
const baseline = '9378d2a5aadd371b7367785fda70b09c5b7d2762'
const index = process.argv.indexOf('--runs')
const runs = index < 0 ? 5 : Number(process.argv[index + 1])
if (!Number.isInteger(runs) || runs < 3 || runs > 20) throw new Error('Use --runs 3..20')
function load(source) {
  const exports = {}
  const code = transpileModule(source, {compilerOptions: {module: ModuleKind.CommonJS, target: ScriptTarget.ES2022}}).outputText
  // Ordinary Node context for both versions: an isolated vm context changes builtin costs.
  Function('exports', 'require', code)(exports, require)
  return exports
}
const before = load(execFileSync('git', ['show', `${baseline}:shared/duplicateSimilarity.ts`], {cwd: root, encoding: 'utf8'}))
const after = load(readFileSync(new URL('../shared/duplicateSimilarity.ts', import.meta.url), 'utf8'))
let state = 123456789
function random(limit) { state ^= state << 13; state ^= state >>> 17; state ^= state << 5; return (state >>> 0) % limit }
const hash = () => random(0x100000000).toString(16).padStart(8, '0') + random(0x100000000).toString(16).padStart(8, '0')
function items(count, patch = () => ({})) {
  const rows = Array.from({length: count}, (_, offset) => ({
    id: offset + 1, path: `/fixture/${offset}.mp4`, basename: `${offset}.mp4`, mediaTypeId: 1,
    filesize: 100_000_000 + offset, oshash: `hash${offset}`, ...patch(offset),
  }))
  for (let i = rows.length - 1; i > 0; i--) { const j = random(i + 1); [rows[i], rows[j]] = [rows[j], rows[i]] }
  return rows
}
const cases = [
  ...[1000, 2500, 5000].map(count => ({name: 'unique sizes and fingerprints', rows: items(count)})),
  {name: 'same size, unique fingerprints', rows: items(5000, () => ({filesize: 100_000_000}))},
  {name: 'exact copies in groups of five', rows: items(5000, i => ({filesize: 100_000_000 + Math.floor(i / 5), oshash: `copy${Math.floor(i / 5)}`}))},
  {name: 'missing fingerprints, same size', rows: items(5000, () => ({filesize: 100_000_000, oshash: null}))},
  {name: 'sparse visual pool (1% of items)', rows: items(5000, i => i % 100 === 0 ? {visualHash: hash()} : {})},
  {name: 'dense visual pool (all items)', rows: items(300, () => ({visualHash: hash()}))},
  {name: 'one fingerprint across five known media types', rows: items(5000, i => ({filesize: 100_000_000, oshash: 'shared', mediaTypeId: i % 5 + 1}))},
]
const policy = after.defaultDuplicatePolicy()
const results = []
for (const test of cases) {
  const expected = before.groupSimilarityItems(test.rows, policy)
  assert.deepEqual(after.groupSimilarityItems(test.rows, policy), expected)
  assert.deepEqual(await after.groupSimilarityItemsAsync(test.rows, policy), expected)
  const samples = {before: [], after: []}
  for (let run = 0; run < runs; run++) {
    await new Promise(resolve => setImmediate(resolve))
    // Alternate order; both implementations receive identical, already allocated items.
    for (const key of run % 2 ? ['after', 'before'] : ['before', 'after']) {
      const implementation = key === 'before' ? before : after
      const start = performance.now()
      const result = implementation.groupSimilarityItems(test.rows, policy)
      samples[key].push(+(performance.now() - start).toFixed(3))
      assert.deepEqual(result, expected)
    }
  }
  const median = values => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)]
  const beforeMs = median(samples.before), afterMs = median(samples.after)
  results.push({name: test.name, count: test.rows.length, groups: expected.length, beforeMedianMs: beforeMs,
    afterMedianMs: afterMs, speedup: +(beforeMs / afterMs).toFixed(2), samples})
}
console.log(JSON.stringify({node: process.version, baseline, runs, seed: 123456789, policy,
  method: 'same TypeScript transpilation in ordinary Node, one untimed parity/warmup pass, alternating order, allocation of input items and assertions excluded from timings',
  parity: 'complete group objects, original/member ordering and evidence matched; async result matched too', results}, null, 2))
