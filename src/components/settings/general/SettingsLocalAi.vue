<template>
  <SettingsSection id="settings-local-ai">
    <div class="mx-4 local-ai">
      <settings-category-divider
        :title="t('settings_labels.local_ai.title')"
        icon="robot-outline"
      >
        <template #title>
          <span class="local-ai__title">
            {{ t('settings_labels.local_ai.title') }}
            <span class="local-ai__beta">{{ t('settings_labels.local_ai.beta') }}</span>
            <SettingsInfoHint :text="helpText"/>
            <ButtonDocumentation id="settings.general.local_ai" dense/>
          </span>
        </template>
      </settings-category-divider>

      <v-alert
        v-if="statusError"
        type="error"
        variant="tonal"
        density="compact"
        rounded="lg"
        class="mb-3"
      >
        <span class="text-caption">{{ statusError }}</span>
      </v-alert>

      <div class="local-ai__panel">
        <div class="local-ai__toggle">
          <div class="local-ai__copy">
            <div class="local-ai__label">{{ t('settings_labels.local_ai.enable') }}</div>
            <p class="local-ai__description" :class="{'text-warning': needsEnable}">
              {{ needsEnable ? t('settings_labels.local_ai.needs_enable') : t('settings_labels.local_ai.summary') }}
            </p>
          </div>
          <v-switch
            :model-value="enabled"
            :aria-label="t('settings_labels.local_ai.enable')"
            color="primary"
            inset
            hide-details
            density="compact"
            class="local-ai__switch"
            :disabled="busy"
            @update:model-value="onToggleEnabled"
          />
        </div>

        <div class="local-ai__model" :class="{'local-ai__model--ready': isReady, 'local-ai__model--error': status.status === 'error'}">
          <span class="local-ai__model-icon" aria-hidden="true">
            <v-icon :icon="isReady ? 'mdi-check-circle-outline' : status.status === 'error' ? 'mdi-alert-circle-outline' : 'mdi-cube-outline'" size="22"/>
          </span>

          <div class="local-ai__copy">
            <div class="local-ai__label">Qwen2.5 1.5B</div>
            <div class="local-ai__meta">
              <span>{{ t('settings_labels.database.backup_size_mb', {size: status.sizeMb || 1066}) }}</span>
              <span aria-hidden="true">·</span>
              <span class="local-ai__status" :title="t('settings_labels.local_ai.status')">
                <span class="local-ai__dot" aria-hidden="true"></span>
                {{ downloading ? t('settings.path_parser.statuses.downloading') : statusLabel }}
              </span>
            </div>
            <p v-if="status.message" class="local-ai__description">{{ status.message }}</p>
          </div>

          <div class="local-ai__actions">
            <v-btn
              icon="mdi-refresh"
              variant="text"
              size="small"
              class="local-ai__secondary"
              :title="t('settings_labels.database.refresh_status')"
              :aria-label="t('settings_labels.database.refresh_status')"
              :disabled="statusLoading || downloading"
              :loading="statusLoading"
              @click="refreshStatus"
            />
            <v-btn
              v-if="hasModelFile"
              icon="mdi-delete-outline"
              variant="text"
              size="small"
              class="local-ai__secondary"
              :title="t('settings_labels.local_ai.delete_model')"
              :aria-label="t('settings_labels.local_ai.delete_model')"
              :disabled="downloading || busy"
              @click="confirmDelete = true"
            />

            <ModelDownloadMenu v-if="showDownload" :kinds="['localAi']" :disabled="downloading || busy || statusLoading || isReady" @installed="refreshStatus" v-slot="{importing}">
              <v-btn
                color="primary"
                variant="flat"
                size="small"
                :disabled="!enabled || statusLoading || isReady || importing"
                :loading="statusLoading"
                @click="confirmDownload = true"
              >
                <v-icon icon="mdi-download" start/>
                {{ t('settings_labels.local_ai.download') }}
              </v-btn>
            </ModelDownloadMenu>

            <v-btn
              v-if="downloading"
              color="error"
              variant="tonal"
              size="small"
              prepend-icon="mdi-stop"
              @click="stopDownload"
            >
              {{ t('common.stop') }}
            </v-btn>

            <v-btn
              v-if="isReady"
              color="primary"
              variant="flat"
              size="small"
              prepend-icon="mdi-message-text-outline"
              :disabled="downloading"
              @click="openChat"
            >
              {{ t('settings_labels.local_ai.open_chat') }}
            </v-btn>
          </div>

          <div v-if="downloading" class="local-ai__progress">
            <v-progress-linear
              :model-value="progress"
              color="primary"
              height="6"
              rounded
            />
            <div class="local-ai__progress-text">
              <span>{{ phaseLabel || t('settings_labels.local_ai.downloading') }}</span>
              <span>{{ Math.round(progress) }}%</span>
            </div>
          </div>
        </div>
      </div>

      <DialogConfirm
        v-if="confirmDownload"
        variant="confirm"
        :dialog="confirmDownload"
        :text="t('settings_labels.local_ai.download_confirm', {size: status.sizeMb || 1066})"
        :confirm-text="t('common.download')"
        @confirm="onConfirmDownload"
        @close="confirmDownload = false"
      />

      <DialogConfirm
        v-if="confirmDelete"
        variant="delete"
        :dialog="confirmDelete"
        :text="t('settings_labels.local_ai.delete_confirm')"
        @confirm="onConfirmDelete"
        @close="confirmDelete = false"
      />
    </div>
  </SettingsSection>
</template>

<script setup lang="ts">
import ModelDownloadMenu from '@/components/ui/ModelDownloadMenu.vue'
import {modelDownloadError} from '@/services/manualModels'
import {computed, onMounted, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {useTasksStore} from '@/stores/tasks'
import {useDialogsStore} from '@/stores/dialogs'
import {setNotification} from '@/services/notificationService'
import {typedApi} from '@/services/typedApi'
import type {LocalAiStatus} from '@/services/typedApi/localAi'
import SettingsSection from '@/components/ui/SettingsSection.vue'
import SettingsCategoryDivider from '@/components/ui/SettingsCategoryDivider.vue'
import SettingsInfoHint from '@/components/settings/SettingsInfoHint.vue'
import ButtonDocumentation from '@/components/ui/ButtonDocumentation.vue'
import DialogConfirm from '@/components/dialogs/DialogConfirm.vue'

const {t} = useI18n()
const tasksStore = useTasksStore()
const dialogsStore = useDialogsStore()

const status = ref<LocalAiStatus>({status: 'disabled', enabled: false, sizeMb: 1066})
const statusLoading = ref(false)
const statusError = ref('')
const downloading = ref(false)
const progress = ref(0)
const phaseLabel = ref('')
const confirmDownload = ref(false)
const confirmDelete = ref(false)
const busy = ref(false)

let abortController: AbortController | null = null
let taskId: string | null = null

const enabled = computed(() => Boolean(status.value.enabled))
const modelOnDisk = computed(() => {
  // The server returns the cache directory even when no model has been downloaded.
  if (typeof status.value.downloaded === 'boolean') return status.value.downloaded
  const s = String(status.value.status || '')
  if (['downloaded', 'loaded', 'error'].includes(s)) return true
  // Disabled still means the GGUF may be on disk — infer from delete-capable states.
  if (s === 'disabled' && status.value.path) return true
  return false
})
/** Usable for chat / assist: feature on + model file ready. */
const isReady = computed(() =>
  enabled.value && ['downloaded', 'loaded'].includes(String(status.value.status || '')),
)
const needsEnable = computed(() => !enabled.value && modelOnDisk.value)
const hasModelFile = computed(() => {
  if (typeof status.value.downloaded === 'boolean') {
    return status.value.downloaded || (status.value.status === 'error' && Boolean(status.value.path))
  }
  return modelOnDisk.value || Boolean(status.value.path && status.value.status !== 'not_downloaded')
})

const statusLabel = computed(() => {
  if (needsEnable.value) {
    return t('settings_labels.local_ai.status_disabled_downloaded')
  }
  if (!enabled.value) {
    return t(status.value.downloaded === false
      ? 'settings.path_parser.statuses.not_downloaded'
      : 'settings.path_parser.statuses.disabled')
  }
  const key = `settings.path_parser.statuses.${status.value.status}`
  const translated = t(key)
  return translated === key ? status.value.status : translated
})

const showDownload = computed(() => !downloading.value && !isReady.value
  && !(needsEnable.value && status.value.status !== 'error'))

const helpText = computed(() => [
  t('settings_labels.local_ai.hint', {size: status.value.sizeMb || 1066}),
  needsEnable.value
    ? t('settings_labels.local_ai.needs_enable')
    : enabled.value ? '' : t('settings_labels.local_ai.enable_hint_off'),
  t('settings_labels.local_ai.enable_hint'),
  [
    t('settings_labels.local_ai.how_to_title'),
    t('settings_labels.local_ai.how_to_chat'),
    t('settings_labels.local_ai.how_to_regex'),
    t('settings_labels.local_ai.how_to_filters'),
    t('settings_labels.local_ai.how_to_docs'),
  ].join('\n'),
])

async function refreshStatus() {
  statusLoading.value = true
  statusError.value = ''
  try {
    status.value = (await typedApi.getLocalAiStatus()).data
  } catch (error) {
    statusError.value = error instanceof Error ? error.message : String(error)
  } finally {
    statusLoading.value = false
  }
}

async function onToggleEnabled(value: boolean | null) {
  busy.value = true
  statusError.value = ''
  try {
    status.value = (await typedApi.setLocalAiEnabled(Boolean(value))).data
  } catch (error) {
    statusError.value = error instanceof Error ? error.message : String(error)
  } finally {
    busy.value = false
  }
}

function stopDownload() {
  abortController?.abort()
}

function openChat() {
  dialogsStore.localAi.show = true
}

function onConfirmDownload() {
  confirmDownload.value = false
  void startDownload()
}

async function startDownload() {
  if (downloading.value) return
  downloading.value = true
  progress.value = 0
  phaseLabel.value = ''
  statusError.value = ''
  abortController = new AbortController()

  taskId = tasksStore.setTask({
    title: t('settings_labels.local_ai.title'),
    subtitle: t('settings_labels.local_ai.downloading'),
    icon: 'robot-outline',
    progress: 0,
    action: stopDownload,
  })

  try {
    await typedApi.streamLocalAiDownload(abortController.signal, (event) => {
      if (event.type === 'status') {
        phaseLabel.value = event.message || ''
        if (typeof event.percent === 'number') {
          progress.value = event.percent
          if (taskId != null) {
            tasksStore.updateTask(taskId, {
              progress: event.percent,
              subtitle: phaseLabel.value,
            })
          }
        }
      }
      if (event.type === 'error') {
        statusError.value = event.message || t('common.error')
      }
      if (event.type === 'done') {
        progress.value = 100
      }
    })
    await refreshStatus()
    setNotification({type: 'success', text: t('settings_labels.local_ai.download_done')})
  } catch (error) {
    if ((error as Error)?.name !== 'AbortError') {
      statusError.value = error instanceof Error ? error.message : String(error)
      modelDownloadError('localAi', error, t)
    }
  } finally {
    downloading.value = false
    if (taskId != null) {
      tasksStore.removeTask(taskId)
      taskId = null
    }
    abortController = null
  }
}

async function onConfirmDelete() {
  confirmDelete.value = false
  busy.value = true
  statusError.value = ''
  try {
    const result = (await typedApi.deleteLocalAiModel()).data
    status.value = result.status
    setNotification({type: 'success', text: t('settings_labels.local_ai.delete_done')})
  } catch (error) {
    statusError.value = error instanceof Error ? error.message : String(error)
  } finally {
    busy.value = false
  }
}

onMounted(() => {
  void refreshStatus()
})
</script>

<style scoped>
.local-ai {
  container-type: inline-size;
}

.local-ai__title {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}

.local-ai__beta {
  display: inline-flex;
  align-items: center;
  margin-inline-start: 4px;
  padding: 1px 7px;
  border: 1px solid rgba(var(--v-theme-primary), .2);
  border-radius: 999px;
  background: rgba(var(--v-theme-primary), .1);
  color: rgb(var(--v-theme-primary));
  font-size: .6875rem;
  font-weight: 600;
  line-height: 1.5;
  letter-spacing: .02em;
  white-space: nowrap;
}

.local-ai__panel {
  overflow: hidden;
  border: 1px solid rgba(var(--v-theme-on-surface), .1);
  border-radius: 16px;
  background: rgba(var(--v-theme-surface), .55);
}

.local-ai__toggle {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 16px;
}

.local-ai__copy {
  flex: 1;
  min-width: 0;
}

.local-ai__label {
  color: rgba(var(--v-theme-on-surface), .92);
  font-size: .875rem;
  font-weight: 600;
  line-height: 1.4;
}

.local-ai__description {
  margin: 4px 0 0;
  color: rgba(var(--v-theme-on-surface), .65);
  font-size: .8125rem;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.local-ai__description.text-warning {
  color: rgb(var(--v-theme-warning));
}

.local-ai__switch {
  flex: 0 0 auto;
}

.local-ai__model {
  --local-ai-state: var(--v-theme-on-surface);
  display: grid;
  grid-template-columns: 40px minmax(0, 1fr) auto;
  align-items: center;
  gap: 12px;
  padding: 16px;
  border-top: 1px solid rgba(var(--v-theme-on-surface), .08);
  background: rgba(var(--v-theme-on-surface), .02);
}

.local-ai__model--ready {
  --local-ai-state: var(--v-theme-success);
}

.local-ai__model--error {
  --local-ai-state: var(--v-theme-error);
}

.local-ai__model-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 40px;
  height: 40px;
  border-radius: 12px;
  color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), .1);
}

.local-ai__model--ready .local-ai__model-icon,
.local-ai__model--error .local-ai__model-icon {
  color: rgb(var(--local-ai-state));
  background: rgba(var(--local-ai-state), .1);
}

.local-ai__meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px 8px;
  margin-top: 4px;
  color: rgba(var(--v-theme-on-surface), .65);
  font-size: .75rem;
  line-height: 1.4;
}

.local-ai__status {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}

.local-ai__dot {
  flex: 0 0 6px;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: currentColor;
}

.local-ai__model--ready .local-ai__status,
.local-ai__model--error .local-ai__status {
  color: rgb(var(--local-ai-state));
}

.local-ai__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 6px;
}

.local-ai__secondary {
  color: rgba(var(--v-theme-on-surface), .6);
}

.local-ai__progress {
  grid-column: 2 / -1;
}

.local-ai__progress-text {
  display: flex;
  justify-content: space-between;
  gap: 12px;
  margin-top: 6px;
  color: rgba(var(--v-theme-on-surface), .65);
  font-size: .75rem;
  overflow-wrap: anywhere;
}

@container (max-width: 560px) {
  .local-ai__toggle,
  .local-ai__model {
    padding: 12px;
  }

  .local-ai__model {
    grid-template-columns: 40px minmax(0, 1fr);
  }

  .local-ai__actions {
    grid-column: 1 / -1;
  }

  .local-ai__progress {
    grid-column: 1 / -1;
  }
}
</style>
