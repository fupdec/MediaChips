/** Exact candidate-index comparison; synthetic data and temporary compiled worker files only. */
import {readFileSync, writeFileSync, mkdtempSync, rmSync, mkdirSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {join, dirname} from 'node:path'
import {Worker} from 'node:worker_threads'
import {performance} from 'node:perf_hooks'
import {createHash} from 'node:crypto'
import assert from 'node:assert/strict'
import ts from 'typescript'

const args = process.argv.slice(2)
const opt = (name, fallback) => args.includes(`--${name}`) ? args[args.indexOf(`--${name}`) + 1] : fallback
const runs = Number(opt('runs', '5'))
const counts = opt('counts', '500,1000').split(',').map(Number)
assert.ok(Number.isInteger(runs) && runs > 0 && runs <= 10)
assert.ok(counts.every(count => Number.isInteger(count) && count >= 10 && count <= 5000))
const source = path => readFileSync(new URL('../' + path, import.meta.url), 'utf8')
const before = source('api/services/testFixtures/visualHashSimilarity.baseline.txt')
const after = source('api/services/visualHashSimilarity.ts')
const helper = source('api/services/visualHammingIndex.ts')
const worker = source('api/workers/visualDuplicatesWorker.ts')
const names = ['popcountBigInt', 'hammingDistanceWords', 'areVisuallySimilar', 'compareVisualFingerprints']
const transpile = (code, instrument = false) => ts.transpileModule(code, {
  compilerOptions: {module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022},
  transformers: instrument ? {before: [context => {
    const visit = node => {
      if (ts.isFunctionDeclaration(node) && names.includes(node.name?.text) && node.body) {
        const increment = ts.factory.createExpressionStatement(ts.factory.createPostfixUnaryExpression(
          ts.factory.createElementAccessExpression(ts.factory.createIdentifier('__counts'), ts.factory.createStringLiteral(node.name.text)),
          ts.SyntaxKind.PlusPlusToken,
        ))
        return ts.factory.updateFunctionDeclaration(node, node.modifiers, node.asteriskToken, node.name,
          node.typeParameters, node.parameters, node.type, ts.factory.updateBlock(node.body, [increment, ...node.body.statements]))
      }
      return ts.visitEachChild(node, visit, context)
    }
    return node => ts.visitNode(node, visit)
  }]} : undefined,
}).outputText

function load(code, instrument = false) {
  const counters = Object.fromEntries(names.map(name => [name, 0]))
  const helpers = {}
  new Function('exports', '__counts', transpile(helper, instrument))(helpers, counters)
  const exports = {}
  new Function('exports', 'require', '__counts', transpile(code, instrument))(exports, id => {
    assert.equal(id, './visualHammingIndex')
    return helpers
  }, counters)
  return {cluster: exports.clusterVisualMatches, counters}
}
const implementations = {before: load(before).cluster, after: load(after).cluster}
const root = mkdtempSync(join(tmpdir(), 'mc-visual-candidates-'))
for (const [variant, code] of Object.entries({before, after})) {
  const path = join(root, variant)
  mkdirSync(join(path, 'services'), {recursive: true})
  mkdirSync(join(path, 'workers'))
  writeFileSync(join(path, 'services/visualHashSimilarity.js'), transpile(code))
  writeFileSync(join(path, 'services/visualHammingIndex.js'), transpile(helper))
  writeFileSync(join(path, 'workers/visualDuplicatesWorker.js'), transpile(worker))
}

function fixture(count, dense = false) {
  let seed = 123456789
  const random = () => { seed ^= seed << 13; seed ^= seed >>> 17; seed ^= seed << 5; return seed >>> 0 }
  const hash = () => random().toString(16).padStart(8, '0') + random().toString(16).padStart(8, '0')
  const rows = Array.from({length: count}, (_, index) => ({id: index + 1, visualHash: hash(),
    visualHashThumbnail: hash(), visualHashTiles: Array.from({length: 9}, hash).join(':'),
  }))
  if (dense) {
    for (let i = 0; i < count; i++) {
      const leader = rows[Math.floor(i / 10) * 10]
      rows[i].visualHash = leader.visualHash
      rows[i].visualHashTiles = leader.visualHashTiles
      rows[i].visualHashThumbnail = rows[0].visualHashThumbnail
    }
  } else {
    Object.assign(rows[1], rows[0], {id: 2})
    rows[3].visualHashThumbnail = rows[2].visualHashThumbnail
    rows[5].visualHashThumbnail = rows[4].visualHashTiles.split(':')[4]
    rows[7].visualHashTiles = rows[6].visualHashTiles
  }
  return rows
}

async function cold(variant, rows) {
  const worker = new Worker(join(root, variant, 'workers/visualDuplicatesWorker.js'))
  try {
    return await new Promise((resolve, reject) => {
      worker.once('message', result => result.ok ? resolve(result.clusters) : reject(new Error(result.error)))
      worker.once('error', reject)
      worker.once('exit', code => reject(new Error('Worker exited without a response: ' + code)))
      worker.postMessage({rows, options: {}})
    })
  } finally { await worker.terminate() }
}

const median = values => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)]
const output = []
try {
  for (const [label, rows] of [...counts.map(count => ['random-' + count, fixture(count)]), ['dense-150', fixture(150, true)]]) {
    const expected = implementations.before(rows)
    assert.deepEqual(implementations.after(rows), expected)
    const counters = {}
    for (const variant of ['before', 'after']) {
      const instrumented = load(variant === 'before' ? before : after, true)
      assert.deepEqual(instrumented.cluster(rows), expected)
      const c = instrumented.counters
      counters[variant] = {hashDistanceChecks: c.popcountBigInt + c.hammingDistanceWords,
        fullFingerprintComparisons: c.areVisuallySimilar + c.compareVisualFingerprints}
    }
    for (const mode of ['pure', 'cold-worker']) {
      const samples = {before: [], after: []}
      // A paired warm-up is excluded; every cold-worker sample still creates a new worker.
      for (let run = 0; run <= runs; run++) {
        for (const variant of run % 2 ? ['after', 'before'] : ['before', 'after']) {
          const start = performance.now()
          const result = mode === 'pure' ? implementations[variant](rows) : await cold(variant, rows)
          const elapsed = performance.now() - start
          assert.deepEqual(result, expected)
          if (run) samples[variant].push(elapsed)
        }
      }
      output.push({label, count: rows.length, mode, groups: expected.length, counters,
        beforeMedianMs: median(samples.before), afterMedianMs: median(samples.after), samples})
      console.log(JSON.stringify(output.at(-1)))
    }
  }
  const result = {date: new Date().toISOString(), node: process.version, seed: 123456789, runs, warmupPairs: 1,
    baselineSHA256: createHash('sha256').update(before).digest('hex'),
    method: 'Identical seeded rows, full ordered result equality, alternating order; uninstrumented timings; counters in separate instrumented runs. Cold workers use the production worker source with either kernel and include startup, serialization and termination. Excludes SQLite, HTTP, media I/O and cache hits.', results: output}
  const destination = opt('out', 'docs/visual-candidates-benchmark.json')
  mkdirSync(dirname(destination), {recursive: true})
  writeFileSync(destination, JSON.stringify(result, null, 2) + '\n')
} finally { rmSync(root, {recursive: true, force: true}) }
