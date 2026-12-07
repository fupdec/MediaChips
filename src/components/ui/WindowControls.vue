<template>
  <div
    class="window-controls"
    :class="{ 'windows-style': windowsStyle, [`caption-${captionStyle}`]: windowsStyle }"
  >
    <!-- 10px glyphs after the native caption buttons: Segoe MDL2 (Windows 10, square corners)
         and Segoe Fluent (Windows 11, rounded corners) ChromeMinimize/Maximize/Restore/Close. -->
    <button
      type="button"
      class="window-control-btn"
      :aria-label="'Minimize'"
      @click="minimize"
    >
      <svg class="window-control-glyph" viewBox="0 0 10 10" aria-hidden="true">
        <path d="M0 5h10" />
      </svg>
    </button>
    <button
      v-if="maximized"
      type="button"
      class="window-control-btn"
      :aria-label="'Restore'"
      @click="unmaximize"
    >
      <svg class="window-control-glyph" viewBox="0 0 10 10" aria-hidden="true">
        <template v-if="roundedGlyphs">
          <rect x="0.5" y="2.5" width="7" height="7" rx="1" />
          <path d="M2.5 2.5v-1a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-1" />
        </template>
        <template v-else>
          <rect x="0.5" y="2.5" width="7" height="7" />
          <path d="M2.5 2.5V0.5h7v7h-2" />
        </template>
      </svg>
    </button>
    <button
      v-else
      type="button"
      class="window-control-btn"
      :aria-label="'Maximize'"
      @click="maximize"
    >
      <svg class="window-control-glyph" viewBox="0 0 10 10" aria-hidden="true">
        <rect x="0.5" y="0.5" width="9" height="9" :rx="roundedGlyphs ? 1 : 0" />
      </svg>
    </button>
    <button
      type="button"
      class="window-control-btn close-app-btn"
      :aria-label="'Close'"
      @click="close"
    >
      <svg class="window-control-glyph" viewBox="0 0 10 10" aria-hidden="true">
        <path d="M0.35 0.35l9.3 9.3M9.65 0.35l-9.3 9.3" />
      </svg>
    </button>
  </div>
</template>

<script setup lang="ts">
import {ref, onMounted, onUnmounted, computed} from 'vue'
import {useRoute} from "vue-router";
import {subscribeElectronIpc} from '@/utils/electronIpc'
import {currentWindowsCaptionStyle} from '@/utils/electronUi'
import {invokeDesktopShell, sendDesktopShell} from '@/services/tauriShell'

const props = defineProps({
  windowType: {
    type: String,
    default: 'main' // 'main' или 'player'
  },
  windowsStyle: {
    type: Boolean,
    default: false,
  },
})

const route = useRoute()

// Windows 10 and 11 draw caption buttons differently; imitate the one the app runs on.
const captionStyle = currentWindowsCaptionStyle()
const roundedGlyphs = computed(() => !props.windowsStyle || captionStyle === 'win11')

const resolvedWindowType = computed(() => route.query.player ? 'player' : props.windowType)

const emit = defineEmits(['minimize', 'maximize', 'unmaximize', 'close'])

const maximized = ref(false)

const minimize = () => {
  emit('minimize')
  void invokeDesktopShell('minimize', resolvedWindowType.value)
}

const maximize = () => {
  maximized.value = true
  emit('maximize')
  void invokeDesktopShell('maximize', resolvedWindowType.value)
}

const unmaximize = () => {
  maximized.value = false
  emit('unmaximize')
  void invokeDesktopShell('unmaximize', resolvedWindowType.value)
}

const close = () => {
  emit('close')
  if (resolvedWindowType.value === 'player') {
    void invokeDesktopShell('closePlayer')
  } else {
    // Soft close: main process hides only when minimize-to-tray is on AND a
    // tray icon exists; otherwise it force-quits (fixes Windows X black-hole).
    sendDesktopShell('closeApp')
  }
}

// Обработчики событий от IPC
const handleMaximize = () => {
  maximized.value = true
}

const handleUnmaximize = () => {
  maximized.value = false
}

let unsubscribeMaximize: (() => void) | undefined
let unsubscribeUnmaximize: (() => void) | undefined

onMounted(() => {
  unsubscribeMaximize = subscribeElectronIpc('maximize', handleMaximize)
  unsubscribeUnmaximize = subscribeElectronIpc('unmaximize', handleUnmaximize)
})

onUnmounted(() => {
  unsubscribeMaximize?.()
  unsubscribeUnmaximize?.()
})
</script>

<style scoped
  lang="scss">
.window-controls {
  position: relative;
  z-index: 3;
  display: flex;
  align-items: stretch;
  height: 100%;
  -webkit-app-region: no-drag;

  .window-control-btn {
    width: 46px;
    min-width: 46px;
    height: 100%;
    min-height: 32px;
    padding: 0;
    border: 0;
    border-radius: 0;
    background: transparent;
    color: inherit;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    -webkit-app-region: no-drag;
  }

  .window-control-glyph {
    width: 10px;
    height: 10px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1;
    overflow: visible;
    pointer-events: none;
  }

  &.windows-style .window-control-btn {
    cursor: default;
  }

  // Windows 11 caption buttons: subtle tint on hover/press (SubtleFillColorSecondary/Tertiary),
  // a short fade, close goes #C42B1C with a white glyph.
  &.windows-style.caption-win11 {
    .window-control-btn {
      transition: background-color 83ms linear, color 83ms linear;

      &:hover {
        background-color: color-mix(in srgb, currentColor 9%, transparent);
      }

      &:active {
        background-color: color-mix(in srgb, currentColor 6%, transparent);

        .window-control-glyph {
          opacity: 0.7;
        }
      }
    }

    .close-app-btn {
      &:hover {
        background-color: #c42b1c;
        color: #fff;
      }

      &:active {
        background-color: rgba(196, 43, 28, 0.9);
        color: #fff;
      }
    }
  }

  // Windows 10 caption buttons: flat, instant states (10% / 20% of the glyph colour),
  // close goes #E81123, pressed #F1707A, both with a white glyph.
  &.windows-style.caption-win10 {
    .window-control-btn {
      &:hover {
        background-color: color-mix(in srgb, currentColor 10%, transparent);
      }

      &:active {
        background-color: color-mix(in srgb, currentColor 20%, transparent);
      }
    }

    .close-app-btn {
      &:hover {
        background-color: #e81123;
        color: #fff;
      }

      &:active {
        background-color: #f1707a;
        color: #fff;
      }
    }
  }

  &:not(.windows-style) {
    .window-control-btn {
      height: 32px;
      cursor: pointer;

      &:hover {
        background-color: rgba(255, 255, 255, 0.1);
      }
    }

    .close-app-btn:hover {
      background-color: #d70000;
      color: #fff;
    }
  }
}
</style>
