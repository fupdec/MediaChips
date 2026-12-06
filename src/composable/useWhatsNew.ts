import { useAppStore } from '@/stores/app'
import { useDialogsStore } from '@/stores/dialogs'
import { useOperationsStore } from '@/stores/operations'
import {
  getLastSeenVersion,
  persistLastSeenVersion,
} from '@/services/updatePreferences'
import { compareSemver, normalizeVersion } from '@/utils/changelogParser'
import { changelogNotesToHtml } from '@/utils/changelogMarkdown'
import { pickWhatsNewHighlights } from '@/services/whatsNewHighlights'
import { isSfwBuild } from '@shared/buildFlags'
import { useRegistrationStore } from '@/stores/registration'
import { readProAccessConfig } from '@/services/proAccessConfig'
import { proTrialDaysLeft, trialClockNow } from '@/utils/proAccess'

// The bundled changelog (raw CHANGELOG.md + legacy history, ~200 KB) is only
// needed when a changelog dialog actually opens, so keep it out of startup.
function loadChangelog() {
  return import('@/services/changelog')
}

/** Days left of a running Pro trial; null for registered users and installs without a trial. */
export function activeTrialDaysLeft(): number | null {
  if (useRegistrationStore().reg) return null
  const config = readProAccessConfig(useAppStore().config)
  return proTrialDaysLeft(config.proTrialStartedAt, trialClockNow(config.proTrialLastSeenAt))
}

export async function openChangelogDialog(options: {
  version: string
  markdown?: string
  title?: string
}): Promise<void> {
  const { getChangelogEntry } = await loadChangelog()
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

  if (compareSemver(currentVersion, lastSeenVersion) <= 0) {
    return
  }

  const { getChangelogEntriesSince } = await loadChangelog()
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
