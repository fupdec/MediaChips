<template>
  <div class="fingerprint-summary-item">
    <div class="fingerprint-summary-item__text">
      <div class="fingerprint-summary-item__title">{{ t(`settings_labels.database.${config.i18nKey}`) }}</div>
      <div class="text-caption text-medium-emphasis">
        {{ active ? progressText : statusText }}
      </div>
      <div v-if="missingHint" class="text-caption text-warning mt-1">{{ missingHint }}</div>
    </div>
    <div class="d-flex flex-wrap align-center ga-2">
      <v-btn v-if="active" color="error" variant="tonal" size="small" @click="stopBackfill">
        {{ t('common.stop') }}
      </v-btn>
      <v-btn
        v-else-if="!statusLoaded || status.pending > 0"
        color="primary"
        variant="tonal"
        size="small"
        :disabled="!canStart"
        @click="startBackfill(false)"
      >
        {{ t(`settings_labels.database.${config.i18nKey}_start`) }}
      </v-btn>
      <v-btn
        :to="{path: '/settings', query: settingsSectionQuery(section)}"
        variant="text"
        size="small"
      >
        {{ t('fileAvailability.openMaintenance') }}
      </v-btn>
    </div>
    <HeavyTaskBlockedHint class="fingerprint-summary-item__blocked" :kind="heavyKind" :active="active"/>
  </div>
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'
import {useSettingsBackfillStream, type SettingsBackfillConfig} from '@/composable/useSettingsBackfillStream'
import {settingsSectionQuery} from '@/utils/settingsNavigation'
import HeavyTaskBlockedHint from '@/components/app/HeavyTaskBlockedHint.vue'

const props = defineProps<{config: SettingsBackfillConfig; section: string}>()
const {t} = useI18n()
const {
  status, statusLoaded, statusText, active, progressText, missingHint,
  canStart, heavyKind, refreshStatus, startBackfill, stopBackfill,
} = useSettingsBackfillStream(props.config)

void refreshStatus()
</script>

<style scoped>
.fingerprint-summary-item {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px 16px;
  padding-block: 8px;
}
.fingerprint-summary-item__text {
  flex: 1 1 220px;
  min-width: 0;
}
.fingerprint-summary-item__title {
  font-size: .875rem;
  font-weight: 600;
}
.fingerprint-summary-item__blocked {
  flex-basis: 100%;
}
</style>
