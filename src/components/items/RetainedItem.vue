<template>
  <slot v-if="!enabled" />
  <div
    v-else
    ref="root"
    class="retained-item"
    :class="{ 'item item-media retained-item--suspended': !mounted }"
    :data-item-id="mounted ? undefined : itemId"
    :style="placeholderStyle"
    :aria-hidden="mounted ? undefined : true"
    @focusout="onFocusout"
    @dragstart.capture="onDragstart"
    @dragend.capture="onDragend"
  >
    <slot v-if="mounted" />
  </div>
</template>

<script setup lang="ts">
import {computed, ref} from 'vue'
import {useRetainedCard} from '@/composable/useRetainedCard'

const props = defineProps<{itemId: number | string; enabled: boolean; layoutKey?: unknown}>()
const root = ref<HTMLElement | null>(null)
const {mounted, placeholderStyle, onFocusout, onDragstart, onDragend} = useRetainedCard(
  root,
  computed(() => props.enabled),
  computed(() => props.layoutKey),
)
</script>

<style scoped>
.retained-item {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  min-width: 0;
  box-sizing: border-box;
  align-self: stretch;
}
</style>
