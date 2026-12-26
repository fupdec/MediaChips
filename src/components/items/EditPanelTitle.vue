<template>
  <span class="edit-panel-title">
    <v-icon size="16" class="edit-panel-title__chevron" aria-hidden="true">
      {{ expanded ? 'mdi-chevron-up' : 'mdi-chevron-down' }}
    </v-icon>
    <v-icon size="15" class="edit-panel-title__icon" aria-hidden="true">{{ icon }}</v-icon>
    <span class="edit-panel-title__label">{{ label }}</span>
    <span v-for="badge in badges" :key="badge.label" class="edit-panel-badge" :title="badge.label" aria-hidden="true">
      <v-icon v-if="badge.icon" size="14">{{ badge.icon }}</v-icon>
      <span>{{ badge.value }}</span>
    </span>
  </span>
</template>

<script setup lang="ts">
defineProps<{
  expanded: boolean
  icon: string
  label: string
  badges?: {label: string; value: string; icon?: string}[]
}>()
</script>
