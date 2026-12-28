<template>
  <v-dialog
    :model-value="dialogsStore.comicReader.show"
    fullscreen
    :scrim="false"
    transition="fade-transition"
    @update:model-value="(open) => { if (!open) close() }"
  >
    <div ref="rootRef" class="comic-reader" @mousemove="onMouseMove">
      <header v-show="chromeVisible" class="comic-reader__bar comic-reader__bar--top">
        <v-btn :aria-label="t('common.close')" icon="mdi-close" variant="text" @click="close"/>
        <div class="comic-reader__title">
          <div class="text-truncate" :title="title">{{ title }}</div>
          <div v-if="seriesLabel" class="text-caption text-truncate comic-reader__series">{{ seriesLabel }}</div>
        </div>
        <template v-if="comic">
          <v-btn
            v-tooltip:bottom="t('comics.shortcut', {action: t('comics.pages'), key: 'T'})"
            :aria-label="t('comics.pages')"
            :active="stripVisible"
            icon="mdi-view-carousel-outline"
            variant="text"
            @click="stripVisible = !stripVisible"
          />
          <v-menu location="bottom end" :close-on-content-click="false">
            <template #activator="{props: menu}">
              <v-btn v-bind="menu" :aria-label="t('comics.view')" icon="mdi-tune" variant="text"/>
            </template>
            <v-list density="compact" min-width="260" class="comic-reader__menu">
              <v-list-subheader>{{ t('comics.layout') }}</v-list-subheader>
              <v-list-item
                v-for="option in layoutOptions"
                :key="option.value"
                :active="layout === option.value"
                :prepend-icon="option.icon"
                :title="t(option.label)"
                @click="setLayout(option.value)"
              />
              <v-list-item
                v-if="layout === 'double'"
                :active="separateCover"
                :prepend-icon="separateCover ? 'mdi-checkbox-marked' : 'mdi-checkbox-blank-outline'"
                :title="t('comics.separate_cover')"
                @click="separateCover = !separateCover"
              />
              <v-list-subheader>{{ t('comics.fit') }}</v-list-subheader>
              <v-list-item
                v-for="option in fitOptions"
                :key="option.value"
                :active="fit === option.value"
                :disabled="layout === 'vertical'"
                :prepend-icon="option.icon"
                :title="t(option.label)"
                @click="setFit(option.value)"
              />
              <v-divider class="my-1"/>
              <v-list-item
                :disabled="layout === 'vertical'"
                prepend-icon="mdi-swap-horizontal"
                :title="t(direction === 'rtl' ? 'comics.direction_rtl' : 'comics.direction_ltr')"
                @click="toggleDirection"
              />
              <v-list-item
                :prepend-icon="finished ? 'mdi-book-remove-outline' : 'mdi-book-check-outline'"
                :title="t(finished ? 'comics.mark_unread' : 'comics.mark_read')"
                @click="toggleFinished"
              />
            </v-list>
          </v-menu>
          <v-btn
            v-tooltip:bottom="t('comics.shortcut', {action: t('comics.magnifier'), key: 'M'})"
            :aria-label="t('comics.magnifier')"
            :aria-pressed="magnifying"
            :active="magnifying"
            icon="mdi-magnify"
            variant="text"
            @click="magnifying = !magnifying"
          />
          <v-btn :aria-label="t('comics.zoom_out')" icon="mdi-magnify-minus-outline" variant="text" @click="setZoom(zoom / 1.2)"/>
          <button type="button" class="comic-reader__zoom" :title="t('comics.zoom_reset')" @click="setZoom(1)">
            {{ Math.round(zoom * 100) }}%
          </button>
          <v-btn :aria-label="t('comics.zoom_in')" icon="mdi-magnify-plus-outline" variant="text" @click="setZoom(zoom * 1.2)"/>
        </template>
        <v-btn
          v-tooltip:bottom="t('comics.shortcut', {action: t('comics.fullscreen'), key: 'F'})"
          :aria-label="t('comics.fullscreen')"
          :icon="isFullscreen ? 'mdi-fullscreen-exit' : 'mdi-fullscreen'"
          variant="text"
          @click="toggleFullscreen"
        />
      </header>

      <div v-if="error" class="comic-reader__message">
        <v-icon icon="mdi-book-alert-outline" size="64"/>
        <div class="text-body-1">{{ error }}</div>
        <div class="d-flex ga-2 flex-wrap justify-center">
          <v-btn variant="tonal" prepend-icon="mdi-refresh" @click="load">{{ t('comics.retry') }}</v-btn>
          <v-btn v-if="media?.path" variant="tonal" prepend-icon="mdi-open-in-new" @click="openExternally">
            {{ t('comics.open_external') }}
          </v-btn>
        </div>
      </div>

      <div v-else-if="!comic" class="comic-reader__message">
        <v-progress-circular indeterminate size="48"/>
      </div>

      <div
        v-else
        ref="stageRef"
        class="comic-reader__stage"
        :class="{'comic-reader__stage--vertical': layout === 'vertical'}"
        @click="onStageClick"
        @wheel="onWheel"
        @scroll.passive="onScroll"
        @pointerdown="onPointerDown"
        @pointerup="onPointerUp"
        @pointermove="onPointerMove"
        @pointerleave="lens = null"
        @pointercancel="cancelPointer"
      >
        <template v-if="layout === 'vertical'">
          <div
            v-for="page in comic.pageCount"
            :key="page"
            :ref="(el) => setPageElement(page - 1, el as HTMLElement | null)"
            class="comic-reader__strip-page"
            :style="verticalPageStyle(page - 1)"
          >
            <div v-if="failed.has(page - 1)" class="comic-reader__broken">
              {{ t('comics.page_failed', {page}) }}
            </div>
            <img
              v-else
              :src="pageUrl(page - 1)"
              :alt="t('comics.page_of', {page, total: comic.pageCount})"
              loading="lazy"
              decoding="async"
              draggable="false"
              @load="onPageLoad(page - 1, $event)"
              @error="failed.add(page - 1)"
            >
          </div>
        </template>
        <div v-else class="comic-reader__spread" :style="{flexDirection: direction === 'rtl' ? 'row-reverse' : 'row'}">
          <template v-for="(page, index) in spread" :key="page">
            <div v-if="failed.has(page)" class="comic-reader__broken">
              {{ t('comics.page_failed', {page: page + 1}) }}
              <v-btn size="small" variant="tonal" @click.stop="failed.delete(page)">{{ t('comics.retry') }}</v-btn>
            </div>
            <img
              v-else
              :src="pageUrl(page)"
              :alt="t('comics.page_of', {page: page + 1, total: comic.pageCount})"
              :style="spreadSizes[index]
                ? {width: `${spreadSizes[index].width}px`, height: `${spreadSizes[index].height}px`}
                : {visibility: 'hidden', position: 'absolute'}"
              draggable="false"
              @load="onPageLoad(page, $event)"
              @error="failed.add(page)"
            >
          </template>
          <div v-if="spreadLoading" class="comic-reader__loading">
            <v-progress-circular indeterminate size="48"/>
            <div v-if="slow && isUnpacked" class="text-body-2">{{ t('comics.unpacking') }}</div>
          </div>
        </div>
      </div>

      <template v-if="turn">
        <div v-if="turn.preview || turn.closing" class="comic-reader__under" aria-hidden="true">
          <img v-for="face in turn.previewPages" :key="face.src" :src="face.src" :style="face.style" alt="">
        </div>
        <div
          v-if="reveal && reveal.backdrop > 0"
          class="comic-reader__under"
          :style="{opacity: reveal.backdrop}"
          aria-hidden="true"
        />
        <div class="comic-reader__sheets" :style="{opacity: reveal?.leaf}">
          <img
            v-if="turn.still"
            class="comic-reader__still"
            :style="turn.still.style"
            :src="turn.still.src"
            alt=""
          >
          <div
            :key="turn.id"
            class="comic-reader__leaf"
            :class="{'comic-reader__leaf--right': turn.right !== turn.closing, 'comic-reader__leaf--paper': turn.paperBack}"
            :style="turn.style"
            aria-hidden="true"
          >
            <div class="comic-reader__panel" :style="fold.front">
              <img :src="turn.src" alt="">
            </div>
            <div class="comic-reader__layer" :style="{filter: fold.shadow}">
              <div class="comic-reader__panel comic-reader__panel--left" :style="fold.back">
                <img :src="turn.reverse" alt="">
                <div class="comic-reader__shade" :style="fold.shade"/>
              </div>
            </div>
          </div>
        </div>
      </template>
      <div v-if="lens" aria-hidden="true" class="comic-reader__lens" :style="lens"/>

      <div v-if="atEnd" class="comic-reader__message comic-reader__end" @click.self="atEnd = false">
        <v-icon icon="mdi-book-check-outline" size="56"/>
        <div class="text-h6">{{ t('comics.the_end') }}</div>
        <div class="d-flex ga-2 flex-wrap justify-center">
          <v-btn v-if="nextComic" color="primary" prepend-icon="mdi-book-arrow-right-outline" @click="openNext">
            <span class="comic-reader__next">{{ t('comics.read_next', {name: nextComic.name || nextComic.basename || ''}) }}</span>
          </v-btn>
          <v-btn variant="tonal" prepend-icon="mdi-restart" @click="goTo(0)">{{ t('comics.start_over') }}</v-btn>
          <v-btn variant="tonal" prepend-icon="mdi-close" @click="close">{{ t('common.close') }}</v-btn>
        </div>
      </div>

      <footer v-if="comic && !error" v-show="chromeVisible" class="comic-reader__bar comic-reader__bar--bottom">
        <div v-if="stripVisible" ref="stripRef" class="comic-reader__strip" :dir="direction">
          <button
            v-for="page in comic.pageCount"
            :key="page"
            type="button"
            class="comic-reader__thumb"
            :class="{'comic-reader__thumb--active': spread.includes(page - 1)}"
            :aria-label="t('comics.page_of', {page, total: comic.pageCount})"
            :aria-current="spread.includes(page - 1) ? 'page' : undefined"
            @click="goTo(page - 1)"
          >
            <img :src="pageUrl(page - 1, 200)" alt="" loading="lazy" decoding="async" draggable="false">
            <span>{{ page }}</span>
          </button>
        </div>
        <div class="comic-reader__slider">
          <v-slider
            :model-value="currentPage + 1"
            :min="1"
            :max="Math.max(comic.pageCount, 1)"
            :step="1"
            :reverse="direction === 'rtl' && layout !== 'vertical'"
            :aria-label="t('comics.pages')"
            color="primary"
            density="compact"
            hide-details
            thumb-label
            @update:model-value="(page) => goTo(page - 1)"
          />
          <span class="comic-reader__counter">
            <input
              type="number"
              min="1"
              :max="comic.pageCount"
              :value="currentPage + 1"
              :aria-label="t('settings_labels.appearance.page')"
              @focus="($event.target as HTMLInputElement).select()"
              @change="jumpToPage"
              @keydown.enter.prevent="($event.target as HTMLInputElement).blur()"
              @keydown.esc.stop.prevent="cancelJump"
            > / {{ comic.pageCount }}
          </span>
        </div>
      </footer>
    </div>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, shallowReactive, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsStore} from '@/stores/items'
import {comicPageUrl, mediaComicsApi} from '@/services/typedApi/mediaComics'
import {openPath} from '@/services/shellService'
import {notifyRequestError} from '@/services/requestErrorNotice'
import {getApiErrorMessage} from '@/types/vue'
import {isTopOverlay} from '@/composable/useDialogHotkeys'
import {findMediaTypeById, isComicMediaType} from '@/utils/mediaType'
import {applyComicProgress} from '@/utils/openComic'
import {
  buildSpreads, pageFold, pageReveal, clampZoom, clickZone, comicCommand, fitSpread, isWidePage, pageAtOffset, spreadIndexOf,
  type ComicFit, type PageSize,
} from '@/utils/comicReader'
import {comicSeriesLabel, type ComicDetails, type ComicDirection, type ComicLayout} from '@shared/comics'
import type {MediaItem} from '@/types/stores'

const FIT_KEY = 'comicReader.fit'
const SAVE_DELAY_MS = 800

const {t} = useI18n()
const appStore = useAppStore()
const dialogsStore = useDialogsStore()
const itemsStore = useItemsStore()

const rootRef = ref<HTMLElement | null>(null)
const stageRef = ref<HTMLElement | null>(null)
const stripRef = ref<HTMLElement | null>(null)
const media = computed(() => dialogsStore.comicReader.media)

const comic = ref<ComicDetails | null>(null)
const error = ref('')
const currentPage = ref(0)
const finished = ref(false)
const layout = ref<ComicLayout>('single')
const direction = ref<ComicDirection>('ltr')
const separateCover = ref(true)
const magnifying = ref(false)
const lens = ref<Record<string, string> | null>(null)
watch(magnifying, (enabled) => {
  lens.value = null
  if (enabled) chromeVisible.value = true
})
const zoom = ref(1)
const atEnd = ref(false)
const chromeVisible = ref(true)
const stripVisible = ref(false)
const slow = ref(false)
const stage = reactive<PageSize>({width: 0, height: 0})
const sizes = shallowReactive(new Map<number, PageSize>())
const failed = shallowReactive(new Set<number>())

const layoutOptions = [
  {value: 'single', icon: 'mdi-file-outline', label: 'comics.layout_single'},
  {value: 'double', icon: 'mdi-book-open-outline', label: 'comics.layout_double'},
  {value: 'vertical', icon: 'mdi-arrow-down-bold-outline', label: 'comics.layout_vertical'},
] as const
const fitOptions = [
  {value: 'screen', icon: 'mdi-fit-to-page-outline', label: 'comics.fit_screen'},
  {value: 'width', icon: 'mdi-arrow-expand-horizontal', label: 'comics.fit_width'},
  {value: 'original', icon: 'mdi-image-size-select-actual', label: 'comics.fit_original'},
] as const

const savedFit = localStorage.getItem(FIT_KEY)
const fit = ref<ComicFit>(fitOptions.find((option) => option.value === savedFit)?.value ?? 'screen')

const title = computed(() => media.value?.name || media.value?.basename || '')
const seriesLabel = computed(() => comic.value ? comicSeriesLabel(comic.value) : '')
/** RAR and 7z comics are unpacked before their first page appears. */
const isUnpacked = computed(() => ['rar', '7z'].includes(comic.value?.format ?? ''))

const spreads = computed(() => buildSpreads(
  comic.value?.pageCount ?? 0, layout.value, (page) => isWidePage(sizes.get(page)), separateCover.value,
))
const spreadIndex = computed(() => spreadIndexOf(spreads.value, currentPage.value))
const spread = computed(() => spreads.value[spreadIndex.value] ?? [])
const spreadSizes = computed(() => {
  const known = spread.value.map((page) => sizes.get(page))
  return known.every((size): size is PageSize => Boolean(size)) ? fitSpread(known, stage, fit.value, zoom.value) : []
})
const spreadLoading = computed(() => spread.value.some((page) => !sizes.has(page) && !failed.has(page)))

const pageUrl = (page: number, maxEdge?: number) => comic.value ? comicPageUrl(comic.value, page, maxEdge) : ''

const ERROR_KEYS: Record<string, string> = {
  comic_not_found: 'comics.errors.not_found',
  comic_remote: 'comics.errors.remote',
  comic_unsupported: 'comics.errors.unsupported',
  comic_encrypted: 'comics.errors.encrypted',
  comic_too_large: 'comics.errors.too_large',
  comic_empty: 'comics.errors.empty',
  comic_damaged: 'comics.errors.damaged',
}

let loadId = 0
async function load() {
  const target = media.value
  if (!target) return
  const id = ++loadId
  separateCover.value = true
  magnifying.value = false
  comic.value = null
  error.value = ''
  atEnd.value = false
  zoom.value = 1
  chromeVisible.value = true
  sizes.clear()
  failed.clear()
  pageElements.clear()
  try {
    const {data} = await mediaComicsApi.details(target.id)
    if (id !== loadId) return
    direction.value = data.direction
    layout.value = data.layout ?? 'single'
    finished.value = data.finished
    // A finished comic is opened to be read again.
    currentPage.value = data.finished ? 0 : data.currentPage
    comic.value = data
    itemsStore.updateItem({id: target.id, item: {
      pageCount: data.pageCount, series: data.series, seriesNumber: data.number, seriesVolume: data.volume,
    }})
    void itemsStore.countViewNumber(target, 'media')
    await nextTick()
    observeStage()
    if (layout.value === 'vertical') scrollToPage(currentPage.value)
  } catch (reason) {
    if (id !== loadId) return
    const code = (reason as {response?: {data?: {code?: string}}})?.response?.data?.code
    error.value = code && ERROR_KEYS[code] ? t(ERROR_KEYS[code]) : getApiErrorMessage(reason, t('comics.errors.damaged'))
  }
}

// --- Progress ---

let saveTimer: ReturnType<typeof setTimeout> | null = null
let dirty = false

function scheduleSave() {
  dirty = true
  if (saveTimer) clearTimeout(saveTimer)
  saveTimer = setTimeout(() => { void saveProgress() }, SAVE_DELAY_MS)
}

async function saveProgress() {
  if (saveTimer) clearTimeout(saveTimer)
  saveTimer = null
  if (!dirty || !comic.value) return
  dirty = false
  const {mediaId, pageCount} = comic.value
  try {
    const {data} = await mediaComicsApi.saveProgress(mediaId, {page: currentPage.value, finished: finished.value})
    applyComicProgress(data, pageCount)
  } catch (reason) {
    void notifyRequestError(reason)
  }
}

function setPage(page: number) {
  if (!comic.value || page === currentPage.value) return
  currentPage.value = page
  if (spread.value.includes(comic.value.pageCount - 1)) finished.value = true
  scheduleSave()
}

function toggleFinished() {
  finished.value = !finished.value
  if (!finished.value) goTo(0)
  scheduleSave()
}

// --- Moving between pages ---

function cancelJump(event: Event) {
  const input = event.target as HTMLInputElement
  input.value = String(currentPage.value + 1)
  input.blur()
}

function jumpToPage(event: Event) {
  const input = event.target as HTMLInputElement
  if (input.validity.valid && input.value) goTo(input.valueAsNumber - 1)
  input.value = String(currentPage.value + 1)
}

let turnId = 0
type TurnImage = {src: string; style: Record<string, string>}
const turn = ref<{
  id: number; right: boolean; style: Record<string, string>
  width: number; height: number; top: number; grip: number; progress: number; preview: boolean
  src: string; reverse: string; paperBack: boolean; closing: boolean; still?: TurnImage; previewPages: TurnImage[]
} | null>(null)
// Closing a spread plays the same single sheet and backdrop in reverse.
const foldProgress = computed(() => {
  const leaf = turn.value
  return leaf?.closing ? 1 - leaf.progress : leaf?.progress ?? 0
})
const reveal = computed(() => {
  const leaf = turn.value
  return leaf?.paperBack ? pageReveal(foldProgress.value, leaf.previewPages.length === 2) : null
})
const fold = computed(() => {
  const leaf = turn.value
  return pageFold(leaf?.width ?? 0, leaf?.height ?? 0, foldProgress.value, leaf?.grip)
})
let turnFrame = 0
let wheelReset: ReturnType<typeof setTimeout> | undefined
let turnSpeed = 0

function clearTurn() {
  cancelAnimationFrame(turnFrame)
  clearTimeout(wheelReset)
  turn.value = null
  turnSpeed = 0
}

watch([comic, layout, direction, separateCover, zoom, fit], clearTurn)

function finishTurn(commit: boolean) {
  const leaf = turn.value
  if (!leaf) {
    turnSpeed = 0
    return
  }
  cancelAnimationFrame(turnFrame)
  clearTimeout(wheelReset)
  if (commit) leaf.preview = false
  const start = performance.now()
  const from = leaf.progress
  const to = commit ? 1 : 0
  const duration = Math.max(100, (commit ? 440 : 220) * Math.sqrt(Math.abs(to - from)) / (1 + turnSpeed * 0.45))
  turnSpeed = 0
  function step(now: number) {
    if (!leaf || leaf !== turn.value) return
    const t = Math.min(1, Math.max(0, (now - start) / duration))
    leaf.progress = from + (to - from) * (t * t * (3 - 2 * t))
    if (t < 1) turnFrame = requestAnimationFrame(step)
    else clearTurn()
  }
  turnFrame = requestAnimationFrame(step)
}

function pullPage(distance: number, speed: number) {
  const forward = (distance > 0) === (direction.value === 'ltr')
  const adjacent = spreads.value[spreadIndex.value + (forward ? 1 : -1)]
  if (!adjacent || atEnd.value) return clearTurn()
  if (!turn.value?.preview || turn.value.right !== (distance < 0)) {
    clearTurn()
    startTurn(forward)
    if (turn.value) turn.value.preview = true
  }
  turnSpeed = Math.min(4, speed)
  if (turn.value) {
    cancelAnimationFrame(turnFrame)
    turn.value.progress = Math.min(.92, Math.abs(distance) / (turn.value.width * (turn.value.still ? 2 : 1)))
  }
}

function startTurn(forward: boolean) {
  turn.value = null
  if (layout.value === 'vertical' || window.matchMedia?.('(prefers-reduced-motion: reduce)').matches) return
  const right = forward === (direction.value === 'rtl')
  const stage = stageRef.value
  const images = stage?.querySelectorAll<HTMLImageElement>('.comic-reader__spread img')
  if (!stage || !images?.length || spreadLoading.value) return
  const image = images[forward ? images.length - 1 : 0]
  const page = image.getBoundingClientRect()
  const box = stage.getBoundingClientRect()
  if (!page.width || !page.height || page.width > box.width + 1) return
  const adjacent = spreads.value[spreadIndex.value + (forward ? 1 : -1)]
  if (stage.scrollWidth > stage.clientWidth + 1) return
  if (!adjacent || images.length !== spread.value.length) return
  const known = adjacent.map(index => sizes.get(index))
  const dimensions = known.every((size): size is PageSize => Boolean(size))
    ? fitSpread(known, box, fit.value, zoom.value) : []
  // Only a backward turn brings the preceding sheet back over the spread.
  const closing = !forward && images.length === 2 && adjacent.length === 1
  const cover = dimensions[0] ?? page
  const width = closing ? cover.width : page.width
  const height = closing ? cover.height : page.height
  const top = closing ? box.top + Math.max(0, (box.height - height) / 2) : page.top
  const spine = closing
    ? box.left + (box.width + (right ? -width : width)) / 2
    : right ? page.right : page.left
  const src = closing ? pageUrl(adjacent[0]) : image.src
  const other = !closing && images.length === 2 ? images[forward ? 0 : 1] : undefined
  const paperBack = !other || adjacent.length === 1
  const bounds = other?.getBoundingClientRect()
  const previewPages = closing
    ? Array.from(images, img => {
      const rect = img.getBoundingClientRect()
      return {src: img.src, style: {width: `${rect.width}px`, height: `${rect.height}px`}}
    })
    : adjacent.map((index, i) => ({
      src: pageUrl(index),
      style: {
        width: dimensions[i] ? `${dimensions[i].width}px` : `${100 / adjacent.length}%`,
        height: dimensions[i] ? `${dimensions[i].height}px` : '100%',
      },
    }))
  turn.value = {
    width, height, top, grip: 1,
    progress: 0, preview: false,
    id: ++turnId, right, src, closing,
    paperBack, reverse: paperBack ? src : pageUrl(adjacent[forward ? 0 : adjacent.length - 1]),
    previewPages: direction.value === 'rtl' ? previewPages.reverse() : previewPages,
    still: other && bounds ? {
      src: other.src,
      style: {
        left: `${bounds.left - box.left}px`, top: `${bounds.top - box.top}px`,
        width: `${bounds.width}px`, height: `${bounds.height}px`,
      },
    } : undefined,
    style: {
      left: `${spine - box.left}px`, top: `${top - box.top}px`,
      width: `${2 * width}px`, height: `${height}px`,
    },
  }
}

function goTo(page: number, animate = false) {
  if (!comic.value) return
  atEnd.value = false
  lens.value = null
  const target = Math.min(Math.max(page, 0), comic.value.pageCount - 1)
  const forward = target > currentPage.value
  if (!animate) clearTurn()
  else {
    if (!turn.value?.preview || turn.value.right !== (forward === (direction.value === 'rtl'))) startTurn(forward)
    finishTurn(true)
  }
  setPage(target)
  if (layout.value === 'vertical') scrollToPage(target)
  else stageRef.value?.scrollTo({top: 0, left: 0})
}

/** Turning pages means reading: the bars leave the page, unless the thumbnails are in use. */
function hideChrome() {
  if (!stripVisible.value && !magnifying.value) chromeVisible.value = false
}

function next() {
  if (atEnd.value || !comic.value) return
  hideChrome()
  const following = spreads.value[spreadIndex.value + 1]
  if (following) {
    goTo(following[0], true)
    return
  }
  // A one-page comic never changes its page, so it is finished here.
  if (!finished.value) {
    finished.value = true
    scheduleSave()
  }
  atEnd.value = true
}

function previous() {
  if (atEnd.value) {
    atEnd.value = false
    return
  }
  hideChrome()
  const preceding = spreads.value[spreadIndex.value - 1]
  if (preceding) goTo(preceding[0], true)
}

/** The next comic of the list this one was opened from. */
const nextComic = computed((): MediaItem | null => {
  const list = (itemsStore.navigationItems.length ? itemsStore.navigationItems : itemsStore.entities) as MediaItem[]
  const index = list.findIndex((item) => item.id === media.value?.id)
  const candidate = index < 0 ? undefined : list[index + 1]
  if (!candidate) return null
  const type = findMediaTypeById(appStore.mediaTypes, candidate.mediaTypeId ?? media.value?.mediaTypeId)
  return isComicMediaType(type) ? candidate : null
})

async function openNext() {
  const target = nextComic.value
  if (!target) return
  await saveProgress()
  dialogsStore.openComicReader(target)
}

// Neighbours load ahead, so a turned page is already there.
let preloaded: HTMLImageElement[] = []
watch([spreadIndex, comic, layout, spreadLoading], () => {
  if (!comic.value || layout.value === 'vertical' || spreadLoading.value) return
  const near = [1, 2, -1].flatMap((step) => spreads.value[spreadIndex.value + step] ?? [])
  preloaded = near.map((page) => {
    const image = new Image()
    image.onload = () => sizes.set(page, {width: image.naturalWidth, height: image.naturalHeight})
    image.src = pageUrl(page)
    return image
  })
})

let slowTimer: ReturnType<typeof setTimeout> | null = null
watch(spreadLoading, (loading) => {
  if (slowTimer) clearTimeout(slowTimer)
  slow.value = false
  if (loading) slowTimer = setTimeout(() => { slow.value = true }, 1500)
}, {immediate: true})

function onPageLoad(page: number, event: Event) {
  const image = event.target as HTMLImageElement
  sizes.set(page, {width: image.naturalWidth, height: image.naturalHeight})
}

// --- Vertical layout ---

const pageElements = new Map<number, HTMLElement>()
function setPageElement(page: number, element: HTMLElement | null) {
  if (element) pageElements.set(page, element)
  else pageElements.delete(page)
}

function verticalPageStyle(page: number) {
  const size = sizes.get(page)
  return {
    width: `${Math.floor(Math.min(stage.width, 900) * zoom.value)}px`,
    // Reserve room before the image arrives, so pages above do not push the text away.
    aspectRatio: size ? `${size.width} / ${size.height}` : '2 / 3',
  }
}

let scrollFrame = 0
/** Scrolling started by goTo reports pages it passes; the target is already set. */
let ignoreScrollUntil = 0
function scrollToPage(page: number) {
  ignoreScrollUntil = Date.now() + 200
  pageElements.get(page)?.scrollIntoView({block: 'start'})
}

function onScroll() {
  lens.value = null
  if (layout.value !== 'vertical' || scrollFrame || Date.now() < ignoreScrollUntil) return
  scrollFrame = requestAnimationFrame(() => {
    scrollFrame = 0
    const element = stageRef.value
    if (!element || !comic.value) return
    const tops = Array.from({length: comic.value.pageCount}, (_, page) => pageElements.get(page)?.offsetTop ?? 0)
    const bottom = element.scrollTop + element.clientHeight >= element.scrollHeight - 4
    setPage(bottom ? comic.value.pageCount - 1 : pageAtOffset(tops, element.scrollTop + element.clientHeight / 2))
  })
}

// --- View ---

function saveView(view: {direction?: ComicDirection; layout?: ComicLayout}) {
  if (!comic.value) return
  mediaComicsApi.saveView(comic.value.mediaId, view).catch((reason) => { void notifyRequestError(reason) })
}

async function setLayout(value: ComicLayout) {
  if (layout.value === value) return
  lens.value = null
  layout.value = value
  zoom.value = 1
  saveView({layout: value})
  await nextTick()
  if (value === 'vertical') scrollToPage(currentPage.value)
}

function toggleDirection() {
  direction.value = direction.value === 'rtl' ? 'ltr' : 'rtl'
  saveView({direction: direction.value})
}

function setFit(value: ComicFit) {
  fit.value = value
  zoom.value = 1
  localStorage.setItem(FIT_KEY, value)
}

async function setZoom(value: number, pointer?: MouseEvent) {
  lens.value = null
  const element = stageRef.value
  const box = element?.getBoundingClientRect()
  const x = pointer?.clientX ?? (box ? box.left + box.width / 2 : 0)
  const y = pointer?.clientY ?? (box ? box.top + box.height / 2 : 0)
  const image = document.elementFromPoint?.(x, y)
  const before = image?.getBoundingClientRect()
  zoom.value = clampZoom(value)
  if (!element || !(image instanceof HTMLImageElement) || !element.contains(image) || !before?.width || !before.height) return
  await nextTick()
  const after = image.getBoundingClientRect()
  element.scrollLeft += after.left + (x - before.left) * after.width / before.width - x
  element.scrollTop += after.top + (y - before.top) * after.height / before.height - y
}

// --- Mouse, touch and keyboard ---

let swipeStart: {time: number; x: number; y: number; id: number} | null = null
let suppressClick = false

let drag: {x: number; y: number; left: number; top: number; id: number} | null = null

function cancelPointer() {
  if (turn.value?.preview) finishTurn(false)
  drag = null
  swipeStart = null
  lens.value = null
}

function gripPage(y: number, delta = 0) {
  const leaf = turn.value
  if (leaf) leaf.grip = Math.max(-1, Math.min(1, 2 * (y - leaf.top - delta) / leaf.height - 1))
}

function onPointerMove(event: PointerEvent) {
  const element = stageRef.value
  if (!element) return
  const start = swipeStart
  if (start && start.id === event.pointerId && !magnifying.value && layout.value !== 'vertical' &&
    element.scrollWidth <= element.clientWidth + 1) {
    const distance = start.x - event.clientX
    if (Math.abs(distance) > Math.max(5, Math.abs(start.y - event.clientY) * 1.5)) {
      if (!suppressClick) element.setPointerCapture?.(event.pointerId)
      suppressClick = true
      pullPage(distance, Math.abs(distance) / Math.max(16, event.timeStamp - start.time))
      if (event.pointerType === 'mouse') gripPage(start.y, event.clientY - start.y)
    } else if (turn.value?.preview) finishTurn(false)
  }
  if (drag && drag.id === event.pointerId && event.buttons === 1) {
    const dx = event.clientX - drag.x
    const dy = event.clientY - drag.y
    if (!suppressClick && Math.hypot(dx, dy) < 5) return
    if (!suppressClick) element.setPointerCapture(event.pointerId)
    suppressClick = true
    element.scrollLeft = drag.left - dx
    element.scrollTop = drag.top - dy
    return
  }
  if (!magnifying.value) return
  const image = event.target
  if (!(image instanceof HTMLImageElement)) {
    lens.value = null
    return
  }
  const page = image.getBoundingClientRect()
  const box = element.getBoundingClientRect()
  lens.value = {
    left: `${event.clientX - box.left}px`,
    top: `${event.clientY - box.top}px`,
    backgroundImage: `url("${image.src}")`,
    backgroundSize: `${page.width * 2}px ${page.height * 2}px`,
    backgroundPosition: `${110 - (event.clientX - page.left) * 2}px ${110 - (event.clientY - page.top) * 2}px`,
  }
}

function onPointerDown(event: PointerEvent) {
  suppressClick = false
  drag = null
  const element = stageRef.value
  if (event.pointerType === 'mouse' && event.button === 0 && element && !magnifying.value &&
    !(event.target as HTMLElement).closest('button') &&
    (element.scrollWidth > element.clientWidth || element.scrollHeight > element.clientHeight)) {
    drag = {x: event.clientX, y: event.clientY, left: element.scrollLeft, top: element.scrollTop, id: event.pointerId}
  }
  if (magnifying.value) onPointerMove(event)
  const canSwipe = event.pointerType === 'touch' && event.isPrimary ||
    event.pointerType === 'mouse' && event.button === 0 && !drag && !(event.target as HTMLElement).closest('button')
  swipeStart = canSwipe ? {time: event.timeStamp, x: event.clientX, y: event.clientY, id: event.pointerId} : null
}

function onPointerUp(event: PointerEvent) {
  drag = null
  if (magnifying.value) return
  const start = swipeStart
  swipeStart = null
  const element = stageRef.value
  if (!start || start.id !== event.pointerId || !element || layout.value === 'vertical') return
  // A page wider than the window is dragged around, not turned.
  if (element.scrollWidth > element.clientWidth + 1) return
  const dx = event.clientX - start.x
  if (Math.abs(dx) < 50 || Math.abs(dx) < Math.abs(event.clientY - start.y) * 1.5) {
    if (turn.value?.preview) finishTurn(false)
    return
  }
  turnSpeed = Math.min(4, Math.abs(dx) / Math.max(16, event.timeStamp - start.time))
  suppressClick = true
  if ((dx < 0) === (direction.value === 'ltr')) next()
  else previous()
  if (event.pointerType === 'mouse') gripPage(start.y, event.clientY - start.y)
}

function onStageClick(event: MouseEvent) {
  if (suppressClick) {
    suppressClick = false
    return
  }
  if (magnifying.value) {
    chromeVisible.value = true
    return
  }
  const box = stageRef.value!.getBoundingClientRect()
  const zone = layout.value === 'vertical' ? 'chrome' : clickZone((event.clientX - box.left) / box.width, direction.value)
  if (zone === 'next') next()
  else if (zone === 'previous') previous()
  else chromeVisible.value = !chromeVisible.value
  if (zone !== 'chrome' && (event as PointerEvent).pointerType !== 'touch') gripPage(event.clientY)
}

let lastWheelEvent = -Infinity
let lastDelta = 0
let wheelDistance = 0
let wheelAxis: 'x' | 'y' | null = null
let wheelTurned = false
let slowing = 0

function onWheel(event: WheelEvent) {
  if (event.ctrlKey || event.metaKey) {
    event.preventDefault()
    setZoom(zoom.value * (event.deltaY < 0 ? 1.1 : 1 / 1.1), event)
    return
  }
  const element = stageRef.value
  if (!element || layout.value === 'vertical') return
  const unit = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? element.clientWidth : 1
  const dx = event.deltaX * unit
  const dy = event.deltaY * unit
  const horizontal = Math.abs(dx) >= Math.abs(dy)
  const delta = horizontal ? dx : dy
  if (!delta) return
  const elapsed = event.timeStamp - lastWheelEvent
  lastWheelEvent = event.timeStamp
  const magnitude = Math.abs(delta)
  const previousMagnitude = Math.abs(lastDelta)
  // macOS can send momentum events continuously between two swipes.
  // A renewed push after deceleration or a reversal starts a new gesture.
  const reversal = wheelTurned && magnitude >= 5 && (horizontal === (wheelAxis === 'x'))
    && delta * wheelDistance < 0
  const renewed = wheelTurned && slowing >= 2 && magnitude >= Math.max(5, previousMagnitude * 1.6)
  if (elapsed > 160 || (elapsed > 80 && magnitude >= 8) || reversal || renewed) {
    wheelDistance = 0
    wheelAxis = null
    wheelTurned = false
    slowing = 0
  }
  if (magnitude < previousMagnitude) slowing++
  else if (magnitude > previousMagnitude * 1.3 && magnitude >= 5) slowing = 0
  lastDelta = delta
  if (wheelTurned) {
    event.preventDefault()
    return
  }
  const axis = wheelAxis ?? (horizontal ? 'x' : 'y')
  if (axis === 'x') {
    if (element.scrollWidth > element.clientWidth + 1) return
  } else {
    const atEdge = dy > 0
      ? element.scrollTop + element.clientHeight >= element.scrollHeight - 1
      : element.scrollTop <= 0
    if (!atEdge) return
  }
  event.preventDefault()
  if (!wheelAxis && !horizontal && magnitude < 3) return
  wheelAxis = axis
  wheelDistance += axis === 'x' ? dx : dy
  if (axis === 'x') {
    pullPage(wheelDistance, Math.abs(dx) / Math.max(10, Math.min(24, elapsed)))
    clearTimeout(wheelReset)
    wheelReset = setTimeout(() => {
      if (turn.value?.preview) finishTurn(false)
    }, 160)
  }
  if (Math.abs(wheelDistance) < (axis === 'x' ? 60 : 36)) return
  wheelTurned = true
  if (axis === 'y') turnSpeed = Math.min(4, magnitude / 80)
  const forward = axis === 'y' ? wheelDistance > 0 : (wheelDistance > 0) === (direction.value === 'ltr')
  if (forward) next()
  else previous()
}

function onKeyDown(event: KeyboardEvent) {
  const overlay = rootRef.value?.closest('.v-overlay')
  if (!overlay || !isTopOverlay(overlay) || !comic.value || event.defaultPrevented) return
  const target = event.target as HTMLElement | null
  // The slider moves with its own arrows, and Space presses a focused button.
  if (target?.closest('.v-slider, input') || (event.key === ' ' && target?.closest('button'))) return
  const element = stageRef.value
  if (event.code === 'KeyM' && !event.ctrlKey && !event.metaKey && !event.altKey) {
    if (!event.repeat) magnifying.value = !magnifying.value
    return
  }
  const command = comicCommand(event, direction.value)
  if (!command) {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      element?.scrollBy({top: event.key === 'ArrowDown' ? 120 : -120})
    }
    return
  }
  event.preventDefault()
  // Space reads a tall page down to its end before turning it.
  if (event.key === ' ' && element) {
    const step = element.clientHeight * 0.9 * (event.shiftKey ? -1 : 1)
    const room = step > 0 ? element.scrollHeight - element.clientHeight - element.scrollTop : element.scrollTop
    if (room > 4) {
      element.scrollBy({top: step, behavior: 'smooth'})
      return
    }
  }
  switch (command) {
    case 'next': return next()
    case 'previous': return previous()
    case 'first': return goTo(0)
    case 'last': return goTo(comic.value.pageCount - 1)
    case 'zoom-in': return setZoom(zoom.value * 1.2)
    case 'zoom-out': return setZoom(zoom.value / 1.2)
    case 'zoom-reset': return setZoom(1)
    case 'fullscreen': return void toggleFullscreen()
    case 'direction': return toggleDirection()
    case 'layout': return void setLayout(layout.value === 'double' ? 'single' : 'double')
    case 'pages':
      stripVisible.value = !stripVisible.value
      chromeVisible.value = true
  }
}

// --- Controls over the page ---

function onMouseMove(event: MouseEvent) {
  const box = rootRef.value?.getBoundingClientRect()
  if (!box || chromeVisible.value) return
  const y = event.clientY - box.top
  if (y < 48 || y > box.height - 48) chromeVisible.value = true
}

watch([stripVisible, spread], async () => {
  if (!stripVisible.value) return
  await nextTick()
  stripRef.value?.querySelector('.comic-reader__thumb--active')?.scrollIntoView({block: 'nearest', inline: 'center'})
})

// --- Fullscreen ---

const isFullscreen = ref(Boolean(document.fullscreenElement))
let enteredFullscreen = false
const syncFullscreen = () => { isFullscreen.value = Boolean(document.fullscreenElement) }

async function toggleFullscreen() {
  try {
    if (document.fullscreenElement) await document.exitFullscreen()
    else {
      // The whole page, not the reader: menus and tooltips are drawn outside of it.
      await document.documentElement.requestFullscreen()
      enteredFullscreen = true
    }
  } catch (reason) {
    console.warn('Fullscreen is unavailable', reason)
  }
}

// --- Lifecycle ---

const resizeObserver = new ResizeObserver(([entry]) => {
  stage.width = entry.contentRect.width
  stage.height = entry.contentRect.height
})
function observeStage() {
  resizeObserver.disconnect()
  if (!stageRef.value) return
  stage.width = stageRef.value.clientWidth
  stage.height = stageRef.value.clientHeight
  resizeObserver.observe(stageRef.value)
}

const flushProgress = () => { void saveProgress() }

function openExternally() {
  if (media.value?.path) void openPath(media.value.path)
}

function close() {
  dialogsStore.closeComicReader()
}

watch(() => media.value?.id, (id) => { if (id) void load() }, {immediate: true})

onMounted(() => {
  window.addEventListener('keydown', onKeyDown)
  window.addEventListener('pagehide', flushProgress)
  document.addEventListener('fullscreenchange', syncFullscreen)
})
onBeforeUnmount(() => {
  clearTurn()
  loadId += 1
  void saveProgress()
  window.removeEventListener('keydown', onKeyDown)
  window.removeEventListener('pagehide', flushProgress)
  document.removeEventListener('fullscreenchange', syncFullscreen)
  resizeObserver.disconnect()
  cancelAnimationFrame(scrollFrame)
  if (slowTimer) clearTimeout(slowTimer)
  for (const image of preloaded) image.onload = null
  if (enteredFullscreen && document.fullscreenElement) void document.exitFullscreen().catch(() => {})
})
</script>

<style scoped>
.comic-reader {
  position: relative;
  width: 100%;
  height: 100%;
  overflow: hidden;
  background: #111;
  color: #eee;
}

.comic-reader__bar {
  position: absolute;
  left: 0;
  right: 0;
  z-index: 2;
  background: rgb(18 18 18 / 88%);
}

.comic-reader__bar--top {
  top: 0;
  display: flex;
  align-items: center;
  gap: 2px;
  padding: calc(4px + env(safe-area-inset-top)) 8px 4px;
}

.comic-reader__bar--bottom {
  bottom: 0;
  padding: 4px 16px calc(6px + env(safe-area-inset-bottom));
}

.comic-reader__title {
  flex: 1;
  min-width: 0;
  padding: 0 8px;
}

.comic-reader__series {
  opacity: 0.7;
}

.comic-reader__zoom {
  min-width: 44px;
  font-size: 13px;
  text-align: center;
}

.comic-reader__stage {
  position: absolute;
  inset: 0;
  overflow: auto;
  overscroll-behavior-x: contain;
  user-select: none;
}

.comic-reader__stage--vertical {
  overflow-x: auto;
}

/* margin: auto, not centring: a page larger than the window stays reachable from its first corner. */
.comic-reader__spread {
  display: flex;
  width: max-content;
  min-width: 100%;
  min-height: 100%;
  align-items: center;
  justify-content: safe center;
}

.comic-reader__spread img,
.comic-reader__strip-page img {
  display: block;
  flex: none;
}

.comic-reader__strip-page {
  margin: 0 auto;
}

.comic-reader__strip-page img {
  width: 100%;
  height: 100%;
}

.comic-reader__loading,
.comic-reader__message {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 16px;
  padding: 24px;
  text-align: center;
}

.comic-reader__loading {
  pointer-events: none;
}

.comic-reader__end {
  z-index: 1;
  background: rgb(10 10 10 / 85%);
}

.comic-reader__next {
  max-width: min(60vw, 420px);
  overflow: hidden;
  text-overflow: ellipsis;
}

.comic-reader__broken {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 12px;
  min-width: 240px;
  min-height: 320px;
  padding: 24px;
  opacity: 0.8;
}

.comic-reader__slider {
  display: flex;
  align-items: center;
  gap: 16px;
}

.comic-reader__under,
.comic-reader__still {
  position: absolute;
  pointer-events: none;
}

.comic-reader__under {
  inset: 0;
  display: flex;
  direction: ltr;
  justify-content: safe center;
  align-items: safe center;
  overflow: hidden;
  background: #111;
}

.comic-reader__under img {
  flex: none;
  object-fit: contain;
}

.comic-reader__sheets {
  position: absolute;
  inset: 0;
  pointer-events: none;
}

.comic-reader__leaf {
  position: absolute;
  pointer-events: none;
  translate: -50% 0;
  direction: ltr;
}

.comic-reader__leaf--right,
.comic-reader__leaf--right img {
  transform: scaleX(-1);
}

.comic-reader__panel {
  position: absolute;
  inset: 0 0 0 50%;
  overflow: hidden;
  transform-origin: left center;
}

.comic-reader__panel--left {
  inset: 0 50% 0 0;
  transform-origin: right center;
}

.comic-reader__layer,
.comic-reader__shade {
  position: absolute;
  inset: 0;
}

.comic-reader__panel img {
  display: block;
  width: 100%;
  height: 100%;
}

.comic-reader__leaf--paper .comic-reader__panel--left {
  background: linear-gradient(105deg, #e2ded6, #fffdf6 45%, #eeeae1);
}

.comic-reader__leaf--paper .comic-reader__panel--left img {
  scale: -1 1;
  opacity: .09;
}

.comic-reader__lens {
  position: absolute;
  width: 220px;
  height: 220px;
  transform: translate(-50%, -50%);
  pointer-events: none;
  background: #111 no-repeat;
  border-radius: 50%;
  box-shadow: 0 0 0 2px #fff, 0 4px 24px #0009;
}

@media (max-width: 480px) {
  .comic-reader__bar--top :deep(.v-btn--icon) {
    width: 36px;
  }

  .comic-reader__title {
    padding: 0;
  }
}

.comic-reader__counter input {
  width: 6ch;
  padding: 4px;
  border-radius: 4px;
  color: inherit;
  background: rgb(255 255 255 / 12%);
  text-align: center;
  appearance: textfield;
}

.comic-reader__counter input::-webkit-inner-spin-button {
  appearance: none;
}

.comic-reader__counter {
  font-size: 13px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.comic-reader__strip {
  display: flex;
  gap: 8px;
  padding: 8px 0;
  overflow-x: auto;
}

.comic-reader__thumb {
  position: relative;
  flex: none;
  width: 72px;
  height: 108px;
  overflow: hidden;
  border: 2px solid transparent;
  border-radius: 4px;
  background: rgb(255 255 255 / 8%);
}

.comic-reader__thumb--active {
  border-color: rgb(var(--v-theme-primary));
}

.comic-reader__thumb img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.comic-reader__thumb span {
  position: absolute;
  right: 2px;
  bottom: 2px;
  padding: 0 4px;
  border-radius: 3px;
  background: rgb(0 0 0 / 65%);
  font-size: 11px;
}
</style>
