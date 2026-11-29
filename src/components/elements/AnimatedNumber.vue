<template>
  <span class="animated-number">{{ text }}</span>
</template>

<script setup lang="ts">
import {computed, onBeforeUnmount, ref, watch} from 'vue'

const props = withDefaults(defineProps<{ value: number; duration?: number; format?: (n: number) => string }>(), {
  duration: 600,
  format: undefined,
})

const shown = ref(props.value)
let raf = 0

const text = computed(() => (props.format ? props.format(shown.value) : String(Math.round(shown.value))))

function stop(): void {
  if (raf) cancelAnimationFrame(raf)
  raf = 0
}

watch(() => props.value, (to) => {
  stop()
  const from = shown.value
  const reduced = typeof window !== 'undefined' && window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
  if (reduced || from === to) {
    shown.value = to
    return
  }
  const start = performance.now()
  const step = (now: number) => {
    const p = Math.min(1, (now - start) / props.duration)
    const eased = 1 - Math.pow(1 - p, 3)
    shown.value = from + (to - from) * eased
    raf = p < 1 ? requestAnimationFrame(step) : 0
  }
  raf = requestAnimationFrame(step)
})

onBeforeUnmount(stop)
</script>

<style scoped>
.animated-number {
  font-variant-numeric: tabular-nums;
}
</style>
