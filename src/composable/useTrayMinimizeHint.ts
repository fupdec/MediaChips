import {i18n} from '@/i18n/loadLocale'
import {
  isFeatureHintSeen,
  markFeatureHintSeen,
} from '@/services/featureHintPreferences'
import {useNotificationsStore} from '@/stores/notifications'
import {subscribeElectronIpc} from '@/utils/electronIpc'

/** Stored in seenFeatureHints — not a spotlight tip, only the tray toast gate. */
export const TRAY_MINIMIZE_HINT_ID = 'tray-minimize'

let inFlight = false

export async function maybeShowTrayMinimizeHint(): Promise<void> {
  if (inFlight || isFeatureHintSeen(TRAY_MINIMIZE_HINT_ID)) return
  inFlight = true
  try {
    await markFeatureHintSeen(TRAY_MINIMIZE_HINT_ID)
    const t = i18n.global.t
    useNotificationsStore().setNotification({
      type: 'info',
      title: String(t('tray.minimized_title')),
      text: String(t('tray.minimized_text')),
      desktop: true,
      timeout: 8000,
      icon: 'tray-full',
    })
  } finally {
    inFlight = false
  }
}

export function setupTrayMinimizeHint(): () => void {
  return subscribeElectronIpc('hid-to-tray', () => {
    void maybeShowTrayMinimizeHint()
  })
}
