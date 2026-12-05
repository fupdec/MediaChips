<template>
  <template v-for="(entry, index) in entries" :key="index">
    <v-divider v-if="entry.type === 'divider'" class="my-1" />
    <v-list-group v-else-if="entry.type === 'menu'">
      <template #activator="{props}">
        <v-list-item
          v-bind="props"
          :title="entry.name"
          :prepend-icon="`mdi-${entry.icon}`"
          :disabled="entry.disabled"
        />
      </template>
      <SelectionMenuEntries :entries="entry.menu ?? []" @activate="emit('activate', $event)" />
    </v-list-group>
    <v-list-item
      v-else-if="entry.type === 'item'"
      link
      :title="entry.name"
      :prepend-icon="`mdi-${entry.icon}`"
      :base-color="entry.color"
      :disabled="entry.disabled"
      @click="entry.action && emit('activate', entry.action)"
    />
  </template>
</template>

<script setup lang="ts">
import type {ItemContextMenuEntry} from '@/types/itemsPage'

defineProps<{entries: ItemContextMenuEntry[]}>()
const emit = defineEmits<{activate: [action: () => unknown]}>()
</script>
