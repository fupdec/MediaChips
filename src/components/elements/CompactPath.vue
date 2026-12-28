<template>
  <span class="compact-path" :title="formatDisplayPath(path)">
    <span v-if="parts.folder" class="compact-path__folder"><bdi>{{ parts.folder }}</bdi></span>
    <span class="compact-path__name">{{ parts.name }}</span>
  </span>
</template>

<script setup lang="ts">
import {formatDisplayPath} from '@/utils/displayPath'
import {computed} from 'vue'
import {splitDisplayPath} from '@/services/originalCopyChoice'

const props = defineProps<{path: string}>()
const parts = computed(() => splitDisplayPath(formatDisplayPath(props.path)))
</script>

<style scoped lang="scss">
.compact-path {
  display: flex;
  align-items: baseline;
  min-width: 0;
  max-width: 100%;
  white-space: nowrap;
  cursor: default;
}
// The folder is cut at its start, so the closest parent folders stay readable next to the file name.
.compact-path__folder {
  flex: 0 1 auto;
  min-width: 2.5em;
  overflow: hidden;
  text-overflow: ellipsis;
  direction: rtl;
  text-align: left;
  opacity: .75;
}
.compact-path__name {
  flex: 0 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  color: rgb(var(--v-theme-on-surface));
  opacity: .9;
}
</style>
