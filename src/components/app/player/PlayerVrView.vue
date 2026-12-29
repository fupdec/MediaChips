<template>
  <canvas
    ref="canvasEl"
    :style="{filter: playerFilterCss(playerStore.videoFilters) || undefined}"
    class="player-vr-view"
    aria-hidden="true"
  />
</template>

<script setup lang="ts">
import {onBeforeUnmount, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {usePlayerStore} from '@/stores/player'
import {createVrRenderer, type VrRenderer} from '@/services/vrRenderer'
import {playerFilterCss} from '@/utils/playerVideoFilters'
import {parseVrMode} from '@/utils/playerVr'

/** Covers the <video> with a flat view into its 180°/360° picture; the element below keeps playing. */
const props = defineProps<{size: {width: number; height: number}}>()
const {t} = useI18n()
const playerStore = usePlayerStore()
const canvasEl = ref<HTMLCanvasElement | null>(null)
let renderer: VrRenderer | null = null
let disposed = false
let drawRequest = 0
let stopFrames: (() => void) | null = null

const fail = (error?: unknown) => {
  if (error) console.warn('VR view is unavailable', error)
  playerStore.setVrMode('off')
  playerStore.changePlayerStatusText({text: t('player.vr_unavailable'), icon: 'alert-circle-outline'})
}

const draw = () => {
  const projection = parseVrMode(playerStore.vrMode)
  if (!renderer || !projection) return
  renderer.draw({yaw: playerStore.vrYaw, pitch: playerStore.vrPitch}, playerStore.zoom, projection, props.size)
}

const requestDraw = () => {
  if (drawRequest) return
  drawRequest = requestAnimationFrame(() => {
    drawRequest = 0
    draw()
  })
}

const showFrame = (video: HTMLVideoElement) => {
  if (!renderer || video.readyState < 2) return
  try {
    renderer.upload(video)
  } catch (error) {
    fail(error)
    return
  }
  draw()
}

/** Calls back for every new frame, including the one after a seek on pause. */
const followFrames = (video: HTMLVideoElement): (() => void) => {
  let handle = 0
  if (typeof video.requestVideoFrameCallback === 'function') {
    const next = () => {
      handle = video.requestVideoFrameCallback(next)
      showFrame(video)
    }
    handle = video.requestVideoFrameCallback(next)
    return () => video.cancelVideoFrameCallback(handle)
  }
  let shownTime = -1
  const next = () => {
    handle = requestAnimationFrame(next)
    if (video.currentTime === shownTime || video.readyState < 2) return
    shownTime = video.currentTime
    showFrame(video)
  }
  handle = requestAnimationFrame(next)
  return () => cancelAnimationFrame(handle)
}

const start = () => {
  if (!canvasEl.value) return
  renderer = createVrRenderer(canvasEl.value)
  if (!renderer) {
    fail()
    return
  }
  // A paused video sends no new frame.
  if (playerStore.player) showFrame(playerStore.player)
}

const onContextLost = (event: Event) => {
  if (disposed) return
  // Without preventDefault the browser never restores the context.
  event.preventDefault()
  renderer = null
}

onMounted(() => {
  canvasEl.value?.addEventListener('webglcontextlost', onContextLost)
  canvasEl.value?.addEventListener('webglcontextrestored', start)
  start()
  watch(() => playerStore.player, video => {
    stopFrames?.()
    stopFrames = video ? followFrames(video) : null
  }, {immediate: true})
})
watch(
  () => [playerStore.vrMode, playerStore.vrYaw, playerStore.vrPitch, playerStore.zoom, props.size.width, props.size.height],
  requestDraw,
)
onBeforeUnmount(() => {
  disposed = true
  stopFrames?.()
  cancelAnimationFrame(drawRequest)
  canvasEl.value?.removeEventListener('webglcontextrestored', start)
  renderer?.dispose()
  renderer = null
})
</script>
