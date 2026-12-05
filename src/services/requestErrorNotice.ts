import {useNotificationsStore} from '@/stores/notifications'
import {getApiErrorMessage} from '@/types/vue'

async function genericErrorText(): Promise<string> {
  try {
    // Loaded on failure only, so cards importing this stay free of the i18n setup.
    const {i18n} = await import('@/i18n/loadLocale')
    return String(i18n.global.t('common.error'))
  } catch {
    return 'Error'
  }
}

/**
 * Tell the user a request behind their action failed. Use it where a catch
 * used to only log: the action looked done, but nothing was saved.
 */
export async function notifyRequestError(error: unknown): Promise<void> {
  try {
    const notifications = useNotificationsStore()
    const text = getApiErrorMessage(error, '') || await genericErrorText()
    notifications.setNotification({type: 'error', text})
  } catch (noticeError) {
    // Best effort: it runs inside catch blocks and must never throw from there.
    console.warn('Could not show request error notice', noticeError)
  }
}
