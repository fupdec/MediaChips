import fs from 'node:fs'
import path from 'node:path'
import {Worker} from 'node:worker_threads'
import type {ApiDb} from '../types/db'
import {runLibraryBackgroundTask} from './libraryMaintenance'
import {
  RISK_SNAPSHOT_REUSE_MS,
  SNAPSHOT_INTERVAL_MS,
  SNAPSHOT_PREFIX,
  listSnapshotEntries,
  newestSnapshotAge,
  selectSnapshotsToRemove,
  snapshotFileName,
  type SnapshotReason,
} from './librarySnapshotRotation'
import {writeLibrarySnapshot, type SnapshotWriteResult} from './librarySnapshotWrite'

/**
 * Small automatic copies of the library database, made without the user asking: every few hours
 * while the app runs, and right before operations that delete or merge a lot (emptying the trash,
 * merging tags or categories, restoring a backup). They cover a crash, a power cut that damages
 * the database, or a step the user regrets. Only the database is copied (media/meta files are not).
 */

export const AUTO_SNAPSHOT_DIR = path.join('backups', 'auto')
/** Space the disk keeps free after a snapshot (the uncompressed working copy included). */
export const SNAPSHOT_FREE_SPACE_MARGIN = 2 * 1024 ** 3
const FIRST_CHECK_DELAY_MS = 5 * 60_000
const CHECK_EVERY_MS = 30 * 60_000

export type SnapshotOutcome =
  | {status: 'created'; file: string; bytes: number}
  | {status: 'skipped'; reason: 'no-library' | 'recent' | 'low-disk-space'}
  | {status: 'corrupt'; detail: string}

type Writer = (dbPath: string, file: string, onCopied: () => void) => Promise<SnapshotWriteResult>

export type SnapshotOptions = {
  /** Skip when the newest snapshot is younger than this. */
  reuseWithinMs?: number
  /** Called once the live database has been read (or the snapshot was skipped or failed). */
  onCopied?: () => void
  now?: () => number
  freeBytes?: (directory: string) => number
  writer?: Writer
}

/** Off in unit tests unless a test turns it on; `MEDIA_CHIPS_AUTO_SNAPSHOTS=0` turns it off anywhere. */
export function automaticSnapshotsEnabled(): boolean {
  const flag = process.env.MEDIA_CHIPS_AUTO_SNAPSHOTS
  if (flag === '0') return false
  return !process.env.VITEST || flag === '1'
}

function freeBytes(directory: string): number {
  const stats = fs.statfsSync(directory)
  return Number(stats.bavail) * Number(stats.bsize)
}

function workerScript(): string {
  return path.join(__dirname, '../workers/librarySnapshotWorker.js')
}

/** VACUUM and gzip of a large library take seconds; a worker keeps the server responsive meanwhile. */
function writeInWorker(dbPath: string, file: string, onCopied: () => void): Promise<SnapshotWriteResult> {
  const script = workerScript()
  if (!fs.existsSync(script)) return writeLibrarySnapshot(dbPath, file, onCopied)
  return new Promise((resolve, reject) => {
    let started = false
    let settled = false
    const settle = (action: () => void) => {
      if (settled) return
      settled = true
      onCopied()
      action()
    }
    // A worker that cannot start (a packaged build that cannot load it) must not cost the snapshot.
    const failed = (error: Error) => {
      if (!started && !settled) {
        settled = true
        writeLibrarySnapshot(dbPath, file, onCopied).then(resolve, reject)
      } else settle(() => reject(error))
    }
    let worker: Worker
    try {
      worker = new Worker(script, {workerData: {dbPath, file}})
    } catch (error) {
      failed(error instanceof Error ? error : new Error(String(error)))
      return
    }
    worker.on('message', (message: {type: string; result?: SnapshotWriteResult; message?: string}) => {
      started = true
      if (message.type === 'copied') onCopied()
      else if (message.type === 'done' && message.result) settle(() => resolve(message.result!))
      else if (message.type === 'error') settle(() => reject(new Error(message.message)))
    })
    worker.on('error', (error: unknown) => failed(error instanceof Error ? error : new Error(String(error))))
    worker.on('exit', code => failed(new Error(`Snapshot worker exited with code ${code}`)))
  })
}

/** Working files of a snapshot that a crash or power cut interrupted; the raw copy is as large as the library. */
function removeLeftovers(directory: string) {
  for (const name of fs.readdirSync(directory)) {
    if (name.startsWith(SNAPSHOT_PREFIX) && /\.(tmp|partial)$/.test(name)) fs.rmSync(path.join(directory, name), {force: true})
  }
}

let current: {copied: Promise<void>; done: Promise<SnapshotOutcome>} | null = null

export async function createLibrarySnapshot(libraryDir: string, reason: SnapshotReason, options: SnapshotOptions = {}): Promise<SnapshotOutcome> {
  let copiedCalled = false
  const onCopied = () => {
    if (copiedCalled) return
    copiedCalled = true
    options.onCopied?.()
  }
  // A snapshot that is already being written was taken before whatever the caller does next.
  if (current) {
    const running = current
    await running.copied
    onCopied()
    return {status: 'skipped', reason: 'recent'}
  }
  let markCopied = () => {}
  const copied = new Promise<void>(resolve => { markCopied = resolve })
  const done = (async (): Promise<SnapshotOutcome> => {
    try {
      const dbPath = path.join(libraryDir, 'db.sqlite')
      if (!fs.existsSync(dbPath)) return {status: 'skipped', reason: 'no-library'}
      const directory = path.join(libraryDir, AUTO_SNAPSHOT_DIR)
      fs.mkdirSync(directory, {recursive: true})
      removeLeftovers(directory)
      const now = options.now ?? Date.now
      if (options.reuseWithinMs !== undefined && newestSnapshotAge(listSnapshotEntries(fs.readdirSync(directory)), now()) < options.reuseWithinMs) {
        return {status: 'skipped', reason: 'recent'}
      }
      const size = ['', '-wal'].reduce((sum, suffix) => {
        try { return sum + fs.statSync(dbPath + suffix).size } catch { return sum }
      }, 0)
      if ((options.freeBytes ?? freeBytes)(directory) < size + SNAPSHOT_FREE_SPACE_MARGIN) return {status: 'skipped', reason: 'low-disk-space'}

      const file = path.join(directory, snapshotFileName(new Date(now()), reason))
      const result = await (options.writer ?? writeInWorker)(dbPath, file, () => { markCopied(); onCopied() })
      if (result.status === 'corrupt') return result
      for (const name of selectSnapshotsToRemove(listSnapshotEntries(fs.readdirSync(directory)), now())) {
        fs.rmSync(path.join(directory, name), {force: true})
      }
      return {status: 'created', file, bytes: result.bytes}
    } finally {
      markCopied()
      onCopied()
    }
  })()
  current = {copied, done}
  try { return await done } finally { current = null }
}

function report(outcome: SnapshotOutcome) {
  if (outcome.status === 'created') console.log('\x1b[36m%s\x1b[0m', `💾 Library snapshot saved: ${outcome.file}`)
  else if (outcome.status === 'corrupt') console.error(`❌ The library database failed an integrity check while making a snapshot (${outcome.detail}). Older snapshots are kept.`)
  else if (outcome.reason === 'low-disk-space') console.warn('⚠️ Not enough free disk space for a library snapshot')
}

/**
 * Called right before an operation that deletes or merges user data. Waits only until the live
 * database has been read (a second or two), never for compression, and never fails the operation.
 */
export async function snapshotBeforeRisk(libraryDir: string | undefined, reason: SnapshotReason): Promise<void> {
  if (!libraryDir || !automaticSnapshotsEnabled()) return
  await new Promise<void>((resolve) => {
    createLibrarySnapshot(libraryDir, reason, {reuseWithinMs: RISK_SNAPSHOT_REUSE_MS, onCopied: resolve})
      .then(report, (error: unknown) => console.warn('⚠️ Library snapshot failed:', error instanceof Error ? error.message : String(error)))
      .finally(resolve)
  })
}

export async function runScheduledSnapshot(db: Pick<ApiDb, 'path'>): Promise<void> {
  const libraryDir = db.path
  if (!libraryDir) return
  try {
    await runLibraryBackgroundTask(async () => {
      report(await createLibrarySnapshot(libraryDir, 'scheduled', {reuseWithinMs: SNAPSHOT_INTERVAL_MS}))
    })
  } catch (error) {
    console.warn('⚠️ Library snapshot failed:', error instanceof Error ? error.message : String(error))
  }
}

let scheduled: NodeJS.Timeout | null = null

/** One timer for the process; it snapshots whichever library is open at each check. */
export function scheduleLibrarySnapshots(db: Pick<ApiDb, 'path'>): void {
  if (scheduled || !automaticSnapshotsEnabled()) return
  const loop = () => {
    void runScheduledSnapshot(db).finally(() => {
      scheduled = setTimeout(loop, CHECK_EVERY_MS)
      scheduled.unref?.()
    })
  }
  scheduled = setTimeout(loop, FIRST_CHECK_DELAY_MS)
  scheduled.unref?.()
}
