<template>
  <div
    ref="sentinel"
    class="items-control-deck-sentinel"
    aria-hidden="true"
  />
  <div
    v-bind="$attrs"
    class="items-control-deck items-control-deck--browser"
    :class="{'items-control-deck--panels-only': panelsOnly}"
    :style="panelsOnly ? {marginTop: `${hiddenHeight}px`} : undefined"
  >
    <div class="items-control-deck__surface items-control-deck__surface--card">
      <div
        ref="deckHeader"
        class="items-page-header items-control-deck__header items-page-header--deck d-flex align-center justify-space-between flex-nowrap ga-2"
      >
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

        <!-- Keeps the header height while the buttons are in the app bar, so the page doesn't shift. -->
        <div v-if="controlsInAppBar" ref="controlsPlaceholder" class="items-control-deck__controls" aria-hidden="true"/>
        <Teleport :to="appBarDeckHost || 'body'" :disabled="!controlsInAppBar">
          <div
            v-if="$slots.controls"
            ref="controls"
            class="d-flex align-center flex-nowrap ga-2 items-control-deck__controls"
            :class="controlsClass"
          >
            <slot name="controls" :in-app-bar="controlsInAppBar" :labels="labelsInAppBar" :toggle-panel="togglePanel" :panel-active="panelActive"/>
          </div>
        </Teleport>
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
import {useDisplay} from 'vuetify'
import {useDeckControlsFlow} from '@/composable/useDeckControlsFlow'
import {appBarDeckHost, useDeckControlsInAppBar} from '@/composable/useDeckControlsInAppBar'

defineOptions({inheritAttrs: false})

const props = withDefaults(defineProps<{
  /** MDI icon name, with or without the `mdi-` prefix. */
  icon: string
  title: string
  controlsClass?: string
  /** Thin indeterminate bar along the bottom edge (scans, long reloads). */
  loading?: boolean
  /** Show the controls in the app bar while the deck is scrolled away (not on phones). */
  controlsToAppBar?: boolean
  /** A panel under the header is open (opened from the app bar, it sticks there without the rest of the deck). */
  panelOpen?: boolean
}>(), {
  controlsClass: undefined,
  loading: false,
  controlsToAppBar: true,
  panelOpen: false,
})

const emit = defineEmits<{
  /** Another panel is opened from the app bar: close the ones left open in the deck. */
  closePanels: []
}>()

const titleExpanded = ref(false)
watch(() => props.title, () => { titleExpanded.value = false })

const {xs} = useDisplay()
const sentinel = ref<HTMLElement | null>(null)

const {deckHeader, controlsInAppBar, labelsInAppBar, panelsOnly, hiddenHeight, panelActive, togglePanel} = useDeckControlsInAppBar({
  enabled: () => props.controlsToAppBar && !xs.value,
  panelOpen: () => props.panelOpen,
  closePanels: () => emit('closePanels'),
  sentinel,
})
const controls = ref<HTMLElement | null>(null)
const controlsPlaceholder = ref<HTMLElement | null>(null)
useDeckControlsFlow(controlsInAppBar, controls, controlsPlaceholder)

const iconName = computed(() => (props.icon.startsWith('mdi-') ? props.icon : `mdi-${props.icon}`))
</script>
