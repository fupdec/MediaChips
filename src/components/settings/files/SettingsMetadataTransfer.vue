<template>
  <div class="metadata-settings">
    <SettingsCategoryDivider :title="t('metadata_transfer.title')" icon="swap-horizontal">
      <template #title>
        <span class="metadata-settings__title">
          <span>{{ t('metadata_transfer.title') }}</span>
          <ButtonDocumentation id="settings.files.metadata_transfer" dense class="metadata-settings__help"/>
        </span>
      </template>
    </SettingsCategoryDivider>

    <div class="metadata-settings__panel">
      <div class="metadata-settings__row">
        <span class="metadata-settings__icon" aria-hidden="true">
          <v-icon icon="mdi-import" size="20"/>
        </span>
        <div class="metadata-settings__text">
          <h3>{{ t('metadata_transfer.import') }}</h3>
          <p>{{ t('metadata_transfer.settings_import_description') }}</p>
        </div>
        <DialogMetadataTransfer>
          <template #activator="{open}">
            <v-btn
              class="metadata-settings__button"
              color="primary"
              variant="flat"
              prepend-icon="mdi-import"
              @click="open()"
            >
              {{ t('metadata_transfer.settings_import_action') }}
            </v-btn>
          </template>
        </DialogMetadataTransfer>
      </div>

      <div class="metadata-settings__export">
        <div class="metadata-settings__row">
          <span class="metadata-settings__icon" aria-hidden="true">
            <v-icon icon="mdi-export" size="20"/>
          </span>
          <div class="metadata-settings__text">
            <h3>{{ t('metadata_transfer.settings_export_title') }}</h3>
            <p>{{ t('metadata_transfer.settings_selection_hint', {action: t('metadata_transfer.title')}) }}</p>
          </div>
          <v-btn
            class="metadata-settings__button"
            color="primary"
            variant="tonal"
            append-icon="mdi-arrow-right"
            to="/media"
          >
            {{ t('metadata_transfer.settings_open_library') }}
          </v-btn>
        </div>

        <div class="metadata-settings__options">
          <div class="metadata-settings__option">
            <v-icon icon="mdi-download-outline" size="18" aria-hidden="true"/>
            <div>
              <div class="metadata-settings__option-heading">
                <span>{{ t('metadata_transfer.export') }}</span>
                <span class="metadata-settings__formats">
                  <span class="metadata-settings__format">JSON</span>
                </span>
              </div>
              <p>{{ t('metadata_transfer.settings_export_description') }}</p>
            </div>
          </div>
          <div class="metadata-settings__option">
            <v-icon icon="mdi-file-document-outline" size="18" aria-hidden="true"/>
            <div>
              <div class="metadata-settings__option-heading">
                <span>{{ t('metadata_transfer.sidecars') }}</span>
                <span class="metadata-settings__formats">
                  <span v-for="format in ['JSON', 'XMP', 'NFO']" :key="format" class="metadata-settings__format">{{ format }}</span>
                </span>
              </div>
              <p>{{ t('metadata_transfer.settings_sidecars_description') }}</p>
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import {defineAsyncComponent} from 'vue'
import {useI18n} from 'vue-i18n'
import SettingsCategoryDivider from '@/components/ui/SettingsCategoryDivider.vue'
import ButtonDocumentation from '@/components/ui/ButtonDocumentation.vue'

const DialogMetadataTransfer = defineAsyncComponent(() => import('@/components/dialogs/DialogMetadataTransfer.vue'))
const {t} = useI18n()
</script>

<style scoped>
.metadata-settings {
  container-type: inline-size;
}

.metadata-settings__title {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}

.metadata-settings__title :deep(.metadata-settings__help) {
  flex: 0 0 28px;
  width: 28px;
  min-width: 28px;
  height: 28px;
  margin: 0;
}

.metadata-settings__panel {
  margin-top: 4px;
  border: 1px solid rgba(var(--v-theme-on-surface), .1);
  border-radius: 16px;
  background: rgba(var(--v-theme-surface), .55);
}

.metadata-settings__row {
  display: grid;
  grid-template-columns: 36px minmax(0, 1fr);
  align-items: center;
  gap: 12px;
  padding: 16px;
}

.metadata-settings__export {
  border-top: 1px solid rgba(var(--v-theme-on-surface), .08);
}

.metadata-settings__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  border-radius: 10px;
  color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), .1);
}

.metadata-settings__text {
  min-width: 0;
}

.metadata-settings__text h3 {
  margin: 0 0 3px;
  font-size: .875rem;
  font-weight: 600;
  line-height: 1.4;
}

.metadata-settings p {
  margin: 0;
  color: rgba(var(--v-theme-on-surface), .72);
  font-size: .8125rem;
  line-height: 1.5;
}

.metadata-settings__button {
  grid-column: 2;
  justify-self: start;
  min-height: 36px;
  max-width: 100%;
  border-radius: 10px;
  box-shadow: none;
  font-size: .8125rem;
  letter-spacing: normal;
  text-transform: none;
}

.metadata-settings__options {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 10px;
  padding: 0 16px 16px;
}

.metadata-settings__option {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  min-width: 0;
  padding: 12px;
  border-radius: 12px;
  background: rgba(var(--v-theme-on-surface), .035);
}

.metadata-settings__option > .v-icon {
  flex-shrink: 0;
  margin-top: 2px;
  color: rgba(var(--v-theme-on-surface), .6);
}

.metadata-settings__option > div {
  flex: 1;
  min-width: 0;
}

.metadata-settings__option-heading {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px 8px;
  margin-bottom: 3px;
  font-size: .8125rem;
  font-weight: 600;
  line-height: 1.4;
}

.metadata-settings__formats {
  display: inline-flex;
  flex-wrap: wrap;
  gap: 4px;
}

.metadata-settings__format {
  padding: 1px 6px;
  border: 1px solid rgba(var(--v-theme-on-surface), .1);
  border-radius: 6px;
  color: rgba(var(--v-theme-on-surface), .72);
  font-size: .6875rem;
  font-weight: 600;
  line-height: 1.4;
}

@container (min-width: 640px) {
  .metadata-settings__row {
    grid-template-columns: 36px minmax(0, 1fr) auto;
    gap: 14px;
  }

  .metadata-settings__button {
    grid-column: 3;
    justify-self: stretch;
    min-width: 200px;
  }

  .metadata-settings__options {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    padding-inline-start: 66px;
  }
}
</style>
