<template>
  <component
    :is="integrated ? 'div' : VSystemBar"
    :class="{ maximized: maximized, 'system-bar-integrated': integrated, 'system-bar-integrated--caption-visible': integrated && !isFullscreen }"
    :color="integrated ? undefined : colorRGBA"
    :style="integrated ? undefined : gradient"
    class="system-bar-custom"
    window
    app
  >
    <div class="app-menu-container">
      <SystemMenuDropdown
        :menu="integrated ? compactMenu : windowMenu"
        icon-src="/icons/icon32x32.png"
        dblclick-action="closeWindow"
        :open-menu-id="openMenuId"
        :is-action-disabled="isActionDisabled"
        :is-action-checked="isActionChecked"
        @update:open-menu-id="openMenuId = $event"
        @action="handleMenuAction"
      />
      <SystemMenuDropdown
        v-for="menu in (integrated ? [] : SYSTEM_MENUS)"
        :key="menu.id"
        :menu="menu"
        :open-menu-id="openMenuId"
        :is-action-disabled="isActionDisabled"
        :is-action-checked="isActionChecked"
        @update:open-menu-id="openMenuId = $event"
        @action="handleMenuAction"
      />
    </div>

    <v-spacer v-if="!integrated"></v-spacer>
    <div
      v-if="!integrated"
      class="app-system-bar-title"
      v-text="app_title"
    ></div>
    <v-spacer v-if="!integrated"></v-spacer>

    <!-- Keep caption controls outside the content layout: drawers can cover its stacking context. -->
    <Teleport to=".v-application" :disabled="!integrated">
      <div
        :class="{'system-bar-custom': integrated, 'system-bar-integrated': integrated}"
        style="display: contents"
      >
        <div v-if="integrated && !isFullscreen" class="windows-caption-drag" aria-hidden="true"/>
        <WindowControls
          v-if="!integrated || !isFullscreen"
          windows-style
          @minimize="minimize"
          @maximize="maximize"
          @unmaximize="unmaximize"
          @close="close"
          window-type="main"
        />
      </div>
    </Teleport>
  </component>
</template>

<script setup lang="ts">
import {ref, computed, onMounted, onUnmounted, defineAsyncComponent} from 'vue'
import {VSystemBar} from 'vuetify/components'
import {useMainWindowFullscreen} from '@/composable/useMainWindowFullscreen'
import {useRouter} from 'vue-router'
import {useAppStore} from '@/stores/app'
import {useHeaderBarStyle} from '@/composable/useHeaderBarStyle'
import {useSystemMenuActions} from '@/composable/useSystemMenuActions'
import {useAppMenuCheckedState} from '@/composable/useAppMenuState'
import {SYSTEM_MENUS, buildWindowMenu, buildCompactWindowMenu} from '@/types/systemMenu'
import {useWindowMaximizedState} from '@/utils/windowMaximizedState'
import type {SystemMenuAction} from '@/types/systemMenu'
import {isAppMenuActionChecked} from '@shared/electron/appMenuState'
import {subscribeElectronIpc} from '@/utils/electronIpc'
import SystemMenuDropdown from '@/components/app/SystemMenuDropdown.vue'
const WindowControls = defineAsyncComponent(() => import('@/components/ui/WindowControls.vue'))

defineProps<{
  integrated?: boolean
  disabled?: boolean
}>()

const emit = defineEmits<{
  lock: []
}>()

const {isFullscreen} = useMainWindowFullscreen()
const maximized = ref(false)
const openMenuId = ref<string | null>(null)

const router = useRouter()
const appStore = useAppStore()
const {runSystemMenuAction, isActionDisabled} = useSystemMenuActions({
  onLock: () => emit('lock'),
})
const menuState = useAppMenuCheckedState()

function isActionChecked(action: SystemMenuAction) {
  return isAppMenuActionChecked(action, menuState.value)
}
const {colorRGBA, gradient} = useHeaderBarStyle('system')

const {isWindowMaximized} = useWindowMaximizedState()
const windowMenu = computed(() => buildWindowMenu(isWindowMaximized.value))

const compactMenu = computed(() => buildCompactWindowMenu(isWindowMaximized.value))

const app_title = computed(() => appStore.app_title || 'MediaChips')

const minimize = () => {}

const maximize = () => {
  maximized.value = true
}

const unmaximize = () => {
  maximized.value = false
}

const close = () => {
  // WindowControls already sends closeApp — do not double-fire IPC.
}

const handleMenuAction = (action: SystemMenuAction) => {
  void runSystemMenuAction(action)
}

const back = () => {
  router.go(-1)
}

const forward = () => {
  router.go(1)
}

const handleMaximize = () => {
  maximized.value = true
}

const handleUnmaximize = () => {
  maximized.value = false
}

const handleNavigationBack = () => {
  back()
}

const handleNavigationForward = () => {
  forward()
}

let unsubscribeMaximize: (() => void) | undefined
let unsubscribeUnmaximize: (() => void) | undefined
let unsubscribeNavigationBack: (() => void) | undefined
let unsubscribeNavigationForward: (() => void) | undefined

onMounted(() => {
  unsubscribeMaximize = subscribeElectronIpc('maximize', handleMaximize)
  unsubscribeUnmaximize = subscribeElectronIpc('unmaximize', handleUnmaximize)
  unsubscribeNavigationBack = subscribeElectronIpc('navigationBack', handleNavigationBack)
  unsubscribeNavigationForward = subscribeElectronIpc('navigationForward', handleNavigationForward)
})

onUnmounted(() => {
  unsubscribeMaximize?.()
  unsubscribeUnmaximize?.()
  unsubscribeNavigationBack?.()
  unsubscribeNavigationForward?.()
})
</script>

<style lang="scss">
.app-menu-container {
  -webkit-app-region: no-drag;
  position: relative;
  z-index: 3;
  display: flex;
  align-items: center;
  height: 100%;
  flex: 0 0 auto;

  .v-btn,
  .system-menu-btn {
    -webkit-app-region: no-drag;
    text-transform: capitalize;
    font-weight: normal;
    letter-spacing: normal;
    padding: 0 8px !important;
    min-width: 0 !important;

    &__content {
      line-height: 1;
    }
  }

  .system-menu-btn.system-menu-btn--icon {
    padding: 0 10px !important;
  }
}

.app-system-bar-title {
  position: absolute;
  left: 0;
  right: 0;
  text-align: center;
  font-size: 12px;
  pointer-events: none;
  z-index: 1;
}

.system-bar-custom.v-system-bar {
  overflow: visible;
  position: relative;
  -webkit-app-region: drag;
  /* Caption buttons sit flush against the window's right edge, as in native Windows.
     !important: Vuetify's `.v-system-bar:not(.v-system-bar--absolute)` padding has equal specificity and loads later. */
  padding-inline-end: 0 !important;
  /* The window-menu icon button brings its own 10px, so the icon sits ~10px from the edge like native apps. */
  padding-inline-start: 0;

  .app-menu-container,
  .app-menu-container .v-btn,
  .system-menu,
  .system-menu-btn,
  .window-controls,
  .window-controls .v-btn,
  .window-controls .window-control-btn {
    -webkit-app-region: no-drag;
  }
}

.context-menu,
.system-menu,
.system-menu-btn,
.system-menu-dropdown,
.system-menu-dropdown .v-list,
.system-menu-dropdown .v-list-item {
  -webkit-app-region: no-drag;
}

.system-menu-btn {
  position: relative;
  z-index: 2;
}

.system-menu-dropdown {
  min-width: 220px !important;
  /* Match the list corners so the backdrop blur does not leave a frame outside it. */
  border-radius: 8px;
}

/* v-menu content is teleported to <body>; do not nest under .system-bar-custom */
.system-menu-dropdown.context-menu,
.system-menu-dropdown .context-menu {
  min-width: 220px;

  .system-menu-item-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;

    .v-hotkey {
      flex: 0 0 auto;
      margin-left: auto;
      /* Plus the row gap: keeps a clear 32px between the label and the shortcut. */
      padding-left: 20px;
    }
  }

  .system-menu-item-lead {
    flex: 1 1 auto;
    min-width: 0;
    display: flex;
    align-items: center;
  }

  /* Fixed slot: the label starts at the same x whether the row has an icon, a check or nothing. */
  .system-menu-item-icon {
    flex: 0 0 24px;
    width: 24px;
    margin-right: 12px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .system-menu-item-label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .system-menu-check--off {
    opacity: 0;
  }

  .system-menu-check--trailing {
    flex: 0 0 auto;
    color: rgb(var(--v-theme-primary));
  }

  .system-menu-swatch {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px rgba(var(--v-border-color), 0.24);
  }
}

@media (max-width: 680px) {
  .app-system-bar-title {
    display: none;
  }
}
</style>

<style lang="scss">
.system-bar-custom.system-bar-integrated {
  display: contents;

  .app-menu-container {
    order: -1;
    flex: 0 0 36px;
    height: 40px;
  }

  .windows-caption-drag,
  .window-controls {
    position: fixed;
    top: 0;
    height: 48px;
    /* Above Vuetify dialog overlays (~2000–2400), below menus (2800): stay clickable in fullscreen dialogs. */
    z-index: 2600;
    background: transparent;
  }

  /* Invisible drag strip in the gap before the caption buttons — no opaque fill.
     122px ≈ 3×34px pills + gaps + horizontal padding on .window-controls. */
  .windows-caption-drag {
    right: 122px;
    width: 32px;
    -webkit-app-region: drag;
  }

  /* Soft header-glass pills (same language as AppBar content-actions), not a solid white slab.
     Nearly-opaque surface still masks the main-scroll thumb under each glyph. */
  .window-controls {
    --caption-glass-bg: rgba(var(--v-theme-surface), 0.95);
    --caption-glass-edge: rgba(var(--v-theme-on-surface), 0.1);
    --caption-glass-hover: rgba(var(--v-theme-on-surface), 0.06);
    right: 0;
    align-items: center;
    gap: 4px;
    padding-inline: 4px 8px;
    box-sizing: border-box;

    .window-control-btn {
      width: 34px;
      min-width: 34px;
      height: 34px;
      min-height: 34px;
      border-radius: var(--sb-radius, 10px);
      background-color: var(--caption-glass-bg);
      box-shadow: inset 0 0 0 1px var(--caption-glass-edge);
    }

    &.windows-style .window-control-btn:hover {
      background-color: var(--caption-glass-bg);
      background-image: linear-gradient(var(--caption-glass-hover), var(--caption-glass-hover));
    }

    &.windows-style .window-control-btn:active {
      background-color: var(--caption-glass-bg);
      background-image: linear-gradient(
        rgba(var(--v-theme-on-surface), 0.1),
        rgba(var(--v-theme-on-surface), 0.1)
      );
    }

    /* Keep the familiar red close affordance on hover/press. */
    &.windows-style .close-app-btn:hover {
      background-color: #c42b1c;
      background-image: none;
      box-shadow: none;
      color: #fff;
    }

    &.windows-style .close-app-btn:active {
      background-color: rgba(196, 43, 28, 0.9);
      background-image: none;
      box-shadow: none;
      color: #fff;
    }
  }
}
</style>
