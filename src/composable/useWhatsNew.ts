import { useAppStore } from '@/stores/app'
import { useDialogsStore } from '@/stores/dialogs'
import { useOperationsStore } from '@/stores/operations'
import {
  getChangelogEntriesSince,
  getChangelogEntry,
  isVersionNewerThan,
} from '@/services/changelog'
import {
  getLastSeenVersion,
  persistLastSeenVersion,
} from '@/services/updatePreferences'
import { normalizeVersion } from '@/utils/changelogParser'
import { changelogNotesToHtml } from '@/utils/changelogMarkdown'
import { pickWhatsNewHighlights } from '@/services/whatsNewHighlights'
import { isSfwBuild } from '@shared/buildFlags'
import { useRegistrationStore } from '@/stores/registration'
import { readProAccessConfig } from '@/services/proAccessConfig'
import { proTrialDaysLeft, trialClockNow } from '@/utils/proAccess'

/** Days left of a running Pro trial; null for registered users and installs without a trial. */
export function activeTrialDaysLeft(): number | null {
  if (useRegistrationStore().reg) return null
  const config = readProAccessConfig(useAppStore().config)
  return proTrialDaysLeft(config.proTrialStartedAt, trialClockNow(config.proTrialLastSeenAt))
}

export function openChangelogDialog(options: {
  version: string
  markdown?: string
  title?: string
}): void {
  const entry = getChangelogEntry(options.version)
  const dialogsStore = useDialogsStore()

  dialogsStore.changelog = {
    show: true,
    title: options.title || '',
    entries: [{
      id: normalizeVersion(options.version),
      version: entry?.version || (options.version.startsWith('v') ? options.version : `v${options.version}`),
      name: entry?.name || '',
      date: entry?.date || '',
      content: entry?.content || changelogNotesToHtml(options.markdown || ''),
    }],
    markSeenOnClose: false,
    seenVersion: '',
    highlightIds: [],
  }
}

export function openChangelogEntriesDialog(entries: Array<{
  id: string
  version: string
  name: string
  date?: string
  content: string
}>, title = ''): void {
  const dialogsStore = useDialogsStore()
  dialogsStore.changelog = {
    show: true,
    title,
    entries,
    markSeenOnClose: false,
    seenVersion: '',
    highlightIds: [],
  }
}

export async function openWhatsNewIfNeeded(isPlayerWindow: boolean): Promise<void> {
  if (isPlayerWindow) {
    return
  }

  const appStore = useAppStore()
  const operationsStore = useOperationsStore()
  const dialogsStore = useDialogsStore()

  if (appStore.isLocked) {
    return
  }

  if (operationsStore.migrationLowDb.dialog) {
    return
  }

  if (dialogsStore.onboarding.show) {
    return
  }

  const currentVersion = normalizeVersion(appStore.appVersion)
  if (!currentVersion) {
    return
  }

  const lastSeenVersion = getLastSeenVersion()

  if (!lastSeenVersion) {
    await persistLastSeenVersion(currentVersion)
    return
  }

  if (!isVersionNewerThan(currentVersion, lastSeenVersion)) {
    return
  }

  const entries = getChangelogEntriesSince(lastSeenVersion, currentVersion)
  if (entries.length === 0) {
    await persistLastSeenVersion(currentVersion)
    return
  }

  dialogsStore.changelog = {
    show: true,
    title: 'whats_new',
    entries,
    markSeenOnClose: true,
    seenVersion: currentVersion,
    highlightIds: pickWhatsNewHighlights({
      lastSeenVersion,
      currentVersion,
      isSfw: isSfwBuild(),
      trialDaysLeft: activeTrialDaysLeft(),
    }).map((item) => item.id),
  }
}

export async function closeChangelogDialog(): Promise<void> {
  const dialogsStore = useDialogsStore()
  const { markSeenOnClose, seenVersion } = dialogsStore.changelog

  dialogsStore.changelog = {
    show: false,
    title: '',
    entries: [],
    markSeenOnClose: false,
    seenVersion: '',
    highlightIds: [],
  }

  if (markSeenOnClose && seenVersion) {
    await persistLastSeenVersion(seenVersion)
  }
}
