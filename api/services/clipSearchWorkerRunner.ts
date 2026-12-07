import {Worker} from 'node:worker_threads'
import path from 'node:path'
import type Database from 'better-sqlite3'
import type {ApiDb} from '../types/db'
import {HttpError} from '../types/errors'
import {getActiveConnection, getSqliteProxy} from '../db/connectionHolder'
import {onLibraryRestoreStart, runLibraryOperation} from './libraryMaintenance'
import {readClipIndexRevision, clearClipIndexTracking, type ClipIndexRevision} from './clipIndexRevision'
import type {ClipSearchOperation, ClipSearchResult, ClipSearchWorkerRequest, ClipSearchWorkerResponse} from '../types/clipSearchWorker'

const actual = (db: ApiDb) => db.sqlite === getSqliteProxy() ? getActiveConnection()?.sqlite : db.sqlite
const changed = () => new HttpError(409, 'The library changed during CLIP search. Retry the search.', {code: 'library_changed'})
type Synced = ClipIndexRevision & {connection: Database.Database; library: string}
type Job = {
  db: ApiDb; connection: Database.Database; libraryPath?: string; model: string; operation: ClipSearchOperation
  signal?: AbortSignal; resolve: (result: ClipSearchResult) => void; reject: (error: Error) => void
  cleanup: () => void; timer?: ReturnType<typeof setTimeout>; snapshot?: Synced
}

/** One persistent index owner. Requests carry query vectors and changed IDs, never the library matrix. */
export function createClipSearchWorker(options: {scriptPath?: string; idleMs?: number; timeoutMs?: number; maxPending?: number} = {}) {
  let worker: Worker | undefined
  let closing = false
  let stopped: Promise<void> = Promise.resolve()
  let active: Job | undefined
  let synced: Synced | undefined
  let tracked: Database.Database | undefined
  let idle: ReturnType<typeof setTimeout> | undefined
  let nextLibrary = 0
  const libraries = new WeakMap<object, string>()
  const queue: Job[] = []
  const valid = (job: Job) => actual(job.db) === job.connection && job.db.path === job.libraryPath && job.connection.open
  const stop = () => {
    const old = worker
    worker = undefined
    synced = undefined
    old?.removeAllListeners()
    old?.on('error', () => {})
    stopped = old ? old.terminate().then(() => {}, () => {}) : stopped
    return stopped
  }
  const finish = (error?: Error, result?: ClipSearchResult) => {
    const job = active
    active = undefined
    if (job) {
      clearTimeout(job.timer)
      job.cleanup()
      if (error) job.reject(error)
      else job.resolve(result!)
    }
    pump()
  }
  const fail = (error: Error) => {
    if (closing) return
    closing = true
    void stop().then(() => { closing = false; finish(error) })
  }
  const response = (message: ClipSearchWorkerResponse) => {
    const job = active
    if (!job) return
    if (!message.ok) { fail(new Error(message.error)); return }
    try {
      if (!valid(job)) throw changed()
      const now = readClipIndexRevision(job.connection)
      const expected = job.snapshot!
      if (now.schema !== expected.schema || now.external !== expected.external || now.value !== expected.value) throw changed()
      synced = expected
      job.connection.prepare('DELETE FROM temp.mc_clip_changes WHERE revision <= ?').run(now.value)
      finish(undefined, message.result)
    } catch (error) { fail(error instanceof Error ? error : new Error(String(error))) }
  }
  const pump = () => {
    if (active || closing) return
    clearTimeout(idle)
    const job = queue.shift()
    if (!job) {
      worker?.unref()
      idle = setTimeout(() => {
        void stop()
        if (tracked) clearClipIndexTracking(tracked)
        tracked = undefined
      }, options.idleMs ?? (Number(process.env.MEDIA_CHIPS_CLIP_CACHE_IDLE_MS) || 5 * 60_000))
      idle.unref()
      return
    }
    active = job
    try {
      if (!valid(job) || job.connection.inTransaction) throw changed()
      if (tracked && tracked !== job.connection) clearClipIndexTracking(tracked)
      tracked = job.connection
      let library = libraries.get(job.connection)
      if (!library) { library = String(++nextLibrary); libraries.set(job.connection, library) }
      library = `${library}:${job.model}`
      const snapshot = {...readClipIndexRevision(job.connection), connection: job.connection, library}
      job.snapshot = snapshot
      let full = !synced || synced.library !== library || synced.schema !== snapshot.schema || synced.external !== snapshot.external
        || snapshot.value < synced.value
      let changedIds: number[] = []
      if (!full) {
        changedIds = (job.connection.prepare('SELECT id FROM temp.mc_clip_changes WHERE revision > ? ORDER BY id LIMIT 4097')
          .all(synced!.value) as {id: number}[]).map(row => row.id)
        if (changedIds.length > 4096) { full = true; changedIds = [] }
      }
      if (!worker) {
        worker = new Worker(options.scriptPath ?? path.join(__dirname, '../workers/clipSearchWorker.js'))
        worker.on('message', response)
        worker.on('error', fail)
        worker.on('exit', code => fail(new Error(`CLIP search worker exited (${code})`)))
      }
      worker.ref()
      job.timer = setTimeout(() => fail(new Error('CLIP search worker timed out')), options.timeoutMs ?? 5 * 60_000)
      const request: ClipSearchWorkerRequest = {
        library, file: path.resolve(job.connection.name), model: job.model, full, changedIds, operation: job.operation,
      }
      if (job.connection.name === ':memory:' || !job.connection.name) throw new Error('CLIP worker requires a file-backed library')
      worker.postMessage(request)
    } catch (error) { fail(error instanceof Error ? error : new Error(String(error))) }
  }
  return {
    run(db: ApiDb, model: string, operation: ClipSearchOperation, signal?: AbortSignal): Promise<ClipSearchResult> {
      if (signal?.aborted) return Promise.reject(signal.reason)
      const connection = actual(db)
      if (!connection?.open) return Promise.reject(changed())
      if (queue.length >= (options.maxPending ?? 8)) return Promise.reject(new HttpError(503, 'CLIP search is busy. Try again shortly.'))
      const mediaTypeId = Number(operation.mediaTypeId)
      operation = {...operation, mediaTypeId: Number.isFinite(mediaTypeId) && mediaTypeId > 0 ? mediaTypeId : null}
      return new Promise((resolve, reject) => {
        const abort = () => {
          const error = signal?.reason instanceof Error ? signal.reason : new DOMException('CLIP search cancelled', 'AbortError')
          if (active === job) fail(error)
          else {
            const index = queue.indexOf(job)
            if (index !== -1) queue.splice(index, 1)
            job.cleanup()
            reject(error)
          }
        }
        const job: Job = {db, connection, libraryPath: db.path, model, operation, signal, resolve, reject,
          cleanup: () => signal?.removeEventListener('abort', abort)}
        signal?.addEventListener('abort', abort, {once: true})
        queue.push(job)
        pump()
      })
    },
    terminate(error: Error = changed()): Promise<void> {
      clearTimeout(idle)
      for (const job of queue.splice(0)) { job.cleanup(); job.reject(error) }
      if (tracked) clearClipIndexTracking(tracked)
      tracked = undefined
      if (closing) return stopped
      closing = true
      return stop().then(() => {
        closing = false
        finish(error)
        if (!active) clearTimeout(idle)
      })
    },
  }
}
const service = createClipSearchWorker()
export const terminateClipSearchWorker = service.terminate
onLibraryRestoreStart(() => { void terminateClipSearchWorker() })

export function searchClipIndex(db: ApiDb, model: string, operation: ClipSearchOperation, signal?: AbortSignal) {
  return runLibraryOperation(() => service.run(db, model, operation, signal))
}
