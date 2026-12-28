<template>
  <v-system-bar
    :class="{ maximized: maximized }"
    class="system-bar-player"
    :color="overlayTheme === 'dark' ? 'rgb(29 29 29 / 38%)' : 'rgb(255 255 255 / 72%)'"
    :theme="overlayTheme"
    window
  >
    <v-spacer></v-spacer>
    <div class="app-system-bar-title" :title="appTitle">
      <span v-if="numberedTitle" class="numbered-title" :aria-label="appTitle">
        <span>{{ numberedTitle.prefix }}</span>
        <span>{{ numberedTitle.number }}</span>
        <span>{{ numberedTitle.suffix }}</span>
      </span>
      <template v-else>{{ appTitle }}</template>
    </div>
    <v-spacer></v-spacer>

    <!-- Импортируем компонент кнопок окна -->
    <WindowControls
      v-if="platform.win || platform.linux"
      windows-style
      @minimize="minimize"
      @maximize="maximize"
      @unmaximize="unmaximize"
      @close="close"
      window-type="player"
    />
  </v-system-bar>
</template>

<script setup lang="ts">
import {ref, onMounted, onUnmounted, computed} from 'vue'
import {storeToRefs} from 'pinia'
import {useAppStore} from '@/stores/app'
import {usePlayerStore} from '@/stores/player'
import WindowControls from '@/components/ui/WindowControls.vue'
import {useDisplay} from 'vuetify'
import {subscribeElectronIpc} from '@/utils/electronIpc'
import {injectPlayerOverlayTheme} from '@/composable/usePlayerOverlayTheme'
import {splitNumberedTitle} from '@/utils/numberedTitle'

defineProps<{
  disabled?: boolean
  os?: boolean | string
}>()

const {platform} = useDisplay()
const overlayTheme = injectPlayerOverlayTheme()
const appStore = useAppStore()
const playerStore = usePlayerStore()
const {mediaWindowTitle} = storeToRefs(playerStore)

const maximized = ref(false)

const appTitle = computed(() => {
  if (mediaWindowTitle.value) return mediaWindowTitle.value
  return appStore.app_title || 'MediaChips'
})
const numberedTitle = computed(() => mediaWindowTitle.value ? splitNumberedTitle(appTitle.value) : null)

// Методы окон (теперь вызываются из WindowControls через emits)
function minimize() {
  // Эта функция вызывается через emit из WindowControls
}

function maximize() {
  maximized.value = true
}

function unmaximize() {
  maximized.value = false
}

function close() {
  // Эта функция вызывается через emit из WindowControls
}

const handleMaximize = () => {
  maximized.value = true
}

const handleUnmaximize = () => {
  maximized.value = false
}

const handleEnterFullScreen = () => {
  playerStore.fullscreen = true
}

const handleLeaveFullScreen = () => {
  playerStore.fullscreen = false
}

let unsubscribeMaximize: (() => void) | undefined
let unsubscribeUnmaximize: (() => void) | undefined
let unsubscribeEnterFullScreen: (() => void) | undefined
let unsubscribeLeaveFullScreen: (() => void) | undefined

onMounted(() => {
  unsubscribeMaximize = subscribeElectronIpc('maximize', handleMaximize)
  unsubscribeUnmaximize = subscribeElectronIpc('unmaximize', handleUnmaximize)
  unsubscribeEnterFullScreen = subscribeElectronIpc('enter-full-screen', handleEnterFullScreen)
  unsubscribeLeaveFullScreen = subscribeElectronIpc('leave-full-screen', handleLeaveFullScreen)
})

onUnmounted(() => {
  unsubscribeMaximize?.()
  unsubscribeUnmaximize?.()
  unsubscribeEnterFullScreen?.()
  unsubscribeLeaveFullScreen?.()
})
</script>

<style lang="scss">
.system-bar-player {
  top: 0 !important;
  left: 0 !important;
  border-radius: 0 !important;
  overflow: hidden;
  backdrop-filter: blur(18px) saturate(1.35);
  -webkit-app-region: drag;
  width: 100% !important;
  position: relative;
  padding-inline-end: 0 !important;

  .window-controls,
  .window-controls .window-control-btn {
    -webkit-app-region: no-drag;
  }

  .app-system-bar-title {
    position: absolute !important;
    left: 0 !important;
    right: 0 !important;
    text-align: center;
    padding: 0 138px;
    max-width: none;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    pointer-events: none;

    .numbered-title {
      display: flex;
      justify-content: center;
      white-space: pre;
    }

    .numbered-title > span {
      overflow: hidden;
      text-overflow: ellipsis;
    }

    .numbered-title > span:nth-child(2) {
      flex: none;
      max-width: 45%;
    }

    .numbered-title > span:last-child {
      // Not `flex: 1`: in a centered title a stretched suffix drifts away from the number.
      // The huge shrink factor still cuts the suffix off before the text in front of the number.
      flex: 0 9999 auto;
    }
  }
}
</style>
