<template>
  <v-dialog
    :model-value="dialogs.adultOnboarding.show"
    persistent
    width="560"
    @update:model-value="onDialogToggle"
  >
    <v-card rounded="lg">
      <DialogHeader
        :header="t('adult_onboarding.title')"
        icon="shield-search"
        closable
        @close="dismiss"
      />

      <v-card-text class="pt-2 pb-0">
        <p class="text-body-2 text-medium-emphasis mb-4">
          {{ t('adult_onboarding.body') }}
        </p>

        <div class="text-subtitle-2 font-weight-medium mb-1">
          {{ t('settings_labels.tools.tpdb_api_key') }}
        </div>
        <div class="text-body-2 text-medium-emphasis mb-3">
          <i18n-t keypath="settings_labels.tools.tpdb_api_key_hint" tag="span">
            <template #site>
              <a
                href="https://theporndb.net/user/api-tokens"
                target="_blank"
                rel="noopener noreferrer"
              >theporndb.net</a>
            </template>
          </i18n-t>
        </div>

        <v-text-field
          v-model="tpdbApiKey"
          density="compact"
          :type="showTpdbApiKey ? 'text' : 'password'"
          :append-inner-icon="showTpdbApiKey ? 'mdi-eye' : 'mdi-eye-off'"
          :placeholder="t('settings_labels.tools.tpdb_api_key_placeholder')"
          :disabled="busy"
          autocomplete="off"
          rounded
          variant="outlined"
          hide-details
          @click:append-inner="showTpdbApiKey = !showTpdbApiKey"
        />
      </v-card-text>

      <v-card-actions class="px-4 pb-4 pt-4 flex-wrap ga-2">
        <v-btn
          variant="text"
          size="small"
          class="text-medium-emphasis"
          :disabled="busy"
          @click="openAdvanced"
        >
          {{ t('adult_onboarding.advanced') }}
        </v-btn>

        <v-spacer />

        <v-btn
          variant="text"
          :disabled="busy"
          @click="dismiss"
        >
          {{ t('adult_onboarding.later') }}
        </v-btn>

        <v-btn
          color="primary"
          variant="flat"
          :disabled="!canFindScenes || busy"
          :loading="busy"
          @click="findScenes"
        >
          {{ t('adult_onboarding.find_scenes') }}
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import {reloadMetaCatalog} from '@/composable/metaCatalog'
import {closeAdultOnboarding, openAdultOnboarding} from '@/composable/useAdultOnboarding'
import {readGlobalConfigString} from '@shared/appGlobalConfig'
import {setNotification} from '@/services/notificationService'
import {setOption} from '@/services/settingsService'
import {
  ADULT_SETUP_REMINDER_KIND,
  clearSetupReminderTask,
  upsertSetupReminderTask,
} from '@/services/setupReminderTasks'
import {typedApi} from '@/services/typedApi'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useSettingsStore} from '@/stores/settings'
import {getApiErrorMessage} from '@/types/vue'
import {useAutoSceneScrapeBatch} from '../composables/useAutoSceneScrapeBatch'
import {ensureSceneScraperMeta} from '../services/ensureSceneScraperMeta'
import {openSceneScraperSettings} from '../services/sceneScraperNoConfigNotify'
import {
  gateAdultSetupFindScenes,
  hasTpdbApiKey,
  readTpdbApiKeyForUi,
  resolveVideoMediaTypeId,
} from '../utils/adultSetupCoach'

const {t} = useI18n()
const dialogs = useDialogsStore()
const appStore = useAppStore()
const settingsStore = useSettingsStore()
const {runForAll: runSceneScrapeForAll} = useAutoSceneScrapeBatch()

const tpdbApiKey = ref('')
const showTpdbApiKey = ref(false)
const busy = ref(false)

const canFindScenes = computed(() => hasTpdbApiKey(tpdbApiKey.value))

function loadTpdbApiKeyFromStores() {
  // Dialog mounts via v-if when show is already true — watch must run immediately.
  tpdbApiKey.value = readTpdbApiKeyForUi(
    settingsStore.tpdbApiKey,
    readGlobalConfigString(appStore.config, 'tpdbApiKey'),
  )
  showTpdbApiKey.value = false
  busy.value = false
}

watch(
  () => dialogs.adultOnboarding.show,
  (show) => {
    if (!show) return
    loadTpdbApiKeyFromStores()
  },
  {immediate: true},
)

function close() {
  closeAdultOnboarding()
}

/** Pin sticky Notifications task + toast so setup survives Later / Advanced / X. */
function parkCoach() {
  upsertSetupReminderTask(ADULT_SETUP_REMINDER_KIND, {
    title: t('adult_onboarding.later_toast_title'),
    subtitle: t('adult_onboarding.reminder_task_subtitle'),
    icon: 'shield-search',
    clickLabel: t('adult_onboarding.open_guide'),
    onOpen: () => openAdultOnboarding(),
  })
  setNotification({
    type: 'info',
    title: t('adult_onboarding.later_toast_title'),
    text: t('adult_onboarding.later_toast_text'),
    timeout: 12000,
    actions: [
      {
        id: 'adult-setup-reopen',
        text: t('adult_onboarding.open_guide'),
        icon: 'shield-search',
        action: () => openAdultOnboarding(),
        hide: true,
      },
    ],
  })
}

function dismiss() {
  close()
  parkCoach()
}

function onDialogToggle(value: boolean) {
  if (!value) dismiss()
}

async function openAdvanced() {
  const mediaTypeId = resolveVideoMediaTypeId(appStore.mediaTypes)
  close()
  parkCoach()
  openSceneScraperSettings(mediaTypeId)
}

async function findScenes() {
  if (busy.value) return

  const mediaTypeId = resolveVideoMediaTypeId(appStore.mediaTypes)
  let videoCount = 0
  if (mediaTypeId != null) {
    try {
      const response = await typedApi.getMediaIds({mediaTypeId})
      videoCount = (response.data.ids || []).length
    } catch {
      videoCount = 0
    }
  }

  const gate = gateAdultSetupFindScenes({
    apiKey: tpdbApiKey.value,
    mediaTypeId,
    videoCount,
  })

  if (gate === 'no_api_key') return

  if (gate === 'no_media_type' || gate === 'no_videos') {
    setNotification({
      type: 'warning',
      title: t('adult_onboarding.no_videos_title'),
      text: t('adult_onboarding.no_videos_text'),
    })
    return
  }

  busy.value = true
  try {
    await setOption(tpdbApiKey.value.trim(), 'tpdbApiKey')
    await ensureSceneScraperMeta({
      mediaTypeId: mediaTypeId!,
      t: (key, fallback) => {
        const translated = t(key)
        return translated === key && fallback ? fallback : translated
      },
    })
    void reloadMetaCatalog()
    clearSetupReminderTask(ADULT_SETUP_REMINDER_KIND)
    close()
    await runSceneScrapeForAll(mediaTypeId!)
  } catch (error) {
    console.error('Adult setup Find scenes failed:', error)
    const detail = getApiErrorMessage(error, '')
    setNotification({
      type: 'error',
      title: t('adult_onboarding.setup_error_title'),
      text: detail || t('adult_onboarding.setup_error_text'),
    })
  } finally {
    busy.value = false
  }
}
</script>
