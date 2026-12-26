import {ref} from 'vue'
import {getElectronAPI} from '@/services/electronBridge'
import {openPath} from '@/services/shellService'
import {setNotification} from '@/services/notificationService'
import {translateLazy} from '@/services/lazyTranslate'
import {getReadableFileSize} from '@/services/formatUtils'
import {useTasksStore} from '@/stores/tasks'
import {useAppStore} from '@/stores/app'
import type {DeviceDownloadRequest, DeviceDownloadStatus} from '@shared/electron/ipc'
import type {OriginalItem, OriginalJob} from '@shared/originalOperations'

const HISTORY_KEY = 'mediachips_device_downloads'
const HISTORY_LIMIT = 100

/** `interrupted`: the app was closed while the file was being saved. */
type DownloadRecord = Omit<DeviceDownloadStatus, 'state'> & {state: DeviceDownloadStatus['state'] | 'interrupted'}

function readHistory(): DownloadRecord[] {
  try {
    const rows = JSON.parse(localStorage.getItem(HISTORY_KEY) || '[]')
    if (!Array.isArray(rows)) return []
    // A download that survived a page reload corrects this with its next status.
    return rows.filter(row => row?.id && row.source).map(row => row.state === 'running' ? {...row, state: 'interrupted'} : row)
  } catch {
    return []
  }
}

/** The server journal knows nothing about files saved by the desktop app, so this computer keeps their history. */
const history = ref<DownloadRecord[]>(readHistory())

function saveHistory() {
  try { localStorage.setItem(HISTORY_KEY, JSON.stringify(history.value)) } catch { /* the list still works until the page is closed */ }
}

function record(status: DeviceDownloadStatus) {
  const index = history.value.findIndex(row => row.id === status.id)
  const previous = history.value[index]
  if (previous) history.value[index] = {...status}
  else history.value = [{...status}, ...history.value].slice(0, HISTORY_LIMIT)
  if (previous?.state !== status.state) saveHistory()
}

/** Downloads of these cards in the shape of server operations, for the operations list. */
export function deviceDownloadJobs(mediaIds: readonly number[]): OriginalJob[] {
  const library = useAppStore().dbPath
  return history.value.filter(row => row.source.library === library && mediaIds.includes(row.source.mediaId)).map(row => {
    // The server reports a stopped operation the same way.
    const failed = row.state === 'failed' || row.state === 'cancelled'
    const item: OriginalItem = {
      id: row.id, kind: 'download', mediaId: row.source.mediaId, copyId: row.source.copyId, conflict: 'fail', phase: 'pending',
      target: {key: row.filePath}, bytes: row.received, total: row.total ?? 0,
      state: row.state === 'interrupted' || failed ? 'failed' : row.state as 'running' | 'completed',
      ...(failed ? {error: row.state === 'cancelled' ? 'cancelled' : row.error} : {}),
    }
    return {id: row.id, createdAt: row.createdAt, state: failed ? 'failed' : row.state as OriginalJob['state'], items: [item]}
  })
}

export function cancelDeviceDownload(id: string) {
  return getElectronAPI()?.invoke('deviceDownload:cancel', id)
}

/** Drops an entry that was replaced by a new attempt. */
export function forgetDeviceDownload(id: string) {
  history.value = history.value.filter(row => row.id !== id)
  saveHistory()
}

/** Download id -> entry in the Tasks panel. Kept after a stop, so a late progress event does not bring the entry back. */
const taskIds = new Map<string, string>()

/** Codes explained under `originals.errors`; anything else is a problem with the source. */
const LOCAL_ERRORS = new Set(['no_space', 'permission_denied'])

async function handleStatus(status: DeviceDownloadStatus) {
  record(status)
  const tasks = useTasksStore()
  if (status.state === 'running') {
    const progress = status.total ? Math.min(99, Math.max(1, status.received / status.total * 100)) : undefined
    const received = getReadableFileSize(status.received)
    const total = status.total ? getReadableFileSize(status.total) : null
    const taskId = taskIds.get(status.id) ?? tasks.setTask({
      subtitle: status.name,
      icon: 'tray-arrow-down',
      action: () => { void cancelDeviceDownload(status.id) },
    })
    taskIds.set(status.id, taskId)
    const [title, amount] = await Promise.all([
      translateLazy('originals.download'),
      total ? translateLazy('background_tasks.subtitle_total', {processed: received, total}) : received,
    ])
    tasks.updateTask(taskId, {title, progress, subtitle: status.received ? `${status.name} · ${amount}` : status.name})
    return
  }

  const taskId = taskIds.get(status.id)
  taskIds.delete(status.id)
  if (taskId) tasks.removeTask(taskId)
  if (status.state === 'cancelled') return

  const title = await translateLazy('originals.download')
  if (status.state === 'completed') {
    const reveal = () => { void openPath(status.filePath, true).catch(() => {}) }
    setNotification({
      type: 'success',
      title,
      text: await translateLazy('originals.states.completed'),
      filePath: status.filePath,
      revealPath: status.filePath,
      actions: [{id: 'reveal', text: await translateLazy('player.trim.open_folder'), icon: 'folder-open-outline', action: reveal}],
    })
    return
  }
  const code = String(status.error || '')
  setNotification({
    type: 'error',
    title,
    text: await translateLazy(LOCAL_ERRORS.has(code) ? `originals.errors.${code}` : 'copies.errors.download_failed'),
    context: [status.name],
  })
}

/** Mirrors downloads of the desktop app into tasks and notifications, including ones started before a page reload. */
export function listenDeviceDownloads(): () => void {
  return getElectronAPI()?.on('deviceDownload:status', payload => { void handleStatus(payload as DeviceDownloadStatus) }) ?? (() => {})
}

/** True when the download has started, false when the user closed the save dialog. */
export async function startDeviceDownload({mediaId, copyId, ...file}: Omit<DeviceDownloadRequest, 'source'> & {mediaId: number; copyId: string}): Promise<boolean> {
  const source = {library: useAppStore().dbPath, mediaId, copyId}
  const result = await getElectronAPI()!.invoke('deviceDownload:start', {...file, source})
  if (result.error) throw new Error(result.error)
  return !result.canceled
}
