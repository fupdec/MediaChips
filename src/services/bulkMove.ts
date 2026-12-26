import type {OriginalItem, OriginalJob, OriginalOperation} from '@shared/originalOperations'
import type {OriginalSourceInfo, OriginalSourceLookup} from '@/services/typedApi/originalOperations'

/**
 * Moving a selection of any size through the durable original-operations queue.
 * The state keeps every server job, so "continue" and "retry" pick up the same jobs with their
 * saved checkpoints instead of submitting the files a second time.
 */
export interface MoveRequest {
  id: number
  folder: string
  organize?: OriginalOperation['organize']
  restore?: {ref: NonNullable<OriginalOperation['undoMove']>; path: string}
}

export interface BulkMoveApi {
  sources: (ids: number[]) => Promise<{data: {items: OriginalSourceLookup[]}}>
  create: (items: OriginalOperation[], options?: {continueOnError?: boolean}) => Promise<{data: OriginalJob}>
  retry: (id: string, conflict: OriginalOperation['conflict']) => Promise<{data: OriginalJob}>
  job: (id: string) => Promise<{data: OriginalJob}>
  cancel: (id: string) => Promise<unknown>
}

interface MoveBatch {operations: OriginalOperation[]; job: OriginalJob | null}

export interface BulkMoveState {
  total: number
  /** Files whose current location is not known yet, or could not be read last time. */
  unresolved: MoveRequest[]
  batches: MoveBatch[]
  names: Map<number, string>
  errors: Map<number, string>
  movedIds: Set<number>
}

export interface BulkMoveProgress {moved: number; processed: number; total: number; percent: number; fileName: string}

export interface BulkMoveResult {
  movedIds: number[]
  failed: Array<{id: number; name: string; error: string}>
  /** Never started: the user stopped, or a problem affects every following file. */
  remainingIds: number[]
  stopped: boolean
  /** The server no longer answers; the running job may still finish there. */
  lost: boolean
  totalBytes: number
}

const LOOKUP_SIZE = 500
/** A job is saved and polled as a whole, so moderate batches keep both cheap. */
const BATCH_SIZE = 200
const POLL_MS = 600
const MAX_LOST_POLLS = 10

const finished = (item: OriginalItem) => item.state === 'completed' || item.state === 'skipped'
const active = (job: OriginalJob) => job.state === 'queued' || job.state === 'running' || job.state === 'awaiting_upload'

export function createBulkMove(items: readonly MoveRequest[]): BulkMoveState {
  const group = globalThis.crypto?.randomUUID?.() ?? Date.now().toString(36) + Math.random().toString(36)
  const unique = [...new Map(items.map(item => [item.id, item])).values()].map(item =>
    item.organize ? {...item, organize: {...item.organize, group}} : item)
  return {total: unique.length, unresolved: unique, batches: [], names: new Map(), errors: new Map(), movedIds: new Set()}
}

export function moveOperation(item: MoveRequest, info: OriginalSourceInfo): OriginalOperation {
  if (item.restore) return {
    kind: 'move', mediaId: item.id, undoMove: item.restore.ref, conflict: 'fail', target: {key: item.restore.path},
  }
  const drive = info.provider === 'gdrive'
  const separator = item.folder.includes('\\') ? '\\' : '/'
  return {
    kind: 'move',
    ...(item.organize && {organize: item.organize}),
    mediaId: item.id,
    conflict: 'fail',
    target: {
      connectionId: info.source.connectionId,
      key: drive ? item.folder : item.folder.replace(/[/\\]+$/, '') + separator + info.name,
      ...(drive ? {name: info.name} : {}),
    },
  }
}

/** Runs (or continues) a move. Safe to call again with the same state after a stop or a failure. */
export async function runBulkMove(state: BulkMoveState, options: {
  api: BulkMoveApi
  conflict?: OriginalOperation['conflict']
  shouldStop?: () => boolean
  onProgress?: (progress: BulkMoveProgress) => void
  onMoved?: (ids: number[]) => void
  wait?: (ms: number) => Promise<void>
}): Promise<BulkMoveResult> {
  const {api, conflict = 'fail', onProgress, onMoved} = options
  const shouldStop = options.shouldStop ?? (() => false)
  const wait = options.wait ?? (ms => new Promise<void>(resolve => { setTimeout(resolve, ms) }))
  let lost = false
  let halted = false

  state.errors.clear()

  const lookup = state.unresolved
  state.unresolved = []
  const operations: OriginalOperation[] = []
  for (let offset = 0; offset < lookup.length; offset += LOOKUP_SIZE) {
    const chunk = lookup.slice(offset, offset + LOOKUP_SIZE)
    if (halted || shouldStop()) { state.unresolved.push(...chunk); continue }
    try {
      const {data} = await api.sources(chunk.map(item => item.id))
      const byId = new Map(data.items.map(item => [item.mediaId, item]))
      for (const item of chunk) {
        const found = byId.get(item.id)
        if (found?.info) {
          state.names.set(item.id, found.info.name)
          operations.push(moveOperation(item, found.info))
        } else {
          state.errors.set(item.id, found?.error || 'not_found')
          state.unresolved.push(item)
        }
      }
    } catch (error) {
      console.error(error)
      state.unresolved.push(...chunk)
      lost = halted = true
    }
  }
  for (let offset = 0; offset < operations.length; offset += BATCH_SIZE) {
    state.batches.push({operations: operations.slice(offset, offset + BATCH_SIZE), job: null})
  }

  const collect = (batch: MoveBatch) => {
    const moved: number[] = []
    for (const item of batch.job?.items ?? []) {
      if (!item.mediaId) continue
      // "skipped" leaves the file where it was, so it is neither moved nor failed.
      if (item.state === 'completed' && !state.movedIds.has(item.mediaId)) {
        state.movedIds.add(item.mediaId)
        moved.push(item.mediaId)
      }
    }
    if (moved.length) onMoved?.(moved)
  }

  const report = (batch: MoveBatch) => {
    if (!onProgress) return
    const items = batch.job?.items ?? []
    const current = items.find(item => item.state === 'running')
    const failed = state.errors.size + state.batches.reduce((sum, entry) =>
      sum + (entry.job?.items.filter(item => item.state === 'failed').length ?? 0), 0)
    const processed = Math.min(state.total, state.movedIds.size + failed)
    const part = current?.total ? Math.min(1, current.bytes / current.total) : 0
    onProgress({
      moved: state.movedIds.size,
      processed,
      total: state.total,
      percent: Math.min(99, (processed + part) / Math.max(1, state.total) * 100),
      fileName: (current?.mediaId && state.names.get(current.mediaId)) || '',
    })
  }

  const drive = async (batch: MoveBatch) => {
    if (!batch.job) {
      batch.job = (await api.create(batch.operations.map(item => ({...item, conflict})), {continueOnError: true})).data
    } else {
      // The state may be stale after a lost connection: ask before deciding to retry.
      batch.job = (await api.job(batch.job.id)).data
      if (batch.job.state === 'failed' || batch.job.state === 'interrupted') {
        batch.job = (await api.retry(batch.job.id, conflict)).data
      }
    }
    let misses = 0
    let cancelSent = false
    collect(batch)
    report(batch)
    while (active(batch.job)) {
      if (shouldStop() && !cancelSent) {
        cancelSent = true
        await api.cancel(batch.job.id).catch(error => { console.error(error); cancelSent = false })
      }
      await wait(POLL_MS)
      try {
        batch.job = (await api.job(batch.job.id)).data
        misses = 0
      } catch (error) {
        if (++misses >= MAX_LOST_POLLS) throw error
        continue
      }
      collect(batch)
      report(batch)
    }
  }

  for (const batch of state.batches) {
    if (batch.job?.state === 'completed') continue
    if (halted || shouldStop()) break
    try {
      await drive(batch)
    } catch (error) {
      console.error(error)
      lost = halted = true
      break
    }
    // The server gives up on a whole job only for problems every other file would hit too.
    if (batch.job?.items.some(item => item.state === 'pending')) halted = true
  }

  const failed: BulkMoveResult['failed'] = [...state.errors].map(([id, error]) => ({id, name: state.names.get(id) || `#${id}`, error}))
  const remainingIds = state.unresolved.filter(item => !state.errors.has(item.id)).map(item => item.id)
  let totalBytes = 0
  for (const batch of state.batches) {
    if (!batch.job) {
      remainingIds.push(...batch.operations.map(item => item.mediaId!))
      continue
    }
    for (const item of batch.job.items) {
      const id = item.mediaId!
      if (item.state === 'completed') totalBytes += item.total
      if (finished(item)) continue
      if (item.state === 'failed' && item.error !== 'cancelled') {
        failed.push({id, name: state.names.get(id) || `#${id}`, error: item.error || 'operation_failed'})
      } else remainingIds.push(id)
    }
  }
  return {movedIds: [...state.movedIds], failed, remainingIds, stopped: shouldStop() && remainingIds.length > 0, lost, totalBytes}
}

/** Failure reasons with counts, most frequent first. */
export function groupMoveErrors(failed: BulkMoveResult['failed']): Array<{error: string; count: number}> {
  const counts = new Map<string, number>()
  for (const {error} of failed) counts.set(error, (counts.get(error) ?? 0) + 1)
  return [...counts].map(([error, count]) => ({error, count})).sort((a, b) => b.count - a.count)
}
