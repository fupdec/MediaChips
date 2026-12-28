<template>
  <!-- MOBILE VERSION -->
  <v-tooltip v-if="mdAndDown || iconOnly" location="bottom">
    <template #activator="{ props }">
      <v-btn
        :aria-label="badge ? `${text} (${badge})` : text"
        v-bind="props"
        :data-feature-hint="featureHint"
        @click="onClick"
        :disabled="disabled"
        :color="color"
        :size="size"
        icon
      >
        <v-badge
          v-if="badge"
          dot
          location="bottom end"
          :offset-x="-4"
          :offset-y="-4"
          color="secondary"
          overlap
        >
          <v-icon :icon="`mdi-${icon}`"/>
        </v-badge>

        <v-icon v-else :icon="`mdi-${icon}`"/>
      </v-btn>
    </template>

    <span>{{ text }}</span>
  </v-tooltip>

  <!-- DESKTOP VERSION -->
  <v-btn
    v-else
    :aria-label="badge ? `${text} (${badge})` : undefined"
    :data-feature-hint="featureHint"
    @click="onClick"
    :disabled="disabled"
    :variant="active ? 'flat' : variant"
    :color="active ? 'primary' : color"
    :size="size"
    rounded="xl"
    class="ml-1"
  >
    <v-icon :icon="`mdi-${icon}`" start/>
    <span>{{ text }}</span>
    <!-- In the sidebar the label may be hidden (collapsed rail): the tooltip names the button. -->
    <v-tooltip v-if="tooltipLocation" activator="parent" :location="tooltipLocation">{{ text }}</v-tooltip>
    <v-badge v-if="badge" :content="String(badge)" inline color="secondary" class="ml-1"/>
    <template v-if="hotkey && !hideHotkey" #append>
      <v-hotkey :keys="hotkey" variant="flat"/>
    </template>
  </v-btn>
</template>

<script setup lang="ts">
import {useDisplay} from 'vuetify'
import type { PropType } from 'vue'

const props = defineProps({
  action: Function as PropType<() => void>,
  icon: String,
  featureHint: String,
  text: String,
  /** A value after the label on the full button, a dot in the bottom right corner of the icon one. */
  badge: {
    type: [String, Boolean, Number] as PropType<string | boolean | number>,
    default: false,
  },
  disabled: Boolean,
  active: Boolean,
  hotkey: String,
  color: {
    type: String,
    default: undefined,
  },
  size: {
    type: String,
    default: undefined,
  },
  variant: {
    type: String as PropType<'text' | 'flat' | 'elevated' | 'outlined' | 'plain' | 'tonal'>,
    default: 'text',
  },
  /** Shows a tooltip with the label on the desktop button; set where the label can be hidden. */
  tooltipLocation: {
    type: String as PropType<'bottom' | 'end'>,
    default: undefined,
  },
  iconOnly: Boolean,
  hideHotkey: Boolean,
})

const {mdAndDown} = useDisplay()

/**
 * Electron/Chromium can leave a clicked header button :focus-visible, so Vuetify keeps its focus
 * overlay on and the button looks pressed. Drop focus after a pointer click (detail > 0);
 * keyboard activation (detail 0) keeps the focus ring.
 */
function onClick(event: MouseEvent) {
  if (event.detail > 0) (event.currentTarget as HTMLElement | null)?.blur()
  props.action?.()
}
</script>

