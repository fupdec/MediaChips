<template>
  <section class="bulk-result" aria-live="polite">
    <div class="bulk-result__head">
      <span class="bulk-result__title">{{ t('bulk_editing.preview_title') }}</span>
      <v-progress-circular v-if="checking" indeterminate size="16" width="2" color="primary"/>
      <span v-else-if="preview" class="bulk-result__count">{{ t('library_actions.will_change', {count: preview.total}) }}</span>
    </div>
    <v-alert v-if="error" type="error" variant="tonal" density="compact" rounded="lg">{{ error }}</v-alert>
    <div v-if="notes.length" class="bulk-result__notes">{{ notes.join(' · ') }}</div>
    <ul v-if="preview?.items.length" class="bulk-result__items">
      <li v-for="item in preview.items" :key="item.id" class="bulk-result__item">
        <span class="bulk-result__name" :title="item.name">{{ item.name }}</span>
        <template v-if="item.to">
          <v-icon icon="mdi-arrow-right" size="14" color="primary"/>
          <span class="bulk-result__to" :title="item.to">{{ item.to }}</span>
        </template>
      </li>
    </ul>
    <div v-if="hidden > 0" class="bulk-result__notes">{{ t('library_actions.preview_more', {count: hidden}) }}</div>
  </section>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {useI18n} from 'vue-i18n'
import type {LibraryActionPreview} from '@shared/libraryActions'

const props = defineProps<{preview: LibraryActionPreview | null; checking: boolean; error: string}>()
const {t} = useI18n()

const notes = computed(() => Object.entries(props.preview?.skipped || {})
  .map(([reason, count]) => t(`library_actions.skipped_${reason}`, {count})))
const hidden = computed(() => props.preview ? props.preview.total - props.preview.items.length : 0)
</script>

<style scoped>
.bulk-result {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin: 16px 12px 8px;
  padding: 12px;
  border-radius: 14px;
  background: rgba(var(--v-theme-on-surface), 0.04);
  font-size: 0.8125rem;
}
.bulk-result__head {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 24px;
}
.bulk-result__title {
  font-size: 0.875rem;
  font-weight: 600;
}
.bulk-result__count {
  color: rgb(var(--v-theme-primary));
  font-weight: 600;
}
.bulk-result__notes {
  color: rgba(var(--v-theme-on-surface), 0.68);
  font-size: 0.75rem;
}
.bulk-result__items {
  max-height: 280px;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}
.bulk-result__item {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 28px;
}
.bulk-result__name,
.bulk-result__to {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.bulk-result__to {
  font-weight: 600;
}
</style>
