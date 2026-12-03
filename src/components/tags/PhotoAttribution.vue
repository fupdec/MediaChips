<template>
  <div v-if="value" :class="['text-caption', compact ? 'openverse-credit text-medium-emphasis' : 'pa-2']">
    <span :title="value.creator">{{ value.creator }}</span>
    · <a :href="value.sourceUrl" target="_blank" rel="noopener noreferrer">{{ t('openverse.source') }}</a>
    · <a :href="value.licenseUrl" target="_blank" rel="noopener noreferrer">{{ value.license }}</a>
    <div v-if="!compact">{{ t('openverse.modified') }}</div>
  </div>
</template>
<script setup lang="ts">
import {useI18n} from 'vue-i18n'
import type {PhotoAttribution} from '@shared/tagPhotos'
defineProps<{value?: PhotoAttribution | null; compact?: boolean}>()
const {t} = useI18n()
</script>

<style scoped>
.openverse-credit {
  margin-top: 4px;
  overflow-wrap: anywhere;
  line-height: 1.5;
}

.openverse-credit a {
  color: inherit;
  text-underline-offset: 2px;
}
</style>
