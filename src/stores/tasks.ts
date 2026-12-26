import { defineStore } from 'pinia'
import { getRandomId } from '@/services/formatUtils'
import type { TaskItem } from '@/types/stores'
import { scheduleDesktopChromeSync } from '@/services/desktopChrome'
import { normalizeMdiIconName } from '@/utils/mdiIcon'
import { findHeavyTaskConflict, HEAVY_TASK_LEASE_RENEW_MS, type HeavyTaskKind } from '@shared/heavyTaskConflict'
import { setNotification } from '@/services/notificationService'
import { heavyTaskBusyTexts, heavyTaskI18nKey } from '@/services/heavyTaskBusy'

export { heavyTaskI18nKey }

/** A running user-started heavy operation; `token` releases exactly this run. */
export interface HeavyTaskLease {
  token: string
  kind: HeavyTaskKind
  /** The server lease that keeps other tabs and devices out; null when the server could not be asked. */
  serverToken: string | null
}

export interface HeavyTaskCheckOptions {
  /** Tell the user what is in the way (default true). */
  notify?: boolean
  ignoreSameKind?: boolean
}

export interface AddedMediaEntry {
  path: string
  mediaId: number
  /** Type the file was added as; one run can add several types. */
  mediaTypeId?: number
  mediaType?: string | null
}

export interface MediaAddingDuplicate {
  path: string
  duplicate: unknown
}

export interface RemoteMediaAddingProcess {
  source: string
  phase: 'scanning' | 'importing' | 'tagging' | 'resolving'
  stopping: boolean
  skipped: number
  skippedPaths: string[]
  inLibrary: number
  remaining: number
  stop: () => void
  retry: (() => Promise<void>) | null
}

export interface MediaAddingState {
  remoteImport: RemoteMediaAddingProcess | null
  paths: string
  excluded: string
  dialogProcess: boolean
  active: boolean
  stopped: boolean
  finished: boolean
  status: string | null
  processed: string
  progress: number
  current: number
  total: number
  errors: string[]
  duplicates: MediaAddingDuplicate[]
  added: string[]
  /** Total files added in this run (may exceed `added.length` when the list is capped). */
  addedTotal: number
  addedMedia: AddedMediaEntry[]
  suggestedTags: string[]
  addedMediaTypeId: number | null
  addedMediaType: string | null
  /** Task id in the notifications/tasks list for this add run. */
  notificationTaskId: string | null
  media_type_id: number | null
  /**
   * Restrict import to these media-type ids.
   * Empty array = all managed types (video/image/audio/text).
   */
  media_type_ids: number[]
  is_parsing: boolean
  is_check_duplicates: boolean
  /** Skip probe/thumbs; use bulk lite insert. */
  is_fast_import: boolean
  /** True when auto-enabled by file-count threshold (checkbox locked on). */
  fast_import_locked: boolean
  skipFileScan: boolean
  directFiles: string[]
  /** When true, successful adds are queued into the media Inbox pending-review list. */
  fromInbox: boolean
  /**
   * After a successful import, register this folder path as watched.
   */
  watchFolderAfterImport: string | null
}

async function notifyHeavyTaskBusy(blocking: HeavyTaskKind, remote: boolean) {
  const {title, text} = await heavyTaskBusyTexts(blocking, remote)
  setNotification({type: 'warning', icon: 'timer-sand', title, text})
}

/** Loaded lazily so the store (imported almost everywhere) does not pull the HTTP client in. */
const loadHeavyTasksApi = () => import('@/services/typedApi/heavyTasks').then(module => (loadedHeavyTasksApi = module.heavyTasksApi))
/** Known once a lease was taken; a closing page has no time left to import it. */
let loadedHeavyTasksApi: typeof import('@/services/typedApi/heavyTasks').heavyTasksApi | null = null

function errorStatus(error: unknown): number | null {
  const status = (error as {response?: {status?: unknown}} | null)?.response?.status
  return typeof status === 'number' ? status : null
}

function busyBlockedBy(error: unknown): HeavyTaskKind | null {
  if (errorStatus(error) !== 409) return null
  const data = (error as {response?: {data?: {code?: unknown; blockedBy?: unknown}}}).response?.data
  return data?.code === 'heavy_task_busy' && typeof data.blockedBy === 'string' ? data.blockedBy as HeavyTaskKind : null
}

let renewTimer: ReturnType<typeof setInterval> | null = null
let removeUnloadRelease: (() => void) | null = null

export const useTasksStore = defineStore('useTasksStore', {
  state: () => ({
    list: [] as TaskItem[],
    heavy: [] as HeavyTaskLease[],
    /** Heavy tasks other tabs and devices run, from the background-tasks poll. */
    remoteHeavy: [] as HeavyTaskKind[],
    mediaAdding: {
      remoteImport: null,
      paths: '',
      excluded: '',
      dialogProcess: false,
      active: false,
      stopped: false,
      finished: false,
      status: '',
      processed: '',
      progress: 0,
      current: 0,
      total: 0,
      errors: [],
      duplicates: [],
      added: [],
      addedTotal: 0,
      addedMedia: [],
      suggestedTags: [],
      addedMediaTypeId: null,
      addedMediaType: null,
      notificationTaskId: null,
      media_type_id: null,
      media_type_ids: [],
      is_parsing: true,
      is_check_duplicates: true,
      is_fast_import: false,
      fast_import_locked: false,
      skipFileScan: false,
      directFiles: [],
      fromInbox: false,
      watchFolderAfterImport: null,
    } as MediaAddingState,
  }),
  getters: {
    /**
     * The running kind that blocks `kind`, or null when it may start now.
     * `ignoreSameKind` is for work that queues behind its own kind (file moves).
     */
    heavyConflict: (state) => (kind: HeavyTaskKind, options: HeavyTaskCheckOptions = {}): HeavyTaskKind | null =>
      findHeavyTaskConflict(
        state.heavy.map(lease => lease.kind).filter(running => !options.ignoreSameKind || running !== kind),
        kind,
      )
      // Other clients do not share this tab's move queue, so their moves always count.
      ?? findHeavyTaskConflict(state.remoteHeavy, kind),
    /** True when `kind` runs only in another tab or device, not here. */
    isRemoteHeavyKind: (state) => (kind: HeavyTaskKind): boolean =>
      !state.heavy.some(lease => lease.kind === kind) && state.remoteHeavy.includes(kind),
  },
  actions: {
    /**
     * Claims a slot for a heavy operation. Returns null (and tells the user what is in the way,
     * unless `notify` is false) when a conflicting operation is already running.
     * Release the returned token in a `finally`.
     */
    async acquireHeavyTask(kind: HeavyTaskKind, options: HeavyTaskCheckOptions = {}): Promise<string | null> {
      if (!this.ensureHeavyTaskFree(kind, options)) return null
      // Claim the local slot before asking the server, so a double click cannot slip in meanwhile.
      const token = `heavy_${getRandomId()}`
      this.heavy.push({token, kind, serverToken: null})
      try {
        const {data} = await (await loadHeavyTasksApi()).acquire(kind)
        const lease = this.heavy.find(item => item.token === token)
        if (lease) {
          lease.serverToken = data.token
          this.startHeavyLeaseRenewal()
        } else {
          // Released while the request was in flight.
          void loadHeavyTasksApi().then(api => api.release(data.token)).catch(() => {})
        }
      } catch (error) {
        const blockedBy = busyBlockedBy(error)
        if (blockedBy) {
          this.releaseHeavyTask(token)
          if (!this.remoteHeavy.includes(blockedBy)) this.remoteHeavy.push(blockedBy)
          if (options.notify !== false) void notifyHeavyTaskBusy(blockedBy, true)
          return null
        }
        // The server is unreachable or too old to know leases: the local lock still protects this tab.
        console.warn('[heavy-tasks] Server lease unavailable, using the local lock only:', error)
      }
      return token
    },
    /** Keeps this tab's server leases alive; a lease the server forgot (sleep, restart) is taken again. */
    startHeavyLeaseRenewal() {
      if (renewTimer) return
      // Otherwise a reload leaves the leases behind and the server refuses the same user until they expire.
      // The tokens stay: a page restored from the back/forward cache takes its leases again on the next renewal.
      const releaseLeases = () => {
        for (const {serverToken} of this.heavy) if (serverToken) loadedHeavyTasksApi?.releaseOnUnload(serverToken)
      }
      window.addEventListener('pagehide', releaseLeases)
      removeUnloadRelease = () => window.removeEventListener('pagehide', releaseLeases)
      renewTimer = setInterval(() => {
        const leases = this.heavy.filter(lease => lease.serverToken)
        if (!leases.length) {
          this.stopHeavyLeaseRenewal()
          return
        }
        void loadHeavyTasksApi().then(async (api) => {
          const stillHeld = (token: string) => this.heavy.some(item => item.token === token)
          for (const lease of leases) {
            if (!lease.serverToken || !stillHeld(lease.token)) continue
            try {
              await api.renew(lease.serverToken)
            } catch (error) {
              if (errorStatus(error) !== 404 || !stillHeld(lease.token)) continue
              try {
                const {data} = await api.acquire(lease.kind)
                if (stillHeld(lease.token)) lease.serverToken = data.token
                else void api.release(data.token).catch(() => {})
              } catch {
                // Someone else took the slot meanwhile; the running task cannot be stopped from here.
                lease.serverToken = null
              }
            }
          }
        }).catch(() => {})
      }, HEAVY_TASK_LEASE_RENEW_MS)
    },
    stopHeavyLeaseRenewal() {
      if (renewTimer) clearInterval(renewTimer)
      renewTimer = null
      removeUnloadRelease?.()
      removeUnloadRelease = null
    },
    /** True when `kind` may start now; otherwise tells the user what is in the way (unless `notify` is false). */
    ensureHeavyTaskFree(kind: HeavyTaskKind, options: HeavyTaskCheckOptions = {}): boolean {
      const blocking = this.heavyConflict(kind, options)
      if (!blocking) return true
      if (options.notify !== false) void notifyHeavyTaskBusy(blocking, this.isRemoteHeavyKind(blocking))
      return false
    },
    releaseHeavyTask(token: string | null | undefined) {
      if (!token) return
      const x = this.heavy.findIndex(lease => lease.token === token)
      if (x < 0) return
      const [lease] = this.heavy.splice(x, 1)
      if (lease.serverToken) {
        const serverToken = lease.serverToken
        void loadHeavyTasksApi().then(api => api.release(serverToken)).catch(() => {})
      }
      if (!this.heavy.some(item => item.serverToken)) this.stopHeavyLeaseRenewal()
    },
    setTask(data: Partial<TaskItem> = {}) {
      const id = `task_${getRandomId()}`
      const {icon, ...rest} = data
      this.list.push({
        ...rest,
        id,
        icon: icon != null ? normalizeMdiIconName(String(icon), 'cog') : icon,
      })
      scheduleDesktopChromeSync()
      return id
    },
    updateTask(id: string, data: Partial<TaskItem>) {
      const x = this.list.findIndex(i => i.id === id)
      if (x > -1) {
        const patch = {...data}
        if (typeof patch.icon === 'string') {
          patch.icon = normalizeMdiIconName(patch.icon, 'cog')
        }
        for (const k in patch) {
          this.list[x][k] = patch[k]
        }
        scheduleDesktopChromeSync()
      }
    },
    removeTask(id: string) {
      const x = this.list.findIndex(i => i.id === id)
      if (x > -1) {
        this.list.splice(x, 1)
        scheduleDesktopChromeSync()
      }
    },
    /** Keep taskbar/dock progress in sync when media-adding updates progress outside updateTask. */
    syncDesktopChrome() {
      scheduleDesktopChromeSync()
    },
  },
})

export default useTasksStore
