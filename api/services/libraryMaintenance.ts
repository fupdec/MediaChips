import {HttpError} from '../types/errors'
import {AsyncLocalStorage} from 'node:async_hooks'

type Lease = {active: boolean; generation: number}
const context = new AsyncLocalStorage<Lease>()
const active = new Set<Lease>()
/** Set inside the action that holds the library exclusively (restore, import or compaction). */
const exclusiveContext = new AsyncLocalStorage<boolean>()
let generation = 0
type ExclusiveKind = 'restore' | 'import' | 'compact'
let exclusive: ExclusiveKind | null = null
const restoreListeners = new Set<() => void>()
export function onLibraryRestoreStart(listener: () => void) {
  restoreListeners.add(listener)
  return () => { restoreListeners.delete(listener) }
}
export const bindLibraryOperation = AsyncLocalStorage.bind
const idle = new Set<() => void>()
export const libraryRestoringError = () => Object.assign(new HttpError(409, 'Library restoration is in progress. Try again after it finishes.', {code: 'library_restoring'}), {code: 'library_restoring'})
export const libraryImportingError = () => Object.assign(new HttpError(409, 'A library import is in progress. Try again after it finishes.', {code: 'library_importing'}), {code: 'library_importing'})
export const libraryCompactingError = () => Object.assign(new HttpError(409, 'The library database is being compacted. Try again after it finishes.', {code: 'library_compacting'}), {code: 'library_compacting'})
const blockedError = () => exclusive === 'import' ? libraryImportingError() : exclusive === 'compact' ? libraryCompactingError() : libraryRestoringError()
/** True while a restore, an import or a compaction holds the library: watchers and periodic workers stand by. */
export const isLibraryRestoring = () => exclusive !== null

/** Late callbacks from disconnected clients must not write to a restored library. */
export function assertLibraryOperationCurrent() {
  const lease = context.getStore()
  if (lease && lease.generation !== generation) {
    throw new HttpError(409, 'The library has changed. Retry the operation.', {code: 'library_changed'})
  }
  if (exclusive && !lease?.active && !exclusiveContext.getStore()) throw blockedError()
}

export function assertLibraryOperationAllowed() {
  assertLibraryOperationCurrent()
  if (exclusive && !context.getStore()?.active) throw blockedError()
}

/** A running operation may finish its nested work while restoration drains it. */
export function beginLibraryOperation() {
  assertLibraryOperationAllowed()
  const lease: Lease = {active: true, generation}
  active.add(lease)
  const release = () => {
    if (!lease.active) return
    lease.active = false
    active.delete(lease)
    if (!active.size) for (const notify of [...idle]) notify()
  }
  return {release, run<T>(action: () => T): T { return context.run(lease, action) }}
}

export async function runLibraryOperation<T>(action: () => T | Promise<T>): Promise<T> {
  const lease = beginLibraryOperation()
  try { return await lease.run(action) } finally { lease.release() }
}

/** Periodic workers skip this pass and resume on their next scheduled tick. */
export async function runLibraryBackgroundTask(action: () => unknown | Promise<unknown>): Promise<void> {
  if (exclusive && !context.getStore()?.active) return
  await runLibraryOperation(action)
}

/**
 * Holds the library for one action: new work is blocked before waiting, running work gets
 * `timeoutMs` to finish, and nothing is touched if it does not. A restore also stops watchers and
 * long jobs and invalidates late callbacks, since the library underneath them is replaced.
 */
export async function withExclusiveLibraryOperation<T>(kind: ExclusiveKind, action: () => Promise<T>, timeoutMs = 30_000): Promise<T> {
  if (exclusive) throw blockedError()
  exclusive = kind
  try {
    if (kind === 'restore') for (const listener of [...restoreListeners]) listener()
    if (active.size) await new Promise<void>((resolve, reject) => {
      const done = () => { clearTimeout(timer); idle.delete(done); resolve() }
      const timer = setTimeout(() => {
        idle.delete(done)
        const message = {
          restore: 'Library operations are still running. Wait for them to finish and retry restoration.',
          import: 'Library operations are still running. Wait for them to finish and retry the import.',
          compact: 'Library operations are still running. Wait for them to finish and retry compacting.',
        }[kind]
        reject(Object.assign(new HttpError(409, message, {code: 'library_busy'}), {code: 'library_busy'}))
      }, timeoutMs)
      idle.add(done)
    })
    if (kind === 'restore') generation += 1
    return await exclusiveContext.run(true, action)
  } finally { exclusive = null }
}

export function withLibraryRestore<T>(action: () => Promise<T>, timeoutMs = 30_000): Promise<T> {
  return withExclusiveLibraryOperation('restore', action, timeoutMs)
}
