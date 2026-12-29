<template>
  <v-container :class="{'home-widgets--tonal': tonal}">
    <!-- Keyed blocks move without remounting once the size of the library is known. -->
    <template v-for="block in homeBlocks" :key="block">
      <div v-if="block === 'hints'" :class="{'mt-6': homeBlocks[0] !== 'hints'}">
        <v-card
          v-if="!showChooseLibraryFolder && settingsStore.show_salutation === '1'"
          class="home-welcome rounded-xl mb-6"
          variant="flat"
        >
          <v-card-text class="home-welcome__body pa-4 pa-sm-5">
            <div class="home-welcome__layout">
              <div class="home-welcome__icon" aria-hidden="true">
                <img
                  src="/icons/icon.png"
                  alt=""
                  class="home-welcome__logo"
                  draggable="false"
                >
              </div>
              <div class="home-welcome__copy min-w-0">
                <div class="home-welcome__eyebrow text-overline mb-1">
                  {{ t('home.show_onboarding') }}
                </div>
                <div class="home-welcome__title mb-2">
                  {{ t('home.welcome') }}
                </div>
                <div class="home-welcome__hint text-body-2 mb-3">
                  {{ t('home.documentation_hint') }}
                </div>
                <div class="home-welcome__meta d-flex flex-wrap align-center">
                  <div class="hint-pointer">
                    <i18n-t
                      keypath="home.keyboard_hint"
                      tag="div"
                      class="home-welcome__keys text-caption d-flex align-center flex-wrap ga-1"
                    >
                      <template #search>
                        <v-hotkey keys="slash" variant="flat"/>
                      </template>
                      <template #shortcuts>
                        <v-hotkey keys="?" variant="flat"/>
                      </template>
                    </i18n-t>
                  </div>
                  <button
                    type="button"
                    class="home-welcome__docs text-caption"
                    @click="emitShowDocs"
                  >
                    {{ t('home.show_documentation') }}
                  </button>
                </div>
              </div>
            </div>
          </v-card-text>
        </v-card>

        <v-card
          v-if="showLibraryProfileBanner"
          class="home-library-profile rounded-xl mb-6"
          variant="tonal"
          color="primary"
        >
          <v-card-text class="d-flex flex-wrap align-center justify-space-between ga-3 pa-4">
            <div class="min-w-0">
              <div class="text-body-1 font-weight-medium">
                {{ t('home.library_profile_banner_title') }}
              </div>
              <div class="text-body-2 text-medium-emphasis">
                {{ t('home.library_profile_banner_body') }}
              </div>
            </div>
            <div class="d-flex flex-wrap align-center ga-2">
              <v-btn
                variant="text"
                size="small"
                :disabled="openingLibraryProfile"
                @click="hideLibraryProfileBanner"
              >
                {{ t('home.library_profile_banner_hide') }}
              </v-btn>
              <v-btn
                color="primary"
                variant="flat"
                rounded
                :loading="openingLibraryProfile"
                @click="onOpenLibraryProfile"
              >
                {{ t('library_profile_suggest.choose_profile') }}
              </v-btn>
            </div>
          </v-card-text>
        </v-card>

        <v-card
          v-if="showChooseLibraryFolder"
          class="home-choose-folder rounded-xl mb-6"
          variant="flat"
        >
          <v-card-text class="home-choose-folder__body pa-4 pa-sm-5">
            <div class="home-choose-folder__layout">
              <div class="home-choose-folder__icon" aria-hidden="true">
                <v-icon size="32">mdi-folder-plus-outline</v-icon>
              </div>
              <div class="home-choose-folder__copy min-w-0">
                <div class="home-choose-folder__eyebrow text-overline mb-1">
                  {{ t('home.choose_library_folder_eyebrow') }}
                </div>
                <div class="home-choose-folder__title mb-2">
                  {{ t('home.choose_library_folder_title') }}
                </div>
                <div class="home-choose-folder__hint text-body-2 mb-1">
                  {{ t('empty_states.choose_library_folder_hint') }}
                </div>
                <div class="home-choose-folder__privacy text-caption mb-4">
                  {{ t('empty_states.choose_library_folder_privacy') }}
                </div>
                <v-btn
                  class="home-choose-folder__cta"
                  color="success"
                  variant="flat"
                  rounded="xl"
                  size="large"
                  :loading="choosingLibraryFolder"
                  :disabled="choosingLibraryFolder"
                  @click="onChooseLibraryFolder"
                >
                  <v-icon start size="22">mdi-folder-plus-outline</v-icon>
                  {{ t('empty_states.choose_library_folder') }}
                </v-btn>
                <div v-if="!IS_DEMO_BUILD" class="d-flex flex-wrap ga-2 mt-3">
                  <v-btn variant="text" rounded prepend-icon="mdi-file-plus-outline"
                    @click="appShell.showAddMediaDialog({source: 'local'})">
                    {{ t('onboarding.add_files') }}
                  </v-btn>
                  <v-btn variant="text" rounded prepend-icon="mdi-server-network-outline"
                    @click="appShell.showAddMediaDialog({source: 'sources'})">
                    {{ t('sources.title') }}
                  </v-btn>
                </div>
              </div>
            </div>
          </v-card-text>
        </v-card>

        <v-alert
          v-if="settingsStore.show_ip_at_home_screen === '1' && apiUrl"
          type="info"
          icon="mdi-web"
          class="mb-6"
          rounded="lg"
          density="compact"
          variant="tonal"
          closable
          @click:close="hideAlert"
        >
          <div class="text-body-2">
            {{ t('settings_labels.general.browser_access') }}
          </div>

          <v-btn
            @click="copy"
            color="info"
            :title="t('settings_labels.general.copy_link')"
            rounded
            size="small"
            variant="text"
            class="mt-2 px-0"
          >
            <v-icon start size="18">mdi-content-copy</v-icon>
            <span class="text-body-2">{{ t('settings_labels.general.copy_link') }}:</span>
            <span class="text-body-2 font-weight-medium ml-1">{{ apiUrl }}</span>
          </v-btn>

          <LanPhoneAccessHints/>
        </v-alert>

        <PwaInstallBanner
          v-if="!showChooseLibraryFolder"
          spaced
          dismissible
        />

        <HomeHighlights v-if="!showChooseLibraryFolder"/>

        <div
          v-if="!showChooseLibraryFolder && showCustomizeWidgetsHint"
          class="home-customize-hint mb-3"
        >
          <v-icon icon="mdi-view-dashboard-edit-outline" color="primary" size="28"/>
          <div class="home-customize-hint__text min-w-0">
            <div class="text-subtitle-2 font-weight-medium">{{ t('home.customize_widgets_hint_title') }}</div>
            <div class="text-caption text-medium-emphasis">{{ t('home.customize_widgets_hint_body') }}</div>
          </div>
          <v-btn
            size="small"
            variant="tonal"
            color="primary"
            rounded="pill"
            @click="openCustomizeWidgetsFromHint"
          >
            {{ t('home.customize_widgets_hint_action') }}
          </v-btn>
          <v-btn
            icon="mdi-close"
            size="x-small"
            variant="text"
            :aria-label="t('whats_new_highlights.dismiss')"
            v-tooltip:top="t('whats_new_highlights.dismiss')"
            @click="dismissCustomizeWidgetsHint"
          />
        </div>
      </div>

      <div v-else>
        <div class="d-flex justify-end flex-wrap ga-2 mb-2">
          <v-btn
            data-feature-hint="customize-home-widgets"
            @click="showWidgetsDialog = true"
            color="primary"
            variant="text"
            rounded
            size="small"
          >
            <v-icon start>mdi-view-dashboard-edit-outline</v-icon>
            {{ t('home.customize_widgets') }}
          </v-btn>
        </div>

        <DialogHomeWidgets v-model="showWidgetsDialog"/>

        <HomeWidgetRenderer
          v-for="widgetId in shownWidgets"
          :key="`${store.dbPath}-${widgetId}`"
          :widget-id="widgetId"
          :limits="limits"
          :media-widgets-enabled="mediaWidgetsEnabled"
          :on-open-media="openMediaItem"
          :on-open-continue="openContinueItem"
          :on-open-continue-list="openContinueList"
          :on-open-favorites-list="openFavoritesList"
          :on-open-top-views-list="openTopViewsList"
          :on-open-inbox-list="openInboxList"
        />
      </div>
    </template>
  </v-container>
</template>

<script setup lang="ts">
import {computed, onBeforeUnmount, onMounted, ref, watch} from "vue"
import {useI18n} from 'vue-i18n'
import {useAppStore} from "@/stores/app"
import {useSettingsStore} from "@/stores/settings"
import {useItemsStore} from "@/stores/items"
import {useWatcherStore} from "@/stores/watcher"
import {useEventBus} from "@/utils/eventBus"
import {IS_DEMO_BUILD} from '@/demo/demoMode'
import {useAppShell} from '@/composable/appShell'
import {chooseLibraryFolderAndImport} from '@/composable/useChooseLibraryFolder'
import {onMediaAdded} from '@/composable/mediaAddedSync'
import {resolveLanShareUrl} from "@/utils/apiBaseUrl"
import {initialLibraryTotal} from '@/composable/useEmptyLibraryLanding'
import {useHomeWidgets} from '@/composable/useHomeWidgets'
import {homeBlockOrder, homeWidgetOrder} from '@/utils/homeWidgets'
import {invalidateHomeMediaCache, useHomeMedia} from '@/composable/useHomeMedia'
import {useOpenMediaList} from "@/utils/openMediaList"
import {
  buildContinueWatchingFilters,
  buildFavoritesFilters,
  buildInboxFilters,
} from "@/utils/homeMediaListFilters"
import {getDefaultVideoType, findMediaTypeById, isAudioMediaType, isComicMediaType, isVideoMediaType} from "@/utils/mediaType"
import {resolveOpenMediaKind} from '@/utils/openMediaKind'
import {openTextMedia} from '@/utils/openTextMedia'
import {openComic} from '@/utils/openComic'
import HomeWidgetRenderer from '@/components/widgets/HomeWidgetRenderer.vue'
import HomeHighlights from '@/components/widgets/HomeHighlights.vue'
import DialogHomeWidgets from '@/components/dialogs/DialogHomeWidgets.vue'
import LanPhoneAccessHints from '@/components/app/LanPhoneAccessHints.vue'
import PwaInstallBanner from '@/components/app/PwaInstallBanner.vue'
import {setOption} from '@/services/settingsService'
import {
  openLibraryProfileChooser,
  shouldShowLibraryProfileHomeBanner,
} from '@/services/libraryProfileSuggest'
import {
  getSeenFeatureHints,
  markFeatureHintSeen,
} from '@/services/featureHintPreferences'
import type { MediaItem } from '@/types/stores'
import {typedApi} from '@/services/typedApi'

const CUSTOMIZE_WIDGETS_HINT_ID = 'home:customize-widgets'

const store = useAppStore()
const settingsStore = useSettingsStore()
const itemsStore = useItemsStore()
const watcherStore = useWatcherStore()
const {on: onEventBus, clearAll: clearEventBusListeners} = useEventBus()
  const appShell = useAppShell()
const {t} = useI18n()
const {openMediaList} = useOpenMediaList()
const {orderedEnabledWidgets, limits, tonal, isWidgetEnabled} = useHomeWidgets()
const { loadHomeMedia } = useHomeMedia()

const showWidgetsDialog = ref(false)
const mediaTotal = ref<number | null>(null)
const libraryChecked = ref(false)
const homeBlocks = computed(() => {
  if (!libraryChecked.value) return []
  return showChooseLibraryFolder.value ? ['hints'] : homeBlockOrder(mediaTotal.value)
})
const shownWidgets = computed(() => homeWidgetOrder(orderedEnabledWidgets.value, mediaTotal.value))
const choosingLibraryFolder = ref(false)
const openingLibraryProfile = ref(false)
const customizeWidgetsHintDismissed = ref(false)

const showCustomizeWidgetsHint = computed(() => (
  !customizeWidgetsHintDismissed.value
  && !getSeenFeatureHints(store.config).includes(CUSTOMIZE_WIDGETS_HINT_ID)
))

async function dismissCustomizeWidgetsHint() {
  customizeWidgetsHintDismissed.value = true
  await markFeatureHintSeen(CUSTOMIZE_WIDGETS_HINT_ID)
}

async function openCustomizeWidgetsFromHint() {
  showWidgetsDialog.value = true
  await dismissCustomizeWidgetsHint()
}

const showChooseLibraryFolder = computed(() => (
  mediaTotal.value === 0 && watcherStore.folders.length === 0
))

const showLibraryProfileBanner = computed(() => (
  !showChooseLibraryFolder.value
  && shouldShowLibraryProfileHomeBanner(settingsStore.libraryProfileSuggestion)
))

async function onOpenLibraryProfile() {
  if (openingLibraryProfile.value) return
  openingLibraryProfile.value = true
  try {
    await openLibraryProfileChooser()
  } finally {
    openingLibraryProfile.value = false
  }
}

async function hideLibraryProfileBanner() {
  await setOption('dismissed:hidden', 'libraryProfileSuggestion')
}

let libraryRequest = 0
async function refreshLibraryEmptyState(initial = false) {
  const request = ++libraryRequest
  try {
    const total = initial ? await initialLibraryTotal() : Number((await typedApi.getHomeExtendedStats()).data.total)
    if (request === libraryRequest) mediaTotal.value = total
  } catch (error) {
    console.error('Failed to load home library empty state:', error)
    if (request === libraryRequest) mediaTotal.value = null
  } finally {
    if (request === libraryRequest) libraryChecked.value = true
  }
}

async function onChooseLibraryFolder() {
  if (choosingLibraryFolder.value) return
  choosingLibraryFolder.value = true
  try {
    await chooseLibraryFolderAndImport()
  } finally {
    choosingLibraryFolder.value = false
  }
}

const apiUrl = computed(() =>
  resolveLanShareUrl(store.config as Parameters<typeof resolveLanShareUrl>[0]),
)

const mediaWidgetsEnabled = computed(() => ({
  inbox: isWidgetEnabled('inbox'),
  continue: isWidgetEnabled('continue'),
  favorites: isWidgetEnabled('favorites'),
  topViews: isWidgetEnabled('topViews'),
}))

async function reloadHomeMediaIfNeeded() {
  const enabled = mediaWidgetsEnabled.value
  if (!enabled.continue && !enabled.favorites && !enabled.topViews && !enabled.inbox) return

  invalidateHomeMediaCache()
  await loadHomeMedia({
    limits: limits.value,
    loadContinue: enabled.continue,
    loadFavorites: enabled.favorites,
    loadTopViews: enabled.topViews,
    loadInbox: enabled.inbox,
  })
}

async function openMediaItem(item: MediaItem) {
  const mediaType = findMediaTypeById(store.mediaTypes, item.mediaTypeId)
  const kind = resolveOpenMediaKind(mediaType, {path: item.path})

  if (kind === 'play-av') {
    await itemsStore.playVideo({
      video: item,
      videos: [item],
    })
    return
  }

  if (kind === 'view-image') {
    itemsStore.viewImage({image: item})
    return
  }

  if (kind === 'preview-text' || kind === 'open-path') {
    openTextMedia(item, {forceExternal: kind === 'open-path'})
    return
  }

  if (kind === 'read-comic') {
    openComic(item)
    return
  }

  await openMediaList({mediaTypeId: item.mediaTypeId})
}

async function openContinueItem(item: MediaItem) {
  const mediaType = findMediaTypeById(store.mediaTypes, item.mediaTypeId)

  if (isComicMediaType(mediaType)) {
    openComic(item)
    return
  }

  if (!isVideoMediaType(mediaType) && !isAudioMediaType(mediaType)) {
    await openMediaList({sortBy: 'viewedAt', sortDir: 'desc', mediaTypeId: item.mediaTypeId})
    return
  }

  await itemsStore.playVideo({
    video: item,
    time: item.time,
    videos: [item],
  })
}

function openContinueList() {
  const videoType = getDefaultVideoType(store.mediaTypes.filter(row => !row.hidden))
  void openMediaList({
    sortBy: 'viewedAt',
    sortDir: 'desc',
    mediaTypeId: videoType?.id,
    filters: buildContinueWatchingFilters(),
  })
}

function openFavoritesList() {
  void openMediaList({
    sortBy: 'viewedAt',
    sortDir: 'desc',
    filters: buildFavoritesFilters(),
  })
}

function openTopViewsList() {
  void openMediaList({sortBy: 'views', sortDir: 'desc'})
}

async function openInboxList() {
  try {
    const response = await typedApi.getHomeMedia({
      continueLimit: 0,
      favoritesLimit: 0,
      topViewsLimit: 0,
      inboxLimit: 500,
    })
    const ids = (response.data.inbox || [])
      .map((item) => Number(item.id))
      .filter((id) => Number.isFinite(id) && id > 0)

    if (ids.length) {
      void openMediaList({
        sortBy: 'createdAt',
        sortDir: 'desc',
        ids,
        scope: {kind: 'inbox', label: t('home.widgets.inbox')},
      })
      return
    }

    void openMediaList({
      sortBy: 'createdAt',
      sortDir: 'desc',
      filters: buildInboxFilters(),
    })
  } catch (error) {
    console.error(error)
    void openMediaList({
      sortBy: 'createdAt',
      sortDir: 'desc',
      filters: buildInboxFilters(),
    })
  }
}

function emitShowDocs() {
  appShell.showDocumentation("app")
}

function copy() {
  if (apiUrl.value) navigator.clipboard.writeText(apiUrl.value)
}

async function hideAlert() {
  await setOption('0', "show_ip_at_home_screen")
}

watch(
  () => [
    store.dbPath,
    limits.value.continue,
    limits.value.favorites,
    limits.value.topViews,
    mediaWidgetsEnabled.value.continue,
    mediaWidgetsEnabled.value.favorites,
    mediaWidgetsEnabled.value.topViews,
  ],
  () => {
    void reloadHomeMediaIfNeeded()
    void refreshLibraryEmptyState()
  },
)

onEventBus('app:database-changed', () => {
  void reloadHomeMediaIfNeeded()
  void refreshLibraryEmptyState()
})
onEventBus('update:watcher', () => {
  void refreshLibraryEmptyState()
})
onEventBus('library:nav-counts-changed', () => {
  void refreshLibraryEmptyState()
})

const stopMediaAdded = onMediaAdded(() => {
  void refreshLibraryEmptyState()
})

onMounted(() => {
  void refreshLibraryEmptyState(true)
})

onBeforeUnmount(() => {
  stopMediaAdded()
  clearEventBusListeners()
  setOption('0', "show_salutation")
})
</script>

<style scoped lang="scss">
.home-customize-hint {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 10px 12px;
  border-radius: 8px;
  background: rgba(var(--v-theme-primary), 0.08);

  &__text {
    flex: 1 1 auto;
    min-width: 0;
  }
}

// One shared 8px radius for every Home widget shell (matches rounded-lg / mood tiles).
:deep(.home-widget-plain),
:deep(.home-widget-surface) {
  border-radius: 8px !important; // beats the rounded-* utility classes
}

// Outlined (non-tonal) cards look like the mood tiles: a quiet hairline, no fill.
:deep(.home-widget-plain) {
  border: 1px solid rgba(var(--v-theme-on-surface), 0.12);
  background: transparent;
}

// "Tonal" widgets: cards that carry the home-widget-surface class get a tint of the primary colour.
.home-widgets--tonal :deep(.home-widget-surface) {
  background: rgba(var(--v-theme-primary), 0.08);
  border-color: rgba(var(--v-theme-primary), 0.28);
}

.home-choose-folder {
  overflow: hidden;
  position: relative;
  border: 2px solid color-mix(in srgb, rgb(var(--v-theme-success)) 55%, transparent);
  box-shadow:
    0 0 0 1px color-mix(in srgb, rgb(var(--v-theme-success)) 18%, transparent),
    0 14px 32px color-mix(in srgb, rgb(var(--v-theme-success)) 20%, transparent);
  background:
    radial-gradient(ellipse 90% 120% at 0% 0%, color-mix(in srgb, rgb(var(--v-theme-success)) 34%, transparent), transparent 58%),
    radial-gradient(ellipse 70% 100% at 100% 100%, color-mix(in srgb, rgb(var(--v-theme-primary)) 22%, transparent), transparent 55%),
    linear-gradient(
      135deg,
      color-mix(in srgb, rgb(var(--v-theme-success)) 14%, rgb(var(--v-theme-surface))) 0%,
      color-mix(in srgb, rgb(var(--v-theme-primary)) 10%, rgb(var(--v-theme-surface))) 100%
    );

  &__layout {
    display: flex;
    align-items: flex-start;
    gap: 16px;
  }

  &__icon {
    flex: 0 0 auto;
    width: 56px;
    height: 56px;
    border-radius: 16px;
    display: grid;
    place-items: center;
    color: rgb(var(--v-theme-on-success));
    background: rgb(var(--v-theme-success));
    box-shadow: 0 8px 18px color-mix(in srgb, rgb(var(--v-theme-success)) 40%, transparent);
  }

  &__eyebrow {
    letter-spacing: 0.12em;
    font-weight: 700;
    color: rgb(var(--v-theme-success));
  }

  &__title {
    font-size: clamp(1.2rem, 2vw, 1.5rem);
    font-weight: 800;
    letter-spacing: -0.03em;
    line-height: 1.15;
  }

  &__hint {
    max-width: 42rem;
    color: rgba(var(--v-theme-on-surface), 0.82);
  }

  &__privacy {
    color: rgba(var(--v-theme-on-surface), 0.62);
  }

  &__cta {
    font-weight: 700;
    min-height: 44px;
    padding-inline: 18px;
    box-shadow: 0 8px 22px color-mix(in srgb, rgb(var(--v-theme-success)) 35%, transparent);
  }

  @media (max-width: 600px) {
    &__layout {
      flex-direction: column;
      align-items: stretch;
    }

    &__cta {
      width: 100%;
    }
  }
}

.home-welcome {
  overflow: hidden;
  position: relative;
  // Logo palette: magenta-violet → amber-gold
  --welcome-violet: #7a3ea8;
  --welcome-magenta: #a3368d;
  --welcome-gold: #ffc511;
  --welcome-amber: #f7941d;
  border: 2px solid color-mix(in srgb, var(--welcome-violet) 45%, transparent);
  box-shadow:
    0 0 0 1px color-mix(in srgb, var(--welcome-violet) 16%, transparent),
    0 14px 32px color-mix(in srgb, var(--welcome-magenta) 18%, transparent);
  background:
    radial-gradient(ellipse 90% 120% at 0% 0%, color-mix(in srgb, var(--welcome-magenta) 32%, transparent), transparent 58%),
    radial-gradient(ellipse 70% 100% at 100% 100%, color-mix(in srgb, var(--welcome-amber) 28%, transparent), transparent 55%),
    linear-gradient(
      135deg,
      color-mix(in srgb, var(--welcome-violet) 12%, rgb(var(--v-theme-surface))) 0%,
      color-mix(in srgb, var(--welcome-gold) 10%, rgb(var(--v-theme-surface))) 100%
    );

  &__layout {
    display: flex;
    align-items: flex-start;
    gap: 16px;
  }

  &__icon {
    flex: 0 0 auto;
    width: 56px;
    height: 56px;
    border-radius: 16px;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, rgb(var(--v-theme-surface)) 82%, white);
    box-shadow:
      0 0 0 1px color-mix(in srgb, var(--welcome-violet) 18%, transparent),
      0 8px 18px color-mix(in srgb, var(--welcome-violet) 22%, transparent);
  }

  &__logo {
    width: 40px;
    height: 40px;
    object-fit: contain;
    user-select: none;
    -webkit-user-drag: none;
  }

  &__eyebrow {
    letter-spacing: 0.12em;
    font-weight: 700;
    color: var(--welcome-magenta);
  }

  &__title {
    font-size: clamp(1.2rem, 2vw, 1.5rem);
    font-weight: 800;
    letter-spacing: -0.03em;
    line-height: 1.15;
  }

  &__hint {
    max-width: 42rem;
    color: rgba(var(--v-theme-on-surface), 0.82);
  }

  &__keys {
    color: rgba(var(--v-theme-on-surface), 0.62);
  }

  &__meta {
    column-gap: 12px;
    row-gap: 4px;
  }

  &__docs {
    appearance: none;
    margin: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: rgba(var(--v-theme-on-surface), 0.48);
    cursor: pointer;
    text-decoration: underline;
    text-decoration-color: rgba(var(--v-theme-on-surface), 0.22);
    text-underline-offset: 2px;
    font: inherit;

    &:hover,
    &:focus-visible {
      color: rgba(var(--v-theme-on-surface), 0.72);
      text-decoration-color: rgba(var(--v-theme-on-surface), 0.4);
    }

    &:focus-visible {
      outline: 2px solid rgba(var(--v-theme-primary), 0.35);
      outline-offset: 2px;
      border-radius: 4px;
    }
  }

  @media (max-width: 600px) {
    &__layout {
      flex-direction: column;
      align-items: stretch;
    }
  }
}
</style>
