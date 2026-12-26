import {reactive} from 'vue'
import {tasksApi} from '@/services/typedApi/tasks'
import {setNotification} from '@/services/notificationService'
import {isElectron} from '@/services/electronBridge'
import {openPath} from '@/services/shellService'
import {notifyMediaAdded} from '@/composable/mediaAddedSync'
import {useAppStore} from '@/stores/app'
import {useTasksStore} from '@/stores/tasks'
import {useDialogsStore} from '@/stores/dialogs'
import type {MediaItem} from '@/types/stores'
import type {VideoUpscaleJobResponse} from '@shared/api/payloads'

type Job = VideoUpscaleJobResponse
type Entry = Job['items'][number]
export type Translate = (key: string, params?: Record<string, unknown>) => string

const POLL_MS = 1000
const MAX_LOST_POLLS = 10
/** Finished jobs stay viewable from their result notification; older ones are forgotten. */
const KEEP_FINISHED = 10
const ACTIVE_ENTRY: ReadonlySet<Entry['status']> = new Set(['downloading', 'running', 'encoding'])

/** Latest known state of the jobs this page follows; the dialog renders from here. */
export const upscaleJobs = reactive(new Map<string, Job>())
/** Jobs stopped from this page: their cancellation is not reported again. */
export const cancellingUpscaleJobs = reactive(new Set<string>())
/** The selection a job was started from, so its dialog can go back to the settings. */
const jobItems = new Map<string, MediaItem[]>()
const followed = new Set<string>()

export function isUpscaleJobActive(job: Pick<Job, 'status'>): boolean {
  return !['done', 'cancelled', 'error'].includes(job.status)
}

export function upscaleCurrentEntry(job: Job): Entry | undefined {
  return job.items.find((entry) => ACTIVE_ENTRY.has(entry.status)) ?? job.items.find((entry) => entry.status === 'queued') ?? job.items[0]
}

/** The engine download has its own percentage; otherwise the mean of every video. Undefined: nothing measurable yet. */
export function upscaleJobProgress(job: Job): number | undefined {
  const entry = upscaleCurrentEntry(job)
  if (entry?.status === 'downloading') return entry.downloadPercent ?? undefined
  if (!job.items.length) return undefined
  const sum = job.items.reduce((total, item) => total + (['done', 'error', 'cancelled'].includes(item.status) ? 100 : item.progress || 0), 0)
  const value = sum / job.items.length
  return value > 0 || !isUpscaleJobActive(job) ? Math.min(100, value) : undefined
}

export function formatUpscaleEta(seconds: number, t: Translate): string {
  const value = Math.max(0, Math.round(seconds))
  if (value < 60) return t('video_conversion.eta_seconds', {seconds: value})
  if (value < 3600) return t('video_conversion.eta_minutes', {minutes: Math.floor(value / 60), seconds: value % 60})
  return t('video_upscale.eta_hours', {hours: Math.floor(value / 3600), minutes: Math.floor((value % 3600) / 60)})
}

export function formatPreviewLength(seconds: number, t: Translate): string {
  return seconds >= 60 && seconds % 60 === 0
    ? t('video_upscale.preview_minutes', {minutes: seconds / 60})
    : t('video_upscale.preview_seconds', {seconds})
}

export function fileName(filePath: string): string {
  return filePath.split(/[/\\]/).filter(Boolean).pop() || filePath
}

/** True when the decoder produced a few more frames than the duration × fps estimate. */
export function isUpscaleEntryFinalizing(entry: Pick<Entry, 'status' | 'framesDone' | 'framesTotal'>): boolean {
  return entry.status === 'running' && Boolean(entry.framesTotal && (entry.framesDone || 0) > entry.framesTotal)
}

/** One line of what a video is doing right now. */
export function upscaleEntryText(entry: Entry, t: Translate, options: {frames?: boolean} = {}): string {
  if (isUpscaleEntryFinalizing(entry)) return t('video_upscale.status_encoding')
  const parts = [t(`video_upscale.status_${entry.status}`)]
  if (entry.status === 'downloading' && entry.downloadPercent != null) parts.push(`${entry.downloadPercent}%`)
  if (options.frames !== false && entry.status === 'running' && entry.framesTotal) parts.push(t('video_upscale.frames', {done: entry.framesDone || 0, total: entry.framesTotal}))
  if (entry.status === 'running' && entry.etaSeconds != null) parts.push(t('video_upscale.eta', {eta: formatUpscaleEta(entry.etaSeconds, t)}))
  return parts.join(' · ')
}

/** What the Tasks card of a job shows: status and ETA come before the file name so a long name never hides the time left. */
export function upscaleTaskView(job: Job, t: Translate) {
  const entry = upscaleCurrentEntry(job)
  const finished = job.items.filter((item) => !ACTIVE_ENTRY.has(item.status) && item.status !== 'queued').length
  const parts = [
    job.items.length > 1 ? `${Math.min(job.items.length, finished + 1)} / ${job.items.length}` : '',
    entry ? upscaleEntryText(entry, t, {frames: false}) : '',
    entry && entry.status !== 'downloading' ? fileName(entry.path) : '',
  ]
  return {
    title: job.preview ? t('video_upscale.task_preview', {length: formatPreviewLength(job.preview, t)}) : t('video_upscale.title'),
    subtitle: parts.filter(Boolean).join(' · '),
    progress: upscaleJobProgress(job),
    actionLabel: t(entry?.status === 'downloading' ? 'video_upscale.cancel_download' : 'video_upscale.cancel'),
  }
}

function remember(job: Job) {
  upscaleJobs.set(job.id, job)
  const finished = [...upscaleJobs.values()].filter((item) => !isUpscaleJobActive(item))
  for (const old of finished.slice(0, Math.max(0, finished.length - KEEP_FINISHED))) {
    upscaleJobs.delete(old.id)
    jobItems.delete(old.id)
  }
}

async function loadTranslate(): Promise<Translate> {
  try {
    const {i18n} = await import('@/i18n/loadLocale')
    return (key, params = {}) => String(i18n.global.t(key, params))
  } catch {
    return (key) => key
  }
}

export function openUpscaleJob(jobId: string): void {
  useDialogsStore().openVideoUpscaleJob(jobId, jobItems.get(jobId))
}

export async function cancelUpscaleJob(jobId: string): Promise<void> {
  if (cancellingUpscaleJobs.has(jobId)) return
  cancellingUpscaleJobs.add(jobId)
  try {
    await tasksApi.cancelUpscale(jobId)
  } catch (error) {
    cancellingUpscaleJobs.delete(jobId)
    throw error
  }
}

function notifyResult(job: Job, t: Translate) {
  const added = job.items.map((item) => Number(item.mediaId)).filter((id) => id > 0)
  if (added.length) notifyMediaAdded(added)
  if (job.status === 'cancelled' && cancellingUpscaleJobs.has(job.id)) return
  const done = job.items.filter((item) => item.status === 'done')
  const errors = job.items.filter((item) => item.status === 'error')
  const output = done.length === 1 ? done[0].outputPath : undefined
  const fileActions = output && isElectron() ? [
    {id: 'play', text: t('video_upscale.open_file'), icon: 'play-circle-outline', action: () => { void openPath(output).catch(() => {}) }},
    {id: 'reveal', text: t('player.trim.open_folder'), icon: 'folder-open-outline', action: () => { void openPath(output, true).catch(() => {}) }},
  ] : []
  const length = job.preview ? formatPreviewLength(job.preview, t) : ''
  setNotification({
    type: errors.length ? 'error' : job.status === 'cancelled' ? 'warning' : 'success',
    icon: 'image-auto-adjust',
    title: job.preview ? t('video_upscale.task_preview', {length}) : t('video_upscale.title'),
    text: job.preview
      ? done.length ? t('video_upscale.preview_ready') : errors[0]?.error || t(`video_upscale.status_${job.items[0]?.status || 'error'}`)
      : t('video_upscale.finished', {done: done.length, errors: errors.length}),
    ...(output ? {filePath: output, revealPath: output} : {}),
    actions: [
      ...fileActions,
      {id: 'details', text: t('video_upscale.open_dialog'), icon: 'open-in-new', hide: true, action: () => openUpscaleJob(job.id)},
    ],
  })
}

/** Jobs live in the server's memory: after its restart nobody will ever finish this one. */
function lostJob(job: Job, t: Translate): Job {
  return {
    ...job,
    status: 'error',
    items: job.items.map((item) => ['done', 'error', 'cancelled'].includes(item.status)
      ? item
      : {...item, status: 'error' as const, etaSeconds: undefined, error: t('video_upscale.job_lost')}),
  }
}

async function follow(initial: Job) {
  const app = useAppStore()
  const tasks = useTasksStore()
  const t = await loadTranslate()
  const library = app.dbPath
  let job = initial
  let misses = 0
  remember(job)
  const taskId = tasks.setTask({
    ...upscaleTaskView(job, t),
    icon: 'image-auto-adjust',
    click: () => openUpscaleJob(job.id),
    clickLabel: t('video_upscale.open_dialog'),
    action: () => { void cancelUpscaleJob(job.id).catch((error) => { console.error(error) }) },
  })
  try {
    while (isUpscaleJobActive(job)) {
      tasks.updateTask(taskId, upscaleTaskView(job, t))
      await new Promise((resolve) => setTimeout(resolve, POLL_MS))
      if (app.dbPath !== library) return
      try {
        const {data} = await tasksApi.getUpscaleJob(job.id)
        if (!data) return
        job = data
        misses = 0
      } catch (error) {
        if (app.dbPath !== library) return
        if ((error as {response?: {status?: number}} | null)?.response?.status === 404) {
          job = lostJob(job, t)
          remember(job)
          break
        }
        // The job goes on on the server; the background tasks poll still shows it.
        if (++misses >= MAX_LOST_POLLS) return
        continue
      }
      if (app.dbPath !== library) return
      remember(job)
    }
  } finally {
    tasks.removeTask(taskId)
  }
  notifyResult(job, t)
  cancellingUpscaleJobs.delete(job.id)
}

/** Shows a job in the Tasks panel until it ends and reports the result, whether or not the dialog stays open. */
export function trackUpscaleJob(job: Job, items: MediaItem[] = []): void {
  if (items.length) jobItems.set(job.id, items.map((item) => ({...item})))
  if (followed.has(job.id) || !isUpscaleJobActive(job)) {
    remember(job)
    return
  }
  followed.add(job.id)
  void follow(job).catch((error) => { console.error(error) }).finally(() => { followed.delete(job.id) })
}

/** Server task ids of the jobs this page already shows with its own controls. */
export function isUpscaleTaskFollowedHere(serverTaskId: string): boolean {
  return serverTaskId.startsWith('videoUpscale:') && followed.has(serverTaskId.slice('videoUpscale:'.length))
}

/** Picks up jobs that were already running when the page or the library was opened. */
export async function resumeUpscaleJobs(): Promise<void> {
  const app = useAppStore()
  const library = app.dbPath
  try {
    const {data} = await tasksApi.listUpscaleJobs()
    if (app.dbPath !== library) return
    for (const job of data) trackUpscaleJob(job)
  } catch {
    // The backend can be briefly unavailable while switching libraries.
  }
}
