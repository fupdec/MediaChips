<template>
  <v-app
    :class="[platformClassList, {
      'not-macos': !isMac,
      'player-active': isPlayerUiActive,
      'player-window-app': isPlayerWindow,
      'electron-win': winElectronUi,
      'shell-tauri': isTauriShell(),
      'sfw-mode': settingsStore.sfwMode === '1',
      'sidebar-chrome': useSidebarChrome,
    }]"
  >
    <div
      v-if="isMacTauriShell() && !isPlayerWindow && !isPlayerUiActive"
      class="tauri-window-top-drag"
      data-tauri-drag-region="deep"
      aria-hidden="true"
    />
    <template v-if="isShellReady && !isPlayerWindow">
      <component :is="AppBar" v-if="!useSidebarChrome" :no-sidebar="useBottomBar"/>

      <component
        :is="navigationComponent"
        :chrome-preview="useSidebarChrome && !useBottomBar"
        @chrome-host-ready="chromeUtilitiesTarget = $event"
        @chrome-actions-host-ready="chromeActionsTarget = $event"
      />

      <!-- Heavy side panels wait for content; shell chrome stays available earlier. -->
      <InspectorPanel v-if="isAppReady && showInspector"/>
    </template>

    <component :is="Player" v-if="isShellReady || isPlayerWindow"/>
    <component :is="ImageViewer" v-if="isShellReady && !isPlayerWindow"/>
    <component :is="ReviewMode" v-if="isAppReady && !isPlayerWindow"/>

    <v-main
      v-if="isShellReady && !isPlayerWindow"
      class="reduced-top app-main-layout"
      :class="[mainLayoutClasses, sidebarChromeClasses]"
      app
    >
      <!-- Sidebar chrome: the content header stays put above the scrolling page. -->
      <!-- Shown with the shell like the regular app bar, not after plugins/session/catalogs:
           its buttons work without them and late data (tabs, counters) fills in afterwards. -->
      <component
        :is="AppBar"
        v-if="useSidebarChrome"
        inline
        :no-sidebar="useBottomBar"
        :utilities-target="useBottomBar ? null : chromeUtilitiesTarget"
        :actions-target="chromeActionsTarget"
      />

      <div
        v-if="isAppReady"
        class="main-scroll"
        :class="{'main-scroll--settings': isSettingsPage}"
        @scroll.capture.passive="onMainScroll"
      >
        <FloatingBottomDock v-if="!store.isLocked"/>
        <SessionFocusBar v-if="!store.isLocked"/>
        <div
          :class="{'main-scroll-inner--settings': isSettingsPage}"
          class="main-scroll-inner"
        >
          <router-view />
        </div>
      </div>

      <div
        v-else-if="!store.isLocked"
        class="app-content-loading"
        aria-live="polite"
        aria-busy="true"
      >
        <v-progress-circular
          indeterminate
          size="64"
          width="2"
        />
      </div>

    </v-main>

    <component :is="HoverImage" v-if="isShellReady && !isPlayerWindow"/>

    <template v-if="isShellReady && !isPlayerWindow">
      <component :is="NotificationsPool"/>
      <component :is="AutoUpdater"/>
    </template>

    <!-- Dialogs (and their hotkeys) mount with content, or earlier when a login gate is up. -->
    <component :is="Dialogs" v-if="isShellReady && !isPlayerWindow && (isAppReady || store.isLocked)"/>

    <div
      v-if="!isShellReady && !isPlayerWindow"
      class="app-startup-splash"
      aria-hidden="true"
    >
      <div class="app-startup-splash__glow"></div>
      <img
        src="/icons/logo.png"
        alt=""
        class="app-startup-splash__logo"
      >
      <div class="app-startup-splash__name">MediaChips</div>
      <div class="app-startup-splash__tagline">{{ t('aboutApp.tagline') }}</div>
    </div>

    <v-overlay :model-value="isPlayerWindow && !isAppReady"
      :opacity="1">
      <v-progress-circular indeterminate
        size="96"
        width="2"/>
    </v-overlay>

    <ContextMenu v-if="isShellReady && !isPlayerWindow"/>
    <ElementSpotlight v-if="isShellReady && !isPlayerWindow"/>
    <FeatureHintOverlay
      v-if="isShellReady && !isPlayerWindow"
      :is-player-window="isPlayerWindow"
      :is-shell-ready="isShellReady"
    />

    <div
      v-if="isElectron && !isPlayerWindow"
      class="main-drop-target"
      aria-hidden="true"
    >
      <div
        class="dropzone"
        :class="{'dropzone--active': dropzoneActive}"
        @click="dismissDropzone"
      >
        <div class="text">{{ t('items.drop_video_or_folder') }}</div>
      </div>
    </div>
  </v-app>
</template>

<script setup lang="ts">
import {computed, defineAsyncComponent, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useRoute} from 'vue-router'
import {useNavigationLayout} from '@/composable/useNavigationLayout'
import {useBrowserLayout as useBrowserLayoutMode} from '@/composable/useBrowserLayout'
import {useAppStore} from '@/stores/app'
import {useSettingsStore} from '@/stores/settings'
import {platformClasses, useAppPlatform} from '@/composable/useAppPlatform'
import {useMacWindowChrome} from '@/composable/useMacWindowChrome'
import {useAppBootstrap} from '@/composable/useAppBootstrap'
import {useCloudMetadataSync} from '@/composable/useCloudMetadataSync'
import {useAppZoom} from '@/composable/useAppZoom'
import {useThemeColorMeta} from '@/composable/useThemeColorMeta'
import {isStandalonePlayerRoute} from '@/utils/playerWindow'
import {isPlayerUiActive} from '@/utils/playerShellState'
import {isWinElectronUi} from '@/utils/electronUi'
import {isMacTauriShell, isTauriShell} from '@/services/tauriShell'

import FloatingBottomDock from '@/components/app/FloatingBottomDock.vue'
import {useGlobalMediaDrop} from '@/composable/useGlobalMediaDrop'
import {loadAppBar, prefetchAppBarChunks, prefetchChunks} from '@/components/app/appBarChunks'

const AppBar = defineAsyncComponent(loadAppBar)
const SessionFocusBar = defineAsyncComponent(() => import('@/components/app/SessionFocusBar.vue'))
const loadSideBarBrowser = () => import('@/components/app/SideBarBrowser.vue')
const loadBottomBar = () => import('@/components/app/BottomBar.vue')
const SideBarBrowser = defineAsyncComponent(loadSideBarBrowser)
const BottomBar = defineAsyncComponent(loadBottomBar)
const InspectorPanel = defineAsyncComponent(() => import('@/components/app/InspectorPanel.vue'))
const Player = defineAsyncComponent(() => import('@/components/app/Player.vue'))
const Dialogs = defineAsyncComponent(() => import('@/components/app/Dialogs.vue'))
const ImageViewer = defineAsyncComponent(() => import('@/components/app/ImageViewer.vue'))
const ReviewMode = defineAsyncComponent(() => import('@/components/app/ReviewMode.vue'))
const HoverImage = defineAsyncComponent(() => import('@/components/app/HoverImage.vue'))
const NotificationsPool = defineAsyncComponent(() => import('@/components/app/NotificationsPool.vue'))
const ContextMenu = defineAsyncComponent(() => import('@/components/app/ContextMenu.vue'))
const ElementSpotlight = defineAsyncComponent(() => import('@/components/app/ElementSpotlight.vue'))
const FeatureHintOverlay = defineAsyncComponent(() => import('@/components/app/FeatureHintOverlay.vue'))
const AutoUpdater = defineAsyncComponent(() => import('@/components/app/AutoUpdater.vue'))

const settingsStore = useSettingsStore()
const store = useAppStore()
const route = useRoute()
const chromeUtilitiesTarget = ref<HTMLElement | null>(null)
const chromeActionsTarget = ref<HTMLElement | null>(null)
const {t} = useI18n()
const {useBottomBar, useSidebarChrome} = useNavigationLayout({
  forceSidebarChrome: route.query.chromePreview === 'sidebar',
})
const {useBrowserLayout, showInspector} = useBrowserLayoutMode()

const navigationComponent = computed(() => {
  if (useBottomBar.value) return BottomBar
  return SideBarBrowser
})

const platform = useAppPlatform()
const {isElectron, isMac} = platform
const platformClassList = platformClasses(platform)
const winElectronUi = isWinElectronUi()
const isPlayerWindow = computed(() => isStandalonePlayerRoute(route))

// Fetch the window chrome chunks now, in parallel with settings/locale loading, instead of
// one after another once the shell is revealed: the header and sidebar then render at once.
if (!isPlayerWindow.value) {
  prefetchAppBarChunks()
  prefetchChunks([useBottomBar.value ? loadBottomBar : loadSideBarBrowser])
}
const appZoom = route.query.player ? null : useAppZoom()
const {dropzoneActive, resetDropzone} = useGlobalMediaDrop()

function dismissDropzone() {
  if (dropzoneActive.value) {
    resetDropzone()
  }
}

// Offsets for the fixed app bar; without it (sidebar chrome) tabs render inside the content.
const addedTopClasses = computed(() => ({
  'added-top-tabs': store.tabs.length > 0 && !useSidebarChrome.value,
}))

useMacWindowChrome(computed(() => useSidebarChrome.value && !isPlayerWindow.value))

// The content header shows its scroll edge once the page slides under it.
const contentScrolled = ref(false)
// Captured: pages that scroll in their own column (settings) mark it with data-page-scroll,
// and scroll events do not bubble. Other nested scrollers (strips, lists) are ignored.
function onMainScroll(event: Event) {
  const target = event.target as HTMLElement
  if (target !== event.currentTarget && !target.hasAttribute?.('data-page-scroll')) return
  contentScrolled.value = target.scrollTop > 1
}
watch(() => route.fullPath, () => { contentScrolled.value = false })

const sidebarChromeClasses = computed(() => ({
  'sidebar-chrome-layout': useSidebarChrome.value,
  'content-scrolled': useSidebarChrome.value && contentScrolled.value,
}))

const mainLayoutClasses = computed(() => ({
  ...addedTopClasses.value,
  'has-bottom-bar': useBottomBar.value,
  'has-browser-layout': useBrowserLayout.value,
}))

const isSettingsPage = computed(() => route.path === '/settings')

const {isAppReady, isShellReady} = useAppBootstrap({isPlayerWindow, appZoom})
useCloudMetadataSync(computed(() => isAppReady.value && !store.isLocked && !isPlayerWindow.value))
useThemeColorMeta()
</script>

<style lang="scss">
@use "@/assets/styles/app-preloader.scss";
</style>
