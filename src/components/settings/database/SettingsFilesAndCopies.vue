<template>
  <div class="files-copies">
    <section id="settings-copy-discovery" class="files-copies__panel files-copies__discovery">
      <div class="files-copies__heading">
        <span class="files-copies__icon"><v-icon size="20">mdi-folder-search-outline</v-icon></span>
        <h3>{{ t('duplicateSimilarity.foldersTitle') }}</h3>
        <SettingsInfoHint :text="[t('copyDiscovery.hint'), t('copyDiscovery.folders_hint')]" />
      </div>
      <MediaCopyDiscovery ref="discovery" :show-heading="false" collapse-history minimal @mapping-changed="mapping?.reload()" />
    </section>

    <section id="settings-bulk-paths" class="files-copies__panel">
      <div class="files-copies__heading">
        <span class="files-copies__icon"><v-icon size="20">mdi-folder-cog-outline</v-icon></span>
        <h3>{{ t('copyDiscovery.manage_paths') }}</h3>
      </div>
      <SettingsBulkPathEditing />
    </section>

    <section id="settings-source-mapping" class="files-copies__panel files-copies__mapping">
      <div class="files-copies__heading">
        <span class="files-copies__icon"><v-icon size="20">mdi-folder-swap-outline</v-icon></span>
        <h3 ref="mappingHeading" tabindex="-1">{{ t('sourceMapping.title') }}</h3>
        <SettingsInfoHint :text="[t('sourceMapping.hint'), t('sourceMapping.suggestion_hint')]" />
        <span ref="suggestionTools" class="files-copies__mapping-tools" />
      </div>
      <div ref="suggestions" class="files-copies__suggestions" />
      <SettingsSourceRootMapping
        ref="mapping"
        minimal
        :suggestions-target="suggestions"
        :suggestion-tools-target="suggestionTools"
        @review="openMapping"
        @mapping-changed="discovery?.reloadMatches()"
      />
    </section>
  </div>
</template>

<script setup lang="ts">
import {defineAsyncComponent, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import SettingsInfoHint from '@/components/settings/SettingsInfoHint.vue'

const SettingsBulkPathEditing = defineAsyncComponent(() => import('@/components/settings/files/SettingsBulkPathEditing.vue'))
const SettingsSourceRootMapping = defineAsyncComponent(() => import('./SettingsSourceRootMapping.vue'))
const MediaCopyDiscovery = defineAsyncComponent(() => import('@/components/items/MediaCopyDiscovery.vue'))

const suggestions = ref<HTMLElement>()
const suggestionTools = ref<HTMLElement>()
const mappingHeading = ref<HTMLElement>()
function openMapping() {
  mappingHeading.value?.focus()
}
const mapping = ref<InstanceType<typeof SettingsSourceRootMapping>>()
const discovery = ref<InstanceType<typeof MediaCopyDiscovery>>()
const {t} = useI18n()
</script>

<style scoped>
.files-copies { display: grid; gap: var(--settings-block-gap); min-width: 0; grid-template-columns: minmax(0, 1fr); }
.files-copies__panel {
  min-width: 0;
  padding: var(--settings-card-padding, 20px);
  border: 1px solid rgba(var(--v-theme-primary), .14);
  border-radius: var(--settings-card-radius, 24px);
  background: linear-gradient(120deg, rgba(var(--v-theme-primary), .045), rgba(var(--v-theme-surface), .6));
}
.files-copies__heading { display: flex; align-items: center; gap: 6px; min-width: 0; }
.files-copies__heading { margin-bottom: 14px; }
.files-copies__icon {
  display: grid;
  place-items: center;
  width: 34px;
  height: 34px;
  flex: 0 0 34px;
  margin-inline-end: 6px;
  border-radius: 10px;
  color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), .09);
}
.files-copies h3 { margin: 0; font-size: .9375rem; font-weight: 700; line-height: 1.4; overflow-wrap: anywhere; }
.files-copies__mapping-tools { display: flex; align-items: center; gap: 4px; margin-inline-start: auto; }
.files-copies__mapping h3:focus { outline: none; }
.files-copies__suggestions { display: grid; gap: 8px; }
.files-copies__suggestions:not(:empty) { margin-bottom: 14px; }
.files-copies__discovery :deep(.copy-discovery) { margin-block: 0; }

@media (max-width: 600px) {
  .files-copies__icon { width: 30px; height: 30px; flex-basis: 30px; margin-inline-end: 2px; }
}
</style>
