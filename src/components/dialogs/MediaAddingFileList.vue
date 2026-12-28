<template>
  <v-card class="media-adding-file-list" variant="outlined" rounded="lg">
    <!-- Rows measure themselves: long paths and messages wrap instead of being cut off. -->
    <v-virtual-scroll :items="items" max-height="320">
      <template #default="{item, index}">
        <div class="media-adding-file-row" :class="{'media-adding-file-row--striped': index % 2 === 1}">
          <slot :item="item">{{ typeof item === 'string' ? formatDisplayPath(item) : item }}</slot>
        </div>
      </template>
    </v-virtual-scroll>
    <slot name="footer" />
  </v-card>
</template>

<script setup lang="ts" generic="T">
import {formatDisplayPath} from '@/utils/displayPath'
defineProps<{items: T[]}>()
defineSlots<{default?(props: {item: T}): unknown, footer?(): unknown}>()
</script>

<style scoped>
/* The outlined variant draws its border in the full text colour. */
.media-adding-file-list {
  border-color: rgba(var(--v-theme-on-surface), .12);
}

.media-adding-file-row {
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 4px;
  min-height: 36px;
  padding: 6px 12px;
  font-size: .8125rem;
  line-height: 1.45;
  overflow-wrap: anywhere;
  user-select: text;
  cursor: text;
}

.media-adding-file-row--striped {
  background: rgba(var(--v-theme-on-surface), .04);
}

.media-adding-file-row:hover {
  background: rgba(var(--v-theme-on-surface), .07);
}
</style>
