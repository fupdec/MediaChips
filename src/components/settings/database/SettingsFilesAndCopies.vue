<template>
  <div class="files-copies">
    <div class="files-copies__actions">
      <SettingsBulkPathEditing mode="relink" compact/>
      <SettingsBulkPathEditing mode="replace" compact/>
    </div>

    <div class="files-copies__stack">
      <section id="settings-copy-discovery" class="duplicates-panel duplicates-folders">
        <div class="duplicates-panel__heading">
          <span class="duplicates-panel__icon"><v-icon size="20">mdi-folder-search-outline</v-icon></span>
          <div>
            <h3>{{ t('duplicateSimilarity.foldersTitle') }}</h3>
            <p>{{ t('duplicateSimilarity.foldersHint') }}</p>
          </div>
        </div>
        <MediaCopyDiscovery :show-heading="false" :show-results="false" collapse-history />
      </section>
      <SettingsSourceRootMapping/>
      <SettingsBulkPathEditing mode="detach" compact/>
    </div>
  </div>
</template>

<script setup lang="ts">
import {defineAsyncComponent} from 'vue'
import {useI18n} from 'vue-i18n'

const SettingsBulkPathEditing = defineAsyncComponent(() => import('@/components/settings/files/SettingsBulkPathEditing.vue'))
const SettingsSourceRootMapping = defineAsyncComponent(() => import('./SettingsSourceRootMapping.vue'))
const MediaCopyDiscovery = defineAsyncComponent(() => import('@/components/items/MediaCopyDiscovery.vue'))

const {t} = useI18n()
</script>

<style scoped>
.files-copies,
.files-copies__stack {
  display: grid;
  gap: 16px;
  min-width: 0;
}

.files-copies__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.duplicates-panel { padding: var(--settings-card-padding, 20px); border: 1px solid rgba(var(--v-theme-on-surface), .09); border-radius: 18px; background: rgb(var(--v-theme-surface)); }
.duplicates-panel__heading { display: flex; align-items: flex-start; gap: 12px; margin-bottom: var(--settings-heading-gap, 12px); }
.duplicates-panel__icon { display: grid; place-items: center; width: 36px; height: 36px; flex-shrink: 0; border-radius: 11px; color: rgb(var(--v-theme-primary)); background: rgba(var(--v-theme-primary), .08); }
.duplicates-panel__heading :is(h3, h4) { font-size: .9375rem; font-weight: 600; line-height: 1.5; }
.duplicates-panel__heading p { margin: 3px 0 0; font-size: .8125rem; line-height: 1.5; color: rgba(var(--v-theme-on-surface), .6); }
.duplicates-folders :deep(.copy-discovery),
.duplicates-folders :deep(.copy-discovery > :last-child) { margin-block: 0; }
.duplicates-folders :deep(.v-textarea textarea) { font-family: monospace; font-size: .8125rem; line-height: 1.6; }
.duplicates-folders :deep(.copy-discovery__job) { border-color: rgba(var(--v-theme-on-surface), .07); }
</style>
