<template>
  <div class="compare-frame">
    <div
      ref="stageRef"
      class="compare-stage"
      :style="stageStyle"
      role="slider"
      tabindex="0"
      :aria-label="ariaLabel"
      aria-valuemin="0"
      aria-valuemax="100"
      :aria-valuenow="Math.round(position)"
      @pointerdown="onPointerDown"
      @pointermove="onPointerMove"
      @pointerup="onPointerUp"
      @pointercancel="onPointerUp"
      @keydown="onKeyDown"
    >
      <img :src="afterSrc" :alt="afterLabel" class="compare-stage__img" draggable="false" />
      <img
        :src="beforeSrc"
        :alt="beforeLabel"
        class="compare-stage__img compare-stage__img--before"
        :style="{clipPath: `inset(0 ${100 - position}% 0 0)`}"
        draggable="false"
      />

      <div v-if="beforeLabel" class="compare-badge compare-badge--before">
        <span>{{ beforeLabel }}</span>
        <span v-if="beforeMeta" class="compare-badge__meta">{{ beforeMeta }}</span>
      </div>
      <div v-if="afterLabel" class="compare-badge compare-badge--after">
        <span>{{ afterLabel }}</span>
        <span v-if="afterMeta" class="compare-badge__meta">{{ afterMeta }}</span>
      </div>

      <div class="compare-divider" :style="{left: `${position}%`}">
        <div class="compare-divider__line" />
        <div class="compare-divider__handle" aria-hidden="true">
          <v-icon icon="mdi-arrow-left-right" size="16" />
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import {computed, ref} from 'vue'

const props = withDefaults(defineProps<{
  beforeSrc: string
  afterSrc: string
  beforeLabel?: string
  afterLabel?: string
  beforeMeta?: string
  afterMeta?: string
  aspectRatio?: number
  ariaLabel?: string
}>(), {
  beforeLabel: '',
  afterLabel: '',
  beforeMeta: '',
  afterMeta: '',
  aspectRatio: 16 / 9,
  ariaLabel: 'Compare original and upscaled frames',
})

const stageRef = ref<HTMLElement | null>(null)
const position = ref(50)
const dragging = ref(false)

const stageStyle = computed(() => {
  const ratio = props.aspectRatio > 0 ? props.aspectRatio : 16 / 9
  return {aspectRatio: String(ratio)}
})

function updateFromClientX(clientX: number) {
  const el = stageRef.value
  if (!el) return
  const rect = el.getBoundingClientRect()
  if (!(rect.width > 0)) return
  const next = ((clientX - rect.left) / rect.width) * 100
  position.value = Math.min(100, Math.max(0, next))
}

function onPointerDown(event: PointerEvent) {
  if (event.button !== 0 && event.pointerType === 'mouse') return
  dragging.value = true
  ;(event.currentTarget as HTMLElement).setPointerCapture(event.pointerId)
  updateFromClientX(event.clientX)
}

function onPointerMove(event: PointerEvent) {
  if (!dragging.value) return
  updateFromClientX(event.clientX)
}

function onPointerUp(event: PointerEvent) {
  if (!dragging.value) return
  dragging.value = false
  try {
    ;(event.currentTarget as HTMLElement).releasePointerCapture(event.pointerId)
  } catch {
    // Pointer capture may already be released.
  }
}

function onKeyDown(event: KeyboardEvent) {
  const step = event.shiftKey ? 10 : 2
  if (event.key === 'ArrowLeft') {
    event.preventDefault()
    position.value = Math.max(0, position.value - step)
  } else if (event.key === 'ArrowRight') {
    event.preventDefault()
    position.value = Math.min(100, position.value + step)
  } else if (event.key === 'Home') {
    event.preventDefault()
    position.value = 0
  } else if (event.key === 'End') {
    event.preventDefault()
    position.value = 100
  }
}
</script>

<style scoped>
.compare-frame {
  display: flex;
  justify-content: center;
  width: 100%;
  overflow: hidden;
  border: 1px solid rgba(var(--v-theme-on-surface), .12);
  border-radius: 12px;
  background: rgb(0 0 0 / 85%);
}

.compare-stage {
  position: relative;
  width: 100%;
  max-height: 360px;
  overflow: hidden;
  cursor: ew-resize;
  touch-action: none;
  user-select: none;
}

.compare-stage:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: -2px;
}

.compare-stage__img {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: contain;
  pointer-events: none;
}

.compare-badge {
  position: absolute;
  top: 8px;
  z-index: 2;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 3px 8px;
  border-radius: 999px;
  background: rgb(0 0 0 / 62%);
  color: #fff;
  font-size: .7rem;
  font-weight: 600;
  line-height: 1.3;
  backdrop-filter: blur(6px);
  pointer-events: none;
}

.compare-badge--before {
  left: 8px;
}

.compare-badge--after {
  right: 8px;
}

.compare-badge__meta {
  opacity: .78;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
}

.compare-divider {
  position: absolute;
  top: 0;
  bottom: 0;
  z-index: 3;
  transform: translateX(-50%);
  pointer-events: none;
}

.compare-divider__line {
  width: 2px;
  height: 100%;
  background: rgb(255 255 255 / 90%);
  box-shadow: 0 0 6px rgb(0 0 0 / 65%);
}

.compare-divider__handle {
  position: absolute;
  top: 50%;
  left: 50%;
  display: grid;
  place-items: center;
  width: 30px;
  height: 30px;
  border: 2px solid #fff;
  border-radius: 50%;
  background: rgb(0 0 0 / 72%);
  color: #fff;
  box-shadow: 0 2px 8px rgb(0 0 0 / 45%);
  transform: translate(-50%, -50%);
}
</style>
