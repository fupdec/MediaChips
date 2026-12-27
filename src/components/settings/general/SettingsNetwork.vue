<template>
  <div class="mx-4">
    <SettingsGroupPanel icon="lan" :title="t('settings_labels.general.group_network')">
      <v-alert
        :type="SETTINGS.allowLanAccess === '1' ? 'info' : 'warning'"
        variant="tonal"
        density="compact"
        class="text-body-2 mb-3"
        rounded="xl"
      >
        <div>
          {{
            SETTINGS.allowLanAccess === '1'
              ? t('settings_labels.general.browser_access')
              : t('settings_labels.general.browser_access_disabled')
          }}
        </div>

        <v-btn
          v-if="SETTINGS.allowLanAccess === '1'"
          @click="copy"
          color="info"
          :title="t('settings_labels.general.copy_link')"
          rounded="xl"
          size="small"
          variant="outlined"
          class="mt-1"
        >
          <v-icon start size="small">mdi-content-copy</v-icon>
          <span>{{ t('settings_labels.general.copy_link') }}:</span>
          <b>{{ frontendUrl }}</b>
        </v-btn>

        <LanPhoneAccessHints v-if="SETTINGS.allowLanAccess === '1'"/>
        <PwaInstallBanner
          v-if="SETTINGS.allowLanAccess === '1'"
          compact
          class="mt-2"
        />
      </v-alert>

      <PwaInstallBanner
        v-if="SETTINGS.allowLanAccess !== '1'"
        class="mb-3"
      />

      <v-alert
        v-if="SETTINGS.allowLanAccess === '1' && SETTINGS.passwordProtection !== '1'"
        type="error"
        variant="tonal"
        density="compact"
        class="text-body-2 mb-3"
        rounded="xl"
      >
        {{ t('settings_labels.general.lan_password_required') }}
      </v-alert>

      <settings-switch
        option="allowLanAccess"
        :title="t('settings_labels.general.allow_lan_access')"
        :hint="lanAccessHint"
        :disabled="lanAccessEnvLocked || (SETTINGS.allowLanAccess !== '1' && SETTINGS.passwordProtection !== '1')"
        @update="refreshNetworkConfig"
      />
    </SettingsGroupPanel>

  </div>
</template>
<script setup lang="ts">
import {computed, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {useSettingsStore} from '@/stores/settings'
import {refreshServerConfig} from '@/services/configService'
import {resolveLanShareUrl} from '@/utils/apiBaseUrl'
import LanPhoneAccessHints from '@/components/app/LanPhoneAccessHints.vue'
import PwaInstallBanner from '@/components/app/PwaInstallBanner.vue'
import SettingsSwitch from '@/components/ui/SettingsSwitch.vue'
import SettingsGroupPanel from '@/components/ui/SettingsGroupPanel.vue'

const {t} = useI18n({useScope: 'global'})

const appStore = useAppStore()
const settingsStore = useSettingsStore()
const lanAccessEnvLocked = ref(false)

const SETTINGS = computed(() => settingsStore)
const frontendUrl = computed(() =>
  resolveLanShareUrl(appStore.config as Parameters<typeof resolveLanShareUrl>[0])
  || appStore.localhost,
)
const lanAccessHint = computed(() =>
  lanAccessEnvLocked.value
    ? t('settings_labels.general.allow_lan_access_env_locked')
    : t('settings_labels.general.allow_lan_access_hint'),
)

const copy = async () => {
  try {
    await navigator.clipboard.writeText(frontendUrl.value)
  } catch (err) {
    console.error('Failed to copy link:', err)
  }
}

async function refreshNetworkConfig() {
  try {
    const config = await refreshServerConfig()
    lanAccessEnvLocked.value = config?.allowLanAccessEnvLocked === true
  } catch (error) {
    console.error('Failed to refresh server config after LAN toggle:', error)
  }
}

void refreshNetworkConfig()
</script>
