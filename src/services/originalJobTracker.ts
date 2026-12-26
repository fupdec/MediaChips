import {originalOperationsApi} from '@/services/typedApi/originalOperations'
import {isElectron} from '@/services/electronBridge'
import {openPath} from '@/services/shellService'
import {setNotification} from '@/services/notificationService'
import {translateLazy} from '@/services/lazyTranslate'
import {getReadableFileSize} from '@/services/formatUtils'
import {useAppStore} from '@/stores/app'
import {useTasksStore} from '@/stores/tasks'
import type {OriginalItem, OriginalJob} from '@shared/originalOperations'

const POLL_MS = 1000
const MAX_LOST_POLLS = 10
/** An upload whose page went away waits for its files forever; it is not running work. */
const STALLED_UPLOAD_MS = 60_000

const ICONS: Record<OriginalItem['kind'], string> = {
  download: 'tray-arrow-down', transfer: 'swap-horizontal', rename: 'pencil-outline', mkdir: 'folder-plus-outline',
  upload: 'tray-arrow-up', move: 'folder-move-outline', delete: 'trash-can-outline',
}

const tracked = new Set<string>()
const active = (job: OriginalJob) => ['queued', 'running', 'awaiting_upload'].includes(job.state)
const finished = (item: OriginalItem) => item.state === 'completed' || item.state === 'skipped'

export function originalItemName(item: OriginalItem): string {
  // Drive keys are opaque IDs; the name travels separately.
  const ref = item.target ?? item.source
  return item.target?.name || (ref?.connectionId === 'google-drive' ? '' : ref?.key.split(/[/\\]/).filter(Boolean).pop() || '')
}

export function originalJobProgress(job: OriginalJob): number {
  const parts = job.items.map(item => finished(item) || item.state === 'failed' ? 1 : item.total ? Math.min(1, item.bytes / item.total) : 0)
  return Math.min(99, Math.max(1, parts.reduce<number>((sum, part) => sum + part, 0) / Math.max(1, job.items.length) * 100))
}

async function subtitle(job: OriginalJob): Promise<string> {
  const item = job.items.find(row => row.state === 'running') ?? job.items.find(row => !finished(row)) ?? job.items[0]
  const count = job.items.length > 1 ? `${job.items.filter(finished).length} / ${job.items.length}` : ''
  const amount = job.state === 'queued'
    ? await translateLazy('originals.states.queued')
    : item.total
      ? await translateLazy('background_tasks.subtitle_total', {processed: getReadableFileSize(item.bytes), total: getReadableFileSize(item.total)})
      : ''
  return [count, originalItemName(item), amount].filter(Boolean).join(' · ')
}

async function notifyResult(job: OriginalJob, stoppedHere: boolean) {
  const title = await translateLazy(`originals.${job.items[0].kind}`)
  const context = job.items.slice(0, 3).map(originalItemName)
  if (job.state === 'completed') {
    const [first] = job.items
    const skipped = job.items.every(item => item.state === 'skipped')
    // Server folders are on this computer only in the desktop app.
    const target = first.kind === 'download' && !skipped && isElectron() ? first.target?.key : undefined
    setNotification({
      type: skipped ? 'info' : 'success',
      title,
      text: await translateLazy(skipped ? 'originals.item_states.skipped' : 'originals.states.completed'),
      context,
      ...(target ? {actions: [{
        id: 'reveal', text: await translateLazy('player.trim.open_folder'), icon: 'folder-open-outline',
        action: () => { void openPath(target, true).catch(() => {}) },
      }]} : {}),
    })
    return
  }
  const failed = job.items.filter(item => item.error)
  const code = failed[0]?.error ?? (job.state === 'interrupted' ? 'cancelled' : 'operation_failed')
  if (code === 'cancelled' && stoppedHere) return
  const key = `originals.errors.${code}`
  const text = await translateLazy(key)
  setNotification({
    type: code === 'cancelled' ? 'info' : 'error',
    title,
    text: text === key ? await translateLazy('originals.errors.operation_failed') : text,
    context: failed.length ? failed.slice(0, 3).map(originalItemName) : context,
  })
}

async function follow(initial: OriginalJob) {
  const app = useAppStore()
  const tasks = useTasksStore()
  const library = app.dbPath
  let job = initial
  let stopped = false
  let misses = 0
  const uploadedBytes = () => job.items.reduce((sum, item) => sum + item.bytes, 0) + job.items.filter(item => item.readyUpload).length
  let uploaded = uploadedBytes()
  let uploadMovedAt = Date.now()
  const title = await translateLazy(`originals.${job.items[0].kind}`)
  const taskId = tasks.setTask({title, subtitle: await subtitle(job), icon: ICONS[job.items[0].kind], progress: originalJobProgress(job)})
  try {
    while (active(job)) {
      // The server can stop queued and running work; an upload is stopped where it is sent from.
      tasks.updateTask(taskId, {
        subtitle: await subtitle(job),
        progress: originalJobProgress(job),
        action: job.state === 'awaiting_upload' ? undefined : () => {
          stopped = true
          void originalOperationsApi.cancel(job.id).catch(error => { console.error(error) })
        },
      })
      await new Promise(resolve => setTimeout(resolve, POLL_MS))
      if (app.dbPath !== library) return
      try {
        job = (await originalOperationsApi.job(job.id)).data
        misses = 0
      } catch {
        // The job goes on without this page; its result stays in the operations history.
        if (++misses >= MAX_LOST_POLLS) return
        continue
      }
      if (app.dbPath !== library) return
      if (uploadedBytes() !== uploaded || job.state !== 'awaiting_upload') { uploaded = uploadedBytes(); uploadMovedAt = Date.now() }
      else if (Date.now() - uploadMovedAt > STALLED_UPLOAD_MS) return
    }
  } finally { tasks.removeTask(taskId) }
  await notifyResult(job, stopped)
}

/** Shows a job in the Tasks panel until it ends, then reports the result, whether or not its dialog is still open. */
export function trackOriginalJob(job: OriginalJob): void {
  if (tracked.has(job.id) || !active(job) || !job.items.length) return
  tracked.add(job.id)
  void follow(job).catch(error => { console.error(error) }).finally(() => { tracked.delete(job.id) })
}

/** Picks up jobs that were already running when the page or the library was opened. */
export async function resumeOriginalJobs(): Promise<void> {
  const app = useAppStore()
  const library = app.dbPath
  try {
    const {data} = await originalOperationsApi.jobs()
    if (app.dbPath !== library) return
    for (const job of data) if (job.state === 'queued' || job.state === 'running') trackOriginalJob(job)
  } catch {
    // The backend can be briefly unavailable while switching libraries.
  }
}
