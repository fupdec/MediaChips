<template>
  <SettingsSection id="settings-upscale-models">
    <div class="mx-4">
      <SettingsCategoryDivider :title="t('upscale_models.title')" icon="image-auto-adjust" />

      <div class="upscale-models__heading-row">
        <div class="upscale-models__heading">{{ t('upscale_models.catalog_title') }}</div>
        <v-tooltip location="top" max-width="420" open-on-hover open-on-click open-on-focus>
          <template #activator="{props: tooltipProps}">
            <v-btn
              v-bind="tooltipProps"
              icon="mdi-information-outline"
              variant="text"
              size="x-small"
              :aria-label="t('common.hint')"
            />
          </template>
          {{ t('upscale_models.catalog_hint') }}
        </v-tooltip>
      </div>
      <UpscaleModelCatalogList manage show-defaults compact class="mb-5" />

      <div class="upscale-models__heading-row">
        <div class="upscale-models__heading">{{ t('upscale_models.custom_title') }}</div>
        <v-tooltip location="top" max-width="420" open-on-hover open-on-click open-on-focus>
          <template #activator="{props: tooltipProps}">
            <v-btn
              v-bind="tooltipProps"
              icon="mdi-information-outline"
              variant="text"
              size="x-small"
              :aria-label="t('common.hint')"
            />
          </template>
          <p class="mb-2">{{ t('upscale_models.hint') }}</p>
          <p class="mb-0">{{ t('upscale_models.sources_hint') }}</p>
        </v-tooltip>
      </div>

      <div class="upscale-models__folder mb-3">
        <v-icon icon="mdi-folder-outline" size="18" />
        <div class="upscale-models__folder-text">
          <div class="text-caption text-medium-emphasis">{{ t('upscale_models.folder') }}</div>
          <code class="upscale-models__path selectable">{{ customUpscaleModelsDir || '…' }}</code>
        </div>
        <v-tooltip location="top" max-width="420" open-on-hover open-on-click open-on-focus>
          <template #activator="{props: tooltipProps}">
            <v-btn
              v-bind="tooltipProps"
              icon="mdi-information-outline"
              variant="text"
              size="x-small"
              :aria-label="t('common.hint')"
            />
          </template>
          {{ t('upscale_models.folder_hint') }}
        </v-tooltip>
      </div>

      <div class="d-flex flex-wrap ga-2 mb-4">
        <v-btn
          color="primary"
          variant="flat"
          rounded
          prepend-icon="mdi-file-import-outline"
          :loading="importing"
          :disabled="importing"
          @click="fileInput?.click()"
        >{{ t('upscale_models.import') }}</v-btn>
        <v-btn
          v-if="customUpscaleModelsDir"
          variant="tonal"
          rounded
          prepend-icon="mdi-folder-open-outline"
          @click="openFolder"
        >{{ t('upscale_models.open_folder') }}</v-btn>
        <v-btn
          variant="text"
          rounded
          prepend-icon="mdi-refresh"
          :loading="loading"
          @click="refresh"
        >{{ t('upscale_models.refresh') }}</v-btn>
        <input
          ref="fileInput"
          type="file"
          multiple
          :accept="CUSTOM_UPSCALE_ACCEPT"
          class="d-none"
          @change="onFilesPicked"
        >
      </div>

      <v-alert v-if="loadError" type="error" variant="tonal" density="compact" rounded="xl" class="mb-3">
        <span class="text-caption">{{ loadError }}</span>
      </v-alert>

      <div v-if="customUpscaleModelsLoaded && !customUpscaleModels.length" class="upscale-models__empty text-body-2 text-medium-emphasis">
        {{ t('upscale_models.empty') }}
      </div>

      <div v-else class="upscale-models__list">
        <div v-for="model in customUpscaleModels" :key="model.id" class="upscale-models__item">
          <v-icon
            :icon="model.valid ? 'mdi-check-circle-outline' : 'mdi-alert-circle-outline'"
            :color="model.valid ? 'success' : 'warning'"
            size="20"
          />
          <div class="upscale-models__body">
            <div class="upscale-models__name">{{ model.id }}</div>
            <div class="text-caption" :class="model.valid ? 'text-medium-emphasis' : 'text-warning'">
              <template v-if="model.valid">{{ t('upscale_models.model_meta', {scale: model.scale, size: formatModelSizeMb(model.sizeBytes)}) }}</template>
              <template v-else-if="model.problem">{{ t(customUpscaleProblemKey(model.problem)) }}</template>
            </div>
          </div>
          <v-btn
            icon="mdi-delete-outline"
            variant="text"
            size="small"
            :aria-label="t('upscale_models.delete')"
            :title="t('upscale_models.delete')"
            @click="pendingDelete = model.id"
          />
        </div>
      </div>

    </div>

    <DialogConfirm
      v-if="pendingDelete"
      variant="delete"
      :dialog="Boolean(pendingDelete)"
      :text="t('upscale_models.delete_confirm', {name: pendingDelete})"
      @close="pendingDelete = null"
      @confirm="confirmDelete"
    />
  </SettingsSection>
</template>

<script setup lang="ts">
import {onMounted, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import SettingsSection from '@/components/ui/SettingsSection.vue'
import SettingsCategoryDivider from '@/components/ui/SettingsCategoryDivider.vue'
import DialogConfirm from '@/components/dialogs/DialogConfirm.vue'
import UpscaleModelCatalogList from '@/components/elements/UpscaleModelCatalogList.vue'
import {openPath} from '@/services/shellService'
import {setNotification} from '@/services/notificationService'
import {
  CUSTOM_UPSCALE_ACCEPT,
  customUpscaleModels,
  customUpscaleModelsDir,
  customUpscaleModelsLoaded,
  customUpscaleProblemKey,
  formatModelSizeMb,
  importCustomUpscaleModels,
  loadCustomUpscaleModels,
  removeCustomUpscaleModel,
} from '@/services/upscaleCustomModels'

const {t} = useI18n()
const fileInput = ref<HTMLInputElement | null>(null)
const importing = ref(false)
const loading = ref(false)
const loadError = ref('')
const pendingDelete = ref<string | null>(null)

function errorText(error: any): string {
  return error?.response?.data?.message || error?.message || String(error)
}

async function refresh() {
  loading.value = true
  loadError.value = ''
  try { await loadCustomUpscaleModels() } catch (error) { loadError.value = errorText(error) } finally { loading.value = false }
}

async function onFilesPicked(event: Event) {
  const input = event.target as HTMLInputElement
  const files = [...(input.files || [])]
  input.value = ''
  if (!files.length) return
  importing.value = true
  try {
    const result = await importCustomUpscaleModels(files)
    if (result.imported.length) setNotification({type: 'success', text: t('upscale_models.import_done', {names: result.imported.join(', ')})})
    for (const failure of result.errors) setNotification({type: 'error', title: failure.file, text: failure.message})
    await refresh()
  } finally { importing.value = false }
}

async function confirmDelete() {
  const id = pendingDelete.value
  pendingDelete.value = null
  if (!id) return
  try { await removeCustomUpscaleModel(id) } catch (error) {
    setNotification({type: 'error', title: t('upscale_models.title'), text: errorText(error)})
  }
}

function openFolder() {
  void openPath(customUpscaleModelsDir.value, true).catch((error) => {
    setNotification({type: 'error', title: t('upscale_models.title'), text: errorText(error)})
  })
}

onMounted(refresh)
</script>

<style scoped>
.upscale-models__heading-row {
  display: flex;
  align-items: center;
  gap: 2px;
  margin-bottom: 8px;
}

.upscale-models__heading {
  font-size: .9375rem;
  font-weight: 600;
}

.upscale-models__folder {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 8px 8px 12px;
  border: 1px solid rgba(var(--v-theme-on-surface), .08);
  border-radius: 12px;
  background: rgba(var(--v-theme-on-surface), .03);
}

.upscale-models__folder-text {
  flex: 1;
  min-width: 0;
}

.upscale-models__path {
  display: block;
  font-size: .8125rem;
  overflow-wrap: anywhere;
}

.upscale-models__empty {
  padding: 16px;
  border: 1px dashed rgba(var(--v-theme-on-surface), .15);
  border-radius: 12px;
  text-align: center;
}

.upscale-models__list {
  display: grid;
  gap: 6px;
}

.upscale-models__item {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 8px 8px 8px 12px;
  border: 1px solid rgba(var(--v-theme-on-surface), .08);
  border-radius: 12px;
}

.upscale-models__body {
  flex: 1;
  min-width: 0;
}

.upscale-models__name {
  overflow: hidden;
  font-size: .875rem;
  font-weight: 500;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
