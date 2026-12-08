<template>
  <v-alert
    v-if="visible && !compact"
    type="info"
    icon="mdi-cellphone-arrow-down"
    class="pwa-install-banner"
    :class="{'mb-6': spaced}"
    rounded="lg"
    density="comfortable"
    variant="tonal"
    :closable="dismissible"
    @click:close="dismiss"
  >
    <div class="text-body-2 mb-2">
      {{ t('settings_labels.general.pwa_install_banner') }}
    </div>
    <div class="d-flex flex-wrap align-center ga-2">
      <v-btn
        v-if="canInstall"
        color="primary"
        rounded
        size="small"
        variant="flat"
        :loading="installing"
        @click="install"
      >
        <v-icon icon="mdi-cellphone-arrow-down" start/>
        {{ t('settings_labels.general.install_app') }}
      </v-btn>
      <div
        v-else
        class="text-caption text-medium-emphasis"
      >
        {{ t('settings_labels.general.add_to_home_screen_hint') }}
      </div>
    </div>
  </v-alert>

  <div
    v-else-if="visible && compact"
    class="pwa-install-banner pwa-install-banner--compact d-flex flex-wrap align-center ga-2"
  >
    <v-btn
      v-if="canInstall"
      color="primary"
      rounded
      size="small"
      variant="tonal"
      :loading="installing"
      @click="install"
    >
      <v-icon icon="mdi-cellphone-arrow-down" start/>
      {{ t('settings_labels.general.install_app') }}
    </v-btn>
    <div
      v-else
      class="text-caption text-medium-emphasis"
    >
      {{ t('settings_labels.general.add_to_home_screen_hint') }}
    </div>
  </div>
</template>

<script setup lang="ts">
import {computed, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {usePwaInstall} from '@/composable/usePwaInstall'

const props = withDefaults(defineProps<{
  /** Extra bottom margin when the banner sits alone on a page. */
  spaced?: boolean
  /** Optional one-shot dismiss for Home; settings keep it visible. */
  dismissible?: boolean
  /** Inline actions for nesting under LAN phone hints (no outer alert). */
  compact?: boolean
}>(), {
  spaced: false,
  dismissible: false,
  compact: false,
})

const DISMISS_KEY = 'mediachips.pwaInstallBannerDismissed'

const {t} = useI18n()
const {canInstall, isInstalled, promptInstall} = usePwaInstall()
const installing = ref(false)
const dismissed = ref(false)
const isElectronHost = Boolean(window.electronAPI)

if (props.dismissible && typeof sessionStorage !== 'undefined') {
  dismissed.value = sessionStorage.getItem(DISMISS_KEY) === '1'
}

const visible = computed(() => (
  !isElectronHost
  && !isInstalled.value
  && !(props.dismissible && dismissed.value)
))

async function install() {
  installing.value = true
  try {
    await promptInstall()
  } finally {
    installing.value = false
  }
}

function dismiss() {
  dismissed.value = true
  try {
    sessionStorage.setItem(DISMISS_KEY, '1')
  } catch {
    // sessionStorage may be unavailable in private modes
  }
}
</script>
