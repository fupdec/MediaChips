<template>
  <div class="database-picker-entry">
    <div class="database-picker-entry__icon" :class="{'database-picker-entry__icon--active': database.active}">
      <v-icon :icon="`mdi-${database.icon || 'database-outline'}`" size="20"/>
    </div>
    <div class="database-picker-entry__info">
      <div class="database-picker-entry__title">
        <span class="database-picker-entry__name" :title="database.name">{{ database.name }}</span>
        <v-chip v-if="database.active" size="x-small" color="success" variant="tonal">
          {{ t('common.active') }}
        </v-chip>
      </div>
      <div class="database-picker-entry__stats">
        <span>
          <v-icon icon="mdi-harddisk" size="14"/>
          {{ size == null ? '…' : getReadableFileSize(size) }}
        </span>
        <span>
          <v-icon icon="mdi-archive-outline" size="14"/>
          {{ t('settings_labels.database.backups_button') }}: {{ backupCount ?? '…' }}
        </span>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'
import type {DatabaseEntry} from '@/types/settings'
import {getReadableFileSize} from '@/services/formatUtils'

defineProps<{database: DatabaseEntry; size?: number; backupCount?: number}>()
const {t} = useI18n()
</script>

<style scoped>
.database-picker-entry {
  display: flex;
  align-items: center;
  gap: 12px;
  min-width: 0;
  width: 100%;
  padding-block: 6px;
}
.database-picker-entry__icon {
  display: grid;
  place-items: center;
  flex: 0 0 36px;
  height: 36px;
  border-radius: 12px;
  color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), .08);
}
.database-picker-entry__icon--active {
  color: rgb(var(--v-theme-success));
  background: rgba(var(--v-theme-success), .1);
}
.database-picker-entry__info {
  flex: 1;
  min-width: 0;
}
.database-picker-entry__title {
  display: flex;
  align-items: center;
  gap: 8px;
}
.database-picker-entry__name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: .875rem;
  font-weight: 600;
}
.database-picker-entry__stats {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 14px;
  margin-top: 3px;
  font-size: .75rem;
  color: rgba(var(--v-theme-on-surface), .6);
  font-variant-numeric: tabular-nums;
}
.database-picker-entry__stats span {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
</style>
