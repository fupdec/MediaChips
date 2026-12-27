<template>
  <div class="files-copies">
    <SettingsSection class="settings-compact-group" padded>
      <SettingsFileAvailability ref="availability" @restore="restoreFolder"/>
    </SettingsSection>

    <SettingsGroupLabel class="files-copies__group" :title="t('settingsLayout.copies_paths_group')" icon="folder-move-outline" accent/>
    <SettingsSection class="settings-compact-group" padded>
      <SettingsFindMissingMedia ref="missingMedia" @relinked="availability?.invalidate()"/>
    </SettingsSection>

    <SettingsSection id="settings-change-root" class="settings-compact-group" padded>
      <SettingsBulkPathEditing operation="root" />
    </SettingsSection>

    <SettingsSection id="settings-bulk-paths" class="settings-compact-group" padded>
      <SettingsBulkPathEditing operation="text" />
    </SettingsSection>

    <SettingsSection id="settings-detach-copies" class="settings-compact-group" padded>
      <SettingsBulkPathEditing operation="detach" />
    </SettingsSection>

    <SettingsGroupLabel class="files-copies__group" :title="t('settingsLayout.copies_duplicates_group')" icon="content-copy" accent/>
    <SettingsSection class="settings-compact-group" padded>
      <section id="settings-copy-discovery" class="files-copies__panel files-copies__discovery">
        <SettingsToolPanel
          :title="t('duplicateSimilarity.foldersTitle')"
          icon="folder-search-outline"
          :description="t('fileAvailability.copiesShort')"
          :info="[t('settingsLayout.copies_discovery_description'), t('copyDiscovery.hint'), t('copyDiscovery.folders_hint')]"
        >
          <MediaCopyDiscovery ref="discovery" :show-heading="false" collapse-history minimal @mapping-changed="mapping?.reload()" />
        </SettingsToolPanel>
      </section>
    </SettingsSection>

    <SettingsSection class="settings-compact-group" padded>
      <section id="settings-source-mapping" class="files-copies__panel files-copies__mapping">
        <SettingsToolPanel
          ref="mappingPanel"
          :title="t('sourceMapping.title')"
          icon="folder-swap-outline"
          :description="t('fileAvailability.mappingShort')"
          :info="[t('settingsLayout.copies_mapping_description'), t('sourceMapping.hint'), t('sourceMapping.suggestion_hint')]"
        >
          <template #actions>
            <span ref="suggestionTools" class="files-copies__mapping-tools" />
          </template>
          <div ref="suggestions" class="files-copies__suggestions" />
          <SettingsSourceRootMapping
            ref="mapping"
            minimal
            :suggestions-target="suggestions"
            :suggestion-tools-target="suggestionTools"
            @review="openMapping"
            @mapping-changed="discovery?.reloadMatches()"
          />
        </SettingsToolPanel>
      </section>
    </SettingsSection>

    <SettingsSection class="settings-compact-group" padded>
      <SettingsFindDuplicates :save-similarity="saveSimilarity"/>
    </SettingsSection>

    <SettingsDuplicateSimilarity ref="similaritySettings" :similarity-mode="true" />

    <SettingsGroupLabel
      id="settings-duplicate-reliability-title"
      class="files-copies__group"
      :title="t('duplicateSimilarity.reliabilityTitle')"
      icon="shield-sync-outline"
      accent
    />

    <SettingsSection id="settings-duplicate-verification" class="settings-compact-group" padded>
      <section class="files-copies__panel" :aria-label="t('duplicateSimilarity.verificationTitle')">
        <SettingsToolPanel
          :title="t('duplicateSimilarity.verificationTitle')"
          icon="shield-check-outline"
          :description="t('duplicateSimilarity.verificationHint')"
        >
          <SettingsSwitch option="copyVerificationSha256" :title="t('copies.full_verification')"
            :hint="t('duplicateSimilarity.shaHint')" data-testid="copy-sha256-setting" class="duplicates-setting" />
        </SettingsToolPanel>
      </section>
    </SettingsSection>

    <SettingsSection id="settings-duplicate-automation" class="settings-compact-group" padded>
      <section class="files-copies__panel" :aria-label="t('duplicateSimilarity.discoveryTitle')">
        <SettingsToolPanel
          :title="t('duplicateSimilarity.discoveryTitle')"
          icon="sync"
          :description="t('duplicateSimilarity.discoveryHint')"
        >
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
        </SettingsToolPanel>
      </section>
    </SettingsSection>

    <SettingsSection class="settings-compact-group" padded>
      <section id="settings-file-fingerprints" class="files-copies__panel">
        <SettingsToolPanel
          :title="t('maintenanceView.duplicateIndex')"
          icon="fingerprint"
          :description="t('fileAvailability.fingerprintsShort')"
        >
          <SettingsFingerprintSummaryItem :config="FINGERPRINT_BACKFILL" section="fingerprint_backfill"/>
          <SettingsFingerprintSummaryItem :config="VISUAL_HASH_BACKFILL" section="visual_hash_backfill"/>
        </SettingsToolPanel>
      </section>
    </SettingsSection>
  </div>
</template>

<script setup lang="ts">
import {defineAsyncComponent, nextTick, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import SettingsGroupLabel from '@/components/settings/SettingsGroupLabel.vue'
import SettingsToolPanel from '@/components/settings/SettingsToolPanel.vue'
import SettingsSection from '@/components/ui/SettingsSection.vue'
import SettingsDuplicateSimilarity from './SettingsDuplicateSimilarity.vue'
import {FINGERPRINT_BACKFILL, VISUAL_HASH_BACKFILL} from '@/composable/useSettingsBackfillStream'

const SettingsFileAvailability = defineAsyncComponent(() => import('./SettingsFileAvailability.vue'))
const SettingsFingerprintSummaryItem = defineAsyncComponent(() => import('./SettingsFingerprintSummaryItem.vue'))
const SettingsFindMissingMedia = defineAsyncComponent(() => import('./SettingsFindMissingMedia.vue'))
const SettingsFindDuplicates = defineAsyncComponent(() => import('./SettingsFindDuplicates.vue'))
const SettingsSwitch = defineAsyncComponent(() => import('@/components/ui/SettingsSwitch.vue'))

const SettingsBulkPathEditing = defineAsyncComponent(() => import('@/components/settings/files/SettingsBulkPathEditing.vue'))
const SettingsSourceRootMapping = defineAsyncComponent(() => import('./SettingsSourceRootMapping.vue'))
const MediaCopyDiscovery = defineAsyncComponent(() => import('@/components/items/MediaCopyDiscovery.vue'))

const suggestions = ref<HTMLElement>()
const suggestionTools = ref<HTMLElement>()
const mappingPanel = ref<InstanceType<typeof SettingsToolPanel>>()
function openMapping() {
  mappingPanel.value?.focus()
}
const availability = ref<InstanceType<typeof SettingsFileAvailability>>()
const missingMedia = ref<InstanceType<typeof SettingsFindMissingMedia>>()

async function restoreFolder(folder: string) {
  if (!missingMedia.value?.selectOriginalFolder(folder)) return
  await nextTick()
  const element = document.getElementById('settings-find-missing-media')
  element?.scrollIntoView({behavior: 'smooth', block: 'start'})
}
const mapping = ref<InstanceType<typeof SettingsSourceRootMapping>>()
const discovery = ref<InstanceType<typeof MediaCopyDiscovery>>()
const {t} = useI18n()
const similaritySettings = ref<InstanceType<typeof SettingsDuplicateSimilarity> | null>(null)

async function saveSimilarity() {
  return similaritySettings.value?.save() ?? true
}
</script>

<style scoped>
.files-copies { display: grid; gap: var(--settings-block-gap); min-width: 0; grid-template-columns: minmax(0, 1fr); }
.files-copies__panel {
  min-width: 0;
}
.files-copies h3 { margin: 0; font-size: .9375rem; font-weight: 700; line-height: 1.4; overflow-wrap: anywhere; }
.files-copies__mapping-tools { display: flex; align-items: center; gap: 4px; margin-inline-start: auto; }
.files-copies__mapping-tools:empty { display: none; }
.files-copies__mapping h3:focus { outline: none; }
.files-copies__suggestions { display: grid; gap: 8px; }
.files-copies__suggestions:not(:empty) { margin-bottom: 14px; }
.files-copies__discovery :deep(.copy-discovery) { margin-block: 0; }

.files-copies__group { margin-block: 0; }
.duplicates-setting :deep(.v-selection-control) { align-items: flex-start; }
.duplicates-automation .duplicates-setting :deep(.v-selection-control) { align-items: center; }
.duplicates-setting :deep(.v-label) { margin-left: 8px !important; }
.duplicates-setting :deep(.v-input__details) { display: none; }
.duplicates-automation > :not(:last-child) { padding-bottom: 14px; margin-bottom: 14px; border-bottom: 1px solid rgba(var(--v-theme-on-surface), .06); }

</style>
