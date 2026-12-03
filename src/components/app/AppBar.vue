<template>
  <!-- Outside v-app-bar (inline/sidebar) buttons would lose the toolbar's flat look and turn
       into elevated surfaces; give them the same defaults the app bar provides. -->
  <v-defaults-provider :defaults="INLINE_DEFAULTS" :disabled="!inline">
  <component
    :is="inline ? 'section' : VAppBar"
    :color="colorRGBA"
    :class="{
      'os-darwin': !inline && showDarwinTrafficLightSpacer,
      'content-actions-preview': inline,
      'content-actions-preview--traffic-lights': inline && noSidebar && showDarwinTrafficLightSpacer,
      'os-windows-electron': isWinElectron,
    }"
    density="compact"
    :extended="tabs.length > 0"
    extension-height="36"
    :hide-on-scroll="xs"
    :style="inline ? undefined : [gradient, {'--app-header-bg': colorRGBA}]"
  >
    <!-- Gradient bg -->
    <!--    <template #image>-->
    <!--      <v-img :src="''" :gradient="gradient" cover/>-->
    <!--    </template>-->

    <div class="darwin-buttons"
      v-if="!inline && showDarwinTrafficLightSpacer"></div>

    <!-- LEFT AREA -->
    <div class="app-bar-container px-1 d-flex align-center flex-1">
      <ItemsSelection v-if="itemsStore.isSelect"/>

      <div
        v-if="isMediaOrTagPage && !itemsStore.isSelect"
        :key="itemsStore.type"
        class="d-flex align-center"
        style="height: 40px;"
      >

        <AppBarButton v-if="showAddMediaButton" feature-hint="network-sources" :action="() => appShell.showAddMediaDialog()" :text="t('media.adding.add_media')" icon="plus"/>
        <TagsAdd v-if="itemsStore.type == 'tag'"/>
        <TagsAdd v-else :button="false"/>

        <AppBarButton
          :disabled="itemsStore.itemsOnPage.length == 0 && itemsStore.entities.length == 0"
          :action="() => itemsStore.toggleSelectMode()"
          :text="t('appbar.buttons.select')"
          icon="checkbox-marked-outline"
          :active="itemsStore.isSelect"
        />

        <v-menu
          v-model="moreMenuOpen"
          location="bottom"
          :transition="false"
          :close-on-content-click="false"
          content-class="app-bar-more-menu"
        >
          <template #activator="{ props: menuProps }">
            <v-btn
              v-bind="menuProps"
              icon
              variant="text"
              class="ml-1"
              :aria-label="t('appbar.buttons.more')"
            >
              <v-icon>mdi-dots-vertical</v-icon>
            </v-btn>
          </template>

          <v-list
            density="compact"
            class="context-menu"
            :lines="false"
            nav
            rounded="lg"
            min-width="180"
          >
            <v-list-item
              v-if="advancedUi"
              :disabled="route.path === '/tag'"
              link
              prepend-icon="mdi-tab"
              :title="t('appbar.buttons.create_tab')"
              @click="runFromMoreMenu(createTab)"
            />
            <v-list-item
              v-if="advancedUi && itemsStore.type == 'tag'"
              link
              prepend-icon="mdi-wrench-cog"
              :title="t('appbar.buttons.edit_meta')"
              @click="runFromMoreMenu(editMetaFromMenu)"
            />
            <v-list-item
              :disabled="randomItemLoading || itemsStore.totalFiltered == 0"
              link
              prepend-icon="mdi-dice-5"
              :title="t('appbar.buttons.open_random')"
              @click="runFromMoreMenu(openRandomItem)"
            />
            <v-list-item
              v-if="advancedUi"
              :disabled="itemsStore.entities.length == 0"
              link
              prepend-icon="mdi-card-search-outline"
              :title="t('review_mode.open')"
              @click="runFromMoreMenu(openReviewFromMenu)"
            />
          </v-list>
        </v-menu>

        <ItemsEditMeta
          v-if="itemsStore.type == 'tag'"
          ref="itemsEditMetaRef"
          :button="false"
        />
      </div>

      <div
        v-else-if="isCardSelectPage && !itemsStore.isSelect"
        class="d-flex align-center"
        style="height: 40px;"
      >
        <AppBarButton v-if="showAddMediaButton" feature-hint="network-sources" :action="() => appShell.showAddMediaDialog()" :text="t('media.adding.add_media')" icon="plus"/>

        <AppBarButton
          v-if="itemsStore.type === 'playlist'"
          :action="openAddPlaylist"
          :text="t('playlists.add_new_playlist')"
          icon="playlist-plus"
        />

        <AppBarButton
          :disabled="itemsStore.itemsOnPage.length == 0 && itemsStore.entities.length == 0"
          :action="() => itemsStore.toggleSelectMode()"
          :text="t('appbar.buttons.select')"
          icon="checkbox-marked-outline"
          :active="itemsStore.isSelect"
        />
      </div>

      <div
        v-else-if="isGalleriesRoute && !itemsStore.isSelect"
        class="d-flex align-center"
        style="height: 40px;"
      >
        <AppBarButton
          :action="() => dialogsStore.openGalleryCreate()"
          :text="t('galleries.new')"
          icon="plus"
        />
      </div>

      <div
        v-else-if="showAddMediaButton && !itemsStore.isSelect"
        class="d-flex align-center"
        style="height: 40px;"
      >
        <AppBarButton feature-hint="network-sources" :action="() => appShell.showAddMediaDialog()" :text="t('media.adding.add_media')" icon="plus"/>
      </div>

      <v-spacer v-if="!inline"/>

      <Teleport :to="utilitiesTarget || 'body'" :disabled="!inline || !utilitiesTarget">
      <!-- RIGHT AREA -->
      <div v-show="!itemsStore.isSelect" class="d-flex align-center">
        <v-chip v-if="showTrialChip"
          class="mr-1"
          size="small"
          :color="(trialDaysLeft ?? 0) <= TRIAL_CHIP_URGENT_DAYS ? 'warning' : 'primary'"
          variant="tonal"
          label
          @click="openRegistrationPaywall">
          {{ t('registration.appbar_trial', {days: trialDaysLeft}) }}
        </v-chip>
        <v-tooltip v-if="showFreeLibraryLock"
          :location="sidebarTooltipLocation ?? 'bottom'">
          <template v-slot:activator="{ props: activatorProps }">
            <v-btn v-bind="activatorProps"
              @click="openRegistrationPaywall"
              icon>
              <v-icon>mdi-lock-question</v-icon>
            </v-btn>
          </template>
          <span>{{ lockTooltip }}</span>
        </v-tooltip>

        <div class="mr-1">
          <GlobalSearch :tooltip-location="sidebarTooltipLocation"/>
        </div>
        <!-- In the sidebar chrome these tools live in the sidebar footer menu instead;
             without a sidebar (bottom bar) the compact header keeps its "more" menu. -->
        <div v-if="!inline || noSidebar" class="d-flex align-center app-bar-actions">
        <template v-if="!compactChromePreview">
          <MediaTrash v-if="advancedUi"/>
          <DialogChangeHistory v-if="settingsStore.showHistoryInAppBar === '1'">
            <template #activator="{open}">
              <v-btn class="history-toolbar-trigger" icon :title="t('change_history.title')" :aria-label="t('change_history.title')" @click="open">
                <v-icon>mdi-history</v-icon>
              </v-btn>
            </template>
          </DialogChangeHistory>
          <Documentation/>
        </template>
        <!-- In the sidebar chrome these tools live in the sidebar footer menu, next to Settings. -->
        <!-- With change history hidden only Help is left: a menu of one item is pointless. -->
        <Documentation v-else-if="settingsStore.showHistoryInAppBar !== '1'"/>
        <template v-else>
          <!-- A regular menu with labels: rare tools stay one click away without crowding the header. -->
          <v-menu
            v-model="utilityMenuOpen"
            location="bottom end"
            :transition="false"
            content-class="app-bar-more-menu"
          >
            <template #activator="{ props: menuProps }">
              <v-btn
                v-bind="menuProps"
                icon
                variant="text"
                class="app-bar-utility-menu"
                :aria-label="t('appbar.buttons.more')"
              >
                <v-icon>mdi-dots-horizontal</v-icon>
                <v-tooltip activator="parent" location="bottom">{{ t('appbar.buttons.more') }}</v-tooltip>
              </v-btn>
            </template>
            <v-list
              density="compact"
              class="context-menu"
              :lines="false"
              nav
              rounded="lg"
              min-width="200"
            >
              <!-- No trash here: the sidebar shows it (footer and rail) under the same setting. -->
              <v-list-item
                link
                prepend-icon="mdi-history"
                :title="t('change_history.title')"
                @click="changeHistoryOpen = true"
              />
              <v-list-item
                link
                prepend-icon="mdi-help-circle-outline"
                :title="t('appbar.buttons.help')"
                @click="dialogsStore.documentation = true"
              />
            </v-list>
          </v-menu>
          <DialogChangeHistory
            v-model="changeHistoryOpen"
          >
            <!-- Opened from the menu item; no default trigger button. -->
            <template #activator/>
          </DialogChangeHistory>
        </template>
        </div>
      </div>
      </Teleport>

      <!-- Always in the far right corner of the header, also while items are selected. -->
      <Notifications class="app-bar-notifications"/>
    </div>

    <div v-if="inline && tabs.length > 0" class="extension-tabs content-tabs-preview"><Tabs/></div>

    <!-- Tabs -->
    <template #extension
      v-if="!inline && tabs.length > 0">
      <div class="extension-tabs">
        <Tabs/>
      </div>
    </template>

    <DialogTabEditing/>
  </component>
  </v-defaults-provider>
</template>

<script setup lang="ts">
import {computed, defineAsyncComponent, onMounted, onUnmounted, ref} from 'vue'
import {VAppBar} from 'vuetify/components'
import {useRoute, useRouter} from 'vue-router'
import {useDisplay} from 'vuetify'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsStore} from '@/stores/items'
import {useRegistrationStore} from '@/stores/registration'
import {useAppShell} from '@/composable/appShell'
import {useSettingsStore} from '@/stores/settings'
import {useFreeLibraryGate} from '@/composable/useFreeLibraryGate'
import {useProFeatureGate} from '@/composable/useProFeatureGate'
import {FREE_LIBRARY_CAP} from '@/utils/freeLibraryCap'
import {useI18n} from 'vue-i18n'
import {useItemsPageCommands} from '@/composable/itemsPageCommands'
import {isFoldersRoute} from '@/composable/useBrowserLayout'
import {useReviewModeLauncher} from '@/composable/useReviewModeLauncher'
import {useHeaderBarStyle} from '@/composable/useHeaderBarStyle'
import {useAppPlatform} from '@/composable/useAppPlatform'
import {subscribeElectronIpc} from '@/utils/electronIpc'
import {typedApi} from '@/services/typedApi'
import {getDuplicatesGroupKey} from '@/utils/mediaSortFilter'
import {getTabUrl} from '@/services/routeService'
import {reloadTabsCatalog} from '@/composable/appCatalogs'
import {copyCurrentPageSettingsToTab} from '@/utils/tabPageSettings'
import type { TabLike } from '@/types/common'

/* Components */
const ItemsSelection = defineAsyncComponent(() => import('@/components/app/appbar/elements/ItemsSelection.vue'))
const TagsAdd = defineAsyncComponent(() => import('@/components/app/appbar/elements/TagsAdd.vue'))
const appShell = useAppShell()
const ItemsEditMeta = defineAsyncComponent(() => import('@/components/app/appbar/elements/ItemsEditMeta.vue'))
const AppBarButton = defineAsyncComponent(() => import('@/components/app/appbar/AppBarButton.vue'))
const Tabs = defineAsyncComponent(() => import('@/components/app/appbar/Tabs.vue'))
const GlobalSearch = defineAsyncComponent(() => import('@/components/app/appbar/GlobalSearch.vue'))
const Documentation = defineAsyncComponent(() => import('@/components/app/appbar/Documentation.vue'))
const MediaTrash = defineAsyncComponent(() => import('@/components/app/appbar/MediaTrash.vue'))
const DialogChangeHistory = defineAsyncComponent(() => import('@/components/dialogs/DialogChangeHistory.vue'))
const Notifications = defineAsyncComponent(() => import('@/components/app/appbar/Notifications.vue'))
const DialogTabEditing = defineAsyncComponent(() => import('@/components/dialogs/DialogTabEditing.vue'))

/* Stores */
const settingsStore = useSettingsStore()
// Simple mode keeps only the everyday actions in the top bar; the rest is in the advanced interface.
const advancedUi = computed(() => settingsStore.advancedUi === '1')
const itemsStore = useItemsStore()
const dialogsStore = useDialogsStore()
const app = useAppStore()
const registrationStore = useRegistrationStore()
const pageCommands = useItemsPageCommands()
const {openReviewMode} = useReviewModeLauncher()

const {inline = false, noSidebar = false, utilitiesTarget = null} = defineProps<{
  inline?: boolean
  /** Inline header without a sidebar (bottom-bar navigation): it keeps the utilities itself. */
  noSidebar?: boolean
  utilitiesTarget?: HTMLElement | null
  actionsTarget?: HTMLElement | null
}>()

/* Router & i18n */
const route = useRoute()
const INLINE_DEFAULTS = {VBtn: {variant: 'text'}} as const
// In the sidebar every button shows its tooltip to the right, like the navigation links there.
const sidebarTooltipLocation = computed(() => (inline && !noSidebar ? 'end' as const : undefined))
// Keep the preview active while navigating until the shell is reloaded.
const compactChromePreview = inline || route.query.chromePreview === 'compact'
const router = useRouter()
const {t} = useI18n()

/* Vuetify display */
const {xs} = useDisplay()
const {colorRGBA, gradient, isWinElectron} = useHeaderBarStyle('app')
const {isMac, isElectron} = useAppPlatform()

/* Fullscreen state — hide traffic-light spacer in native fullscreen */
const fullscreen = ref(false)
const itemsEditMetaRef = ref<{editMeta: () => void} | null>(null)

/* Colors */
const tabs = computed(() => app.tabs)
const reg = computed(() => registrationStore.reg)
const {
  libraryCount,
  grandfathered,
  atCap,
  refreshLibraryCount,
  openPaywall,
} = useFreeLibraryGate()

const showFreeLibraryLock = computed(() => !reg.value && !grandfathered.value)

const {trialDaysLeft} = useProFeatureGate()
// Reminder only near the end of the 30-day trial; earlier it is just noise.
const TRIAL_CHIP_DAYS = 7
const TRIAL_CHIP_URGENT_DAYS = 3
const showTrialChip = computed(() => !reg.value && (trialDaysLeft.value ?? 0) > 0 && (trialDaysLeft.value ?? 0) <= TRIAL_CHIP_DAYS)

const lockTooltip = computed(() => {
  if (atCap.value) {
    return t('registration.appbar_free_limit', {cap: FREE_LIBRARY_CAP})
  }
  return t('registration.appbar_free_slots', {
    count: libraryCount.value,
    cap: FREE_LIBRARY_CAP,
  })
})

const showDarwinTrafficLightSpacer = computed(() => (
  isMac && isElectron && !isWinElectron && !fullscreen.value
))

const isMediaOrTagPage = computed(() =>
  (itemsStore.type === 'media' || itemsStore.type === 'tag')
  && !isFoldersRoute(route.path),
)

const isCardSelectPage = computed(() =>
  itemsStore.type === 'mark'
  || itemsStore.type === 'playlist'
  || isFoldersRoute(route.path),
)

const isGalleriesRoute = computed(() => route.path === '/galleries')

const isTagsSurface = computed(() => {
  const path = route.path
  if (path === '/tags' || path.startsWith('/tags/')) return true
  if (itemsStore.type === 'tag') return true
  return false
})

/** Add-media control in the app bar on every library surface except tag pages. */
const showAddMediaButton = computed(() => {
  if (itemsStore.isSelect || isTagsSurface.value) return false
  if (route.path.startsWith('/settings')) return false

  return itemsStore.type === 'media'
    || itemsStore.type === 'mark'
    || itemsStore.type === 'playlist'
    || isFoldersRoute(route.path)
    || route.path === '/'
    || route.path.startsWith('/media')
    || route.path.startsWith('/meta')
    || route.path.startsWith('/tag')
    || route.path.startsWith('/markers')
    || route.path.startsWith('/playlists')
})

function openAddPlaylist() {
  dialogsStore.openPlaylistAdd()
}

async function syncFullscreenState() {
  if (!isElectron || !window.electronAPI?.invoke) return
  try {
    const value = await window.electronAPI.invoke('isMainFullscreen')
    fullscreen.value = value === true
  } catch {
    // ignore — keep last known state
  }
}

const randomItemLoading = ref(false)
const moreMenuOpen = ref(false)
const utilityMenuOpen = ref(false)
const changeHistoryOpen = ref(false)

function runFromMoreMenu(action: () => void | Promise<void>) {
  moreMenuOpen.value = false
  void action()
}

async function openRandomItem() {
  // If already loading, skip to avoid double-clicks.
  if (randomItemLoading.value) return

  randomItemLoading.value = true
  try {
    if (itemsStore.type === 'media') {
      // Use the full filtered list when scoped (semantic / more-like-this).
      if (itemsStore.listScopeIds?.length) {
        const ids = itemsStore.listScopeIds
        const rand = Math.floor(Math.random() * ids.length)
        await pageCommands.openRandomItem(ids[rand])
        return
      }

      // Fetch ALL filtered IDs so the random truly spans
      // the entire filtered set, not just the loaded page.
      const mediaTypeId = itemsStore.environment.media_type_id
      const mediaType = app.mediaTypes?.find((item) => item.id === mediaTypeId)

      const response = await typedApi.getMediaIds({
        mediaTypeId,
        filters: itemsStore.filters,
        sortBy: itemsStore.sortBy,
        direction: itemsStore.sortDir,
        find_duplicates: itemsStore.find_duplicates,
        duplicates_by: getDuplicatesGroupKey(mediaType, itemsStore.duplicates_by),
      })

      const ids = response.data.ids || []
      if (ids.length > 0) {
        const rand = Math.floor(Math.random() * ids.length)
        await pageCommands.openRandomItem(ids[rand])
        return
      }
    }
  } catch {
    // Fall through to frontend entities fallback on error.
  } finally {
    randomItemLoading.value = false
  }

  // Fallback for non-media pages (tags) or when the API returns empty.
  const ids = itemsStore.entities.map(i => i.id)
  if (ids.length > 0) {
    const rand = Math.floor(Math.random() * ids.length)
    pageCommands.openRandomItem(ids[rand])
  }
}

function openReviewFromMenu() {
  void openReviewMode()
}

function editMetaFromMenu() {
  itemsEditMetaRef.value?.editMeta()
}

async function createTab() {
  if (route.path === '/tag') return

  try {
    const { data } = await typedApi.createTab({
      name: itemsStore.name,
      icon: itemsStore.icon,
      url: route.path,
      tagId: itemsStore.environment.tag_id,
      mediaTypeId: itemsStore.environment.media_type_id,
      metaId: itemsStore.environment.meta_id,
    })

    const tabId = Number((data as TabLike)?.id)
    if (Number.isFinite(tabId) && tabId > 0) {
      await copyCurrentPageSettingsToTab(tabId)
    }

    const url = getTabUrl(data as TabLike)
    router.push(url)
    void reloadTabsCatalog()
  } catch (error) {
    console.error(error)
  }
}

function openRegistrationPaywall() {
  openPaywall()
}

const handleEnterFullScreen = () => {
  fullscreen.value = true
}

const handleLeaveFullScreen = () => {
  fullscreen.value = false
}

let unsubscribeEnterFullScreen: (() => void) | undefined
let unsubscribeLeaveFullScreen: (() => void) | undefined

onMounted(() => {
  void syncFullscreenState()
  void refreshLibraryCount()
  unsubscribeEnterFullScreen = subscribeElectronIpc('enter-full-screen', handleEnterFullScreen)
  unsubscribeLeaveFullScreen = subscribeElectronIpc('leave-full-screen', handleLeaveFullScreen)
  window.addEventListener('focus', syncFullscreenState)
})

onUnmounted(() => {
  unsubscribeEnterFullScreen?.()
  unsubscribeLeaveFullScreen?.()
  window.removeEventListener('focus', syncFullscreenState)
})
</script>

<style scoped
  lang="scss">
.content-actions-preview {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 4px 12px;
  /* One row lines up with the sidebar title bar and the macOS traffic lights (trafficLightPosition y=17). */
  min-height: var(--mac-titlebar-height, 48px);
  /* The last 36px button ends 12px from the window edge, like the sidebar header. */
  padding: 4px 12px 4px 16px;
  background: transparent;
  user-select: none;

  .app-bar-container {
    order: 2;
    flex: 0 1 auto !important;
    width: auto;
    min-width: 0;
    flex-wrap: wrap;
    gap: 4px;
    margin-inline-start: auto;
    padding-inline: 0 !important;
  }

  .content-tabs-preview {
    order: 1;
    flex: 1 1 280px;
    width: 0;
    min-width: 0;
    /* Exactly the 26px tab row, centred on the header line (the classic 28px box sat them high). */
    min-height: 0;
    align-self: center;
    align-items: center;
    padding: 0;
    overflow: hidden;
  }

  :deep(.v-tabs) {
    width: 100%;
  }

  /*
    Scroll arrows sit over the ends of the tab row. Clip the row at their inner edges with the
    tabs' own pill radius, so no tab shows around the round arrow buttons, and let the arrows
    sit on the header itself instead of a coloured disc.
  */
  :deep(.v-slide-group--has-affixes) {
    .v-slide-group__container {
      clip-path: inset(0 28px round 13px);
    }

    .v-slide-group__prev,
    .v-slide-group__next {
      background-color: transparent;
    }
  }

  /* No sidebar under the macOS traffic lights (bottom-bar navigation): keep their corner free,
     plus the same gap the sidebar leaves after them so the first tab pill doesn't touch them. */
  &.content-actions-preview--traffic-lights {
    padding-inline-start: calc(var(--mac-traffic-lights-width, 78px) + 12px);
  }

  /* Same rounded squares as the sidebar header instead of 48px circles and pills. */
  :deep(.v-btn:not(.v-tab)) {
    height: 36px;
    border-radius: var(--sb-radius, 10px);
    box-shadow: none;
  }

  :deep(.v-btn--icon:not(.v-tab)) {
    width: 36px;
    min-width: 36px;
  }

  /* The notification bell stays a circle, like in the classic app bar. */
  :deep(.notifications-bell .v-btn) {
    border-radius: 50%;
  }
}

/* Follow the sidebar instantly when it collapses; keep the slide of hide-on-scroll. */
.v-app-bar {
  transition-property: transform, box-shadow !important;
}

/* Without a title bar the empty part of the content header moves the window, like a macOS toolbar. */
:global(.os-mac.env-electron) .content-actions-preview {
  -webkit-app-region: drag;

  :deep(:is(button, a, input, textarea, [role='button'], [role='tab'], .v-chip, .v-field, .v-slide-group__prev, .v-slide-group__next)) {
    -webkit-app-region: no-drag;
  }
}

.darwin-buttons {
  width: 96px;
  height: 36px;
  border-radius: 25px;
  margin-left: 5px;
  flex-shrink: 0;
}

.extension-tabs {
  padding-inline: 8px;
  min-height: 28px;
  height: auto;
  width: 100%;
  display: flex;
  justify-content: flex-start;
}
</style>

<!-- Teleported menu — must be unscoped to match SystemBar density. -->
<style lang="scss">
.app-bar-more-menu {
  min-width: 180px !important;

  .v-list {
    padding: 4px !important;
  }

  .v-list-item {
    min-height: 32px !important;
    padding-top: 0 !important;
    padding-bottom: 0 !important;
    padding-inline: 8px !important;
  }

  .v-list-item__prepend {
    margin-inline-end: 10px !important;

    > .v-icon {
      font-size: 18px !important;
    }

    .v-list-item__spacer {
      width: 10px !important;
    }
  }

  .v-list-item-title {
    font-size: 0.8125rem !important;
    line-height: 1.25 !important;
  }
}
</style>
