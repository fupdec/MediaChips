<template>
  <v-tooltip location="top start" max-width="560" open-delay="350" open-on-focus content-class="compact-path__tooltip">
    <template #activator="{props: tooltipProps}">
      <span v-bind="tooltipProps" class="compact-path" tabindex="0" :aria-label="path">
        <span v-if="parts.folder" class="compact-path__folder"><bdi>{{ parts.folder }}</bdi></span>
        <span class="compact-path__name">{{ parts.name }}</span>
      </span>
    </template>
    <span class="compact-path__full">{{ path }}</span>
  </v-tooltip>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {splitDisplayPath} from '@/services/originalCopyChoice'

const props = defineProps<{path: string}>()
const parts = computed(() => splitDisplayPath(props.path))
</script>

<style scoped lang="scss">
.compact-path {
  display: flex;
  align-items: baseline;
  min-width: 0;
  max-width: 100%;
  white-space: nowrap;
  border-radius: 4px;
  cursor: default;
  &:focus-visible { outline: 2px solid rgb(var(--v-theme-primary)); outline-offset: 1px; }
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

<style lang="scss">
.compact-path__tooltip .compact-path__full {
  display: block;
  overflow-wrap: anywhere;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: .75rem;
  line-height: 1.5;
}
</style>
