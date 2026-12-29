<template>
  <v-container
    class="markers-layout-container"
    :class="{
      'markers-page--has-selection': clipStudioMode && selectedOrder.length > 0,
      'markers-page--clip-studio': clipStudioMode,
    }"
  >
    <PageControlDeck
      class="markers-control-deck"
      icon="tooltip-outline"
      :title="t('navigation.markers')"
      controls-class="markers-control-deck__controls"
      :panel-open="showFiltersPanel || clipStudioMode"
      @close-panels="showFiltersPanel = false"
    >
      <template v-if="!marksStore.isLoading && marksStore.totalFiltered > 0" #badges>
        <span class="items-page-header__meta">
          <template v-if="marksStore.totalFiltered !== marksStore.total">
            {{ t('enrollment_quality.filter_result', {shown: marksStore.totalFiltered, total: marksStore.total}) }}
          </template>
          <template v-else>
            {{ marksStore.totalFiltered }}
          </template>
        </span>
      </template>

      <template #controls="{inAppBar, labels, togglePanel, panelActive}">
        <PillSlider
          v-if="!smAndDown && !inAppBar"
          :model-value="itemsStore.size"
          :min="1"
          :max="6"
          :step="0.01"
          :aria-label="t('settings_labels.appearance.item_size')"
          v-tooltip:top="t('settings_labels.appearance.item_size')"
          class="markers-control-deck__size-slider"
          @update:model-value="onSizeChange"
        />

        <DeckSortPicker
          :compact="inAppBar"
          :labeled="labels"
          :model-value="marksStore.sortBy"
          :items="markSortOptions"
          :direction="marksStore.sortDir === 'desc' ? 'desc' : 'asc'"
          :disabled="marksStore.isLoading"
          @update:model-value="onSortChange"
          @toggle-direction="toggleSortDir"
        />

        <AppBarButton
          v-if="labels"
          :action="() => onStudioToggle(togglePanel)"
          :text="t('markers.clip_studio_mode')"
          icon="movie-open-outline"
          :active="panelActive(clipStudioMode)"
        />
        <v-btn
          v-else
          color="primary"
          :variant="panelActive(clipStudioMode) ? 'flat' : 'tonal'"
          size="small"
          :icon="smAndDown || inAppBar"
          :rounded="smAndDown || inAppBar ? undefined : 'xl'"
          class="markers-control-deck__studio-toggle"
          v-tooltip:top="clipStudioMode ? t('markers.clip_studio_mode_on') : t('markers.clip_studio_mode')"
          :aria-label="t('markers.clip_studio_mode')"
          @click="onStudioToggle(togglePanel)"
        >
          <v-icon size="18" :start="!smAndDown && !inAppBar">mdi-movie-open-outline</v-icon>
          <span v-if="!smAndDown && !inAppBar">{{ t('markers.clip_studio_mode') }}</span>
        </v-btn>

        <AppBarButton
          v-if="labels"
          :action="() => { showFiltersPanel = togglePanel(showFiltersPanel) }"
          :text="t('appbar.buttons.filter')"
          icon="filter-outline"
          :badge="activeFiltersCount"
          :active="panelActive(showFiltersPanel)"
        />
        <v-btn
          v-else
          :aria-label="activeFiltersCount ? `${t('appbar.buttons.filter')} (${activeFiltersCount})` : t('appbar.buttons.filter')"
          @click="showFiltersPanel = togglePanel(showFiltersPanel)"
          v-tooltip:top="t('appbar.buttons.filter')"
          color="primary"
          :variant="panelActive(showFiltersPanel) ? 'flat' : 'tonal'"
          size="small"
          icon
        >
          <v-badge
            v-if="activeFiltersCount > 0"
            :content="activeFiltersCount"
            :dot="inAppBar"
            :location="inAppBar ? 'bottom end' : 'top end'"
            :offset-x="inAppBar ? -4 : 0"
            :offset-y="inAppBar ? -4 : 0"
            color="secondary"
            :floating="!inAppBar"
          >
            <v-icon size="18">mdi-filter-outline</v-icon>
          </v-badge>
          <v-icon
            v-else
            size="18"
          >
            mdi-filter-outline
          </v-icon>
        </v-btn>
      </template>


      <v-expand-transition>
        <div
          v-if="clipStudioMode"
          class="items-control-deck__section markers-control-deck__studio"
        >
          <div
            v-if="!smAndDown"
            class="markers-control-deck__studio-hint text-caption text-medium-emphasis"
          >
            {{ t('markers.clip_studio_subtitle') }}
            · {{ t('markers.select_ranged_hint') }}
            <span class="ml-1">{{ t('markers.select_range_hint') }}</span>
          </div>
          <div class="markers-control-deck__studio-row d-flex align-center flex-wrap ga-2">
            <v-btn
              :variant="clipSort === 'selection' ? 'flat' : 'tonal'"
              color="primary"
              size="small"
              :icon="smAndDown"
              :rounded="smAndDown ? undefined : 'xl'"
              class="markers-control-deck__studio-action"
              v-tooltip:top="t('tags.play_clips_in_order')"
              :aria-label="t('tags.play_clips_in_order')"
              @click="setReelOrderMode"
            >
              <v-icon size="18" :start="!smAndDown">mdi-sort-clock-ascending-outline</v-icon>
              <span v-if="!smAndDown">{{ t('tags.play_clips_in_order') }}</span>
            </v-btn>
            <v-btn
              :variant="clipSort === 'shuffle' ? 'flat' : 'tonal'"
              color="primary"
              size="small"
              :icon="smAndDown"
              :rounded="smAndDown ? undefined : 'xl'"
              class="markers-control-deck__studio-action"
              v-tooltip:top="t('tags.play_clips_shuffle')"
              :aria-label="t('tags.play_clips_shuffle')"
              @click="shuffleReelOrder"
            >
              <v-icon size="18" :start="!smAndDown">mdi-shuffle-variant</v-icon>
              <span v-if="!smAndDown">{{ t('tags.play_clips_shuffle') }}</span>
            </v-btn>
            <v-spacer/>
            <v-btn
              color="secondary"
              variant="tonal"
              size="small"
              :icon="smAndDown"
              :rounded="smAndDown ? undefined : 'xl'"
              class="markers-control-deck__select-all"
              :disabled="!rangedIdsOnPage.length"
              v-tooltip:top="t('markers.select_all_clips', {count: rangedIdsOnPage.length})"
              :aria-label="t('markers.select_all_clips', {count: rangedIdsOnPage.length})"
              @click="selectAllRangedOnPage"
            >
              <v-icon size="18" :start="!smAndDown">mdi-checkbox-multiple-marked-outline</v-icon>
              <span v-if="!smAndDown" class="markers-control-deck__select-all-label">
                {{ t('markers.select_all_clips', {count: rangedIdsOnPage.length}) }}
              </span>
            </v-btn>
          </div>
        </div>
      </v-expand-transition>

      <div
        v-if="showFiltersPanel"
        class="items-control-deck__section markers-control-deck__filters"
      >
        <v-text-field
          v-model="searchInput"
          :placeholder="t('markers.search_placeholder')"
          :aria-label="t('markers.search_placeholder')"
          prepend-inner-icon="mdi-magnify"
          variant="outlined"
          density="compact"
          color="primary"
          bg-color="surface"
          rounded="lg"
          clearable
          hide-details
          single-line
          class="markers-control-deck__search"
          @click:clear="applySearch('')"
          @keydown.enter="applySearch(searchInput)"
          @blur="applySearch(searchInput)"
        />
        <v-chip
          size="small"
          :color="marksStore.clipsOnly || clipStudioMode ? 'primary' : undefined"
          :variant="marksStore.clipsOnly || clipStudioMode ? 'flat' : 'tonal'"
          :prepend-icon="clipStudioMode ? 'mdi-lock' : 'mdi-movie-open-play-outline'"
          :class="{'markers-control-deck__clips-locked': clipStudioMode}"
          v-tooltip:top="clipStudioMode ? t('markers.clips_only_locked') : undefined"
          @click="toggleClipsOnly"
        >
          {{ t('markers.clips_only') }}
        </v-chip>
        <v-chip-group
          :model-value="marksStore.selectedTypes"
          @update:model-value="onTypesChange"
          color="primary"
          class="markers-control-deck__filter-chips"
          multiple
        >
          <v-chip value="favorite" size="small">
            <v-icon icon="mdi-heart" size="small" start/>
            {{ t('meta.default_names.favorite') }}
          </v-chip>
          <v-chip value="bookmark" size="small">
            <v-icon icon="mdi-bookmark" size="small" start/>
            {{ t('meta.default_names.bookmark') }}
          </v-chip>
          <v-chip value="chapter" size="small">
            <v-icon icon="mdi-movie-open-outline" size="small" start/>
            {{ t('player.auto_chapters') }}
          </v-chip>
          <v-chip
            v-for="meta in marksStore.filterMetas"
            :key="meta.id"
            :value="String(meta.id)"
            size="small"
            :prepend-icon="`mdi-${String(meta.icon || 'tag')}`"
            :text="String(meta.name ?? '')"
          />
        </v-chip-group>
      </div>
    </PageControlDeck>

    <Teleport to="body">
      <div v-if="marqueeActive" class="card-marquee" :style="boxStyle" aria-hidden="true"/>
    </Teleport>
    <DialogBulkMarks
      v-if="dialogsStore.bulkMarkIds.length"
      :ids="dialogsStore.bulkMarkIds"
      @close="dialogsStore.bulkMarkIds = []"
      @saved="onBulkSaved"
    />

    <Loading v-if="marksStore.isLoading"/>

    <div
      v-else-if="marksStore.marksOnPage.length"
      ref="gridRef"
      class="markers-grid items-page-grid"
      :style="gridStyle"
    >
      <div
        v-for="mark in marksStore.marksOnPage"
        :key="mark.id"
        class="markers-grid__cell"
        :data-item-id="mark.id"
        @click.capture="onModifiedClick($event, Number(mark.id))"
      >
        <ItemMarker
          :mark="mark"
          :selectable="itemsStore.isSelect || clipStudioMode"
          :require-range="!itemsStore.isSelect"
          :selected="isMarkSelected(Number(mark.id))"
          @update:selected="(selected, meta) => onMarkCardSelect(Number(mark.id), selected, meta)"
        />
      </div>
    </div>

    <div
      v-if="marksStore.isLoaded && marksStore.total === 0"
      class="layout-img"
    >
      <v-img
        src="/images/no-data.svg"
        max-height="40vh"
        class="my-4"
        contain
      />
      <div class="text-h6 mb-1">{{ t('markers.no_markers_title') }}</div>
      <div class="text--secondary mb-4">{{ t('markers.no_markers_hint') }}</div>
      <div class="d-flex justify-center">
        <v-btn
          color="success"
          variant="flat"
          rounded="xl"
          size="large"
          @click="openLibrary"
        >
          <v-icon start>mdi-folder-play-outline</v-icon>
          {{ t('markers.open_library') }}
        </v-btn>
      </div>
    </div>

    <div
      v-else-if="marksStore.isLoaded && marksStore.totalFiltered === 0"
      class="layout-img"
    >
      <v-img
        src="/images/filters/filters-no-results-marks.svg"
        max-height="40vh"
        class="my-4"
        contain
      />
      <div class="text--secondary mb-4">{{ t('markers.no_results') }}</div>
      <div class="d-flex justify-center">
        <v-btn
          color="primary"
          variant="flat"
          rounded="xl"
          @click="clearMarkerFilters"
        >
          <v-icon start>mdi-filter-off</v-icon>
          {{ t('markers.clear_filters') }}
        </v-btn>
      </div>
    </div>

    <div
      v-if="marksStore.marksOnPage.length && !marksStore.hasMore && marksStore.totalFiltered > 0 && mainScrollOverflowing"
      class="scroll-top-after-items d-flex justify-center my-8"
    >
      <v-btn
        @click="scrollTop"
        color="primary"
        rounded
        variant="outlined"
      >
        <v-icon start>mdi-format-vertical-align-top</v-icon>
        {{ t('items.scroll_to_top') }}
      </v-btn>
    </div>

    <div
      v-if="marksStore.marksOnPage.length && marksStore.hasMore && (marksStore.isLoadingMore || showInfiniteLoader)"
      class="infinite-loader-full-height"
    >
      <Loading v-intersect="infiniteScrolling"/>
    </div>

    <Transition name="markers-selection">
      <div
        v-if="clipStudioMode && selectedOrder.length"
        class="markers-reel-tray"
      >
        <div class="markers-reel-tray__inner">
          <div class="markers-reel-tray__header d-flex align-center justify-space-between ga-2 flex-wrap">
            <div class="text-body-2">
              <strong>{{ t('markers.reel_title') }}</strong>
              <span class="text-medium-emphasis ml-2">
                {{ t('markers.selected_count', {count: selectedOrder.length}) }}
                <template v-if="selectedRangedIds.length !== selectedOrder.length">
                  · {{ t('markers.clips_in_selection', {count: selectedRangedIds.length}) }}
                </template>
                <template v-if="selectedClipsDurationLabel">
                  · {{ selectedClipsDurationLabel }}
                </template>
              </span>
            </div>
            <div class="d-flex align-center ga-2 flex-wrap">
              <v-btn
                color="primary"
                variant="flat"
                rounded="xl"
                size="small"
                :disabled="!selectedRangedIds.length || playingClips || exportingClips"
                :loading="playingClips"
                @click="playSelectedClips"
              >
                <v-icon start>mdi-playlist-play</v-icon>
                {{ t('markers.play_selected_clips', {count: selectedRangedIds.length}) }}
              </v-btn>
              <v-menu>
                <template #activator="{ props: menuProps }">
                  <v-btn
                    v-bind="menuProps"
                    color="secondary"
                    variant="tonal"
                    rounded="xl"
                    size="small"
                    :disabled="!selectedRangedIds.length || playingClips || exportingClips"
                    :loading="exportingClips"
                  >
                    <v-icon start>mdi-export</v-icon>
                    {{ t('markers.export_selected_clips', {count: selectedRangedIds.length}) }}
                    <v-icon end>mdi-menu-down</v-icon>
                  </v-btn>
                </template>
                <v-list
                  density="compact"
                  class="markers-reel-tray__export-menu"
                >
                  <v-list-item
                    :title="t('markers.export_mode_concat')"
                    prepend-icon="mdi-filmstrip"
                    @click="exportSelectedClips('concat')"
                  />
                  <v-list-item
                    :title="t('markers.export_mode_folder')"
                    prepend-icon="mdi-folder-multiple-outline"
                    @click="exportSelectedClips('folder')"
                  />
                </v-list>
              </v-menu>
              <v-btn
                color="error"
                variant="tonal"
                rounded="xl"
                size="small"
                :disabled="!selectedOrder.length || deletingSelected"
                :loading="deletingSelected"
                @click="deleteConfirmOpen = true"
              >
                <v-icon start>mdi-delete-outline</v-icon>
                {{ t('markers.delete_selected', {count: selectedOrder.length}) }}
              </v-btn>
              <v-btn
                variant="text"
                rounded="xl"
                size="small"
                @click="clearSelection"
              >
                <v-icon start>mdi-close</v-icon>
                {{ t('markers.clear_selection') }}
              </v-btn>
            </div>
          </div>

          <draggable
            v-model="reelMarks"
            item-key="id"
            class="markers-reel-tray__list"
            :animation="180"
            ghost-class="markers-reel-tray__ghost"
            @end="onReelReorder"
          >
            <template #item="{ element, index }">
              <div class="markers-reel-tray__card">
                <div class="markers-reel-tray__thumb">
                  <v-img
                    :src="reelThumbUrl(element)"
                    :aspect-ratio="16 / 9"
                    cover
                  >
                    <template #error>
                      <v-img
                        src="/images/unavailable.png"
                        :aspect-ratio="16 / 9"
                        cover
                      />
                    </template>
                  </v-img>
                  <span class="markers-reel-tray__index">{{ index + 1 }}</span>
                  <span v-if="reelClipDuration(element)" class="markers-reel-tray__dur">
                    {{ reelClipDuration(element) }}
                  </span>
                </div>
                <div class="markers-reel-tray__name text-caption text-truncate">
                  {{ element.media?.name || element.media?.basename || `#${element.id}` }}
                </div>
              </div>
            </template>
          </draggable>
          <div class="text-caption text-medium-emphasis mt-1">
            {{ t('markers.reel_reorder_hint') }}
          </div>
        </div>
      </div>
    </Transition>

    <DialogConfirm
      :dialog="deleteConfirmOpen"
      variant="delete"
      :text="t('markers.delete_selected_confirm', {count: selectedOrder.length})"
      :permanent-text="t('media.delete_permanently_confirm')"
      :confirm-text="t('common.delete_count', {count: selectedOrder.length})"
      :check-box-text="t('actions.delete_permanently')"
      :check-box="deletePermanently"
      @update:check-box="deletePermanently = $event"
      @close="deleteConfirmOpen = false; deletePermanently = false"
      @confirm="confirmDeleteSelected"
    />
  </v-container>
</template>

<script setup lang="ts">
import {ref, computed, watch, onMounted, onBeforeUnmount, nextTick} from 'vue'
import {useI18n} from 'vue-i18n'
import {useRouter} from 'vue-router'
import {useDisplay} from 'vuetify'
import AppBarButton from '@/components/app/appbar/AppBarButton.vue'
import draggable from 'vuedraggable'
import {useMarksStore} from '@/stores/marks'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {usePlayerStore} from '@/stores/player'
import {getDefaultMediaTypeId} from '@/utils/mediaType'
import {MARK_SORT_PARAMS} from '@/utils/markSort'
import {scrollMainTo} from '@/utils/mainScroll'
import useMarkImageGenerator from '@/composable/GeneratingThumbsForMarks'
import PageControlDeck from '@/components/elements/PageControlDeck.vue'
import {useResponsiveGridLayout} from '@/composable/useResponsiveGridLayout'
import {useMainScrollOverflow} from '@/composable/useMainScrollOverflow'
import {useDialogsStore} from '@/stores/dialogs'
import {useCardMarqueeSelection} from '@/composable/useCardMarqueeSelection'
import DialogBulkMarks from '@/components/dialogs/DialogBulkMarks.vue'
import ItemMarker from '@/components/items/ItemMarker.vue'
import PillSlider from '@/components/ui/PillSlider.vue'
import Loading from '@/components/elements/Loading.vue'
import DeckSortPicker from '@/components/elements/DeckSortPicker.vue'
import {pickerOption} from '@/utils/pagePickerField'
import DialogConfirm from '@/components/dialogs/DialogConfirm.vue'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import {runBulkDeleteJob} from '@/services/bulkDeleteJob'
import {runMarkClipsExport} from '@/services/exportMarkClipsUi'
import {loadMarkIdClipsForPlayback} from '@/services/tagClipsPlayback'
import {getReadableDuration} from '@/services/formatUtils'
import {getErrorResponseData} from '@/types/vue'
import {loadMarkImageDisplayUrl} from '@/utils/markThumb'
import {useEventBus} from '@/utils/eventBus'
import type {MarkItem} from '@/types/stores'

const {t} = useI18n()
const router = useRouter()
const {smAndDown} = useDisplay()
const marksStore = useMarksStore()
const appStore = useAppStore()
const dialogsStore = useDialogsStore()
const itemsStore = useItemsStore()
const playerStore = usePlayerStore()
const eventBus = useEventBus()

useMarkImageGenerator()

const gridRef = ref<HTMLElement | null>(null)
const gridOptions = computed(() => ({size: Number(itemsStore.size) || 3, gapSize: 'auto'}))
const {gridStyle} = useResponsiveGridLayout(gridRef, gridOptions)

function onSizeChange(value: number) {
  itemsStore.updateState({key: 'size', value})
}

function syncMarkersItemsStore() {
  itemsStore.type = 'mark'
  itemsStore.entities = marksStore.marksOnPage as typeof itemsStore.entities
  itemsStore.itemsOnPage = marksStore.marksOnPage as typeof itemsStore.itemsOnPage
  itemsStore.totalFiltered = marksStore.totalFiltered
}

watch(
  () => [marksStore.marksOnPage, marksStore.totalFiltered] as const,
  () => {
    if (itemsStore.type === 'mark') syncMarkersItemsStore()
  },
  {deep: true},
)

const searchInput = ref(marksStore.search || '')
const showInfiniteLoader = ref(false)
const markersPageStorageKey = 'mediachips:markers-page-state'

type MarkersPageState = {
  showFiltersPanel?: boolean
}

function readMarkersPageState(): MarkersPageState {
  if (typeof window === 'undefined') return {}
  try {
    const raw = window.localStorage.getItem(markersPageStorageKey)
    if (!raw) return {}
    const value = JSON.parse(raw) as MarkersPageState
    return value && typeof value === 'object' ? value : {}
  } catch {
    return {}
  }
}

function writeMarkersPageState(patch: Partial<MarkersPageState>) {
  if (typeof window === 'undefined') return
  try {
    const current = readMarkersPageState()
    window.localStorage.setItem(markersPageStorageKey, JSON.stringify({...current, ...patch}))
  } catch {
    // Storage can be unavailable in restricted browser contexts.
  }
}

const showFiltersPanel = ref(readMarkersPageState().showFiltersPanel === true)

const activeFiltersCount = computed(() => {
  let count = 0
  if (marksStore.search.trim()) count += 1
  if (marksStore.clipsOnly) count += 1
  const defaults = marksStore.getDefaultTypes(marksStore.filterMetas)
  const selected = new Set(marksStore.selectedTypes.map(String))
  const isDefaultSelection = defaults.length > 0
    && defaults.length === selected.size
    && defaults.every((type) => selected.has(String(type)))
  if (defaults.length > 0 && !isDefaultSelection) count += 1
  return count
})


const {mainScrollOverflowing} = useMainScrollOverflow({
  watchSources: [
    () => marksStore.marksOnPage.length,
    () => marksStore.hasMore,
    () => marksStore.totalFiltered,
  ],
})

/** Selection order (first selected = first in reel). */
const selectedOrder = ref<number[]>([])
const selectedMarkCache = ref(new Map<number, MarkItem>())
const reelThumbUrls = ref(new Map<number, string>())
const lastSelectedId = ref<number | null>(null)
/** Clip Studio selection / reel mode (checkboxes + locked clips-only). */
const clipStudioMode = ref(false)
const {active: marqueeActive, boxStyle} = useCardMarqueeSelection({
  root: gridRef,
  enabled: computed(() => Boolean(gridRef.value) && !clipStudioMode.value),
})

function onModifiedClick(event: MouseEvent, id: number) {
  if (clipStudioMode.value || !(event.ctrlKey || event.metaKey || event.shiftKey)) return
  event.stopPropagation()
  event.preventDefault()
  itemsStore.toggleSelect(event, {id})
}

async function onBulkSaved() {
  dialogsStore.bulkMarkIds = []
  itemsStore.clearSelection()
  await marksStore.loadFilterMetas()
  await onMarkersReload()
}

/** Visual mode for reel controls; play/export always follow tray (`selection`) order. */
const clipSort = ref<'selection' | 'shuffle'>('selection')
const playingClips = ref(false)
const exportingClips = ref(false)
const deletingSelected = ref(false)
const deleteConfirmOpen = ref(false)
const deletePermanently = ref(false)

const selectedIdSet = computed(() => new Set(selectedOrder.value))

const rangedIdsOnPage = computed(() =>
  marksStore.marksOnPage
    .filter((mark) => typeof mark.end === 'number')
    .map((mark) => Number(mark.id))
    .filter((id) => Number.isFinite(id) && id > 0),
)

const rangedIdSetOnPage = computed(() => new Set(rangedIdsOnPage.value))

const selectedRangedIds = computed(() =>
  selectedOrder.value.filter((id) => {
    const cached = selectedMarkCache.value.get(id)
    if (cached && typeof cached.end === 'number') return true
    return rangedIdSetOnPage.value.has(id)
  }),
)

const reelMarks = computed({
  get: () => selectedRangedIds.value
    .map((id) => selectedMarkCache.value.get(id))
    .filter((mark): mark is MarkItem => Boolean(mark)),
  set: (next: MarkItem[]) => {
    const rangedSet = new Set(selectedRangedIds.value)
    const reorderedRanged = next.map((mark) => Number(mark.id)).filter((id) => rangedSet.has(id))
    const nonRanged = selectedOrder.value.filter((id) => !rangedSet.has(id))
    selectedOrder.value = [...reorderedRanged, ...nonRanged]
  },
})

const selectedClipsDurationSec = computed(() => {
  let total = 0
  for (const id of selectedRangedIds.value) {
    const mark = selectedMarkCache.value.get(id)
    if (!mark || typeof mark.end !== 'number') continue
    const start = Number(mark.time) || 0
    total += Math.max(0, mark.end - start)
  }
  return total
})

const selectedClipsDurationLabel = computed(() => {
  if (selectedClipsDurationSec.value <= 0) return ''
  return getReadableDuration(selectedClipsDurationSec.value)
})

function cacheMark(id: number) {
  const mark = marksStore.marksOnPage.find((item) => Number(item.id) === id)
  if (mark) {
    const next = new Map(selectedMarkCache.value)
    next.set(id, mark)
    selectedMarkCache.value = next
    void ensureReelThumb(mark)
  }
}

async function ensureReelThumb(mark: MarkItem) {
  const markId = Number(mark.id)
  if (!Number.isFinite(markId) || markId <= 0) return
  if (reelThumbUrls.value.has(markId)) return
  try {
    const media = mark.media as {id?: number} | undefined
    const url = await loadMarkImageDisplayUrl({
      markId,
      mediaPath: appStore.mediaPath,
      mediaId: media?.id || Number(mark.mediaId) || undefined,
    })
    if (!selectedIdSet.value.has(markId)) return
    const next = new Map(reelThumbUrls.value)
    next.set(markId, url)
    reelThumbUrls.value = next
  } catch {
    if (!selectedIdSet.value.has(markId)) return
    const next = new Map(reelThumbUrls.value)
    next.set(markId, '/images/unavailable.png')
    reelThumbUrls.value = next
  }
}

function addToSelection(id: number) {
  if (selectedIdSet.value.has(id)) return
  selectedOrder.value = [...selectedOrder.value, id]
  cacheMark(id)
}

function removeFromSelection(id: number) {
  selectedOrder.value = selectedOrder.value.filter((item) => item !== id)
  const next = new Map(selectedMarkCache.value)
  next.delete(id)
  selectedMarkCache.value = next
  const thumbs = new Map(reelThumbUrls.value)
  thumbs.delete(id)
  reelThumbUrls.value = thumbs
}

function toggleSelected(
  id: number,
  selected: boolean,
  meta?: {shiftKey?: boolean},
) {
  if (!clipStudioMode.value) return
  if (!Number.isFinite(id) || id <= 0) return

  if (meta?.shiftKey && lastSelectedId.value != null) {
    const ids = rangedIdsOnPage.value
    const from = ids.indexOf(lastSelectedId.value)
    const to = ids.indexOf(id)
    if (from >= 0 && to >= 0) {
      const [start, end] = from < to ? [from, to] : [to, from]
      for (let i = start; i <= end; i += 1) addToSelection(ids[i]!)
      lastSelectedId.value = id
      return
    }
  }

  if (selected) addToSelection(id)
  else removeFromSelection(id)
  lastSelectedId.value = id
}

function isMarkSelected(id: number) {
  if (itemsStore.isSelect) return itemsStore.selectedIds.has(id)
  return clipStudioMode.value && selectedIdSet.value.has(id)
}

function onMarkCardSelect(
  id: number,
  selected: boolean,
  meta?: {shiftKey?: boolean},
) {
  if (itemsStore.isSelect) {
    itemsStore.toggleSelect(
      meta?.shiftKey ? ({shiftKey: true} as MouseEvent) : null,
      {id},
    )
    return
  }
  toggleSelected(id, selected, meta)
}

function selectAllRangedOnPage() {
  if (!clipStudioMode.value) return
  for (const id of rangedIdsOnPage.value) addToSelection(id)
  lastSelectedId.value = rangedIdsOnPage.value[rangedIdsOnPage.value.length - 1] ?? null
}

function clearSelection() {
  selectedOrder.value = []
  selectedMarkCache.value = new Map()
  reelThumbUrls.value = new Map()
  lastSelectedId.value = null
}

/** From the app bar a studio left on out of sight is shown first, not switched off. */
function onStudioToggle(togglePanel: (open: boolean) => boolean) {
  if (togglePanel(clipStudioMode.value) !== clipStudioMode.value) void toggleClipStudioMode()
}

async function toggleClipStudioMode() {
  if (clipStudioMode.value) {
    clipStudioMode.value = false
    clearSelection()
    deleteConfirmOpen.value = false
    return
  }
  clipStudioMode.value = true
  if (!marksStore.clipsOnly) {
    await marksStore.setClipsOnly(true)
  }
}

async function confirmDeleteSelected() {
  const ids = [...selectedOrder.value]
  if (!ids.length || deletingSelected.value) return
  const permanent = deletePermanently.value
  deletingSelected.value = true
  deleteConfirmOpen.value = false
  deletePermanently.value = false
  try {
    await runBulkDeleteJob({
      ids,
      permanent,
      start: () => typedApi.startEntityDeleteJob('Mark', {ids, permanent}),
      onSettled: async ({failedIds, remainingIds}) => {
        const left = new Set([...failedIds, ...remainingIds])
        if (left.size) selectedOrder.value = selectedOrder.value.filter(id => left.has(id))
        else clearSelection()
        await marksStore.reloadMarks()
      },
    })
  } finally {
    deletingSelected.value = false
  }
}

function onReelReorder() {
  // v-model setter on reelMarks already rewrites selectedOrder.
}

function reelThumbUrl(mark: MarkItem): string {
  const markId = Number(mark.id)
  return reelThumbUrls.value.get(markId) || '/images/unavailable.png'
}

function reelClipDuration(mark: MarkItem): string {
  if (typeof mark.end !== 'number') return ''
  const start = Number(mark.time) || 0
  const length = Math.max(0, mark.end - start)
  return length > 0 ? getReadableDuration(length) : ''
}

function onSelectionKeydown(event: KeyboardEvent) {
  if (dialogsStore.bulkMarkIds.length || event.key !== 'Escape') return
  const target = event.target as HTMLElement | null
  if (target?.closest?.('input, textarea, [contenteditable="true"]')) return
  if (itemsStore.isSelect) {
    itemsStore.clearSelection()
    return
  }
  if (selectedOrder.value.length) {
    clearSelection()
    return
  }
  if (clipStudioMode.value) {
    void toggleClipStudioMode()
  }
}

async function onMarkersReload() {
  clearSelection()
  await marksStore.reloadMarks()
  syncMarkersItemsStore()
}

function openLibrary() {
  const id = getDefaultMediaTypeId(appStore.mediaTypes)
  void router.push(id != null ? `/media?mediaTypeId=${id}` : '/media')
}

function clearMarkerFilters() {
  searchInput.value = ''
  marksStore.setSearch('')
  marksStore.setSelectedTypes([])
  if (marksStore.clipsOnly) marksStore.setClipsOnly(false)
  clearSelection()
}

const toggleClipsOnly = () => {
  if (clipStudioMode.value) return
  marksStore.setClipsOnly(!marksStore.clipsOnly)
  clearSelection()
}

const onTypesChange = (types: string[]) => {
  marksStore.setSelectedTypes(types || [])
}

const markSortOptions = computed(() =>
  MARK_SORT_PARAMS.map((param) => pickerOption(param.param, t(param.textKey), param.icon)),
)

const onSortChange = (sortBy: string) => {
  if (marksStore.sortBy === sortBy) {
    toggleSortDir()
    return
  }
  marksStore.setSortBy(sortBy)
}

const toggleSortDir = () => {
  marksStore.setSortDir(marksStore.sortDir === 'asc' ? 'desc' : 'asc')
}

const applySearch = (value: string) => {
  const nextValue = value || ''
  if (nextValue === marksStore.search) return
  marksStore.setSearch(nextValue)
}

const infiniteScrolling = (isIntersecting: boolean) => {
  if (isIntersecting === false) return
  marksStore.loadNextPage()
}

const scrollTop = () => {
  scrollMainTo({top: 0, behavior: 'smooth'})
}

function setReelOrderMode() {
  clipSort.value = 'selection'
}

function shuffleReelOrder() {
  clipSort.value = 'shuffle'
  const ranged = [...selectedRangedIds.value]
  if (ranged.length < 2) return
  for (let i = ranged.length - 1; i > 0; i -= 1) {
    const j = Math.floor(Math.random() * (i + 1))
    const tmp = ranged[i]!
    ranged[i] = ranged[j]!
    ranged[j] = tmp
  }
  const rangedSet = new Set(ranged)
  const nonRanged = selectedOrder.value.filter((id) => !rangedSet.has(id))
  selectedOrder.value = [...ranged, ...nonRanged]
}

const playSelectedClips = async () => {
  if (!clipStudioMode.value || !selectedRangedIds.value.length || playingClips.value) return
  playingClips.value = true
  try {
    const loaded = await loadMarkIdClipsForPlayback(async (body) => {
      const res = await typedApi.getMarkClips(body)
      return {
        items: res.data?.items || [],
        count: Number(res.data?.count ?? 0),
      }
    }, selectedRangedIds.value, 'selection')

    if (loaded.empty || !loaded.first) {
      setNotification({
        type: 'warning',
        title: t('tags.play_clips_empty_title'),
        text: t('tags.play_clips_empty_text'),
      })
      return
    }

    await itemsStore.playVideo({
      video: loaded.first,
      videos: loaded.playlist.length ? loaded.playlist : [loaded.first],
      time: loaded.first.segmentStart,
      trustPath: true,
    })
    if (loaded.playlist.length > 1) {
      playerStore.setPlaylistItems(loaded.playlist)
    }
  } catch (error) {
    setNotification({
      type: 'error',
      title: t('tags.play_clips_empty_title'),
      text: getErrorResponseData<{message?: string}>(error)?.message
        || (error instanceof Error ? error.message : String(error)),
    })
  } finally {
    playingClips.value = false
  }
}

const exportSelectedClips = async (mode: 'concat' | 'folder' = 'concat') => {
  if (!clipStudioMode.value || !selectedRangedIds.value.length || exportingClips.value) return
  exportingClips.value = true
  try {
    await runMarkClipsExport({
      scope: {markIds: selectedRangedIds.value},
      sort: 'selection',
      mode,
      countHint: selectedRangedIds.value.length,
      t: (key, params) => (params == null ? t(key) : t(key, params)),
    })
  } finally {
    exportingClips.value = false
  }
}

watch(showFiltersPanel, (value) => {
  writeMarkersPageState({showFiltersPanel: value})
})

onMounted(async () => {
  searchInput.value = marksStore.search || ''
  syncMarkersItemsStore()
  window.addEventListener('keydown', onSelectionKeydown)
  eventBus.on('markers:reload', onMarkersReload)
  await nextTick()
  await marksStore.loadFilterMetas()
  await marksStore.fetchMarks()
  syncMarkersItemsStore()

  setTimeout(() => {
    showInfiniteLoader.value = true
  }, 500)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onSelectionKeydown)
  dialogsStore.bulkMarkIds = []
  eventBus.off('markers:reload', onMarkersReload)
  if (itemsStore.type === 'mark') {
    itemsStore.clearSelection()
    itemsStore.type = ''
    itemsStore.entities = []
    itemsStore.itemsOnPage = []
    itemsStore.totalFiltered = 0
  }
})
</script>

<style lang="scss" scoped>
.markers-layout-container.v-container {
  padding-top: 16px;
}

.markers-page--has-selection {
  padding-bottom: 220px;
}

.markers-grid {
  display: flex;
  flex-wrap: wrap;
  gap: var(--grid-gap-y, 12px) var(--grid-gap-x, 12px);
  min-width: 0;

  &__cell {
    flex: 0 0 var(--card-width, 250px);
    width: var(--card-width, 250px);
    min-width: 0;
  }
}

/* The deck and its controls row are rendered by PageControlDeck, so they do not carry this
   component's scope id: reach them through :deep from the page root. */
.markers-layout-container {
  /* Match LayoutItems / ToolbarSort deck control metrics exactly. */
  --markers-deck-control-h: 40px;

  :deep(.markers-control-deck__controls) {
    flex: 1 1 auto;
    justify-content: flex-end;
    align-items: center;
    min-width: 0;
    overflow: hidden;
    // Room for the filter badge that sticks out of the button; the negative margin keeps the layout unchanged.
    padding: 10px 10px 0 0;
    margin: -10px -10px 0 0;
  }
}

.markers-control-deck {
  &__size-slider {
    width: 222px;
    flex: 0 0 auto;
  }

  &__field {
    margin-inline: 0 !important;
    flex: 0 0 auto;

    :deep(.v-input) {
      --v-input-control-height: var(--markers-deck-control-h);
      --v-input-padding-top: 0;
    }

    :deep(.v-field) {
      --v-input-control-height: var(--markers-deck-control-h);
      height: var(--markers-deck-control-h) !important;
      min-height: var(--markers-deck-control-h) !important;
      font-size: 0.75rem;
    }

    :deep(.v-field__field) {
      height: var(--markers-deck-control-h);
    }

    :deep(.v-field__input) {
      min-height: var(--markers-deck-control-h) !important;
      max-height: var(--markers-deck-control-h) !important;
      flex-wrap: nowrap !important;
      overflow: hidden;
      padding-top: 0 !important;
      padding-bottom: 0 !important;
      padding-inline: 12px 8px !important;
      align-items: center;
      font-size: 0.75rem !important;
      line-height: 1.2 !important;
    }

    :deep(.v-field__prepend-inner),
    :deep(.v-field__append-inner),
    :deep(.v-field__clearable) {
      padding-top: 0 !important;
      align-self: center;
    }

    :deep(.v-field__append-inner .v-icon),
    :deep(.v-field__prepend-inner .v-icon) {
      font-size: 16px !important;
    }

    :deep(.v-autocomplete__selection),
    :deep(.v-autocomplete__selection-text),
    :deep(.v-select__selection),
    :deep(.v-select__selection-text) {
      margin-inline-end: 0;
      max-width: 100%;
      overflow: hidden;
      white-space: nowrap !important;
      text-overflow: ellipsis;
      font-size: 0.75rem !important;
      line-height: 1.2 !important;
    }

    :deep(.v-input__prepend) {
      margin-inline-end: 4px;
      align-self: center;
      padding-top: 0 !important;
    }

    :deep(.v-input__prepend .v-btn) {
      width: var(--markers-deck-control-h) !important;
      height: var(--markers-deck-control-h) !important;
    }
  }

  &__search {
    --qf-h: 30px;
    width: 200px;
    min-width: 140px;
    max-width: 200px;
    flex: 0 0 auto;
    font-size: 0.8125rem;

    :deep(.v-field) {
      --v-input-control-height: var(--qf-h);
      --v-field-padding-top: 0px;
      --v-field-padding-bottom: 0px;
      --v-field-input-padding-top: 0px;
      --v-field-input-padding-bottom: 0px;
      min-height: var(--qf-h);
      font-size: inherit;
    }

    :deep(.v-field__input) {
      min-height: var(--qf-h);
      padding-top: 0;
      padding-bottom: 0;
      align-items: center;
    }

    :deep(.v-field__prepend-inner),
    :deep(.v-field__clearable) {
      align-items: center;
      padding-top: 0;
    }

    :deep(.v-field__prepend-inner .v-icon) {
      color: rgb(var(--v-theme-primary));
      opacity: 0.9;
    }

    :deep(.v-icon) {
      font-size: 16px;
    }
  }

  &__select-all {
    flex: 0 0 auto;
    font-size: 0.75rem !important;
  }

  &__select-all-label {
    max-width: 160px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  &__filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 16px;
    padding: 8px var(--deck-pad-x, 14px) 10px;
    min-width: 0;
    font-size: 0.8125rem;

    :deep(.v-chip) {
      height: 30px;
      padding-inline: 12px;
      font-size: inherit;
    }

    :deep(.v-chip__prepend) {
      margin-inline-start: 0;
    }

    :deep(.v-chip__prepend > .v-icon),
    :deep(.v-chip__content > .v-icon--start) {
      margin-inline-start: 0;
    }
  }

  &__filter-chips {
    flex: 1 1 auto;
    min-width: 0;
    margin: 0 !important;

    :deep(.v-slide-group__content) {
      flex-wrap: wrap;
      gap: 6px 4px;
    }

    :deep(.v-chip-group) {
      margin: 0;
    }
  }

  &__studio {
    padding: 10px var(--deck-pad-x, 14px) 12px;
  }

  &__studio-hint {
    margin-bottom: 8px;
    line-height: 1.35;
  }

  &__studio-row {
    min-width: 0;
  }

  &__studio-action {
    flex: 0 0 auto;
    font-size: 0.75rem !important;
  }

  &__clips-locked {
    cursor: default;
    opacity: 1 !important;
  }

  &__studio-toggle {
    flex: 0 0 auto;
  }

  @media (max-width: 959px) {
    &__controls {
      flex-wrap: wrap;
      justify-content: flex-end;
    }

    &__search {
      flex: 0 1 140px;
      width: auto;
      max-width: 180px;
    }
  }
}

.markers-reel-tray {
  position: fixed;
  /* Stay inside v-main: drawers set --v-layout-* on the layout root. */
  left: calc(var(--v-layout-left, 0px) + 12px);
  right: calc(var(--v-layout-right, 0px) + 12px);
  bottom: calc(var(--v-layout-bottom, 0px) + 12px + env(safe-area-inset-bottom, 0px));
  z-index: 20;
  display: flex;
  justify-content: center;
  pointer-events: none;

  &__inner {
    pointer-events: auto;
    width: min(1080px, 100%);
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px;
    border-radius: 16px;
    background: rgb(var(--v-theme-surface));
    border: 1px solid rgba(var(--v-border-color), var(--v-border-opacity));
    box-shadow: 0 12px 32px -14px rgba(0, 0, 0, 0.35);
  }

  &__list {
    display: flex;
    gap: 8px;
    overflow-x: auto;
    padding-bottom: 2px;
  }

  &__card {
    flex: 0 0 120px;
    width: 120px;
    cursor: grab;
  }

  &__thumb {
    position: relative;
    border-radius: 10px;
    overflow: hidden;
    background: rgba(var(--v-theme-on-surface), 0.08);
  }

  &__index {
    position: absolute;
    left: 4px;
    top: 4px;
    min-width: 18px;
    padding: 0 4px;
    border-radius: 6px;
    font-size: 11px;
    line-height: 18px;
    text-align: center;
    color: #fff;
    background: rgba(0, 0, 0, 0.65);
  }

  &__dur {
    position: absolute;
    right: 4px;
    bottom: 4px;
    padding: 0 4px;
    border-radius: 6px;
    font-size: 10px;
    line-height: 16px;
    color: #fff;
    background: rgba(0, 0, 0, 0.65);
  }

  &__name {
    margin-top: 4px;
    opacity: 0.85;
  }

  &__ghost {
    opacity: 0.45;
  }

  &__export-menu {
    min-width: 0;
    padding: 4px 0;

    :deep(.v-list-item) {
      min-height: 32px !important;
      padding-inline: 10px !important;
    }

    :deep(.v-list-item__prepend) {
      margin-inline-end: 8px;
    }

    :deep(.v-list-item__prepend > .v-icon),
    :deep(.v-list-item__prepend .v-icon) {
      font-size: 16px !important;
      width: 16px !important;
      height: 16px !important;
    }

    :deep(.v-list-item-title) {
      font-size: 0.8125rem;
      line-height: 1.2;
    }
  }
}

.markers-selection-enter-active,
.markers-selection-leave-active {
  transition: opacity 0.18s ease, transform 0.18s ease;
}

.markers-selection-enter-from,
.markers-selection-leave-to {
  opacity: 0;
  transform: translateY(10px);
}
.card-marquee {
  position: fixed;
  z-index: 18;
  pointer-events: none;
  box-sizing: border-box;
  border: 1px solid rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), 0.14);
  border-radius: 2px;
}
</style>
