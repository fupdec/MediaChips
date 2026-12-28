<template>
  <v-btn
    v-tooltip:top="label"
    :aria-label="label"
    :color="color"
    class="notification-icon"
    variant="tonal"
    size="36"
    icon
  >
    <v-icon size="20">mdi-{{ icon }}</v-icon>
    <span
      v-if="progress != null"
      class="notification-icon__progress"
      :style="{transform: `scaleX(${Math.max(0, Math.min(100, progress)) / 100})`}"
      aria-hidden="true"
    ></span>
  </v-btn>
</template>

<script setup lang="ts">
/** A pop-up notification reduced to its icon; the click that expands it is handled by the owner. */
defineProps<{
  icon?: string
  color?: string
  /** Plain text: the tooltip and the accessible name. */
  label: string
  /** 0–100 while the notification reports progress. */
  progress?: number | null
}>()
</script>

<style scoped lang="scss">
.notification-icon {
  overflow: hidden;
  pointer-events: all;
  // The tonal tint alone is see-through over the page.
  background: rgb(var(--v-theme-surface));
  border: 1px solid currentColor;
  border-radius: 10px;
  box-shadow: 0 4px 14px rgba(0, 0, 0, 0.28);

  &__progress {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 3px;
    background: currentColor;
    transform-origin: left center;
  }
}
</style>
