<template>
  <div class="media-selected-paths" role="group" :aria-label="t('media.adding.paths_section')">
    <!-- Virtual: "select all" may bring thousands of files. -->
    <v-virtual-scroll :items="paths" :item-height="32" :max-height="136">
      <template #default="{item}">
        <div class="media-selected-paths__row">
          <span class="media-selected-paths__path" :title="titles?.[item] || formatDisplayPath(item)"><bdi>{{ titles?.[item] || formatDisplayPath(item) }}</bdi></span>
          <v-btn icon="mdi-close" size="x-small" variant="text" :disabled="disabled"
                 :aria-label="t('media.adding.remove_from_selection', {path: titles?.[item] || formatDisplayPath(item)})"
                 @click="emit('remove', item)" />
        </div>
      </template>
    </v-virtual-scroll>
  </div>
</template>

<script setup lang="ts">
import {formatDisplayPath} from '@/utils/displayPath'
import {useI18n} from 'vue-i18n'

/** What will be added, wherever it was picked: folders left behind while browsing stay in sight. */
defineProps<{
  paths: string[]
  /** Readable names of remote files that are known only by id. */
  titles?: Record<string, string>
  disabled?: boolean
}>()
const emit = defineEmits<{remove: [path: string]}>()
const {t} = useI18n()
</script>

<style scoped>
.media-selected-paths {
  flex-shrink: 0;
  border-top: 1px solid rgba(var(--v-theme-primary), .1);
}

.media-selected-paths__row {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 32px;
  padding-inline: 12px 6px;
  font-size: .8125rem;
}

/* Cut at the start: the end of a path tells files apart. <bdi> keeps the path itself readable. */
.media-selected-paths__path {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  direction: rtl;
  text-align: left;
}
</style>
