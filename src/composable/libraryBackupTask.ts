import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import {heavyTaskBusyTexts} from '@/services/heavyTaskBusy'
import {useTasksStore} from '@/stores/tasks'
import {getApiErrorMessage, getErrorResponseData} from '@/types/vue'
import {HEAVY_TASK_BUSY_CODE, isHeavyTaskKind} from '@shared/heavyTaskConflict'

type Translate = (key: string, params?: Record<string, unknown>) => string

export interface LibraryBackupTaskOptions {
  databaseId: string
  /** Library name shown in the notification and the task. */
  name: string
  t: Translate
  databaseOnly?: boolean
}

/**
 * Creates a ZIP backup of a library as a heavy task: one backup at a time across tabs and devices,
 * never during a library reset, and listed in the Tasks panel until the archive is written
 * (large libraries take minutes). Returns true when the backup was created.
 */
export async function runLibraryBackupTask({databaseId, name, t, databaseOnly = false}: LibraryBackupTaskOptions): Promise<boolean> {
  const tasksStore = useTasksStore()
  const heavyToken = await tasksStore.acquireHeavyTask('libraryBackup')
  if (!heavyToken) return false

  const title = t('settings_labels.database.create_backup_now')
  const progressText = t('settings_labels.database.creating_backup', {name})
  setNotification({type: 'info', icon: 'content-save-plus-outline', title, text: progressText})
  const taskId = tasksStore.setTask({
    title,
    subtitle: progressText,
    icon: 'content-save-plus-outline',
    color: 'success',
  })

  try {
    if (databaseOnly) await typedApi.createBackup(databaseId, {databaseOnly: true})
    else await typedApi.createBackup(databaseId)
    setNotification({
      type: 'success',
      icon: 'content-save-check-outline',
      title: t('settings_labels.database.backup_created'),
      text: t('settings_labels.database.backup_created_hint', {name}),
    })
    return true
  } catch (error) {
    const data = getErrorResponseData<{code?: string; blockedBy?: unknown}>(error)
    if (data?.code === HEAVY_TASK_BUSY_CODE && isHeavyTaskKind(data.blockedBy)) {
      const busy = await heavyTaskBusyTexts(data.blockedBy, true)
      setNotification({type: 'warning', icon: 'timer-sand', ...busy})
    } else {
      setNotification({type: 'error', title, text: getApiErrorMessage(error, t('common.error'))})
    }
    return false
  } finally {
    tasksStore.removeTask(taskId)
    tasksStore.releaseHeavyTask(heavyToken)
  }
}
