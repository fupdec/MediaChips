import {useNotificationsStore} from '@/stores/notifications'
import {getApiErrorMessage} from '@/types/vue'
import {translateLazy} from '@/services/lazyTranslate'

/**
 * Tell the user a request behind their action failed. Use it where a catch
 * used to only log: the action looked done, but nothing was saved.
 */
export async function notifyRequestError(error: unknown): Promise<void> {
  try {
    const notifications = useNotificationsStore()
    const text = getApiErrorMessage(error, '') || await translateLazy('common.error', {}, 'Error')
    notifications.setNotification({type: 'error', text})
  } catch (noticeError) {
    // Best effort: it runs inside catch blocks and must never throw from there.
    console.warn('Could not show request error notice', noticeError)
  }
}
