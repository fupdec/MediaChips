import {ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {setNotification} from '@/services/notificationService'
import {typedApi} from '@/services/typedApi'
import type {WatchedFolderEntry} from '@/services/watcherUtils'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useWatcherStore} from '@/stores/watcher'
import {pruneWatcherEntries} from '@/utils/watcherReportUtils'

/** Pause, narrow or remove watched folders. Media files and library cards are never touched. */
export function useWatchedFolderActions() {
  const {t} = useI18n()
  const appStore = useAppStore()
  const dialogsStore = useDialogsStore()
  const watcherStore = useWatcherStore()
  const busy = ref(false)

  // The folder watcher follows `folders`, so the server is told about the change from there.
  function applyFolders(folders: WatchedFolderEntry[]) {
    watcherStore.folders = folders
    watcherStore.files = pruneWatcherEntries(watcherStore.files, folders)
  }

  function patchFolder(id: number, patch: Partial<WatchedFolderEntry>) {
    applyFolders(watcherStore.folders.map((folder) => (Number(folder.id) === id ? {...folder, ...patch} : folder)))
  }

  async function run(request: () => Promise<unknown>, apply: () => void, errorKey: string) {
    if (busy.value) return
    busy.value = true
    try {
      await request()
      apply()
    } catch (error) {
      console.error('Failed to change a watched folder:', error)
      setNotification({type: 'error', text: t(errorKey)})
    } finally {
      busy.value = false
    }
  }

  function setFolderWatch(id: number, watch: boolean) {
    return run(
      () => typedApi.updateWatchedFolder(id, {watch}),
      () => patchFolder(id, {watch}),
      'notifications_text.folder_toggle_failed',
    )
  }

  /** The last media type cannot be turned off: pause the folder instead. */
  async function setFolderType(id: number, mediaTypeId: number, enabled: boolean) {
    const folder = watcherStore.folders.find((entry) => Number(entry.id) === id)
    if (!folder) return
    const ids = new Set(folder.types.map((type) => Number(type.id)))
    if (enabled) ids.add(mediaTypeId)
    else ids.delete(mediaTypeId)
    if (!ids.size) {
      setNotification({type: 'info', text: t('media_inbox.one_type_required')})
      return
    }
    await run(
      () => typedApi.updateWatchedFolder(id, {types: [...ids]}),
      () => patchFolder(id, {types: appStore.mediaTypes.filter((type) => ids.has(Number(type.id)))}),
      'notifications_text.folder_update_failed',
    )
  }

  function removeFolder(id: number, name: string) {
    dialogsStore.confirm.text = t('media_inbox.remove_folder_confirm', {name})
    dialogsStore.confirm.confirmText = t('common.remove')
    dialogsStore.confirm.action = () => run(
      () => typedApi.deleteWatchedFolder(id),
      () => applyFolders(watcherStore.folders.filter((folder) => Number(folder.id) !== id)),
      'notifications_text.folder_remove_failed',
    )
    dialogsStore.confirm.show = true
  }

  return {busy, setFolderWatch, setFolderType, removeFolder}
}
