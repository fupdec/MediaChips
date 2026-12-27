<template>
  <SettingsSection id="settings-upscale-models">
    <div class="mx-4">
      <SettingsCategoryDivider :title="t('upscale_models.title')" icon="image-auto-adjust" />

      <UpscaleModelCatalogList manage show-defaults compact>
        <template #heading>
          <div class="upscale-models__heading-row">
            <div class="upscale-models__heading">{{ t('upscale_models.catalog_title') }}</div>
            <SettingsInfoHint :text="t('upscale_models.catalog_hint')"/>
          </div>
        </template>
      </UpscaleModelCatalogList>

      <div class="upscale-models__custom">
        <div class="upscale-models__custom-header">
          <div class="upscale-models__heading-row">
            <div class="upscale-models__heading">{{ t('upscale_models.custom_title') }}</div>
            <SettingsInfoHint :text="[t('upscale_models.hint'), t('upscale_models.sources_hint'), `${t('upscale_models.folder')}: ${t('upscale_models.folder_hint')}`]"/>
            <span v-if="customUpscaleModelsLoaded && !customUpscaleModels.length" class="upscale-models__empty">
              {{ t('upscale_models.empty') }}
            </span>
          </div>
          <v-btn
            color="primary"
            variant="tonal"
            size="small"
            prepend-icon="mdi-file-import-outline"
            :loading="importing"
            :disabled="importing"
            @click="fileInput?.click()"
          >{{ t('upscale_models.import') }}</v-btn>
          <input
            ref="fileInput"
            type="file"
            multiple
            :accept="CUSTOM_UPSCALE_ACCEPT"
            class="d-none"
            @change="onFilesPicked"
          >
        </div>

        <div class="upscale-models__folder">
          <v-icon icon="mdi-folder-outline" size="16" />
          <code class="upscale-models__path selectable" :title="`${t('upscale_models.folder')}: ${customUpscaleModelsDir || '…'}`">{{ customUpscaleModelsDir || '…' }}</code>
          <v-btn
            v-if="customUpscaleModelsDir"
            icon="mdi-folder-open-outline"
            variant="text"
            size="x-small"
            :title="t('upscale_models.open_folder')"
            :aria-label="t('upscale_models.open_folder')"
            @click="openFolder"
          />
          <v-btn
            variant="text"
            icon="mdi-refresh"
            size="x-small"
            :title="t('upscale_models.refresh')"
            :aria-label="t('upscale_models.refresh')"
            :loading="loading"
            @click="refresh"
          />
        </div>

        <v-alert v-if="loadError" type="error" variant="tonal" density="compact" rounded="lg" class="mt-3">
          <span class="text-caption">{{ loadError }}</span>
        </v-alert>

        <div v-if="customUpscaleModels.length" class="upscale-models__list">
          <div v-for="model in customUpscaleModels" :key="model.id" class="upscale-models__item">
            <v-icon
              :icon="model.valid ? 'mdi-check-circle-outline' : 'mdi-alert-circle-outline'"
              :color="model.valid ? 'success' : 'warning'"
              size="18"
            />
            <div class="upscale-models__body">
              <div class="upscale-models__name" :title="model.id">{{ model.id }}</div>
              <div class="text-caption upscale-models__meta" :class="model.valid ? 'text-medium-emphasis' : 'text-warning'">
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
import SettingsInfoHint from '@/components/settings/SettingsInfoHint.vue'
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
  flex-wrap: wrap;
  align-items: center;
  gap: 4px;
  min-width: 0;
}

.upscale-models__heading {
  font-size: .875rem;
  font-weight: 600;
}

.upscale-models__custom {
  margin-top: 16px;
  padding-top: 16px;
  border-top: 1px solid rgba(var(--v-theme-on-surface), .08);
}

.upscale-models__custom-header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.upscale-models__folder {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-top: 4px;
  color: rgba(var(--v-theme-on-surface), .6);
}

.upscale-models__path {
  flex: 1;
  min-width: 0;
  font-size: .75rem;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.upscale-models__empty {
  margin-inline-start: 4px;
  color: rgba(var(--v-theme-on-surface), .55);
  font-size: .75rem;
}

.upscale-models__list {
  margin-top: 8px;
}

.upscale-models__item {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 4px 0;
  border-top: 1px solid rgba(var(--v-theme-on-surface), .08);
}

.upscale-models__body {
  display: flex;
  flex: 1;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 2px 12px;
  min-width: 0;
}

.upscale-models__name {
  max-width: 100%;
  overflow: hidden;
  font-size: .8125rem;
  font-weight: 500;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.upscale-models__meta {
  overflow-wrap: anywhere;
}
</style>
