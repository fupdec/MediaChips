<template>
  <div class="data-folder">
    <div class="data-folder__header">
      <div class="data-folder__icon" aria-hidden="true">
        <v-icon icon="mdi-folder-outline" size="26"/>
      </div>
      <div class="data-folder__copy">
        <h3>{{ t('settings_labels.tools.data_folder_title') }}</h3>
        <p>{{ t('settings_labels.tools.open_app_data_folder') }}</p>
      </div>
      <v-btn
        class="data-folder__action"
        color="primary"
        rounded="lg"
        variant="tonal"
        prepend-icon="mdi-folder-open-outline"
        append-icon="mdi-chevron-right"
        :disabled="!store.dbPath"
        @click="openFolder"
      >
        {{ t('settings_labels.tools.open_data_folder_btn') }}
      </v-btn>
    </div>
    <div v-if="store.dbPath" class="data-folder__path">
      <div class="data-folder__value" :title="store.dbPath">
        <bdi dir="ltr">{{ store.dbPath }}</bdi>
      </div>
      <v-btn
        icon="mdi-content-copy"
        size="small"
        variant="text"
        color="primary"
        :title="t('common.copy_path')"
        :aria-label="t('common.copy_path')"
        @click="copyToClipboard(store.dbPath, {successText: t('common.copied')})"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {copyToClipboard} from '@/utils/copyToClipboard'
import {openPath} from '@/services/shellService'

const store = useAppStore()
const {t} = useI18n()

const openFolder = () => {
  // dbPath is already the active database directory (app_storage/<id>), not a file.
  if (!store.dbPath) return
  openPath(store.dbPath, false)
}
</script>

<style scoped>
.data-folder__header {
  display: flex;
  align-items: center;
  gap: 16px;
  flex-wrap: wrap;
}

.data-folder__icon {
  display: grid;
  place-items: center;
  flex: 0 0 48px;
  height: 48px;
  border-radius: 14px;
  color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), .09);
}

.data-folder__copy {
  flex: 1 1 18rem;
  min-width: 0;
}

.data-folder__copy h3 {
  margin: 0 0 6px;
  font-size: .9375rem;
  font-weight: 600;
  line-height: 1.4;
}

.data-folder__copy p {
  margin: 0;
  color: rgba(var(--v-theme-on-surface), .65);
  font-size: .8125rem;
  line-height: 1.6;
}

.data-folder__action {
  min-height: 40px;
  height: auto;
  padding-block: 9px;
  max-width: 100%;
  text-transform: none;
  white-space: normal;
}

@media (max-width: 600px) {
  .data-folder__copy {
    flex-basis: calc(100% - 64px);
  }

  .data-folder__action {
    width: 100%;
  }
}

.data-folder__path {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-top: 18px;
  padding-top: 10px;
  border-top: 1px solid rgba(var(--v-theme-on-surface), .08);
  color: rgba(var(--v-theme-on-surface), .65);
}

.data-folder__value {
  flex: 1;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
  /* Keep the active directory visible when the path is too long. */
  direction: rtl;
  text-align: left;
  font: .8125rem/1.5 ui-monospace, monospace;
  user-select: text;
}
</style>
