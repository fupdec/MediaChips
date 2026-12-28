<template>
  <v-snackbar
    v-model="show"
    :timeout="snackbarTimeout"
    vertical
    variant="flat"
    rounded="xl"
    :color="snackbarColor"
    min-width="0"
    max-width="720"
    class="updater-snackbar"
    :style="{ '--updater-accent': `rgb(var(--v-theme-${accent}))` }"
    elevation="0"
  >
    <div class="d-flex align-start ga-3">
      <v-avatar :color="iconColor" variant="tonal" size="40" class="flex-shrink-0">
        <v-icon :icon="headerIcon" size="24"></v-icon>
      </v-avatar>

      <div class="flex-grow-1 min-width-0">
        <div v-if="headerTitle" class="text-subtitle-1 font-weight-bold updater-title">{{ headerTitle }}</div>

        <div
          v-if="showVersionChips"
          class="d-flex align-center flex-wrap ga-2 mt-2"
        >
          <v-chip size="small" variant="outlined">v{{ status.currentVersion }}</v-chip>
          <v-icon icon="mdi-arrow-right" size="18"></v-icon>
          <v-chip size="small" color="success" variant="flat">v{{ status.nextVersion }}</v-chip>
        </div>

        <div class="text-body-2 mt-2 updater-message">{{ message }}</div>
      </div>
    </div>

    <div v-if="showReleaseNotesPreview" class="release-notes-box mt-3">
      <div class="text-overline release-notes-label">{{ t('changelog.whats_new_title') }}</div>
      <ul
        v-if="releaseNotesBullets.length"
        class="release-notes-bullets text-body-2 font-weight-medium"
      >
        <li
          v-for="(bullet, index) in releaseNotesBullets"
          :key="`${index}-${bullet}`"
        >
          {{ bullet }}
        </li>
      </ul>
      <div
        v-else
        class="text-body-2 font-weight-medium release-notes-preview"
      >
        {{ releaseNotesPreview }}
      </div>
    </div>

    <v-progress-linear
      v-if="status.state === 'downloading'"
      :model-value="Number(status.percent || 0)"
      color="success"
      class="mt-4"
      rounded
      height="8"
    />

    <template v-slot:actions>
      <div class="updater-actions">
        <div class="updater-actions__side">
          <v-btn
            v-if="showViewChangelog"
            @click="handleViewChangelog"
            color="primary"
            variant="text"
            prepend-icon="mdi-text-box-outline"
          >
            {{ t('auto_update.view_changelog') }}
          </v-btn>
        </div>

        <div class="updater-actions__group updater-actions__group--secondary">
          <v-btn
            v-if="showSkipVersion"
            @click="handleSkipVersion"
            variant="text"
            class="text-medium-emphasis"
          >
            {{ t('auto_update.skip_version') }}
          </v-btn>

          <v-btn
            v-if="showDismiss"
            @click="handleDismiss"
            variant="tonal"
          >
            {{ dismissLabel }}
          </v-btn>
        </div>

        <div
          v-if="showPrimaryGroup"
          class="updater-actions__group"
        >
          <v-btn
            v-if="status.state === 'error'"
            @click="handleRetry"
            color="primary"
            variant="flat"
            prepend-icon="mdi-refresh"
          >
            {{ t('auto_update.retry') }}
          </v-btn>

          <v-btn
            v-if="status.state === 'available' && !status.manualInstall"
            @click="handleDownload"
            color="success"
            variant="flat"
            prepend-icon="mdi-download"
            :loading="isDownloading"
          >
            {{ t('auto_update.download') }}
          </v-btn>

          <v-btn
            v-if="status.state === 'available-manual' || showManualInstall"
            @click="handleInstall"
            color="success"
            variant="flat"
            prepend-icon="mdi-download"
          >
            {{ t('auto_update.download_from_github') }}
          </v-btn>

          <v-btn
            v-if="status.state === 'downloaded' && !status.manualInstall"
            @click="handleInstall"
            color="success"
            variant="flat"
            prepend-icon="mdi-restart"
          >
            {{ t('auto_update.install_now') }}
          </v-btn>

          <v-btn
            v-if="showFallbackDownload"
            @click="openReleases"
            color="success"
            variant="flat"
            prepend-icon="mdi-open-in-new"
          >
            {{ t('common.download') }}
          </v-btn>
        </div>
      </div>
    </template>
  </v-snackbar>
</template>

<script setup lang="ts">
import {computed, onMounted, ref, watch} from 'vue'
import {useAppStore} from '@/stores/app'
import {useI18n} from 'vue-i18n'
import {useAppUpdater} from '@/composable/useAppUpdater'
import {openChangelogDialog} from '@/composable/useWhatsNew'
import type {VersionHistoryEntry} from '@/services/changelog'
import {openExternal} from '@/services/shellService'
import {
  changelogNotesToPlainBullets,
  changelogNotesToPlainPreview,
} from '@/utils/changelogMarkdown'

const appStore = useAppStore()
const {t} = useI18n()
const {
  status,
  lastCheckManual,
  ensureInitialized,
  check,
  download,
  install,
  dismiss,
  skipOfferedVersion,
} = useAppUpdater()

const show = ref(false)
const isDownloading = ref(false)
// A running check or download keeps sending progress; it must not reopen a toast the user hid.
const hiddenState = ref('')
const releasesUrl = 'https://github.com/fupdec/MediaChips/releases/latest'

const message = computed(() => {
  switch (status.value.state) {
    case 'checking':
      return t('auto_update.checking')
    case 'available':
      return t('auto_update.available', {
        current: status.value.currentVersion,
        next: status.value.nextVersion,
      })
    case 'available-manual':
      return t(status.value.downloadUrl === releasesUrl ? 'auto_update.available' : 'auto_update.available_manual', {
        current: status.value.currentVersion,
        next: status.value.nextVersion,
      })
    case 'downloading':
      return t('auto_update.downloading', {
        percent: Math.round(Number(status.value.percent || 0)),
      })
    case 'downloaded':
      return t('auto_update.ready_to_install', {
        version: status.value.nextVersion,
      })
    case 'downloaded-manual':
      return t('auto_update.ready_to_install_manual', {
        version: status.value.nextVersion,
      })
    case 'up-to-date':
      return t('auto_update.up_to_date', {
        version: status.value.currentVersion,
      })
    case 'error':
      if (isSignatureError.value) {
        return t('auto_update.mac_unsigned_error')
      }
      return t('auto_update.error', {
        message: status.value.message || t('auto_update.error_unknown'),
      })
    case 'disabled':
      if (status.value.reason === 'dev') {
        return t('auto_update.dev_hint')
      }
      if (status.value.reason === 'portable') {
        return t('auto_update.portable_hint')
      }
      return t('auto_update.disabled_hint')
    default:
      return ''
  }
})

// The toast surface stays neutral; the state is shown by a coloured top stripe.
const accent = computed(() => {
  if (status.value.state === 'error' && !isSignatureError.value) return 'error'
  if (['downloaded', 'downloaded-manual', 'up-to-date'].includes(status.value.state)) return 'success'
  return 'primary'
})

const snackbarColor = 'surface'

const headerIcon = computed(() => {
  switch (status.value.state) {
    case 'checking': return 'mdi-refresh'
    case 'downloading': return 'mdi-cloud-download-outline'
    case 'downloaded':
    case 'downloaded-manual':
    case 'up-to-date': return 'mdi-check-circle-outline'
    case 'error': return 'mdi-alert-circle-outline'
    case 'disabled': return 'mdi-information-outline'
    default: return 'mdi-rocket-launch-outline'
  }
})

const iconColor = computed(() => accent.value)

const headerTitle = computed(() => (
  ['available', 'available-manual'].includes(status.value.state)
    ? t('auto_update.new_version_available')
    : t('auto_update.title')
))

const showVersionChips = computed(() => (
  ['available', 'available-manual'].includes(status.value.state)
  && Boolean(status.value.currentVersion) && Boolean(status.value.nextVersion)
))

const isSignatureError = computed(() => {
  const message = String(status.value.message || '')
  return /code signature/i.test(message) || /не удалось удовлетворить требован/i.test(message)
})

const showManualInstall = computed(() => (
  status.value.state === 'downloaded-manual' ||
  (status.value.state === 'error' && isSignatureError.value)
))

const snackbarTimeout = computed(() => {
  if (['checking', 'downloading', 'available', 'available-manual', 'downloaded', 'downloaded-manual', 'error'].includes(status.value.state)) {
    return -1
  }
  return 4000
})

const showDismiss = computed(() => (
  ['checking', 'downloading', 'available', 'available-manual', 'downloaded', 'downloaded-manual', 'error', 'up-to-date', 'disabled'].includes(status.value.state)
))

const dismissLabel = computed(() => (
  ['checking', 'downloading', 'up-to-date'].includes(status.value.state) ? t('common.close') : t('auto_update.later')
))

const showSkipVersion = computed(() => (
  ['available', 'available-manual'].includes(status.value.state)
  && Boolean(status.value.nextVersion)
))

const OFFERED_UPDATE_STATES = ['available', 'available-manual', 'downloaded', 'downloaded-manual']

// The bundled changelog is a large chunk; load it only once an update is offered.
const bundledNextEntry = ref<VersionHistoryEntry | null>(null)
const bundledNextMarkdown = ref('')
watch(
  () => (OFFERED_UPDATE_STATES.includes(status.value.state) ? status.value.nextVersion : ''),
  async (version) => {
    if (!version) {
      bundledNextEntry.value = null
      bundledNextMarkdown.value = ''
      return
    }
    const {getBundledChangelogEntries, getChangelogEntry} = await import('@/services/changelog')
    const {normalizeVersion} = await import('@/utils/changelogParser')
    if (version !== status.value.nextVersion) return
    bundledNextEntry.value = getChangelogEntry(version)
    const bundled = getBundledChangelogEntries().find((entry) => (
      normalizeVersion(entry.id) === normalizeVersion(version)
    ))
    bundledNextMarkdown.value = bundled?.markdown || ''
  },
  {immediate: true},
)

const showViewChangelog = computed(() => {
  if (!OFFERED_UPDATE_STATES.includes(status.value.state)) {
    return false
  }

  const version = status.value.nextVersion
  if (!version) {
    return false
  }

  return Boolean(bundledNextEntry.value || String(status.value.releaseNotes || '').trim())
})

const releaseNotesPreview = computed(() => {
  const version = status.value.nextVersion
  if (!version) {
    return ''
  }

  const bundled = bundledNextEntry.value
  if (bundled?.name) {
    return bundled.name
  }

  return changelogNotesToPlainPreview(String(status.value.releaseNotes || ''))
})

const releaseNotesBullets = computed(() => {
  if (!OFFERED_UPDATE_STATES.includes(status.value.state)) {
    return [] as string[]
  }

  const fromBundled = changelogNotesToPlainBullets(bundledNextMarkdown.value, 3)
  if (fromBundled.length) return fromBundled

  const fromRemote = changelogNotesToPlainBullets(String(status.value.releaseNotes || ''), 3)
  if (fromRemote.length) return fromRemote

  return releaseNotesPreview.value ? [releaseNotesPreview.value] : []
})

const showReleaseNotesPreview = computed(() => (
  showViewChangelog.value && (releaseNotesBullets.value.length > 0 || Boolean(releaseNotesPreview.value))
))

const showPrimaryGroup = computed(() => (
  status.value.state === 'error' ||
  showFallbackDownload.value ||
  (status.value.state === 'available' && !status.value.manualInstall) ||
  (status.value.state === 'downloaded' && !status.value.manualInstall) ||
  status.value.state === 'available-manual' ||
  showManualInstall.value
))

const showFallbackDownload = computed(() => (
  status.value.state === 'disabled' ||
  (status.value.state === 'error' && !isSignatureError.value)
))

watch(status, (value) => {
  if (value.state === hiddenState.value) return
  hiddenState.value = ''

  if (!lastCheckManual.value) {
    if (['available', 'available-manual', 'downloading', 'downloaded', 'downloaded-manual', 'error'].includes(value.state)) {
      show.value = true
    }
    return
  }

  if (['checking', 'available', 'available-manual', 'downloading', 'downloaded', 'downloaded-manual', 'error', 'up-to-date', 'disabled'].includes(value.state)) {
    show.value = true
  }
}, {deep: true, immediate: true})

async function handleDownload() {
  isDownloading.value = true
  try {
    await download()
  } finally {
    isDownloading.value = false
  }
}

function handleInstall() {
  install()
}

function handleRetry() {
  check({manual: true})
}

function handleDismiss() {
  show.value = false
  if (['checking', 'downloading'].includes(status.value.state)) {
    hiddenState.value = status.value.state
    return
  }
  dismiss()
}

function handleViewChangelog() {
  const version = status.value.nextVersion
  if (!version) {
    return
  }

  void openChangelogDialog({
    version,
    markdown: status.value.releaseNotes,
    title: t('auto_update.changelog_for', { version: version.startsWith('v') ? version : `v${version}` }),
  })
}

async function handleSkipVersion() {
  await skipOfferedVersion()
  show.value = false
}

function openReleases() {
  void openExternal(String(status.value.releasesUrl || releasesUrl))
}

onMounted(() => {
  if (appStore.isElectron && window.electronAPI?.updater) {
    ensureInitialized()
  }
})
</script>

<style scoped>
.updater-snackbar :deep(.v-snackbar__wrapper) {
  /* Vertical snackbar centres its children and shrinks them to their content;
     stretch so the progress bar and the notes block span the whole toast. */
  align-items: stretch;
  width: min(720px, calc(100vw - 32px));
  max-width: min(720px, calc(100vw - 32px));
  position: relative;
  overflow: hidden;
  border: 1px solid rgba(var(--v-theme-on-surface), 0.12);
  /* Large halo so the toast floats above the whole app */
  box-shadow:
    0 24px 64px rgba(0, 0, 0, 0.45),
    0 8px 24px rgba(0, 0, 0, 0.3),
    0 0 0 1px rgba(0, 0, 0, 0.08),
    0 0 48px rgba(0, 0, 0, 0.25) !important;
}

.updater-snackbar :deep(.v-snackbar__wrapper)::before {
  content: '';
  position: absolute;
  inset: 0 0 auto 0;
  height: 4px;
  background: var(--updater-accent);
}

.updater-snackbar :deep(.v-snackbar__content) {
  width: 100%;
  box-sizing: border-box;
  padding: 18px 18px 8px;
}

.updater-snackbar :deep(.v-snackbar__actions) {
  align-self: stretch;
  margin: 0;
  padding: 0 14px 14px;
}

.updater-actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px 16px;
  width: 100%;
  padding-top: 12px;
  border-top: 1px solid rgba(var(--v-theme-on-surface), 0.1);
}

.updater-actions__side {
  display: flex;
  margin-right: auto;
}

.updater-actions__group {
  display: flex;
  align-items: center;
  gap: 8px;
}

.updater-actions__group--secondary {
  padding-right: 16px;
  border-right: 1px solid rgba(var(--v-theme-on-surface), 0.12);
}

.updater-actions__group--secondary:last-child {
  padding-right: 0;
  border-right: 0;
}

.updater-message {
  line-height: 1.5;
  opacity: 0.95;
}

.release-notes-box {
  padding: 10px 14px;
  border-radius: 10px;
  border-left: 4px solid rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-on-surface), 0.07);
}

.release-notes-label {
  line-height: 1.2;
  opacity: 0.75;
}

.release-notes-preview {
  display: -webkit-box;
  -webkit-line-clamp: 3;
  -webkit-box-orient: vertical;
  overflow: hidden;
}

.release-notes-bullets {
  margin: 4px 0 0;
  padding-left: 1.15em;
  list-style: disc;
}

.release-notes-bullets li {
  line-height: 1.4;
}

.release-notes-bullets li + li {
  margin-top: 4px;
}

.min-width-0 {
  min-width: 0;
}
</style>
