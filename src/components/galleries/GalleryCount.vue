<template>
  <span class="gallery-count">
    <v-icon size="16" icon="mdi-image-multiple-outline" aria-hidden="true"/>
    {{ t('galleries.image_count', {count}, count) }}
  </span>
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'

defineProps<{count: number}>()
const {t} = useI18n()
</script>

<style scoped>
.gallery-count {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: .8rem;
  color: rgba(var(--v-theme-on-surface), .6);
}
</style>
