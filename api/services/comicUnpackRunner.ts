import path from 'node:path'
import {Worker} from 'node:worker_threads'
import type {ComicErrorCode} from '../../shared/comics'
import {ComicError} from './comicPages'
import type {ComicUnpackIndex} from './comicUnpack'

/** With `outDir` the pages are unpacked there, without it only the index is read. */
export type ComicWorkerRequest = {file: string; outDir?: string}

export type ComicWorkerResponse =
  | {ok: true; index?: ComicUnpackIndex; files?: string[]}
  | {ok: false; code: ComicErrorCode; message: string}

const MAX_WORKERS = 2
const TIMEOUT_MS = 10 * 60_000

/** One short-lived worker per archive: its memory grows to the archive size and WebAssembly never gives it back. */
export function createComicUnpackRunner(options: {scriptPath?: string; timeoutMs?: number} = {}) {
  let running = 0
  const waiting: Array<() => void> = []

  const runWorker = (request: ComicWorkerRequest) => new Promise<Extract<ComicWorkerResponse, {ok: true}>>((resolve, reject) => {
    const worker = new Worker(
      options.scriptPath ?? path.join(__dirname, '../workers/comicArchiveWorker.js'),
      {workerData: request},
    )
    const settle = (finish: () => void) => {
      clearTimeout(timer)
      worker.removeAllListeners()
      worker.on('error', () => {})
      // Settle only after the thread is gone, so nobody deletes a folder it still writes to.
      void worker.terminate().catch(() => {}).then(finish)
    }
    const fail = (message: string) => settle(() => reject(new ComicError('comic_damaged', message)))
    const timer = setTimeout(() => fail('Unpacking took too long'), options.timeoutMs ?? TIMEOUT_MS)
    worker.once('message', (response: ComicWorkerResponse) => settle(() => {
      if (response.ok) resolve(response)
      else reject(new ComicError(response.code, response.message))
    }))
    worker.once('error', (error) => fail(error instanceof Error ? error.message : String(error)))
    worker.once('exit', (code) => fail(`Unpacking stopped (${code})`))
  })

  async function run(request: ComicWorkerRequest) {
    if (running >= MAX_WORKERS) await new Promise<void>((resolve) => { waiting.push(resolve) })
    else running += 1
    try {
      return await runWorker(request)
    } finally {
      const next = waiting.shift()
      // The slot passes straight to the next job.
      if (next) next()
      else running -= 1
    }
  }

  return {
    async index(file: string): Promise<ComicUnpackIndex> {
      return (await run({file})).index!
    },
    async unpack(file: string, outDir: string): Promise<string[]> {
      return (await run({file, outDir})).files!
    },
  }
}

export type ComicUnpackRunner = ReturnType<typeof createComicUnpackRunner>
