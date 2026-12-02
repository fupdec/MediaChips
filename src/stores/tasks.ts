import { defineStore } from 'pinia'
import { getRandomId } from '@/services/formatUtils'
import type { TaskItem } from '@/types/stores'
import { scheduleDesktopChromeSync } from '@/services/desktopChrome'
import { normalizeMdiIconName } from '@/utils/mdiIcon'
import { findHeavyTaskConflict, type HeavyTaskKind } from '@/services/heavyTaskConflict'
import { setNotification } from '@/services/notificationService'

/** A running user-started heavy operation; `token` releases exactly this run. */
export interface HeavyTaskLease {
  token: string
  kind: HeavyTaskKind
}

export interface HeavyTaskCheckOptions {
  /** Tell the user what is in the way (default true). */
  notify?: boolean
  ignoreSameKind?: boolean
}

export function heavyTaskI18nKey(kind: HeavyTaskKind): string {
  return `heavy_tasks.kinds.${kind.replace(':', '_')}`
}

export interface AddedMediaEntry {
  path: string
  mediaId: number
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
  parsingTags: boolean
  suggestedTags: string[]
  addedMediaTypeId: number | null
  addedMediaType: string | null
  detectingFaces: boolean
  faceDetectionProgress: number
  faceDetectionProcessed: number
  faceDetectionTotal: number
  faceDetectionRemaining: number
  facesFound: number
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

/** Loaded lazily: the tasks store is imported almost everywhere and must not pull in i18n. */
async function notifyHeavyTaskBusy(blocking: HeavyTaskKind) {
  const [{translate}, {useSettingsStore}] = await Promise.all([
    import('@/utils/translate'),
    import('@/stores/settings'),
  ])
  const locale = (useSettingsStore().locale || 'en') as import('@/utils/translate').Locale
  setNotification({
    type: 'warning',
    icon: 'timer-sand',
    title: translate('heavy_tasks.busy_title', {}, locale),
    text: translate('heavy_tasks.busy_text', {task: translate(heavyTaskI18nKey(blocking), {}, locale)}, locale),
  })
}

export const useTasksStore = defineStore('useTasksStore', {
  state: () => ({
    list: [] as TaskItem[],
    heavy: [] as HeavyTaskLease[],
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
      parsingTags: false,
      suggestedTags: [],
      addedMediaTypeId: null,
      addedMediaType: null,
      detectingFaces: false,
      faceDetectionProgress: 0,
      faceDetectionProcessed: 0,
      faceDetectionTotal: 0,
      faceDetectionRemaining: 0,
      facesFound: 0,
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
      ),
  },
  actions: {
    /**
     * Claims a slot for a heavy operation. Returns null (and tells the user what is in the way,
     * unless `notify` is false) when a conflicting operation is already running.
     * Release the returned token in a `finally`.
     */
    acquireHeavyTask(kind: HeavyTaskKind, options: HeavyTaskCheckOptions = {}): string | null {
      if (!this.ensureHeavyTaskFree(kind, options)) return null
      const token = `heavy_${getRandomId()}`
      this.heavy.push({token, kind})
      return token
    },
    /** True when `kind` may start now; otherwise tells the user what is in the way (unless `notify` is false). */
    ensureHeavyTaskFree(kind: HeavyTaskKind, options: HeavyTaskCheckOptions = {}): boolean {
      const blocking = this.heavyConflict(kind, options)
      if (!blocking) return true
      if (options.notify !== false) void notifyHeavyTaskBusy(blocking)
      return false
    },
    releaseHeavyTask(token: string | null | undefined) {
      if (!token) return
      const x = this.heavy.findIndex(lease => lease.token === token)
      if (x > -1) this.heavy.splice(x, 1)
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
