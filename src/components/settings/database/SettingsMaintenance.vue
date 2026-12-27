<template>
  <SettingsList>
    <SettingsLibraryHealthGuide/>
    <SettingsGenerateVideoImages/>
    <section
      id="settings-duplicate-index"
      class="maintenance-duplicate-index"
      :aria-label="t('maintenanceView.duplicateIndex')"
    >
      <SettingsBackfillTask :config="FINGERPRINT_BACKFILL">
        <SettingsSwitch
          option="remoteOshashBackground"
          :title="t('settings_labels.database.remote_oshash_background')"
          :hint="t('settings_labels.database.remote_oshash_background_hint')"
          data-testid="remote-oshash-background"
        />
      </SettingsBackfillTask>
      <SettingsBackfillTask :config="VISUAL_HASH_BACKFILL"/>
    </section>
    <SettingsBackfillTask :config="VIDEO_CODEC_BACKFILL"/>
    <SettingsBackfillTask :config="CLIP_EMBEDDING_BACKFILL"/>
    <SettingsDetectFaces/>
    <SettingsFindDuplicates :save-similarity="saveSimilarity"/>
    <section
      id="settings-duplicate-options"
      class="maintenance-duplicate-options"
      :aria-label="t('maintenanceView.duplicateOptions')"
    >
      <SettingsDuplicateSimilarity ref="similaritySettings" :similarity-mode="true" />

      <SettingsGroupLabel
        id="settings-duplicate-reliability-title"
        :title="t('duplicateSimilarity.reliabilityTitle')"
        icon="shield-sync-outline"
        accent
      />

      <section class="duplicates-panel">
        <div class="duplicates-panel__heading">
          <span class="duplicates-panel__icon"><v-icon size="20">mdi-shield-check-outline</v-icon></span>
          <div>
            <h4>{{ t('duplicateSimilarity.verificationTitle') }}</h4>
            <p>{{ t('duplicateSimilarity.verificationHint') }}</p>
          </div>
        </div>
        <SettingsSwitch option="copyVerificationSha256" :title="t('copies.full_verification')"
          :hint="t('duplicateSimilarity.shaHint')" data-testid="copy-sha256-setting" class="duplicates-setting" />
      </section>

      <section class="duplicates-panel">
        <div class="duplicates-panel__heading">
          <span class="duplicates-panel__icon"><v-icon size="20">mdi-sync</v-icon></span>
          <div>
            <h4>{{ t('duplicateSimilarity.discoveryTitle') }}</h4>
            <p>{{ t('duplicateSimilarity.discoveryHint') }}</p>
          </div>
        </div>
        <div class="duplicates-automation">
          <SettingsSwitch option="duplicatesCheckOnAdd" :title="t('duplicatesOnAdd.setting')"
          :hint="t('duplicatesOnAdd.setting_hint')" data-testid="duplicates-check-on-add" class="duplicates-setting" />
          <SettingsSwitch option="copyDiscoveryOnImport" :title="t('duplicateSimilarity.onImport')"
          :hint="t('duplicateSimilarity.onImportHint')" data-testid="copy-auto-import" class="duplicates-setting" />
          <SettingsSwitch option="copyDiscoveryOnFolderUpdate" :title="t('duplicateSimilarity.onFolder')"
          :hint="t('duplicateSimilarity.onFolderHint')" data-testid="copy-auto-folders" class="duplicates-setting" />
          <SettingsSwitch option="copyDiscoveryOnReconnect" :title="t('duplicateSimilarity.onReconnect')"
          :hint="t('duplicateSimilarity.onReconnectHint')" data-testid="copy-auto-reconnect" class="duplicates-setting" />
        </div>
      </section>
    </section>
    <SettingsTagImageAiUpscale/>
    <SettingsFindMissingMedia/>
    <SettingsGroupLabel :title="t('settingsLayout.maintenance_media_data')" icon="file-document-outline" accent/>
    <SettingsBackfillTask :config="MEDIA_CREATED_BACKFILL"/>
    <SettingsGroupLabel :title="t('settingsLayout.maintenance_cleanup')" icon="delete-sweep-outline" accent/>
    <SettingsClearGeneratedImages/>
    <SettingsLibraryReset/>
  </SettingsList>
</template>

<script setup lang="ts">
import {defineAsyncComponent, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import SettingsList from '@/components/ui/SettingsList.vue'
import SettingsGroupLabel from '@/components/settings/SettingsGroupLabel.vue'
import SettingsDuplicateSimilarity from './SettingsDuplicateSimilarity.vue'
import {
  CLIP_EMBEDDING_BACKFILL,
  FINGERPRINT_BACKFILL,
  MEDIA_CREATED_BACKFILL,
  VIDEO_CODEC_BACKFILL,
  VISUAL_HASH_BACKFILL,
} from '@/composable/useSettingsBackfillStream'

const SettingsLibraryHealthGuide = defineAsyncComponent(() => import('./SettingsLibraryHealthGuide.vue'))
const SettingsGenerateVideoImages = defineAsyncComponent(() => import('./SettingsGenerateVideoImages.vue'))
const SettingsBackfillTask = defineAsyncComponent(() => import('./SettingsBackfillTask.vue'))
const SettingsDetectFaces = defineAsyncComponent(() => import('./SettingsDetectFaces.vue'))
const SettingsFindDuplicates = defineAsyncComponent(() => import('./SettingsFindDuplicates.vue'))
const SettingsTagImageAiUpscale = defineAsyncComponent(() => import('./SettingsTagImageAiUpscale.vue'))
const SettingsFindMissingMedia = defineAsyncComponent(() => import('./SettingsFindMissingMedia.vue'))
const SettingsClearGeneratedImages = defineAsyncComponent(() => import('./SettingsClearGeneratedImages.vue'))
const SettingsLibraryReset = defineAsyncComponent(() => import('./SettingsLibraryReset.vue'))
const SettingsSwitch = defineAsyncComponent(() => import('@/components/ui/SettingsSwitch.vue'))

const {t} = useI18n()
const similaritySettings = ref<InstanceType<typeof SettingsDuplicateSimilarity> | null>(null)

async function saveSimilarity() {
  return similaritySettings.value?.save() ?? true
}
</script>

<style scoped>
.maintenance-duplicate-index,
.maintenance-duplicate-options {
  display: grid;
  gap: var(--settings-block-gap);
  min-width: 0;
}

.duplicates-panel { padding: var(--settings-card-padding, 20px); border: 1px solid rgba(var(--v-theme-on-surface), .09); border-radius: 18px; background: rgb(var(--v-theme-surface)); }
.duplicates-panel__heading { display: flex; align-items: flex-start; gap: 12px; margin-bottom: var(--settings-heading-gap, 12px); }
.duplicates-panel__icon { display: grid; place-items: center; width: 36px; height: 36px; flex-shrink: 0; border-radius: 11px; color: rgb(var(--v-theme-primary)); background: rgba(var(--v-theme-primary), .08); }
.duplicates-panel__heading :is(h3, h4) { font-size: .9375rem; font-weight: 600; line-height: 1.5; }
.duplicates-panel__heading p { margin: 3px 0 0; font-size: .8125rem; line-height: 1.5; color: rgba(var(--v-theme-on-surface), .6); }
.duplicates-setting :deep(.v-selection-control) { align-items: flex-start; }
.duplicates-automation .duplicates-setting :deep(.v-selection-control) { align-items: center; }
.duplicates-setting :deep(.v-label) { margin-left: 8px !important; }
.duplicates-setting :deep(.v-input__details) { display: none; }
.duplicates-automation > :not(:last-child) { padding-bottom: 14px; margin-bottom: 14px; border-bottom: 1px solid rgba(var(--v-theme-on-surface), .06); }
</style>
