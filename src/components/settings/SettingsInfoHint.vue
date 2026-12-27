<template>
  <v-tooltip location="top" max-width="360" open-on-hover open-on-click open-on-focus>
    <template #activator="{props: tooltipProps}">
      <slot :props="tooltipProps">
        <button
          v-bind="tooltipProps"
          type="button"
          class="settings-info-hint"
          :aria-label="content"
          @click.stop.prevent
        >
          <v-icon size="16" aria-hidden="true">mdi-information-outline</v-icon>
        </button>
      </slot>
    </template>
    <span class="settings-info-hint__text">{{ content }}</span>
  </v-tooltip>
</template>

<script setup lang="ts">
import {computed} from 'vue'

const props = defineProps<{text: string | string[]}>()
const content = computed(() => Array.isArray(props.text) ? props.text.filter(Boolean).join('\n\n') : props.text)

defineSlots<{default?(props: {props: Record<string, unknown>}): unknown}>()
</script>

<style scoped>
.settings-info-hint {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 24px;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: transparent;
  color: rgba(var(--v-theme-on-surface), .5);
  cursor: help;
  vertical-align: middle;
}
.settings-info-hint:hover,
.settings-info-hint:focus-visible {
  color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), .08);
}
.settings-info-hint:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: 1px;
}
.settings-info-hint__text {
  white-space: pre-line;
  line-height: 1.5;
  overflow-wrap: anywhere;
}
</style>
