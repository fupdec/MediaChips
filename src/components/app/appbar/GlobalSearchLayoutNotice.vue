<template>
  <div class="global-search-layout-notice text-caption text-medium-emphasis" role="status">
    <v-icon size="14" class="mr-1">mdi-keyboard-outline</v-icon>
    <span>{{ t('globalSearch.layout_corrected', {query: queries.join(', ')}) }}</span>
    <button type="button" class="global-search-layout-notice__link" @click="emit('open-settings')">
      {{ t('globalSearch.layout_corrected_disable') }}
    </button>
  </div>
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'

defineProps<{
  /** The corrected queries that produced the shown results. */
  queries: string[]
}>()

const emit = defineEmits<{
  'open-settings': []
}>()

const {t} = useI18n()
</script>

<style scoped>
.global-search-layout-notice {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 2px 6px;
  padding: 6px 12px;
}

.global-search-layout-notice__link {
  border: 0;
  padding: 0;
  background: none;
  color: rgb(var(--v-theme-primary));
  cursor: pointer;
  font: inherit;
  text-decoration: underline;
}
</style>
