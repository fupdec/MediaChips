/** @vitest-environment node */
import {afterAll, afterEach, beforeAll, describe, expect, it} from 'vitest'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {transpileModule, ModuleKind, ScriptTarget} from 'typescript'
import {createVisualDuplicateWorker} from './visualDuplicateWorkerRunner'
import {clusterVisualMatches, type VisualHashRow} from './visualHashSimilarity'

let root: string
let scriptPath: string
const runners: ReturnType<typeof createVisualDuplicateWorker>[] = []
beforeAll(() => {
  root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-visual-worker-'))
  // A clean checkout has no emitted JS. Compile the worker and its pure helpers into a temp tree.
  for (const file of ['workers/visualDuplicatesWorker', 'services/visualHashSimilarity', 'services/visualHammingIndex']) {
    const output = path.join(root, `${file}.js`)
    fs.mkdirSync(path.dirname(output), {recursive: true})
    fs.writeFileSync(output, transpileModule(fs.readFileSync(path.join(process.cwd(), 'api', `${file}.ts`), 'utf8'), {
      compilerOptions: {module: ModuleKind.CommonJS, target: ScriptTarget.ES2022},
    }).outputText)
  }
  scriptPath = path.join(root, 'workers/visualDuplicatesWorker.js')
})
afterEach(() => { for (const runner of runners.splice(0)) runner.terminate() })
afterAll(() => fs.rmSync(root, {recursive: true, force: true}))
function runner(options: Parameters<typeof createVisualDuplicateWorker>[0] = {}) {
  const result = createVisualDuplicateWorker({scriptPath, ...options})
  runners.push(result)
  return result
}
const rows: VisualHashRow[] = [
  {id: 1, visualHash: 'ffffffffffffffff', visualHashThumbnail: '123456789abcdef0'},
  {id: 2, visualHash: 'fffffffffffffffe'},
  {id: 3, visualHash: '0000000000000000', visualHashThumbnail: '123456789abcdef0'},
]

describe('real visual duplicate worker', () => {
  it('preserves strong/possible evidence and reuses the worker for queued jobs', async () => {
    const worker = runner()
    const requests = [{rows, options: {}}, {rows: rows.slice(0, 2), options: {maxGridDistance: 0}}, {rows: [], options: {}}]
    const results = await Promise.all(requests.map(request => worker.run(request)))
    expect(results).toEqual(requests.map(request => clusterVisualMatches(request.rows, request.options)))
  })

  it('cancels active and queued jobs without dropping unrelated requests', async () => {
    const worker = runner()
    const active = new AbortController(), queued = new AbortController()
    const first = worker.run({rows, options: {}}, active.signal)
    const second = worker.run({rows, options: {}}, queued.signal)
    const firstRejected = expect(first).rejects.toMatchObject({name: 'AbortError'})
    const secondRejected = expect(second).rejects.toMatchObject({name: 'AbortError'})
    const third = worker.run({rows, options: {}})
    queued.abort()
    active.abort()
    await Promise.all([firstRejected, secondRejected])
    expect(await third).toEqual(clusterVisualMatches(rows))
  })

  it('bounds the queue and rejects pending work on shutdown', async () => {
    const worker = runner({maxPending: 1})
    const first = worker.run({rows, options: {}})
    const second = worker.run({rows, options: {}})
    const rejected = [expect(first).rejects.toThrow('terminated'), expect(second).rejects.toThrow('terminated')]
    await expect(worker.run({rows, options: {}})).rejects.toMatchObject({status: 503})
    worker.terminate()
    await Promise.all(rejected)
  })

  it('rejects crashes, including a clean unexpected exit, and can restart', async () => {
    const failing = path.join(root, 'exit.js')
    fs.writeFileSync(failing, 'process.exit(0)')
    const worker = runner({scriptPath: failing})
    await expect(worker.run({rows, options: {}})).rejects.toThrow('exited (0)')
    fs.copyFileSync(scriptPath, failing)
    // Relative imports in the restarted script must resolve from workers/.
    fs.writeFileSync(failing, fs.readFileSync(scriptPath, 'utf8').replace('../services/visualHashSimilarity', './services/visualHashSimilarity'))
    expect(await worker.run({rows, options: {}})).toEqual(clusterVisualMatches(rows))
  })

  it('times out a stuck job and resumes queued work with a fresh worker', async () => {
    const stuck = path.join(root, 'stuck.js')
    fs.writeFileSync(stuck, "require('node:worker_threads').parentPort.on('message', () => {})")
    const worker = runner({scriptPath: stuck, timeoutMs: 1000})
    await expect(worker.run({rows, options: {}})).rejects.toThrow('timed out')
    fs.writeFileSync(stuck, fs.readFileSync(scriptPath, 'utf8').replace('../services/visualHashSimilarity', './services/visualHashSimilarity'))
    expect(await worker.run({rows, options: {}})).toEqual(clusterVisualMatches(rows))
  })
})
