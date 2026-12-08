<template>
  <div
    class="context-menu__hint"
    role="note"
  >
    <v-icon
      v-if="icon"
      class="context-menu__hint-icon"
      :icon="icon.startsWith('mdi-') ? icon : `mdi-${icon}`"
      size="16"
    />
    <div class="context-menu__hint-body">
      <slot>
        <span
          v-if="text"
          class="context-menu__hint-text"
        >{{ text }}</span>
      </slot>
    </div>
  </div>
</template>

<script setup lang="ts">
/**
 * Non-interactive footer/help row for context-style menus.
 * Wraps inside the menu width instead of stretching it.
 */
withDefaults(defineProps<{
  text?: string
  icon?: string
}>(), {
  text: '',
  icon: 'information-outline',
})
</script>
