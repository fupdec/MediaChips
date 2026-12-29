<template>
  <!-- Outside v-app-bar (inline/sidebar) buttons would lose the toolbar's flat look and turn
       into elevated surfaces; give them the same defaults the app bar provides. -->
  <v-defaults-provider :defaults="INLINE_DEFAULTS" :disabled="!inline">
  <component
    :is="inline ? 'section' : VAppBar"
    ref="headerRef"
    :color="colorRGBA"
    class="app-header"
    :class="{
      'os-darwin': !inline && showDarwinTrafficLightSpacer,
      'content-actions-preview': inline,
      'content-actions-preview--traffic-lights': inline && (noSidebar || sidebarHidden) && showDarwinTrafficLightSpacer,
      'os-windows-electron': isWinElectron,
      'content-actions-preview--sidebar-hidden': inline && sidebarHidden,
      'content-actions-preview--away': inline && headerAway,
      'content-actions-preview--no-tabs': inline && !showHeaderTabs,
      'windows-caption-space': isWinElectron && !fullscreen && (!inline || !showInspector || !inspectorOpen),
    }"
    density="compact"
    :extended="showHeaderTabs"
    extension-height="36"
    :model-value="inline ? undefined : !headerAway"
    :style="inline ? undefined : [gradient, {'--app-header-bg': colorRGBA}]"
  >
    <!-- Gradient bg -->
    <!--    <template #image>-->
    <!--      <v-img :src="''" :gradient="gradient" cover/>-->
    <!--    </template>-->

    <div class="darwin-buttons"
      v-if="!inline && showDarwinTrafficLightSpacer"></div>

    <!-- Hidden sidebar: its toggle opens the header (right after the macOS window buttons), before
         the tabs and actions, the same place it has in the expanded sidebar's title bar. -->
    <v-btn
      v-if="showSidebarToggle"
      class="app-header__panel-toggle app-header__sidebar-toggle"
      icon
      variant="text"
      :aria-label="t('browser_layout.expand_sidebar')"
      data-sidebar-peek-trigger
      @click="expandSidebar"
      @mouseenter="sidebarPeek.enter('toggle')"
      @mouseleave="sidebarPeek.leave('toggle')"
    >
      <v-icon>mdi-dock-left</v-icon>
      <v-tooltip activator="parent" location="bottom">
        <span class="d-inline-flex align-center ga-2">
          <span>{{ t('browser_layout.expand_sidebar') }}</span>
          <v-hotkey keys="b" variant="flat"/>
        </span>
      </v-tooltip>
    </v-btn>

    <SystemBar v-if="isWinElectron" integrated @lock="app.isLocked = true"/>

    <!-- LEFT AREA -->
    <div class="app-bar-container px-1 d-flex align-center flex-1">
      <!-- Page actions give way when the header gets narrow (they clip, the "more" menu takes the
           page actions); notifications and the panel toggle at the end always stay visible. -->
      <div class="app-header__left" :class="{'flex-grow-1': itemsStore.isSelect}">
      <ItemsSelection v-if="itemsStore.isSelect"/>

      <div
        v-if="isMediaOrTagPage && !itemsStore.isSelect"
        :key="itemsStore.type"
        class="d-flex align-center app-header__group app-header__group--overflow"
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
          hotkey="s"
        />

        <AppBarOverflowActions :actions="pageActions" :menu-only="xs"/>

        <ItemsEditMeta
          v-if="itemsStore.type == 'tag'"
          ref="itemsEditMetaRef"
          :button="false"
        />
      </div>

      <div
        v-else-if="isCardSelectPage && !itemsStore.isSelect"
        class="d-flex align-center app-header__group"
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
          hotkey="s"
        />
      </div>

      <div
        v-else-if="isGalleriesRoute && !itemsStore.isSelect"
        class="d-flex align-center app-header__group"
      >
        <AppBarButton
          :action="() => dialogsStore.openGalleryCreate()"
          :text="t('galleries.create_gallery')"
          icon="plus"
        />
      </div>

      <div
        v-else-if="showAddMediaButton && !itemsStore.isSelect"
        class="d-flex align-center app-header__group"
      >
        <AppBarButton feature-hint="network-sources" :action="() => appShell.showAddMediaDialog()" :text="t('media.adding.add_media')" icon="plus"/>
      </div>
      </div>

      <v-spacer v-if="!inline && !itemsStore.isSelect"/>

      <!-- Sort, group, appearance and filter buttons of a scrolled-away control deck land here. -->
      <div
        v-show="!itemsStore.isSelect"
        :ref="setDeckHost"
        class="app-header__deck"
      />

      <Teleport :to="utilitiesTarget || 'body'" :disabled="!inline || !utilitiesTarget">
      <!-- RIGHT AREA: search stays in selection mode; the rarer utility cluster hides. -->
      <div class="d-flex align-center app-header__group">
        <template v-if="!itemsStore.isSelect">
          <v-chip v-if="showTrialChip"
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
              <v-btn :aria-label="lockTooltip" v-bind="activatorProps"
                @click="openRegistrationPaywall"
                icon>
                <v-icon>mdi-lock-question</v-icon>
              </v-btn>
            </template>
            <span>{{ lockTooltip }}</span>
          </v-tooltip>
        </template>

        <!-- app-header__search: the sidebar header stretches this wrapper into a full-width field. -->
        <div class="d-flex align-center app-header__search">
          <GlobalSearch/>
        </div>
        <!-- In the sidebar chrome these tools live in the sidebar footer menu instead;
             without a sidebar (bottom bar) the compact header keeps its "more" menu. -->
        <div
          v-if="!itemsStore.isSelect && (!inline || noSidebar)"
          class="d-flex align-center app-bar-actions app-header__group"
        >
        <template v-if="!compactChromePreview">
          <MediaTrash/>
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

      <!-- The open inspector hosts notifications after its own header actions. -->
      <Notifications
        v-if="!showInspector || !inspectorOpen"
        class="app-bar-notifications"
      />

      <!-- Brings back the collapsed inspector; hiding it is the same dock-right button in the inspector's own header. -->
      <span v-if="showInspectorToggle" class="app-header__divider" aria-hidden="true"/>
      <v-btn
        v-if="showInspectorToggle"
        class="app-header__panel-toggle"
        icon
        variant="text"
        :aria-label="t('browser_layout.expand_inspector')"
        @click="toggleInspector"
      >
        <!-- Mirror of the sidebar's dock-left toggle: same glyph family, size and shape. -->
        <v-icon>mdi-dock-right</v-icon>
        <v-tooltip activator="parent" location="bottom">
          <span class="d-inline-flex align-center ga-2">
            <span>{{ t('browser_layout.expand_inspector') }}</span>
            <v-hotkey keys="i" variant="flat"/>
          </span>
        </v-tooltip>
      </v-btn>
    </div>

    <div v-if="inline && showHeaderTabs" class="extension-tabs content-tabs-preview"><Tabs :feature-hint="!noSidebar"/></div>

    <!-- Tabs -->
    <template #extension
      v-if="!inline && showHeaderTabs">
      <div class="extension-tabs">
        <Tabs :feature-hint="!noSidebar"/>
      </div>
    </template>

    <DialogTabEditing/>
  </component>
  </v-defaults-provider>
</template>

<script setup lang="ts">
import {IS_DEMO_BUILD} from '@/demo/demoMode'
import SystemBar from '@/components/app/SystemBar.vue'
// Tiny buttons the bar always shows: bundled with it so they don't pop in a round trip later.
import AppBarButton from '@/components/app/appbar/AppBarButton.vue'
import Documentation from '@/components/app/appbar/Documentation.vue'
import MediaTrash from '@/components/app/appbar/MediaTrash.vue'
import AppBarOverflowActions from '@/components/app/appbar/AppBarOverflowActions.vue'
import type {AppBarOverflowAction} from '@/components/app/appbar/overflowActions'
import {pageHeaderActions} from '@/composable/pageHeaderActions'
import {appBarButtonsRoom, appBarDeckHost} from '@/composable/useDeckControlsInAppBar'
import {loadAppBarTabs, loadGlobalSearch, loadNotifications} from '@/components/app/appBarChunks'
import {contentHeaderCover} from '@/composable/contentHeader'
import {useBottomBarAutoHide} from '@/composable/useBottomBarAutoHide'
import {computed, defineAsyncComponent, onMounted, onUnmounted, ref, watch} from 'vue'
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
import {isFoldersRoute, useBrowserLayout} from '@/composable/useBrowserLayout'
import {setOption} from '@/services/settingsService'
import {useInspectorVisibility} from '@/composable/useInspectorVisibility'
import {useSidebarPeek} from '@/composable/useSidebarPeek'
import {useNavigationLayout} from '@/composable/useNavigationLayout'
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
// Tabs, search and notifications are prefetched together with the bar (see appBarChunks.ts).
const Tabs = defineAsyncComponent(loadAppBarTabs)
const GlobalSearch = defineAsyncComponent(loadGlobalSearch)
const DialogChangeHistory = defineAsyncComponent(() => import('@/components/dialogs/DialogChangeHistory.vue'))
const Notifications = defineAsyncComponent(loadNotifications)
const DialogTabEditing = defineAsyncComponent(() => import('@/components/dialogs/DialogTabEditing.vue'))

/* Stores */
const settingsStore = useSettingsStore()
const {showInspector} = useBrowserLayout()
const {inspectorOpen, toggleInspector} = useInspectorVisibility()
const showInspectorToggle = computed(() => showInspector.value && !inspectorOpen.value)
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

/*
  The inline (sidebar chrome) header floats over the scrolling page; the layout reads its live
  height from --content-header-h to pad the content and offset sticky bars under it.
*/
const headerRef = ref<HTMLElement | {$el?: unknown} | null>(null)
function setDeckHost(el: unknown): void {
  appBarDeckHost.value = el instanceof HTMLElement ? el : null
}

/*
  On a phone the header leaves and returns together with the bottom bar. Not in Electron, where it
  also carries the window buttons, and not while it shows the selection actions.
*/
const {hidden: phoneBarsHidden} = useBottomBarAutoHide(() => itemsStore.isSelect)
const headerAway = computed(() => xs.value && !isElectron && phoneBarsHidden.value)

let headerHeight = 0
/** What sticks under the header follows it up; the page padding (--content-header-h) stays. */
function syncHeaderCover(): void {
  if (!headerLayoutEl) return
  const cover = headerAway.value ? 0 : headerHeight
  contentHeaderCover.value = cover
  headerLayoutEl.style.setProperty('--content-header-cover', `${cover}px`)
}
watch(headerAway, syncHeaderCover)

let headerResizeObserver: ResizeObserver | null = null
let headerLayoutEl: HTMLElement | null = null

function getHeaderEl(): HTMLElement | null {
  const raw = headerRef.value
  return raw instanceof HTMLElement ? raw : (raw?.$el instanceof HTMLElement ? raw.$el : null)
}

const headerWidth = ref(0)
let headerWidthObserver: ResizeObserver | null = null

function observeHeaderWidth(): void {
  const el = getHeaderEl()
  if (!el || typeof ResizeObserver === 'undefined') return
  headerWidthObserver = new ResizeObserver(() => { headerWidth.value = el.offsetWidth })
  headerWidthObserver.observe(el)
}

function stopObservingHeaderWidth(): void {
  headerWidthObserver?.disconnect()
  headerWidthObserver = null
  appBarButtonsRoom.value = 0
}

function observeInlineHeaderHeight(): void {
  if (!inline || typeof ResizeObserver === 'undefined') return
  const el = getHeaderEl()
  headerLayoutEl = el?.closest<HTMLElement>('.app-main-layout') ?? null
  if (!el || !headerLayoutEl) return
  const layout = headerLayoutEl
  headerResizeObserver = new ResizeObserver(() => {
    headerHeight = Math.ceil(el.getBoundingClientRect().height)
    layout.style.setProperty('--content-header-h', `${headerHeight}px`)
    syncHeaderCover()
  })
  headerResizeObserver.observe(el)
}

function stopObservingInlineHeaderHeight(): void {
  headerResizeObserver?.disconnect()
  headerResizeObserver = null
  headerLayoutEl?.style.removeProperty('--content-header-h')
  headerLayoutEl?.style.removeProperty('--content-header-cover')
  contentHeaderCover.value = 0
  headerLayoutEl = null
}

/* Colors */
const tabs = computed(() => app.tabs)
// The "tabs in the sidebar" option lists them there instead (see useNavigationLayout).
const {useSidebarTabs} = useNavigationLayout()
const showHeaderTabs = computed(() => tabs.value.length > 0 && !useSidebarTabs.value)

/** Taken from the buttons by the tabs in the same row, or by the search and tools of the classic bar. */
const SHARED_ROW_WIDTH = 320
watch([headerWidth, showHeaderTabs], ([width, withTabs]) => {
  appBarButtonsRoom.value = inline && !withTabs ? width : Math.max(0, width - SHARED_ROW_WIDTH)
})
const reg = computed(() => registrationStore.reg)
const {
  libraryCount,
  unlimited,
  atCap,
  refreshLibraryCount,
  openPaywall,
} = useFreeLibraryGate()

const showFreeLibraryLock = computed(() => !unlimited.value)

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

/** A collapsed sidebar is hidden completely: the header holds the button that brings it back. */
const sidebarHidden = computed(() => !noSidebar && settingsStore.sidebarCollapsed === '1')
const showSidebarToggle = sidebarHidden
// Resting on the toggle peeks the hidden sidebar out (like the Claude app); a click pins it.
const sidebarPeek = useSidebarPeek()
function expandSidebar(): void {
  void setOption('0', 'sidebarCollapsed')
}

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
  if (IS_DEMO_BUILD || itemsStore.isSelect || isTagsSurface.value) return false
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
const utilityMenuOpen = ref(false)
const changeHistoryOpen = ref(false)

/**
 * Page actions shown as buttons while they fit in the header; the ones that don't fit move into
 * the "more" menu. Earlier entries are kept on the bar longest, so the everyday ones go first.
 */
const pageActions = computed<AppBarOverflowAction[]>(() => {
  // The open page's own actions (e.g. tag clips) lead: the row gives up its last buttons first.
  const list: AppBarOverflowAction[] = [...pageHeaderActions.value, {
    id: 'open-random',
    icon: 'dice-5',
    text: t('appbar.buttons.open_random'),
    disabled: randomItemLoading.value || itemsStore.totalFiltered == 0,
    run: openRandomItem,
  }]
  if (itemsStore.type === 'media') {
    list.push({
      id: 'review-mode',
      icon: 'card-search-outline',
      text: t('review_mode.open'),
      disabled: itemsStore.entities.length == 0,
      run: openReviewFromMenu,
    })
  }
  if (itemsStore.type == 'tag') {
    list.push({
      id: 'edit-meta',
      icon: 'wrench-cog',
      text: t('all_tags.edit_category'),
      run: editMetaFromMenu,
    })
  }
  list.push({
    id: 'create-tab',
    icon: 'tab',
    text: t('appbar.buttons.create_tab'),
    disabled: route.path === '/tag',
    run: createTab,
  })
  return list
})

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
  observeInlineHeaderHeight()
  observeHeaderWidth()
})

onUnmounted(() => {
  unsubscribeEnterFullScreen?.()
  unsubscribeLeaveFullScreen?.()
  window.removeEventListener('focus', syncFullscreenState)
  stopObservingInlineHeaderHeight()
  stopObservingHeaderWidth()
})
</script>

<style scoped
  lang="scss">
.content-actions-preview {
  display: flex;
  align-items: center;
  /* One line while everything fits; when the tabs don't fit next to the actions they wrap
     onto their own line below them (wrap-reverse stacks the first line, the tabs, at the bottom). */
  flex-wrap: wrap-reverse;
  gap: 4px 12px;
  /* One row lines up with the sidebar title bar and the macOS traffic lights (trafficLightPosition y=17). */
  min-height: var(--mac-titlebar-height, 48px);
  /* The last button ends 12px from the window edge, like the sidebar header. */
  padding: 4px 12px 4px 16px;
  background: transparent;
  user-select: none;
  transition: transform 0.2s ease;

  &.content-actions-preview--away {
    transform: translateY(-100%);
    pointer-events: none;
  }

  @media (prefers-reduced-motion: reduce) {
    transition: none;
  }

  .app-bar-container {
    order: 2;
    /* Takes the free space before the tabs do, but only up to what its buttons need: the rest
       goes back to the tabs. It may shrink to nothing (its page actions clip, see
       .app-header__left), so the header always stays one row. */
    flex: 1000 1 0 !important;
    width: auto;
    min-width: 0;
    max-width: max-content;
    /* Reserve all available room only while choosing the selection button layout. */
    &:has(.items-selection[data-measuring]) {
      max-width: none;
    }
    /* Buttons never wrap onto a second line: page actions shrink into their "more" menu,
       and when even the rest does not fit next to the tabs, the tabs take a row of their own. */
    flex-wrap: nowrap;
    gap: 4px;
    margin-inline-start: auto;
    padding-inline: 0 !important;
  }

  /* No tabs to share the row with: the buttons may take all of it. */
  &.content-actions-preview--no-tabs .app-bar-container {
    max-width: none;
    justify-content: flex-end;

    .items-selection {
      justify-content: safe flex-end;
    }
  }

  &.content-actions-preview--sidebar-hidden:not(.content-actions-preview--traffic-lights) {
    padding-inline-start: 10px;
  }

  /* Before the tabs (and before the actions when there are no tabs). */
  .app-header__sidebar-toggle {
    order: -2;
    flex: none;
  }

  .content-tabs-preview {
    order: 1;
    /* Leftover space after the buttons, but never less than 400px (40% on a narrow header). */
    flex: 1 1 0;
    width: 0;
    min-width: min(400px, 40%);
    /* Exactly the tab row, centred on the header line (the classic 28px box sat them high). */
    min-height: 0;
    align-self: center;
    align-items: center;
    padding: 0;
    overflow: hidden;
  }

  :deep(.v-tabs) {
    width: 100%;
    /* Tabs are as tall as the header buttons here (Tabs.vue sets 26px for the classic bar). */
    --v-tabs-height: var(--app-header-btn) !important;
    height: var(--app-header-btn);
  }

  /*
    Taller pills: a 24px round image inset 4px (+1px border) on every side, the close cross
    centred 7px from the right edge, the title 5px after the image (or 10px from the edge).
  */
  .content-tabs-preview :deep(.v-tab) {
    height: var(--app-header-btn) !important;
    min-height: var(--app-header-btn) !important;
    line-height: calc(var(--app-header-btn) - 2px);
    padding-left: 4px;
    padding-right: 30px;
    font-size: 0.8125rem;
    /* Never squeezed by the row (it scrolls instead) and never spills into the next tab:
       a long title ends in an ellipsis before the close cross. */
    flex: 0 0 auto;
    overflow: hidden;

    > .v-btn__content {
      min-width: 0;
      max-width: 100%;
    }

    .tab-name {
      margin-left: 6px;

      &:has(.tab-avatar, .tab-initials, .tab-icon) {
        margin-left: 0;
      }
    }

    .tab-avatar,
    .tab-initials,
    .tab-icon {
      width: 24px;
      height: 24px;
    }

    .tab-initials {
      font-size: 10px;
    }

    .close-btn {
      right: 7px;
    }
  }

  /*
    Scroll arrows sit over the ends of the tab row. Clip the row at their inner edges with the
    tabs' own pill radius, so no tab shows around the round arrow buttons, and let the arrows
    sit on the header itself instead of a coloured disc.
  */
  :deep(.v-slide-group--has-affixes) {
    .v-slide-group__container {
      /* Cut at the middle of each 28px arrow: the tabs run in under its glass half-way. */
      clip-path: inset(0 14px round calc(var(--app-header-btn) / 2));
    }

    .v-slide-group__prev,
    .v-slide-group__next {
      background-color: transparent;
    }
  }

  /*
    The header is transparent and the page scrolls under it, so its controls carry their own
    surface: a dense, nearly opaque fill with a hairline edge. No backdrop-filter here: every
    control would be its own blur region over the scrolling grid, and Chromium re-blurs each
    of them on every scroll frame, which makes scrolling and paging stutter.
    The ring is inset: the page-actions row clips everything outside its 34px line.
    Filled (active/primary) buttons keep their colour.
  */
  --header-glass-bg: rgba(var(--v-theme-surface), 0.95);
  --header-glass-edge: rgba(var(--v-theme-on-surface), 0.1);
  --header-glass-hover: rgba(var(--v-theme-on-surface), 0.06);

  :deep(.v-btn:not(.v-tab):not(.close-btn):not(.v-btn--variant-flat):not(.v-btn--variant-elevated)) {
    background-color: var(--header-glass-bg);
    box-shadow: inset 0 0 0 1px var(--header-glass-edge);
  }

  .content-tabs-preview :deep(.v-tab) {
    background-color: var(--header-glass-bg);
    /* The hairline is the tab's own 1px border: an inset ring would sit inside that (otherwise
       transparent) border and leave a pale band of glass around it, like a white frame. */
    border-color: var(--header-glass-edge);
    box-shadow: none;

    &:hover {
      background-color: var(--header-glass-bg);
      background-image: linear-gradient(var(--header-glass-hover), var(--header-glass-hover));
    }
  }

  /* The selected tab keeps its primary border. */
  .content-tabs-preview :deep(.v-tab.v-tab--selected) {
    &,
    &:hover {
      background-color: rgba(255, 255, 255, 0.9);
      background-image: none;
      border-color: rgb(var(--v-theme-primary));
      box-shadow: none;
    }
  }

  .content-tabs-preview :deep(.v-slide-group--has-affixes) {
    .v-slide-group__prev,
    .v-slide-group__next {
      background-color: var(--header-glass-bg);
      box-shadow: inset 0 0 0 1px var(--header-glass-edge);
    }
  }

  /* No sidebar under the macOS traffic lights (bottom-bar navigation): keep their corner free,
     plus the same gap the sidebar leaves after them so the first tab pill doesn't touch them. */
  &.content-actions-preview--traffic-lights {
    padding-inline-start: calc(var(--mac-traffic-lights-width, 78px) + 10px);
  }
}

/*
  One button language for the whole header (classic app bar and the compact content header),
  matching the sidebar header: 34px rounded squares with 20px icons, text actions the same
  height and radius instead of 48px circles and pills. Tabs keep their own pill style,
  and the 18px close cross inside a tab (.close-btn, app.scss) is left alone.
*/
.app-header {
  --app-header-btn: 34px;
  --app-header-btn-radius: var(--sb-radius, 10px);
  --app-header-icon: 20px;
  --app-header-gap: 4px;

  .app-header__group {
    gap: var(--app-header-gap);
    min-height: var(--app-header-btn);

    /* Spacing comes from the gap; drop the old one-off ml-1/mr-1 on direct children. */
    > :deep(*) {
      margin-inline: 0 !important;
    }
  }

  .app-bar-container {
    gap: var(--app-header-gap);
  }

  /* Gives way first when the row is short: shrinks and clips instead of pushing the rest out. */
  .app-header__left {
    display: flex;
    align-items: center;
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    gap: var(--app-header-gap);
  }

  /* Its page actions row may shrink to nothing: everything then sits in the "more" menu. */
  .app-header__group--overflow {
    min-width: 0;
  }

  .app-header__deck {
    flex: none;

    &:not(:has(> *)) {
      display: none;
    }

    :deep(.items-control-deck__controls) {
      gap: var(--app-header-gap) !important;

      /* Spacing comes from the gap, not from AppBarButton's own ml-1. */
      > .v-btn {
        margin-inline: 0 !important;
      }
    }
  }

  /* Never squeezed or pushed out of the header. */
  .app-bar-notifications,
  .app-header__panel-toggle {
    flex-shrink: 0;
  }

  :deep(.v-btn:not(.v-tab):not(.close-btn)) {
    height: var(--app-header-btn) !important;
    /* Beat Vuetify's rounded-xl utility on AppBarButton (it is !important). */
    border-radius: var(--app-header-btn-radius) !important;
    box-shadow: none;
    letter-spacing: normal;
    text-transform: none;
  }

  :deep(.v-btn:not(.v-tab):not(.v-btn--icon):not(.close-btn)) {
    padding-inline: 10px 12px;
    font-size: 0.8125rem;

    .v-icon--start {
      font-size: 18px;
      margin-inline: 0 6px;
    }
  }

  :deep(.v-btn--icon:not(.v-tab):not(.close-btn)) {
    width: var(--app-header-btn) !important;
    min-width: var(--app-header-btn) !important;

    > .v-btn__content > .v-icon,
    > .v-btn__content > .v-badge .v-icon:not(.notifications-bell__gear) {
      font-size: var(--app-header-icon);
    }
  }

  :deep(.v-chip) {
    height: 26px;
    border-radius: 8px;
  }

  /* Panel toggles sit at the far edge, set off from the tools by a hairline. */
  .app-header__divider {
    flex: 0 0 1px;
    align-self: center;
    width: 1px;
    height: 16px;
    margin-inline: 2px;
    background: currentColor;
    opacity: 0.16;
  }
}

/* Follow the sidebar instantly when it collapses; keep the slide of the phone header. */
.v-app-bar {
  transition-property: transform, box-shadow !important;
}

/* Window drag over the content header (macOS sidebar chrome) lives in app.scss with the
   sidebar and inspector headers, so the whole top band of the window moves it. */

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

<style lang="scss">
.app-header.windows-caption-space {
  padding-inline-end: 170px !important;
}

.electron-win.sidebar-chrome:not(.player-active):has(.system-bar-integrated--caption-visible) .inspector-panel__header {
  min-height: 48px;
  padding-inline-end: 170px;
}

.electron-win .system-bar-integrated .windows-caption-drag {
  user-select: none;
}
</style>
