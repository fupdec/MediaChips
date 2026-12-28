import {apiClient} from '@/services/apiClient'
import {setNotification} from '@/services/notificationService'
import {translateLazy} from '@/services/lazyTranslate'
import {useNotificationsStore} from '@/stores/notifications'
import {useDialogsStore} from '@/stores/dialogs'
import {useTasksStore} from '@/stores/tasks'
import {useItemsListSync} from '@/composable/itemsListSync'
import {eventBus} from '@/utils/eventBus'
import {chunkIds} from '@/utils/trashBatches'
import {escapeHtml} from '@/utils/sanitizeHtml'
import {formatDisplayPath} from '@/utils/displayPath'
import {getApiErrorMessage} from '@/types/vue'
import {isRemoteMediaPath} from '@shared/remoteMedia'
import type {MediaItem} from '@shared/entities/media'
import type {MissingMediaCard, MissingMediaStatus, TrashedMissingMedia, TrashMissingMediaResult} from '@shared/fileAvailability'

const CHUNK_SIZE = 200
const t = (key: string, params: Record<string, unknown> = {}) => translateLazy(key, params)

export const missingMediaApi = {
  status: (body: {id: number; path: string; library?: string}) =>
    apiClient.post<MissingMediaStatus>('/api/Media/missing/status', body).then(response => response.data),
  trash: (body: {library: string; items: Array<{id: number; path: string}>; confirmedDrives: string[]}) =>
    apiClient.post<TrashMissingMediaResult>('/api/Media/missing/trash', body).then(response => response.data),
  restore: (body: {library: string; items: TrashedMissingMedia[]}) =>
    apiClient.post<{restoredIds: number[]}>('/api/Media/missing/restore', body).then(response => response.data),
}

type RestoreListener = (library: string | null, ids: number[]) => void
const restoreListeners = new Set<RestoreListener>()

export function onMissingMediaRestored(listener: RestoreListener): () => void {
  restoreListeners.add(listener)
  return () => { restoreListeners.delete(listener) }
}

/** Cards restored through the Trash dialog. */
export function notifyTrashRestored(ids: number[]) {
  for (const listener of restoreListeners) listener(null, ids)
}

async function showError(error: unknown) {
  setNotification({
    type: 'error',
    title: await t('missingMedia.failed'),
    text: getApiErrorMessage(error, ''),
  })
}

function closeCardNotifications(library: string, ids: Iterable<number>) {
  const keys = new Set([...ids].map(id => `${library}:${id}`))
  const store = useNotificationsStore()
  for (const notification of [...store.notifications]) {
    if (typeof notification.missingMediaKey === 'string' && keys.has(notification.missingMediaKey)) {
      store.closeNotification(notification.id)
    }
  }
}

export async function confirmMissingMediaTrash(cards: MissingMediaCard[]): Promise<boolean> {
  const dialogs = useDialogsStore()
  if (dialogs.confirm.show || dialogs.confirm.busy) return false
  const offline = cards.filter(card => card.disconnectedDrive)
  const drives = [...new Set(offline.map(card => card.disconnectedDrive!))]
  const [text, confirmText, driveText] = await Promise.all([
    t('missingMedia.confirm', {count: cards.length}),
    t('missingMedia.trashSelected', {count: cards.length}),
    offline.length ? t('missingMedia.confirmDrives', {count: offline.length}) : Promise.resolve(''),
  ])
  if (dialogs.confirm.show || dialogs.confirm.busy) return false

  return new Promise<boolean>(resolve => {
    let settled = false
    const finish = (value: boolean) => {
      if (settled) return
      settled = true
      stop()
      resolve(value)
    }
    const stop = dialogs.$subscribe(() => {
      if (!dialogs.confirm.show && !dialogs.confirm.busy) finish(false)
    }, {flush: 'sync'})
    Object.assign(dialogs.confirm, {
      show: true,
      text: escapeHtml(text),
      confirmText,
      variant: offline.length ? 'warning' : 'confirm',
      checkBox: false,
      checkBoxText: '',
      checkBox2: false,
      checkBox2Text: '',
      checkBox2RequiresPrimary: false,
      permanentText: '',
      warnOriginalDeletion: false,
      notice: offline.length ? `${driveText} ${drives.map(drive => formatDisplayPath(drive)).join(', ')}` : '',
      noticeActionText: '',
      noticeAction: null,
      action: () => finish(true),
    })
  })
}

export async function restoreMissingCards(library: string, items: TrashedMissingMedia[]): Promise<TrashedMissingMedia[]> {
  const remaining: TrashedMissingMedia[] = []
  const restored: number[] = []
  let failure: unknown = null
  for (const chunk of chunkIds(items, CHUNK_SIZE)) {
    try {
      const {restoredIds} = await missingMediaApi.restore({library, items: chunk})
      const done = new Set(restoredIds)
      restored.push(...restoredIds)
      remaining.push(...chunk.filter(item => !done.has(item.id)))
    } catch (error) {
      failure ??= error
      remaining.push(...chunk)
    }
  }
  if (restored.length) {
    useItemsListSync().getItemsFromDb({type: 'media'})
    eventBus.$emit('update:watcher')
    for (const listener of restoreListeners) listener(library, restored)
  }
  if (restored.length) {
    setNotification({type: 'success', title: await t('missingMedia.restored', {count: restored.length})})
  }
  if (failure) await showError(failure)
  else if (remaining.length) {
    setNotification({type: 'warning', title: await t('media_trash.restore_blocked', {count: remaining.length})})
  }
  return remaining
}

export async function trashMissingCards(
  library: string,
  cards: MissingMediaCard[],
  confirmedDrives: string[] = [],
): Promise<TrashMissingMediaResult> {
  const result: TrashMissingMediaResult = {trashed: [], skipped: []}
  const chunks = chunkIds(cards.map(({id, path}) => ({id, path})), CHUNK_SIZE)
  const tasks = chunks.length > 1 ? useTasksStore() : null
  let stopped = false
  let taskId: string | null = null
  let failure: unknown = null
  let processed = 0

  try {
    if (tasks) {
      taskId = tasks.setTask({
        title: await t('missingMedia.trashSelected', {count: cards.length}),
        icon: 'delete-outline',
        progress: 0,
        action: () => { stopped = true },
      })
    }
    for (const chunk of chunks) {
      if (stopped) break
      const response = await missingMediaApi.trash({library, items: chunk, confirmedDrives})
      result.trashed.push(...response.trashed)
      result.skipped.push(...response.skipped)
      processed += chunk.length
      const ids = response.trashed.map(item => item.id)
      if (ids.length) {
        useItemsListSync().removeEntitiesFromState({ids, type: 'media'})
        closeCardNotifications(library, ids)
      }
      if (tasks && taskId) tasks.updateTask(taskId, {progress: processed / cards.length * 100})
    }
  } catch (error) {
    failure = error
  } finally {
    if (tasks && taskId) tasks.removeTask(taskId)
  }

  if (result.trashed.length) {
    eventBus.$emit('update:watcher')
    let remaining = [...result.trashed]
    let restoring = false
    let notificationId = 0
    const [title, restoreText, openText, skippedText] = await Promise.all([
      t('missingMedia.trashed', {count: result.trashed.length}),
      t('media_trash.restore'),
      t('missingMedia.openTrash'),
      result.skipped.length ? t('missingMedia.skipped', {count: result.skipped.length}) : Promise.resolve(''),
    ])
    const actions = [
      {
        id: 'restore',
        text: restoreText,
        icon: 'restore',
        action: async () => {
          if (restoring) return
          restoring = true
          try {
            remaining = await restoreMissingCards(library, remaining)
            if (!remaining.length) useNotificationsStore().closeNotification(notificationId)
          } finally {
            restoring = false
          }
        },
      },
      {
        id: 'trash',
        text: openText,
        action: () => useDialogsStore().openMediaTrash(),
      },
    ]
    notificationId = setNotification({
      type: result.skipped.length ? 'warning' : 'success',
      title,
      text: skippedText,
      timeout: 10000,
      actions,
    })
  } else if (result.skipped.length) {
    setNotification({
      type: 'warning',
      title: await t('missingMedia.skipped', {count: result.skipped.length}),
    })
  }
  if (failure) await showError(failure)
  return result
}

export async function notifyMissingMedia(media: {id?: number; path?: string; ext?: string}): Promise<void> {
  const id = Number(media.id)
  const filePath = media.path || ''
  const fallback = async () => {
    setNotification({
      type: 'error',
      title: await t('notifications_text.file_not_found'),
      text: filePath,
    })
  }
  if (!Number.isInteger(id) || id <= 0 || !filePath || isRemoteMediaPath(filePath)) {
    await fallback()
    return
  }

  let status: MissingMediaStatus
  try {
    status = await missingMediaApi.status({id, path: filePath})
  } catch {
    await fallback()
    return
  }
  if (!status || status.state !== 'missing') {
    await fallback()
    return
  }

  const {library} = status
  const drive = status.disconnectedDrive
  const [title, locateText, removeText, warning] = await Promise.all([
    t(drive ? 'missingMedia.driveDisconnected' : 'notifications_text.file_not_found'),
    t('missingMedia.locate'),
    t('missingMedia.remove'),
    drive ? t('missingMedia.driveWarning', {drive: formatDisplayPath(drive)}) : Promise.resolve(''),
  ])

  closeCardNotifications(library, [id])
  let busy = false
  let notificationId = 0

  const currentStatus = async (): Promise<MissingMediaStatus | null> => {
    const current = await missingMediaApi.status({id, path: filePath, library})
    if (current.state !== 'missing') {
      useNotificationsStore().closeNotification(notificationId)
      setNotification({type: 'info', title: await t('missingMedia.changed'), text: filePath})
      return null
    }
    return current
  }

  const run = async (action: () => Promise<void>) => {
    if (busy) return
    busy = true
    try {
      await action()
    } catch (error) {
      await showError(error)
    } finally {
      busy = false
    }
  }

  const locate = () => run(async () => {
    if (!await currentStatus()) return
    const dialogs = useDialogsStore()
    useNotificationsStore().show = false
    dialogs.mediaCardAction = {
      kind: 'relink',
      mediaIds: [id],
      media: {id, path: filePath, ...(media.ext ? {ext: media.ext} : {})} as MediaItem,
      copyId: undefined,
      onRelinked: () => closeCardNotifications(library, [id]),
    }
  })

  const remove = () => run(async () => {
    const current = await currentStatus()
    if (!current) return
    const card: MissingMediaCard = {
      id,
      path: filePath,
      ...(current.disconnectedDrive ? {disconnectedDrive: current.disconnectedDrive} : {}),
    }
    if (card.disconnectedDrive && !await confirmMissingMediaTrash([card])) return
    await trashMissingCards(library, [card], card.disconnectedDrive ? [card.disconnectedDrive] : [])
  })

  notificationId = setNotification({
    type: drive ? 'warning' : 'error',
    title,
    text: warning ? `${warning} ${filePath}` : filePath,
    timeout: 15000,
    missingMediaKey: `${library}:${id}`,
    actions: [
      {id: 'locate', text: locateText, icon: 'file-link-outline', action: () => { void locate() }},
      {id: 'remove', text: removeText, icon: 'delete-outline', action: () => { void remove() }},
    ],
  })
}
