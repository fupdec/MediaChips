import path from 'path'
import os from 'os'
import fs from 'fs'
import {createHash, randomUUID} from 'crypto'
import watcher from '@parcel/watcher'
import {isPathUnderExcluded} from '../../api/utils/watchedFolderExcludes'
import {normalizeMediaPath} from '../../api/utils/normalizeUserPath'
import {
  needsPollingForPath,
  stabilityThresholdMs,
} from '../../api/utils/watchPathHints'

export type FolderWatcherEvent = 'add' | 'change' | 'unlink' | 'ready' | 'error'

type Listener = (...args: unknown[]) => void

export type WatchFoldersInput = {
  /** Absolute folder roots to watch (one subscription / poller each). */
  folderPaths: string[]
  /** Extensions per folder path (no leading dot), as built by the WS client. */
  extensionsByFolder: Record<string, string[]>
  excludedPaths?: string[]
}

/**
 * Thin EventEmitter-like wrapper around @parcel/watcher that mirrors the
 * chokidar surface used by watcherWsHandler: add / unlink / ready / error / close.
 *
 * - Folder roots only (chokidar ≥4 dropped globs).
 * - Extension + exclude + dotfile filtering in JS.
 * - awaitWriteFinish-style settle on create.
 * - Network /Volumes / UNC → snapshot polling via getEventsSince.
 */
export class ParcelFolderWatcher {
  private listeners = new Map<FolderWatcherEvent, Listener[]>()
  private subscriptions: Array<{unsubscribe: () => Promise<void>}> = []
  private pollTimers = new Map<string, ReturnType<typeof setTimeout>>()
  private snapshotFiles = new Set<string>()
  private pendingCreates = new Map<string, ReturnType<typeof setTimeout>>()
  private pendingAdds = new Set<string>()
  private closed = false
  private readyEmitted = false
  private readonly excluded: string[]
  private readonly extByFolder: Array<{root: string; rootKey: string; exts: Set<string>}>

  constructor(private readonly input: WatchFoldersInput) {
    this.excluded = (input.excludedPaths || [])
      .map((item) => normalizeMediaPath(item))
      .filter(Boolean)

    this.extByFolder = Object.entries(input.extensionsByFolder || {}).map(([root, exts]) => {
      const normalized = normalizeMediaPath(root) || root
      return {
        root: normalized,
        rootKey: normalized.replace(/\\/g, '/').toLowerCase().replace(/\/+$/, ''),
        exts: new Set((exts || []).map((ext) => String(ext || '').replace(/^\./, '').toLowerCase())),
      }
    })
  }

  on(event: FolderWatcherEvent, listener: Listener): this {
    const list = this.listeners.get(event) || []
    list.push(listener)
    this.listeners.set(event, list)
    return this
  }

  private emit(event: FolderWatcherEvent, ...args: unknown[]): void {
    for (const listener of this.listeners.get(event) || []) {
      try {
        listener(...args)
      } catch (error) {
        console.error('ParcelFolderWatcher listener error:', error)
      }
    }
  }

  async start(): Promise<void> {
    const roots = [...new Set(
      (this.input.folderPaths.length
        ? this.input.folderPaths
        : Object.keys(this.input.extensionsByFolder || {})
      ).map((item) => normalizeMediaPath(item) || item).filter(Boolean),
    )]

    if (!roots.length) {
      this.emitReady()
      return
    }

    await Promise.all(roots.map((root) => this.watchRoot(root)))
    // Ready is emitted via notifyReady() after the handler attaches listeners.
  }

  /** Call after `.on('ready', …)` so the handler does not miss the event. */
  notifyReady(): void {
    this.emitReady()
  }

  private async watchRoot(root: string): Promise<void> {
    if (needsPollingForPath(root)) {
      await this.startPolling(root)
      return
    }

    try {
      const subscription = await watcher.subscribe(
        root,
        (err, events) => {
          if (this.closed) return
          if (err) {
            this.emit('error', err)
            return
          }
          this.handleNativeEvents(events || [], root)
        },
        {ignore: ['**/.*', '**/.*/**']},
      )
      this.subscriptions.push(subscription)
    } catch (error) {
      // Fall back to polling when native subscribe fails (some network mounts).
      console.warn('Parcel subscribe failed, falling back to polling:', root, error)
      await this.startPolling(root)
    }
  }

  private async startPolling(root: string): Promise<void> {
    const snapshotPath = snapshotFileFor(root)
    this.snapshotFiles.add(snapshotPath)
    const startedAt = Date.now()
    try {
      await watcher.writeSnapshot(root, snapshotPath)
    } catch (error) {
      this.emit('error', error)
      return
    }
    this.scheduleNextPoll(root, snapshotPath, Date.now() - startedAt)
  }

  /** The next pass waits for the previous one: a big network folder takes longer to read than the interval. */
  private scheduleNextPoll(root: string, snapshotPath: string, lastPassMs: number): void {
    if (this.closed) {
      this.removeSnapshots()
      return
    }
    this.pollTimers.set(root, setTimeout(() => {
      const startedAt = Date.now()
      void this.pollOnce(root, snapshotPath)
        .then(() => this.scheduleNextPoll(root, snapshotPath, Date.now() - startedAt))
    }, nextPollDelayMs(lastPassMs)))
  }

  private async pollOnce(root: string, snapshotPath: string): Promise<void> {
    if (this.closed) return
    const nextSnapshot = `${snapshotPath}.next`
    this.snapshotFiles.add(nextSnapshot)
    try {
      // The new snapshot comes first. In the other order a file created between the two
      // calls is in the snapshot but in no event; now it is at worst reported twice.
      await watcher.writeSnapshot(root, nextSnapshot)
      const events = await watcher.getEventsSince(root, snapshotPath)
      await fs.promises.rename(nextSnapshot, snapshotPath)
      if (!this.closed) this.handleNativeEvents(events || [], root)
    } catch (error) {
      if (!this.closed) this.emit('error', error)
    }
  }

  private removeSnapshots(): void {
    for (const file of this.snapshotFiles) fs.rm(file, {force: true}, () => {})
  }

  private handleNativeEvents(
    events: Array<{type: string; path: string}>,
    root: string,
  ): void {
    const settleMs = stabilityThresholdMs(needsPollingForPath(root))

    for (const event of events) {
      const filePath = event.path
      if (!filePath || this.shouldIgnore(filePath)) continue
      if (!this.matchesWatchedExtension(filePath)) continue

      if (event.type === 'create') {
        this.queueCreate(filePath, settleMs)
      } else if (event.type === 'update') {
        this.queueCreate(filePath, settleMs, 'change')
      } else if (event.type === 'delete') {
        this.cancelCreate(filePath)
        this.emit('unlink', filePath)
      }
    }
  }

  private queueCreate(filePath: string, settleMs: number, event: 'add' | 'change' = 'add'): void {
    const settledEvent = event === 'add' || this.pendingAdds.has(filePath) ? 'add' : 'change'
    this.cancelCreate(filePath)
    if (settledEvent === 'add') this.pendingAdds.add(filePath)
    const timer = setTimeout(() => {
      this.pendingCreates.delete(filePath)
      this.pendingAdds.delete(filePath)
      if (this.closed) return
      // File may have been deleted during settle.
      try {
        if (!fs.existsSync(filePath)) return
      } catch {
        return
      }
      this.emit(settledEvent, filePath)
    }, settleMs)
    this.pendingCreates.set(filePath, timer)
  }

  private cancelCreate(filePath: string): void {
    this.pendingAdds.delete(filePath)
    const timer = this.pendingCreates.get(filePath)
    if (timer) {
      clearTimeout(timer)
      this.pendingCreates.delete(filePath)
    }
  }

  private shouldIgnore(filePath: string): boolean {
    if (/(^|[\/\\])\../.test(filePath)) return true
    return isPathUnderExcluded(filePath, this.excluded)
  }

  private matchesWatchedExtension(filePath: string): boolean {
    if (!this.extByFolder.length) return true

    const normalized = normalizeMediaPath(filePath) || filePath
    const key = normalized.replace(/\\/g, '/').toLowerCase()
    const ext = path.extname(normalized).replace(/^\./, '').toLowerCase()
    if (!ext) return false

    let best: {rootKey: string; exts: Set<string>} | null = null
    for (const entry of this.extByFolder) {
      if (key === entry.rootKey || key.startsWith(`${entry.rootKey}/`)) {
        if (!best || entry.rootKey.length > best.rootKey.length) {
          best = entry
        }
      }
    }
    if (!best) return false
    return best.exts.has(ext)
  }

  private emitReady(): void {
    if (this.readyEmitted || this.closed) return
    this.readyEmitted = true
    this.emit('ready')
  }

  async close(): Promise<void> {
    this.closed = true
    for (const timer of this.pendingCreates.values()) clearTimeout(timer)
    this.pendingCreates.clear()
    this.pendingAdds.clear()
    for (const timer of this.pollTimers.values()) clearTimeout(timer)
    this.pollTimers.clear()
    this.removeSnapshots()

    await Promise.all(this.subscriptions.map(async (sub) => {
      try {
        await sub.unsubscribe()
      } catch {
        // ignore
      }
    }))
    this.subscriptions = []
  }
}

const POLL_MIN_MS = 1000
const POLL_MAX_MS = 60_000

/** Rests four times as long as the pass took, so polling keeps a slow disk busy a fifth of the time at most. */
export function nextPollDelayMs(lastPassMs: number): number {
  return Math.min(POLL_MAX_MS, Math.max(POLL_MIN_MS, lastPassMs * 4))
}

export async function watchFolders(input: WatchFoldersInput): Promise<ParcelFolderWatcher> {
  const instance = new ParcelFolderWatcher(input)
  await instance.start()
  return instance
}

function snapshotFileFor(root: string): string {
  const hash = createHash('sha1').update(root).digest('hex').slice(0, 16)
  // Unique per watcher: two clients sharing one file would swallow each other's events.
  return path.join(os.tmpdir(), `mediachips-watch-${hash}-${randomUUID().slice(0, 8)}.txt`)
}
