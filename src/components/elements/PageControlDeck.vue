<template>
  <div
    ref="controlDeckSentinel"
    class="items-control-deck-sentinel"
    aria-hidden="true"
  />
  <div
    v-bind="$attrs"
    class="items-control-deck items-control-deck--browser"
    :class="controlDeckClass"
  >
    <div class="items-control-deck__surface items-control-deck__surface--card">
      <div
        class="items-page-header items-control-deck__header items-page-header--deck d-flex align-center justify-space-between flex-nowrap ga-2"
      >
        <button
          type="button"
          class="items-control-deck__sticky-pin"
          :class="{'items-control-deck__sticky-pin--active': stickyControlDeck}"
          :aria-pressed="stickyControlDeck ? 'true' : 'false'"
          :aria-label="pinLabel"
          v-tooltip:top="pinLabel"
          @click="toggleStickyControlDeck"
        >
          <span class="items-control-deck__sticky-pin-glyph" aria-hidden="true">
            <v-icon size="16" icon="mdi-pin"/>
          </span>
        </button>

        <div class="items-page-header__title min-width-0">
          <div class="items-page-header__heading min-width-0">
            <v-icon class="items-page-header__icon" start>{{ iconName }}</v-icon>
            <!-- A cut title opens in full on tap; the text itself is always there for screen readers. -->
            <span
              class="items-page-header__name"
              :class="{'text-truncate': !titleExpanded}"
              :title="title"
              @click="titleExpanded = !titleExpanded"
            >{{ title }}</span>
          </div>
          <div v-if="$slots.badges" class="items-page-header__badges">
            <slot name="badges"/>
          </div>
        </div>

        <div
          v-if="$slots.controls"
          class="d-flex align-center flex-nowrap ga-2 items-control-deck__controls"
          :class="controlsClass"
        >
          <slot name="controls"/>
        </div>
      </div>

      <!-- Sections under the header (filters, appearance, studio rows). -->
      <slot/>

      <v-progress-linear
        v-if="loading"
        class="items-control-deck__progress"
        color="primary"
        height="3"
        indeterminate
        absolute
        location="bottom"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useStickyControlDeck} from '@/composable/useStickyControlDeck'

defineOptions({inheritAttrs: false})

const props = withDefaults(defineProps<{
  /** MDI icon name, with or without the `mdi-` prefix. */
  icon: string
  title: string
  controlsClass?: string
  /** Thin indeterminate bar along the bottom edge (scans, long reloads). */
  loading?: boolean
}>(), {
  controlsClass: undefined,
  loading: false,
})

const {t} = useI18n()

const titleExpanded = ref(false)
watch(() => props.title, () => { titleExpanded.value = false })

const {
  controlDeckSentinel,
  controlDeckClass,
  stickyControlDeck,
  toggleStickyControlDeck,
} = useStickyControlDeck()

const iconName = computed(() => (props.icon.startsWith('mdi-') ? props.icon : `mdi-${props.icon}`))

const pinLabel = computed(() => (stickyControlDeck.value
  ? t('settings_labels.appearance.sticky_control_deck_unpin')
  : t('settings_labels.appearance.sticky_control_deck_pin')))
</script>
