<template>
  <v-dialog
    v-bind="$attrs"
    :attach="attach"
    :model-value="modelValue"
    :width="DIALOG_WIDTHS[size]"
    :fullscreen="fullscreen"
    :persistent="persistent"
    scrollable
    @update:model-value="onToggle"
  >
    <template v-if="$slots.activator" #activator="activator">
      <slot name="activator" v-bind="activator" />
    </template>

    <v-card class="app-dialog" :class="cardClass">
      <DialogHeader
        :header="title"
        :subheader="subtitle"
        :icon="icon"
        :tone="tone"
        :buttons="buttons"
        :dirty="guard?.dirty.value"
        :loading="loading"
        compact
        closable
        :close-disabled="closeLocked"
        :close-label="closeLabel"
        @close="requestClose"
      />

      <div v-if="$slots.toolbar" class="app-dialog__toolbar px-4 py-3 px-sm-6">
        <slot name="toolbar" />
      </div>

      <v-card-text :class="flush ? 'pa-0' : 'pa-4 pa-sm-6'">
        <slot />
      </v-card-text>
    </v-card>
  </v-dialog>

  <DialogUnsaved
    v-if="guard"
    :attach="attach"
    :model-value="guard.confirmOpen.value"
    @update:model-value="setConfirmOpen"
    @discard="guard.discard()"
  />
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {useDisplay} from 'vuetify'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import type {DialogHeaderButton, DialogHeaderTone} from '@/components/elements/dialogHeaderTypes'
import DialogUnsaved from '@/components/dialogs/DialogUnsaved.vue'
import type {UnsavedGuard} from '@/composable/useUnsavedGuard'
import {DIALOG_WIDTHS, type DialogSize} from '@/utils/dialogSizes'

/**
 * The common frame of dialogs: one of four widths, full screen on phones, every action in the header
 * (the main one last, next to the close button) and one way to close. Other v-dialog props pass through.
 */
defineOptions({inheritAttrs: false})

const props = withDefaults(defineProps<{
  modelValue: boolean
  title: string
  subtitle?: string
  icon?: string
  size?: DialogSize
  tone?: DialogHeaderTone
  buttons?: DialogHeaderButton[]
  /** Ignore outside clicks. Esc and the close button still work. */
  persistent?: boolean
  /** Thin progress line under the header. */
  loading?: boolean
  /** Overlay target, e.g. the player in native fullscreen; the unsaved question follows it. */
  attach?: string | boolean
  closeDisabled?: boolean
  closeLabel?: string
  /** Class of the card: other v-dialog attributes, `class` included, go to the overlay. */
  cardClass?: string
  /** No padding around the content: it draws its own background or reaches the edges. */
  flush?: boolean
  /** Result of useUnsavedGuard(): the frame then asks before dropping input and locks closing while saving. */
  guard?: UnsavedGuard
}>(), {
  size: 'md',
  attach: false,
  tone: 'primary',
  buttons: () => [],
})

const emit = defineEmits<{
  /** Every way to close without a guard; with one, the guard's own `close` is called instead. */
  close: []
  /** The element in the `activator` slot was used. */
  open: []
}>()

const {xs} = useDisplay()
// A small dialog is a question or a single choice: it stays a card on phones too.
const fullscreen = computed(() => xs.value && props.size !== 'sm')
const closeLocked = computed(() => props.closeDisabled || Boolean(props.guard?.busy.value))

function requestClose() {
  if (closeLocked.value) return
  if (props.guard) props.guard.requestClose()
  else emit('close')
}

function onToggle(open: boolean) {
  if (open) emit('open')
  else requestClose()
}

function setConfirmOpen(open: boolean) {
  const {guard} = props
  if (guard) guard.confirmOpen.value = open
}
</script>

<style scoped>
/* Stays in place while the content scrolls. */
.app-dialog__toolbar {
  flex-shrink: 0;
  border-bottom: 1px solid rgba(var(--v-border-color), var(--v-border-opacity));
}

/* The global 16px radius of dialog cards would leave cut corners in full screen. */
:global(.v-dialog--fullscreen > .v-overlay__content > .app-dialog.v-card) {
  border-radius: 0 !important;
}
</style>
