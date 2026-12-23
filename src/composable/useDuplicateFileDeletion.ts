import {ref} from 'vue'
import {useI18n} from 'vue-i18n'
import type {DuplicateFileDeletion, DuplicateKeptReason} from '@shared/duplicateFileDeletion'
import {typedApi} from '@/services/typedApi'
import {useNotificationsStore} from '@/stores/notifications'
import {getErrorResponseData} from '@/types/vue'

const REASONS: DuplicateKeptReason[] = ['different', 'in_library', 'same_file', 'missing', 'protected']

// Shared by every instance: the run goes on after its dialog is closed.
const deletingDuplicates = ref(false)

/**
 * Deletes planned duplicates one by one with progress and a stop button, then tells what was kept and why.
 * Every file is compared with the copy that stays, which takes a while for large videos.
 */
export function useDuplicateFileDeletion() {
  const {t} = useI18n()
  const notifications = useNotificationsStore()

  async function deleteDuplicates(plan: DuplicateFileDeletion[]): Promise<DuplicateFileDeletion[]> {
    if (deletingDuplicates.value || !plan.length) return []
    deletingDuplicates.value = true
    let stopped = false
    const deleted: DuplicateFileDeletion[] = []
    const kept = new Map<DuplicateKeptReason | 'error', number>()

    const progressId = notifications.setNotification({
      type: 'info',
      icon: 'delete-outline',
      title: t('media.adding.deleting_files'),
      text: `0 / ${plan.length}`,
      timeout: 0,
      progressPercent: 0,
      actions: [{id: 'duplicates-stop', text: t('common.stop'), close: true, action: () => { stopped = true }}],
    })
    try {
      for (const [index, item] of plan.entries()) {
        if (stopped) break
        try {
          await typedApi.deleteDuplicateFile(item)
          deleted.push(item)
        } catch (error) {
          console.error('Duplicate was not deleted:', item.path, error)
          const code = getErrorResponseData<{code?: DuplicateKeptReason}>(error)?.code
          const reason = code && REASONS.includes(code) ? code : 'error'
          kept.set(reason, (kept.get(reason) || 0) + 1)
        }
        notifications.updateNotification(progressId, {
          text: `${index + 1} / ${plan.length}`,
          progressPercent: Math.round(((index + 1) / plan.length) * 100),
        })
      }
    } finally {
      notifications.closeNotification(progressId)
      deletingDuplicates.value = false
    }

    const complete = deleted.length === plan.length
    notifications.setNotification({
      type: complete ? 'success' : 'warning',
      title: t('media.adding.duplicates_deleted', {count: deleted.length, total: plan.length}),
      text: [
        ...(stopped && !complete ? [t('media.adding.duplicates_delete_stopped')] : []),
        ...[...kept].map(([reason, count]) => t(`media.adding.duplicate_kept.${reason}`, {count})),
      ].join(' · '),
      ...(complete ? {} : {timeout: 0}),
    })
    return deleted
  }

  return {deletingDuplicates, deleteDuplicates}
}
