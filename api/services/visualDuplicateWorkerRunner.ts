import {Worker} from 'node:worker_threads'
import path from 'node:path'
import type {VisualDuplicateWorkerRequest, VisualDuplicateWorkerResponse} from '../types/visualDuplicateWorker'
import type {VisualDuplicateCluster} from './visualHashSimilarity'
import {HttpError} from '../types/errors'

type Job = {
  request: VisualDuplicateWorkerRequest
  resolve: (clusters: VisualDuplicateCluster[]) => void
  reject: (error: Error) => void
  cleanup: () => void
  timer?: ReturnType<typeof setTimeout>
}

/** One CPU worker; bounded waiting work, no synchronous fallback on failure. */
export function createVisualDuplicateWorker(options: {scriptPath?: string; timeoutMs?: number; maxPending?: number} = {}) {
  let worker: Worker | undefined
  let active: Job | undefined
  const queue: Job[] = []
  const abortError = () => new DOMException('Visual duplicate search cancelled', 'AbortError')
  const stop = () => {
    const previous = worker
    worker = undefined
    previous?.removeAllListeners()
    previous?.on('error', () => {})
    void previous?.terminate().catch(() => {})
  }
  const finish = (error?: Error, clusters?: VisualDuplicateCluster[]) => {
    const job = active
    active = undefined
    if (job) {
      clearTimeout(job.timer)
      job.cleanup()
      if (error) job.reject(error)
      else job.resolve(clusters!)
    }
    pump()
  }
  const fail = (error: Error) => {
    stop()
    finish(error)
  }
  const pump = () => {
    if (active) return
    const job = queue.shift()
    if (!job) { worker?.unref(); return }
    active = job
    try {
      if (!worker) {
        worker = new Worker(options.scriptPath ?? path.join(__dirname, '../workers/visualDuplicatesWorker.js'))
        worker.on('message', (response: VisualDuplicateWorkerResponse) => {
          if (response.ok) finish(undefined, response.clusters)
          else finish(new Error(response.error))
        })
        worker.on('error', fail)
        worker.on('exit', code => fail(new Error(`Visual duplicate worker exited (${code})`)))
      }
      worker.ref()
      job.timer = setTimeout(() => fail(new Error('Visual duplicate worker timed out')), options.timeoutMs ?? 5 * 60_000)
      worker.postMessage(job.request)
    } catch (error) { fail(error instanceof Error ? error : new Error(String(error))) }
  }
  return {
    run(request: VisualDuplicateWorkerRequest, signal?: AbortSignal): Promise<VisualDuplicateCluster[]> {
      signal?.throwIfAborted()
      if (queue.length >= (options.maxPending ?? 8)) {
        return Promise.reject(new HttpError(503, 'Visual duplicate search is busy. Try again shortly.'))
      }
      return new Promise((resolve, reject) => {
        const job: Job = {request, resolve, reject, cleanup: () => signal?.removeEventListener('abort', abort)}
        const abort = () => {
          const error = signal?.reason instanceof Error ? signal.reason : abortError()
          if (active === job) fail(error)
          else {
            const index = queue.indexOf(job)
            if (index !== -1) queue.splice(index, 1)
            job.cleanup()
            reject(error)
          }
        }
        signal?.addEventListener('abort', abort, {once: true})
        queue.push(job)
        pump()
      })
    },
    terminate(error = new Error('Visual duplicate worker terminated')) {
      for (const job of queue.splice(0)) { job.cleanup(); job.reject(error) }
      stop()
      finish(error)
    },
  }
}

const service = createVisualDuplicateWorker()
export const runVisualDuplicateWorker = service.run
export const terminateVisualDuplicateWorker = service.terminate
