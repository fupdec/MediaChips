<template>
  <div
    ref="itemRootRef"
    :draggable="isCardDragEnabled"
    @contextmenu.stop="showContextMenu"
    @click.capture="onSelectModeClickCapture"
    @dblclick.capture="onSelectModeDblClickCapture"
    @mousedown="onItemMouseDown"
    @dragstart="onCardDragStart"
    @dragend="onCardDragEnd"
    @dragover="onMediaTagDragOver"
    @dragleave="onMediaTagDragLeave"
    @drop="onMediaTagDrop"
    :class="[
      {favorite: is_favorite_active && item.favorite},
      {'big-preview': big_preview},
      {'item-media': type === 'media'},
      {'item-tag': type === 'tag'},
      {'item--fluid': isFluidCard},
      {'item--selecting': itemsStore.isSelect},
      {'item--inspector-focused': isInspectorFocused},
      {'item--keyboard-cursor': isKeyboardCursor},
      {'item--context-target': is_context_target},
      {'item--tag-drop-target': isTagDropTarget},
      {'item--tag-drop-ready': isTagDropReady && !isTagDropTarget},
      `item__size-${isFluidCard ? 3 : Math.round(itemsStore.size)}`,
      `item-view-${itemsStore.view}`,
    ]"
    class="item"
    :data-item-id="item.id"
    :style="itemRootStyle"
  >
    <v-card
      v-if="showCardView"
      class="item_wrapper"
      :color="card_color"
      variant="flat"
      :hover="!itemsStore.isSelect"
    >
      <div class="item_preview" :style="itemPreviewStyle">
        <ItemPreviewVideo
          v-if="type === 'media' && isVideoMedia"
          @update-big-preview="(val) => big_preview = val"
          :preview-aspect="customPreviewAspect"
          :media="item"
          :is-file-exists="is_file_exists"
          :preview-active="showPreview"
        />
        <ItemPreviewImage
          v-else-if="type === 'media' && isImageMedia"
          :preview-aspect="customPreviewAspect"
          :media="item"
          :is-file-exists="is_file_exists"
          :preview-active="showPreview"
        />
        <ItemPreviewAudio
          v-else-if="type === 'media' && isAudioMedia"
          :preview-aspect="customPreviewAspect"
          :media="item"
          :is-file-exists="is_file_exists"
        />
        <ItemPreviewText
          v-else-if="type === 'media' && (isTextMedia || isFileMedia)"
          :external-only="isFileMedia"
          :preview-aspect="customPreviewAspect"
          :media="item"
          :is-file-exists="is_file_exists"
        />
        <ItemPreviewComic
          v-else-if="type === 'media' && isComicMedia"
          :preview-aspect="customPreviewAspect"
          :media="item"
          :is-file-exists="is_file_exists"
        />
        <ItemPreviewTag
          v-if="type=='tag'"
          :tag="item"
          :meta="previewMeta"
          :preview-active="showPreview"
        />

        <div
          v-if="isNowPlaying"
          class="item-playing-badge"
          :class="{'item-playing-badge--icon-only': isCompactPlayingBadge}"
          role="status"
          :aria-label="t('player.controls.now_playing')"
        >
          <v-icon size="18" icon="mdi-equalizer"/>
          <span v-if="!isCompactPlayingBadge">{{ t('player.controls.now_playing') }}</span>
        </div>
        <!-- Compact "★ 4" when rated; full stars appear on hover (item.scss). -->
        <div
          v-if="showPreviewRatingBadge"
          class="item-rating-badge"
          aria-hidden="true"
        >
          <v-icon size="13" icon="mdi-star"/>
          <span>{{ ratingBadgeText }}</span>
        </div>
        <ItemRating
          v-if="!isImageOnlyView && !isListView && !ratingFavoriteInCard && is_rating_active"
          :item="item"
          :type="type"
        ></ItemRating>
        <ItemFavorite
          v-if="!isImageOnlyView && !isListView && !ratingFavoriteInCard && is_favorite_active"
          :item="item"
          :type="type"
        ></ItemFavorite>
      </div>

      <div
        v-if="isMasonryOrSquaresImage && showPreview"
        class="masonry-meta-overlay"
        @click.stop="handleCardActivate"
        @dblclick.stop="editItem"
      >
        <div
          v-if="ratingFavoriteInCard && (is_rating_active || is_favorite_active)"
          class="masonry-meta-overlay__rating"
          @click.stop
        >
          <div class="masonry-meta-overlay__rating-left">
            <ItemRating
              v-if="is_rating_active"
              :item="item"
              :type="type"
            />
          </div>
          <div class="masonry-meta-overlay__rating-right">
            <ItemFavorite
              v-if="is_favorite_active"
              :item="item"
              :type="type"
            />
          </div>
        </div>

        <div
          class="masonry-meta-overlay__title"
          :title="cardTitle"
        >
          {{ cardTitle }}
        </div>

        <ItemPinnedMeta
          muted-tags
          :item="item"
          :tags="item.tags"
          :values="item.values"
          :type="type"
        />
      </div>

      <div
        v-if="!isImageOnlyView && type === 'media' && ((isVideoMedia || isAudioMedia) && item.duration || isComicMedia && playbackPercent > 0)"
        class="item-playback-progress"
        role="progressbar"
        :aria-label="cardTitle"
        aria-valuemin="0"
        aria-valuemax="100"
        :aria-valuenow="playbackPercent"
      >
        <div v-if="playbackPercent > 0" class="item-playback-progress__value" :style="{width: `${playbackPercent}%`}"/>
      </div>

      <div
        v-if="!isImageOnlyView && !(type === 'media' && isImageMedia && (itemsStore.view == 3 || itemsStore.view == 6))"
        @click="handleCardActivate"
        @dblclick="editItem"
        class="description"
      >
        <div v-if="!isListView && ratingFavoriteInCard && (is_rating_active || is_favorite_active)"
             @click.stop
             class="rating-favorite-in-description">
          <div class="rating-favorite-in-description__left">
            <ItemRating v-if="is_rating_active"
                        :item="item"
                        :type="type"></ItemRating>
          </div>
          <div class="rating-favorite-in-description__right">
            <ItemFavorite v-if="is_favorite_active"
                          :item="item"
                          :type="type"></ItemFavorite>
          </div>
        </div>
        <div
          v-if="!(itemsStore.view == 2 && type === 'media' && isVideoMedia)"
          class="item-title"
        >
          <span v-if="numberedTitle" class="numbered-title" :title="cardTitle" :aria-label="cardTitle">
            <span>{{ numberedTitle.prefix }}</span>
            <span>{{ numberedTitle.number }}</span>
            <span>{{ numberedTitle.suffix }}</span>
          </span>
          <span v-else v-text="cardTitle" :title="cardTitle" />
        </div>
        <div
          v-if="comicSeries && !lean"
          class="px-1 synonyms text-medium-emphasis"
          :title="comicSeries"
          v-text="comicSeries"
        />
        <div
          v-if="!lean && meta?.synonyms && item.synonyms"
          class="px-1 synonyms text-medium-emphasis"
          :title="synonymsPlainText"
          v-html="sanitizeInlineHtml(item.synonyms)"
        />

        <ItemPinnedMeta
          v-if="!lean"
          muted-tags
          :item="item"
          :tags="item.tags"
          :values="item.values"
          :type="type"
          :collapse-limit="cardChipLimit"
        />
      </div>

      <div
        v-if="isListView && (is_rating_active || is_favorite_active)"
        @click.stop
        class="list-rating-favorite"
      >
        <ItemRating v-if="is_rating_active"
                    :item="item"
                    :type="type"></ItemRating>
        <ItemFavorite v-if="is_favorite_active"
                      :item="item"
                      :type="type"></ItemFavorite>
      </div>

      <v-icon
        v-if="!isImageOnlyView && item.bookmark && settingsStore.show_bookmark_on_card === '1'"
        :title="item.bookmark"
        icon="mdi-bookmark"
        class="bookmark"
        color="red"
      />

      <v-btn :aria-label="t('common.more')" @mouseup="showContextMenu"
             class="item-menu-btn"
             size="small"
             variant="text"
             :ripple="false"
             icon>
        <v-icon size="x-large"
                icon="mdi-dots-vertical"></v-icon>
      </v-btn>

      <div
        v-if="isImageOnlyView"
        class="item-minimal-filename"
        :title="minimalFilename"
        @click.stop="handleCardActivate"
        @dblclick.stop="editItem"
      >
        <div class="item-title">
          <span class="item-minimal-filename__text">{{ minimalFilename }}</span>
        </div>
      </div>
    </v-card>

    <v-chip
      v-else-if="itemsStore.view == 2 && type == 'tag'"
      @contextmenu.stop="showContextMenu"
      @mousedown="stopSmoothScroll($event)"
      @mouseover.stop="showHoverImage($event, tagMetaId, item.id, 'tag', {
        label: item.name,
        imageAspectRatio: meta?.imageAspectRatio,
      })"
      @mouseleave.stop="hideHoverImage"
      :variant="tagChipVariant"
      :color="tagChipColor"
      :style="tagChipStyle"
      :size="getChipSize"
      rounded="pill"
      :class="['tag-chip-view', tagChipClass]"
    >
      <ItemPreviewTag v-if="tagItem && showPreview"
                      :tag="tagItem"
                      :meta="previewMeta"></ItemPreviewTag>
      <div @click="handleCardActivate"
           @dblclick="editItem"
           class="tag-chip-view__label">{{ item.name }}
      </div>
    </v-chip>

    <div
      v-if="itemsStore.isSelect"
      :draggable="isMediaDragEnabled"
      @click.stop="toggleSelect"
      @dragstart.stop="onMediaDragStart"
      :class="{ 'item-select-overlay--selected': is_selected }"
      class="item-select-overlay"
    >
      <button
        type="button"
        class="item-select-btn"
        :class="{'item-select-btn--on': is_selected}"
        :aria-pressed="is_selected"
        :aria-label="is_selected ? t('appbar.buttons.unselect') : t('appbar.buttons.select')"
        tabindex="-1"
      >
        <v-icon
          v-if="is_selected"
          size="18"
          icon="mdi-check"
        />
      </button>
    </div>

    <div
      v-if="isTagDropTarget"
      class="item-tag-drop-overlay"
      aria-hidden="true"
    >
      <span class="item-tag-drop-overlay__label">
        <v-icon
          size="16"
          :icon="tagDropMove ? 'mdi-swap-horizontal' : 'mdi-tag-plus'"
        />
        <span class="item-tag-drop-overlay__text">
          {{ tagDropMove
            ? t('items.tag_drop_move', {name: activeTagDrag?.name || ''})
            : t('items.tag_drop_add', {name: activeTagDrag?.name || ''}) }}
        </span>
      </span>
    </div>
  </div>
</template>

<script setup lang="ts">
import {formatDisplayPath} from '@/utils/displayPath'
import {splitNumberedTitle} from '@/utils/numberedTitle'
import {sanitizeInlineHtml} from '@/utils/sanitizeHtml'
import {ref, computed, watch, onMounted, onBeforeUnmount} from 'vue'
import {useI18n} from 'vue-i18n'
import {toggleMixedGridSelection} from '@/composable/mixedGridSelection'
import {contextMenuRetargetsSelection} from '@/utils/cardClickSelection'
import {useRoute} from 'vue-router'
import {useItemsStore} from '@/stores/items'
import {useFsBrowseSelection} from '@/stores/fsBrowseSelection'
import {useSettingsStore} from '@/stores/settings'
import {useDialogsStore} from '@/stores/dialogs'
import {useContextMenu} from '@/stores/contextMenu'
import ItemPreviewVideo from '@/components/items/ItemPreviewVideo.vue'
import ItemPreviewImage from '@/components/items/ItemPreviewImage.vue'
import ItemPreviewAudio from '@/components/items/ItemPreviewAudio.vue'
import ItemPreviewText from '@/components/items/ItemPreviewText.vue'
import ItemPreviewComic from '@/components/items/ItemPreviewComic.vue'
import ItemPreviewTag from '@/components/items/ItemPreviewTag.vue'
import ItemPinnedMeta from '@/components/items/ItemPinnedMeta.vue'
import ItemRating from '@/components/items/ItemRating.vue'
import ItemFavorite from '@/components/items/ItemFavorite.vue'
import useItemContextMenu from '@/composable/ItemContextMenu'
import {useLazyInView} from '@/composable/useLazyInView'
import {useBrowserLayout, isInspectorRoute} from '@/composable/useBrowserLayout'
import {getMediaCardAspect} from '@/utils/gridLayout'
import {comicReadPercent, comicSeriesLabel} from '@shared/comics'
import {getCustomImageAspect, isAudioMediaType, isComicMediaType, isFileMediaType, isImageMediaType, isTextMediaType, isVideoMediaType, getMediaDeleteAssetFolder, findMediaTypeById} from '@/utils/mediaType'
import {checkFileExists as checkPathExists} from '@/services/fileService'
import {isMediaFileAvailable} from '@/services/mediaCopyAvailability'
import {getTagChipTextStyle, hexToRgba} from '@/services/formatUtils'
import {isNearWhiteColor} from '@/utils/headerColorUtils'
import {hideHoverImage, showHoverImage} from '@/services/hoverService'
import {isImageOnlyItemsView} from '@/utils/itemsView'
import {
  canNativeMediaDragOut,
  collectMediaDragPaths,
  isOutboundMediaDragActive,
  onOutboundMediaDragChange,
  setOutboundMediaDragActive,
  startNativeMediaDragOut,
} from '@/utils/mediaDragOut'
import {buildMediaDragGhostDataUrl} from '@/utils/mediaDragGhost'
import {
  clearMediaTagDrag,
  getActiveMediaTagDragPayload,
  isMediaTagDragActive,
  isMediaTagDragEvent,
  onMediaTagDragChange,
  readMediaTagDragPayload,
} from '@/utils/mediaTagDrag'
import type {MediaTagDragPayload} from '@/utils/mediaTagDrag'
import {useMediaTagTransfer} from '@/composable/useMediaTagTransfer'
import {useSessionFocusActions} from '@/composable/useSessionFocusActions'
import {getActiveDraggedTagIds, readSessionFocusTagsDrag, writeSessionFocusTagsDrag} from '@/utils/sessionFocusDrag'
import {normalizeSessionFocusTag, type SessionFocusTag} from '@/stores/sessionFocus'
import {selectionDragIds, sessionFocusTagsFromIds} from '@/utils/selectionCardDrag'
import {
  buildSelectionDragGhostDataUrl,
  selectionDragGhostStickers,
  setSelectionDragImage,
} from '@/utils/selectionDragGhost'
import {setNotification} from '@/services/notificationService'
import {isMediaPageItem, isTagPageItem} from '@/utils/pageItem'
import {markItemHidden, markItemVisible} from '@/utils/visibleItemsWindow'
import {bumpMountedItems} from '@/utils/galleryPerfCounters'
import {toChipVariant} from '@/utils/chipVariant'
import {getCardChipLimit} from '@/utils/gridLayout'
import {resolveTagChipColor} from '@shared/tagChipColor'
import {useAppStore} from '@/stores/app'
import {isMediaNowPlaying} from '@/utils/nowPlayingMedia'
import path from 'path-browserify'
import type {MediaType} from '@/types/media'
import type {ContextMenuEntry, MediaItem, Meta, Tag} from '@/types/stores'

const props = withDefaults(defineProps<{
  item: MediaItem | Tag
  reg?: boolean
  x?: number
  type?: 'media' | 'tag'
  meta?: Meta | null
  mediaType?: MediaType | null
  /**
   * Virtual grid already windows mounted cards — load thumbs immediately instead of
   * waiting on IntersectionObserver (avoids blank posters after scrollbar seeks).
   */
  eagerPreview?: boolean
  /** Prefer filesystem basename over library title (folder browse). */
  preferFilename?: boolean
  /** Virtual fixed-height cards: only name, rating and favorite (predictable height). */
  lean?: boolean
}>(), {
  reg: true,
  x: 0,
  type: 'media',
  eagerPreview: false,
  preferFilename: false,
  lean: false,
})

const emit = defineEmits<{
  getItemsFromDb: []
  getTabs: []
  parseMetadata: []
  removeEntitiesFromState: []
  getTags: []
  playVideo: [payload: unknown]
}>()

const itemsStore = useItemsStore()
const settingsStore = useSettingsStore()
const ratingFavoriteInCard = computed(() => settingsStore.ratingAndFavoriteInCard == '1')
const dialogsStore = useDialogsStore()
const appStore = useAppStore()
const contextMenuStore = useContextMenu()
const {transferTagToMedia} = useMediaTagTransfer()
const {applyTagToItem} = useSessionFocusActions()
const {useBrowserLayout: browserLayoutActive} = useBrowserLayout()
const route = useRoute()
const {t} = useI18n()

const inspectorClickMode = computed(() =>
  browserLayoutActive.value && isInspectorRoute(route.path),
)

const contextMenu = computed(() => contextMenuStore)

const is_file_exists = ref(true)
const big_preview = ref(false)
const itemRootRef = ref<HTMLElement | null>(null)
const checkedFilePath = ref<string | null>(null)
const isTagDropTarget = ref(false)
const mediaTagDragActive = ref(isMediaTagDragActive())
const activeTagDrag = ref<MediaTagDragPayload | null>(getActiveMediaTagDragPayload())
const tagDropMove = ref(false)
const { isInView, wasInView } = useLazyInView(itemRootRef, { rootMargin: '800px 0px' })

let unsubscribeMediaTagDrag: (() => void) | null = onMediaTagDragChange((active) => {
  mediaTagDragActive.value = active
  activeTagDrag.value = active ? getActiveMediaTagDragPayload() : null
  if (!active) {
    isTagDropTarget.value = false
    tagDropMove.value = false
  }
})

const showPreview = computed(() => props.eagerPreview || isInView.value)

const resolvedMediaType = computed(() => {
  if (props.mediaType) return props.mediaType
  if (props.type !== 'media') return null
  return findMediaTypeById(appStore.mediaTypes, (props.item as MediaItem).mediaTypeId)
})

const isVideoMedia = computed(() => isVideoMediaType(resolvedMediaType.value))
const isImageMedia = computed(() => isImageMediaType(resolvedMediaType.value))
const isAudioMedia = computed(() => isAudioMediaType(resolvedMediaType.value))
const isFileMedia = computed(() => isFileMediaType(resolvedMediaType.value))
const isTextMedia = computed(() => isTextMediaType(resolvedMediaType.value))
const isComicMedia = computed(() => isComicMediaType(resolvedMediaType.value))

const isImageOnlyView = computed(() => isImageOnlyItemsView(itemsStore.view))

const isListView = computed(() => Number(itemsStore.view) === 5)

const showPreviewRatingBadge = computed(() =>
  !isImageOnlyView.value
  && !isListView.value
  && !ratingFavoriteInCard.value
  && is_rating_active.value
  && Number(props.item.rating) > 0,
)

const ratingBadgeText = computed(() => {
  const value = Number(props.item.rating)
  return Number.isInteger(value) ? String(value) : value.toFixed(1)
})

// Full alias list for the tooltip — the visible block is clamped to 2 lines.
const synonymsPlainText = computed(() => {
  const raw = (props.item as {synonyms?: unknown}).synonyms
  if (typeof raw !== 'string' || !raw) return undefined
  return raw.replace(/<[^>]*>/g, '').replace(/&nbsp;/g, ' ').trim() || undefined
})

const isMasonryOrSquaresImage = computed(() =>
  props.type === 'media'
  && isImageMedia.value
  && (Number(itemsStore.view) === 3 || Number(itemsStore.view) === 6)
)

// Card grids use one stable structural class; all dimensions come from width.
const isFluidCard = computed(() => [1, 3, 4, 6].includes(Number(itemsStore.view)))
/** XS cards: icon-only now-playing plaque — the full label overflows the poster. */
const isCompactPlayingBadge = computed(() => !isFluidCard.value && Math.round(itemsStore.size) <= 1)

const showCardView = computed(() => {
  const view = Number(itemsStore.view)
  if (view === 1 || isImageOnlyView.value) return true
  if (view === 2 && props.type === 'media' && isVideoMedia.value) return true
  if ((view === 3 || view === 6) && props.type === 'media' && isImageMedia.value) return true
  if (view === 5 && (props.type === 'media' || props.type === 'tag')) return true
  return false
})

const tagItem = computed((): Tag | null => (
  isTagPageItem(props.item, props.type) ? props.item : null
))

const mediaItem = computed((): MediaItem | null => (
  isMediaPageItem(props.item, props.type) ? props.item : null
))

const minimalFilename = computed(() => {
  if (mediaItem.value) {
    if (mediaItem.value.basename) return mediaItem.value.basename
    if (mediaItem.value.path) return path.basename(formatDisplayPath(mediaItem.value.path))
    return mediaItem.value.name || ''
  }
  return props.item.name || ''
})

const comicSeries = computed(() => {
  const media = mediaItem.value
  if (!isComicMedia.value || !media) return ''
  return comicSeriesLabel({series: media.series, volume: media.seriesVolume, number: media.seriesNumber})
})

const playbackPercent = computed(() => {
  if (isComicMedia.value && mediaItem.value) {
    return comicReadPercent({...mediaItem.value, finished: mediaItem.value.comicFinished})
  }
  const duration = Number(mediaItem.value?.duration) || 0
  const time = Number(props.item.time) || 0
  return duration > 0 ? Math.min(100, Math.max(0, time / duration * 100)) : 0
})

const cardTitle = computed(() =>
  props.preferFilename && props.type === 'media'
    ? minimalFilename.value
    : (props.item.name || ''),
)

const numberedTitle = computed(() => props.type === 'media' ? splitNumberedTitle(cardTitle.value) : null)

const tagMetaId = computed((): number | null => {
  if (props.meta?.id) return props.meta.id
  const metaId = tagItem.value?.metaId
  return typeof metaId === 'number' ? metaId : null
})

const previewMeta = computed((): Meta => props.meta ?? { id: 0 })

const tagPreviewAspectStyle = computed(() => {
  if (props.type !== 'tag') return undefined
  const ratio = Number(previewMeta.value.imageAspectRatio)
  return {
    '--tag-preview-aspect': String(ratio > 0 ? ratio : 1),
  }
})

const itemRootStyle = computed(() => tagPreviewAspectStyle.value)

/** Ratio set for a custom section. Mosaic, squares and timeline keep their own geometry. */
const customPreviewAspect = computed(() =>
  props.type === 'media' && [1, 4, 5].includes(Number(itemsStore.view))
    ? getCustomImageAspect(resolvedMediaType.value)
    : null,
)

/** Preview width/height in the card view: comic covers are portrait, tag thumbs follow the category. */
const cardPreviewAspect = computed((): number => {
  if (props.type !== 'tag') return customPreviewAspect.value ?? getMediaCardAspect(isComicMedia.value)
  const ratio = Number(previewMeta.value.imageAspectRatio)
  return ratio > 0 ? ratio : 1
})

const itemPreviewStyle = computed((): Record<string, string> | undefined => {
  if (!isComicMedia.value && !customPreviewAspect.value) return undefined
  const aspect = String(cardPreviewAspect.value)
  return {aspectRatio: aspect, '--media-preview-aspect': aspect}
})

const cardChipLimit = computed((): number =>
  getCardChipLimit(Number(itemsStore.size), cardPreviewAspect.value),
)

type ChipVariant = import('@/utils/chipVariant').ChipVariant

const tagChipVariant = computed((): ChipVariant | undefined =>
  toChipVariant(props.meta?.chipVariant),
)

const tagChipColor = computed((): string | undefined => {
  if (props.type !== 'tag') return undefined
  return resolveTagChipColor(props.meta?.color, props.item.color)
})

const tagChipStyle = computed(() => {
  const color = tagChipColor.value
  if (!color) return undefined
  return getTagChipTextStyle(color, tagChipVariant.value)
})

const tagChipClass = computed(() => {
  const color = tagChipColor.value
  if (!color) return undefined
  return [
    'tag-chip--colored',
    isNearWhiteColor(color) ? 'tag-chip--light' : undefined,
  ].filter(Boolean).join(' ')
})

const is_selected = computed(() => {
  return itemsStore.selectedIds.has(props.item.id)
})

const isMediaDragEnabled = computed(() => (
  props.type === 'media'
  && canNativeMediaDragOut()
  && Boolean(mediaItem.value?.path)
  && is_file_exists.value !== false
))

const isTagCardDragEnabled = computed(() => (
  props.type === 'tag'
  && Number(props.item.id) > 0
  && Number(tagMetaId.value) > 0
))

const isCardDragEnabled = computed(() => isMediaDragEnabled.value || isTagCardDragEnabled.value)

/** Suppress the synthetic click that fires when a native drag ends over the card. */
let suppressEditClicks = false
let suppressEditClickListener: ((event: MouseEvent) => void) | null = null
let suppressEditMouseUpListener: ((event: MouseEvent) => void) | null = null
let suppressEditTimeout: ReturnType<typeof setTimeout> | null = null
let suppressOutboundUnsub: (() => void) | null = null

function clearEditClickSuppress() {
  suppressEditClicks = false
  if (suppressEditClickListener) {
    window.removeEventListener('click', suppressEditClickListener, true)
    suppressEditClickListener = null
  }
  if (suppressEditMouseUpListener) {
    window.removeEventListener('mouseup', suppressEditMouseUpListener, true)
    suppressEditMouseUpListener = null
  }
  if (suppressOutboundUnsub) {
    suppressOutboundUnsub()
    suppressOutboundUnsub = null
  }
  if (suppressEditTimeout) {
    clearTimeout(suppressEditTimeout)
    suppressEditTimeout = null
  }
}

function scheduleEditClickDisarm(ms: number) {
  if (suppressEditTimeout) clearTimeout(suppressEditTimeout)
  suppressEditTimeout = setTimeout(() => {
    clearEditClickSuppress()
  }, ms)
}

function armEditClickSuppress() {
  clearEditClickSuppress()
  suppressEditClicks = true

  // Capture-phase: block the click that follows releasing a drag over the card.
  suppressEditClickListener = (event: MouseEvent) => {
    if (!suppressEditClicks) return
    event.preventDefault()
    event.stopPropagation()
    event.stopImmediatePropagation()
  }

  // Do not disarm on mouseup while OS outbound drag is active — macOS can
  // deliver mouseup mid-drag / at startDrag, which previously cleared suppress
  // before the user released over the description.
  suppressEditMouseUpListener = () => {
    if (isOutboundMediaDragActive()) return
    scheduleEditClickDisarm(600)
  }

  // Only disarm when outbound transitions true → false. Ignore the initial
  // sync callback (mousemove arms suppress before outbound starts).
  let sawOutbound = isOutboundMediaDragActive()
  suppressOutboundUnsub = onOutboundMediaDragChange((active) => {
    if (active) {
      sawOutbound = true
      if (suppressEditTimeout) {
        clearTimeout(suppressEditTimeout)
        suppressEditTimeout = null
      }
      return
    }
    if (!sawOutbound) return
    scheduleEditClickDisarm(750)
  })

  window.addEventListener('click', suppressEditClickListener, true)
  window.addEventListener('mouseup', suppressEditMouseUpListener, true)
}

const onTagCardDragStart = (event: DragEvent) => {
  const draggedId = Number(props.item.id)
  const ids = selectionDragIds(
    draggedId,
    itemsStore.selection,
    itemsStore.selected_last,
    itemsStore.selectionTrail,
  )
  const tags = ids.length > 1
    ? sessionFocusTagsFromIds(
      ids,
      id => itemsStore.getItemById(id) as Tag | undefined,
      tagMetaId.value,
      props.meta?.icon ? String(props.meta.icon) : null,
    )
    : []
  const tag = tags[tags.length - 1] ?? normalizeSessionFocusTag({
    tagId: draggedId,
    metaId: Number(tagMetaId.value),
    name: String(props.item.name || ''),
    icon: props.meta?.icon ? String(props.meta.icon) : null,
    color: props.item.color ? String(props.item.color) : null,
  })
  if (!tag) {
    event.preventDefault()
    return
  }
  writeSessionFocusTagsDrag(event, tags.length > 1 ? tags : [tag])
  if (tags.length > 1) {
    setSelectionDragImage(
      event,
      selectionDragGhostStickers(
        itemsStore.selection,
        itemsStore.selected_last,
        itemsStore.selectionTrail,
        1,
      ),
      itemsStore.selection.length,
    )
    return
  }
  setTagCardDragImage(event)
}

/**
 * Native drag image of the live card was unreliable (fixed row stride in the virtual
 * grid, stuck ripple, neighbouring card bleeding in). Build a clean standalone ghost.
 */
const setTagCardDragImage = (event: DragEvent) => {
  const transfer = event.dataTransfer
  const card = itemRootRef.value?.querySelector<HTMLElement>('.item_wrapper')
  if (!transfer?.setDragImage || !card) return

  // Ripple is started by mousedown on the description and never released by a drag.
  card.querySelectorAll('.v-ripple__container').forEach((node) => node.remove())

  const rect = card.getBoundingClientRect()
  if (rect.width <= 0 || rect.height <= 0) return
  const preview = card.querySelector<HTMLElement>('.item_preview')
  const previewRect = preview?.getBoundingClientRect()
  const previewImg = preview?.querySelector<HTMLImageElement>('img')
  const cardStyle = window.getComputedStyle(card)

  const ghost = document.createElement('div')
  Object.assign(ghost.style, {
    position: 'fixed',
    top: '-10000px',
    left: '-10000px',
    width: `${rect.width}px`,
    height: `${rect.height}px`,
    overflow: 'hidden',
    borderRadius: '17px',
    background: cardStyle.backgroundColor || '#fff',
    boxSizing: 'border-box',
    pointerEvents: 'none',
    font: cardStyle.font,
    color: cardStyle.color,
  } as Partial<CSSStyleDeclaration>)

  const mediaHeight = previewRect ? Math.min(previewRect.height, rect.height) : rect.height * 0.8
  const media = document.createElement('div')
  Object.assign(media.style, {
    width: '100%',
    height: `${mediaHeight}px`,
    background: '#7878782b',
    overflow: 'hidden',
  } as Partial<CSSStyleDeclaration>)
  const src = previewImg?.currentSrc || previewImg?.src
  if (src) {
    const img = document.createElement('img')
    img.src = src
    Object.assign(img.style, {
      width: '100%',
      height: '100%',
      objectFit: 'cover',
      display: 'block',
    } as Partial<CSSStyleDeclaration>)
    media.appendChild(img)
  }
  ghost.appendChild(media)

  const title = document.createElement('div')
  title.textContent = String(props.item.name || '')
  Object.assign(title.style, {
    padding: '0.5em 0.7em',
    fontWeight: '700',
    fontSize: '1.1em',
    whiteSpace: 'nowrap',
    overflow: 'hidden',
    textOverflow: 'ellipsis',
  } as Partial<CSSStyleDeclaration>)
  ghost.appendChild(title)

  document.body.appendChild(ghost)
  const offsetX = Math.min(Math.max(event.clientX - rect.left, 0), rect.width)
  const offsetY = Math.min(Math.max(event.clientY - rect.top, 0), rect.height)
  transfer.setDragImage(ghost, offsetX, offsetY)
  setTimeout(() => ghost.remove(), 0)
}

const onCardDragStart = (event: DragEvent) => {
  if (props.type === 'tag') {
    onTagCardDragStart(event)
    return
  }
  onMediaDragStart(event)
}

const onCardDragEnd = () => {
  if (props.type === 'tag') clearMediaTagDrag()
}

const onMediaDragStart = (event: DragEvent) => {
  // Suppress drop-in overlay immediately — dragenter can race with this handler.
  // On macOS startDrag returns early; keep this flag until mouseup/blur.
  setOutboundMediaDragActive(true)
  window.mediaDragAPI?.beginOutboundDrag?.()
  armEditClickSuppress()

  if (!isMediaDragEnabled.value || !mediaItem.value) {
    event.preventDefault()
    setOutboundMediaDragActive(false)
    window.mediaDragAPI?.endOutboundDrag?.()
    return
  }

  const paths = collectMediaDragPaths(
    mediaItem.value,
    itemsStore.selection,
    {
      getItemById: itemsStore.getItemById,
      itemsOnPage: itemsStore.itemsOnPage,
      entities: itemsStore.entities,
    },
  )

  if (paths.length === 0) {
    event.preventDefault()
    setOutboundMediaDragActive(false)
    window.mediaDragAPI?.endOutboundDrag?.()
    return
  }

  // Hand off to Electron native file drag; do not use HTML5 Files transfer.
  event.preventDefault()
  const folder = getMediaDeleteAssetFolder(resolvedMediaType.value)
  const thumbPath = folder && appStore.mediaPath
    ? path.join(appStore.mediaPath, folder, 'thumbs', `${mediaItem.value.id}.jpg`)
    : null
  // Main builds the rounded card ghost (with thumb) via sharp; renderer icon is fallback only.
  const pile = paths.length > 1
    ? selectionDragGhostStickers(
      itemsStore.selection,
      itemsStore.selected_last,
      itemsStore.selectionTrail,
    )
    : []
  const iconDataUrl = pile.length > 1
    ? buildSelectionDragGhostDataUrl(pile, paths.length)
    : buildMediaDragGhostDataUrl({
      cardEl: itemRootRef.value,
      title: mediaItem.value.name,
      count: paths.length,
      thumbPath,
    })
  startNativeMediaDragOut(paths, {
    iconDataUrl,
    thumbPath,
    title: mediaItem.value.name,
    count: paths.length,
  })
}

/** The dragged tag would land on itself (its own tag card / the card it came from). */
const isOwnTagDrag = (payload: MediaTagDragPayload | null): boolean => {
  if (!payload) return false
  // A pile of selected tags can still land on one of those tag cards: the others apply.
  if (getActiveDraggedTagIds().length > 1) return false
  if (props.type === 'tag') return Number(payload.tagId) === Number(tagItem.value?.id)
  const sourceId = Number(payload.sourceMediaId)
  return sourceId > 0 && sourceId === Number(mediaItem.value?.id)
}

/** Faint outline on every card that can take the dragged tag. */
const isTagDropReady = computed(() => {
  if (!mediaTagDragActive.value) return false
  if (props.type === 'media' && !mediaItem.value) return false
  if (props.type === 'tag' && !tagItem.value) return false
  if (props.type !== 'media' && props.type !== 'tag') return false
  return !isOwnTagDrag(activeTagDrag.value)
})

const canAcceptMediaTagDrop = (event: DragEvent): boolean => {
  if (!mediaTagDragActive.value && !isMediaTagDragEvent(event)) return false
  if (isOwnTagDrag(activeTagDrag.value)) return false
  if (props.type === 'media' && mediaItem.value) return true
  if (props.type === 'tag' && tagItem.value) return true
  return false
}

const onMediaTagDragOver = (event: DragEvent) => {
  // Own card: keep the drop from falling through to the grid behind it.
  if (mediaTagDragActive.value && isOwnTagDrag(activeTagDrag.value)) {
    event.stopPropagation()
    return
  }
  if (!canAcceptMediaTagDrop(event)) return
  event.preventDefault()
  event.stopPropagation()
  tagDropMove.value = props.type === 'media'
    && event.shiftKey
    && Number(activeTagDrag.value?.sourceMediaId) > 0
  if (event.dataTransfer) {
    event.dataTransfer.dropEffect = tagDropMove.value ? 'move' : 'copy'
  }
  isTagDropTarget.value = true
}

const onMediaTagDragLeave = (event: DragEvent) => {
  if (!isTagDropTarget.value) return
  const next = event.relatedTarget
  if (next instanceof Node && itemRootRef.value?.contains(next)) return
  isTagDropTarget.value = false
  tagDropMove.value = false
}

const onMediaTagDrop = async (event: DragEvent) => {
  if (!canAcceptMediaTagDrop(event)) return
  event.preventDefault()
  event.stopPropagation()
  isTagDropTarget.value = false

  const draggedTags = readSessionFocusTagsDrag(event)
  const payload = readMediaTagDragPayload(event)
  clearMediaTagDrag()
  if (!payload && !draggedTags.length) return

  if (draggedTags.length > 1) {
    await dropDraggedTags(draggedTags)
    return
  }

  if (!payload) return

  if (props.type === 'tag' && tagItem.value) {
    if (Number(payload.tagId) === Number(tagItem.value.id)) return
    const alreadyHad = (tagItem.value.tags || []).some((entry) => Number(entry.tagId) === Number(payload.tagId))
    if (alreadyHad) {
      setNotification({
        type: 'info',
        text: t('items.tag_already_on_card', {name: payload.name || ''}),
      })
      return
    }
    const ok = await applyTagToItem({
      tagId: payload.tagId,
      metaId: payload.metaId,
      name: payload.name || '',
      icon: payload.icon ?? null,
      color: payload.color ?? null,
    }, tagItem.value.id, 'tag')
    setNotification({
      type: ok ? 'success' : 'error',
      text: ok
        ? t('items.tag_copied', {name: payload.name || ''})
        : t('items.tag_transfer_failed'),
    })
    return
  }

  if (!mediaItem.value) return

  const mode = event.shiftKey && Number(payload.sourceMediaId) > 0 ? 'move' : 'copy'
  const result = await transferTagToMedia(payload, mediaItem.value.id, mode)
  if (result.ok) {
    setNotification({
      type: 'success',
      text: mode === 'move'
        ? t('items.tag_moved', {name: payload.name || ''})
        : t('items.tag_copied', {name: payload.name || ''}),
      filePath: mediaItem.value.path,
    })
    return
  }
  if (result.reason === 'already_had') {
    setNotification({
      type: 'info',
      text: t('items.tag_already_on_card', {name: payload.name || ''}),
      filePath: mediaItem.value.path,
    })
    return
  }
  if (result.reason === 'same_card') return
  setNotification({
    type: 'error',
    text: t('items.tag_transfer_failed'),
    filePath: mediaItem.value.path,
  })
}

const dropDraggedTags = async (tags: SessionFocusTag[]) => {
  const targetId = props.type === 'tag' ? Number(tagItem.value?.id) : Number(mediaItem.value?.id)
  if (!Number.isFinite(targetId) || targetId <= 0) return

  let added = 0
  let failed = 0
  for (const tag of tags) {
    if (props.type === 'tag' && Number(tag.tagId) === targetId) continue
    if (props.type === 'tag' && tagItem.value) {
      const alreadyHad = (tagItem.value.tags || []).some((entry) => Number(entry.tagId) === Number(tag.tagId))
      if (alreadyHad) continue
      const ok = await applyTagToItem(tag, targetId, 'tag')
      if (ok) added++
      else failed++
      continue
    }
    if (!mediaItem.value) return
    const result = await transferTagToMedia({
      tagId: tag.tagId,
      metaId: tag.metaId,
      sourceMediaId: 0,
      name: tag.name,
      icon: tag.icon,
      color: tag.color,
    }, mediaItem.value.id, 'copy')
    if (result.ok) added++
    else if (result.reason !== 'already_had' && result.reason !== 'same_card') failed++
  }

  const filePath = mediaItem.value?.path
  if (added > 0) {
    setNotification({
      type: 'success',
      text: t('notifications_text.tags_added_count', {count: added}),
      filePath,
    })
    return
  }
  if (failed > 0) {
    setNotification({
      type: 'error',
      text: t('items.tag_transfer_failed'),
      filePath,
    })
    return
  }
  setNotification({
    type: 'info',
    text: t('items.tag_already_on_card', {name: tags[0]?.name || ''}),
    filePath,
  })
}

// The focus frame steps aside while the context menu is open: the menu shows its own target.
const isInspectorFocused = computed(() =>
  !contextMenuStore.show
  && inspectorClickMode.value
  && !itemsStore.isSelect
  && itemsStore.selection.length === 1
  && is_selected.value,
)

const isKeyboardCursor = computed(() =>
  !contextMenuStore.show
  && itemsStore.isSelect
  && itemsStore.selected_last != null
  && Number(itemsStore.selected_last) === Number(props.item.id),
)

const isNowPlaying = computed(() => props.type === 'media' && isMediaNowPlaying(props.item.id))

const is_context_target = computed(() => {
  return contextMenuStore.show
    && contextMenuStore.targetNestedTagId == null
    && contextMenuStore.targetItemId != null
    && Number(contextMenuStore.targetItemId) === Number(props.item.id)
})

const card_color = computed(() => {
  // Media cards must stay uncolored; only tag category cards may use a tint.
  if (props.type !== 'tag' || !props.meta?.color) return ''
  const color = tagChipColor.value
  return color ? hexToRgba(color, 9) : ''
})

const is_rating_active = computed(() => {
  return props.type === 'tag' ? props.meta?.rating : true
})

const is_favorite_active = computed(() => {
  return props.type === 'tag' ? props.meta?.favorite : true
})

const getChipSize = computed(() => {
  switch (Math.round(itemsStore.size)) {
    case 1:
      return 'x-small'
    case 2:
      return 'small'
    case 4:
      return 'large'
    case 5:
      return 'x-large'
    default:
      return 'default'
  }
})

const stopSmoothScroll = (event: MouseEvent) => {
  if (event.button != 1) return
  event.preventDefault()
  event.stopPropagation()
}

const onItemMouseDown = (event: MouseEvent) => {
  stopSmoothScroll(event)
  if (event.button !== 0 || !isMediaDragEnabled.value) return

  const startX = event.clientX
  const startY = event.clientY
  const onMove = (moveEvent: MouseEvent) => {
    if (Math.hypot(moveEvent.clientX - startX, moveEvent.clientY - startY) < 5) return
    armEditClickSuppress()
    cleanup()
  }
  const cleanup = () => {
    window.removeEventListener('mousemove', onMove, true)
    window.removeEventListener('mouseup', cleanup, true)
  }
  window.addEventListener('mousemove', onMove, true)
  window.addEventListener('mouseup', cleanup, true)
}

const editItem = () => {
  if (suppressEditClicks) return
  if (isMediaPageItem(props.item, props.type)) {
    dialogsStore.editMedia(props.item, resolvedMediaType.value ?? undefined)
  } else if (isTagPageItem(props.item, props.type) && props.meta) {
    dialogsStore.editTag(props.item, props.meta)
  }
}

const focusClickedCard = () => {
  itemsStore.focusForInspector(props.item)
}

const handleCardActivate = (e?: MouseEvent) => {
  if (itemsStore.isSelect) {
    toggleSelect(e ?? null)
    return
  }

  if (inspectorClickMode.value) {
    if (e && (e.ctrlKey || e.metaKey || e.shiftKey)) {
      toggleSelect(e)
      return
    }
    focusClickedCard()
    return
  }

  editItem()
}

const showContextMenu = (e: MouseEvent) => {
  e.preventDefault()

  if (contextMenuRetargetsSelection(
    itemsStore.isSelect,
    itemsStore.selectedIds.has(Number(props.item.id)),
  )) {
    itemsStore.selectSingle(props.item)
    if (route.path === '/folders') useFsBrowseSelection().clearSelection()
  }

  const {getContextMenu} = useItemContextMenu(
    props.item,
    props.type,
    props.meta,
    is_file_exists.value,
    emit,
  )

  const content = getContextMenu()

  contextMenu.value.showContextMenu({
    content: content as ContextMenuEntry[],
    selectionCount: itemsStore.isSelect && itemsStore.selection.length > 1
      ? itemsStore.selection.length
      : 0,
    x: e.clientX,
    y: e.clientY,
    tagMeta: props.meta,
    targetItemId: props.item.id,
    // Lets the menu show the media details for cards outside the items list (folder browser).
    detailMedia: props.type === 'media' ? props.item as MediaItem : null,
  })
}

const toggleSelect = (e: MouseEvent | null) => {
  if (route.path === '/folders') toggleMixedGridSelection({kind: 'media', id: props.item.id}, e)
  else itemsStore.toggleSelect(e, props.item)
}

// In select mode any click inside the card only toggles its selection:
// rating stars, the favorite heart, pinned meta and preview controls sit above
// the select overlay, so intercept in the capture phase before they react.
const onSelectModeClickCapture = (e: MouseEvent) => {
  if (!itemsStore.isSelect) return
  e.stopPropagation()
  e.preventDefault()
  toggleSelect(e)
}

const onSelectModeDblClickCapture = (e: MouseEvent) => {
  if (!itemsStore.isSelect) return
  e.stopPropagation()
  e.preventDefault()
}

watch(isInView, (visible) => {
  const id = Number(props.item.id)
  if (!Number.isFinite(id)) return
  if (visible || props.eagerPreview) markItemVisible(id)
  // Do not hide on the initial false — that races virtual-grid prefetch IDs.
  else if (wasInView.value) markItemHidden(id)
}, { immediate: true })

watch(() => props.eagerPreview, (eager) => {
  const id = Number(props.item.id)
  if (!Number.isFinite(id)) return
  if (eager) markItemVisible(id)
}, { immediate: true })

onMounted(() => {
  bumpMountedItems(1)
})

onBeforeUnmount(() => {
  bumpMountedItems(-1)
  markItemHidden(Number(props.item.id))
  // Virtual grids unmount cards without mouseleave — drop floating hover chrome.
  hideHoverImage()
  clearEditClickSuppress()
  unsubscribeMediaTagDrag?.()
  unsubscribeMediaTagDrag = null
})

watch(
  () => [wasInView.value, mediaItem.value?.path, Boolean(mediaItem.value?.hasCopies)] as const,
  ([visible, path, hasCopies]) => {
    if (!visible || !path) return
    const checkKey = hasCopies ? `${path}#copies` : path
    if (checkedFilePath.value === checkKey) return

    checkedFilePath.value = checkKey
    // Original first; a copy is consulted only if it is missing (network copy => always shown).
    void isMediaFileAvailable(mediaItem.value, checkPathExists).then((exists) => {
      if (checkedFilePath.value !== checkKey) return
      is_file_exists.value = exists
    })
  },
)

watch(
  () => mediaItem.value?.path ?? null,
  (path) => {
    if (path !== checkedFilePath.value) {
      checkedFilePath.value = null
      is_file_exists.value = true
    }
  },
)
</script>
<style scoped>
.item .description .item-title > span.numbered-title {
  display: flex;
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
  flex: 1 1 0;
}
</style>
