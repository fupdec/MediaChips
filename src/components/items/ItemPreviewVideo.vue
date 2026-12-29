<template>
  <div :class="[hostClasses, {'video-preview-host--frames': hasFrameHover}]">
    <!-- CARD VIEW -->
    <div
      v-if="isViewCard && showCardAnchor"
      ref="cardAnchorRef"
      class="video-preview-host__anchor"
      aria-hidden="true"
    >
      <v-img
        :transition="IMG_NO_TRANSITION"
        v-if="showThumbImage"
        :key="thumbDisplayKey"
        :src="thumb || undefined"
        cover
        class="video-preview-host__anchor-thumb"
      />
    </div>

    <Teleport to="body" :disabled="!useBigPreviewPortal">
      <v-responsive
        v-if="isViewCard"
        ref="previewRef"
        v-ripple="gridBigPreview.isExpanded.value ? false : { class: `text-primary` }"
        :aspect-ratio="containerAspect"
        class="video-preview-container"
        :class="[previewContainerClasses, { 'timeline-preview-active': timelineMounted, 'timeline-preview-leaving': timelineLeaving, 'is-grid-fallback': isGridFallbackActive, 'video-preview-container--chrome-hidden': chromeHidden, 'video-preview-container--darwin-electron': isDarwinElectron && !isDarwinFullscreen }]"
        :style="previewAppearStyle"
        @blur="handlePreviewBlur"
        @click="handlePreviewClick"
        @dblclick.stop="handlePreviewDblClick"
        @contextmenu="handlePreviewContextMenu"
        @mousedown="handlePreviewMouseDown"
        @mouseleave="onPreviewMouseLeave"
        @mousemove="onPreviewMouseMove"
        @mouseenter="onPreviewMouseEnter"
      >
      <div
        v-if="showStaticGridPoster"
        class="thumb thumb--grid-frame"
        :class="{'thumb--cover': useCoverThumb}"
        @click.stop="handleMediaClick"
        @dblclick.stop="handlePreviewDblClick"
      >
        <div
          class="grid-sprite-frame"
          :style="staticGridFrameStyle"
        >
          <div
            class="grid-sprite-sheet"
            :style="staticGridSheetStyle"
          />
        </div>
      </div>
      <v-img
        :transition="IMG_NO_TRANSITION"
        v-else-if="showThumbImage"
        :key="thumbDisplayKey"
        :aspect-ratio="gridBigPreview.isVisual.value ? undefined : containerAspect"
        :src="thumb || undefined"
        class="thumb"
        :class="{'thumb--cover': useCoverThumb}"
        :contain="!useCoverThumb"
        :cover="useCoverThumb"
        @click.stop="handleMediaClick"
        @dblclick.stop="handlePreviewDblClick"
        @load="onThumbLoad"
        @error="onThumbError"
      />
      <MediaThumbPlaceholder
        v-else-if="previewActive && isThumbMissing"
        type="video"
        :file-path="media?.path"
        class="thumb"
        @click.stop="handleMediaClick"
        @dblclick.stop="handlePreviewDblClick"
      />
      <div
        v-else
        class="thumb thumb--placeholder"
        aria-hidden="true"
      />

      <div
        v-if="showEmbeddedPlayHint"
        class="embedded-play-hint"
      >
        <v-icon color="white" size="48">mdi-play</v-icon>
      </div>

      <div v-if="!isCompactHost && !isImageOnlyView && hasDuration" class="duration">{{ duration }}</div>

      <div
        v-if="!isCompactHost && !isImageOnlyView && hasResolution && settingsStore.show_thumb_resolution === '1'"
        class="resolution resolution--dot"
        :data-quality="qualityTone"
      >
        <span class="resolution__dot" aria-hidden="true" />
        <div
          :class="qualityTone"
          class="text"
        >
          {{ quality }}
        </div>
        <div class="value">
          {{ height }}
        </div>
      </div>

      <!-- PREVIEW UNAVAILABLE NOTICE (from <video> playback errors only) -->
      <div
        v-if="showPreviewUnavailableNotice"
        class="preview-unavailable-notice"
        @click.stop="handleMediaClick"
        @dblclick.stop="handlePreviewDblClick"
        @contextmenu="handlePreviewContextMenu"
      >
        <v-icon size="18" class="preview-unavailable-notice__icon">mdi-alert-outline</v-icon>
        <span>{{ t('player.preview_format_unavailable') }}</span>
      </div>

      <div
        v-if="showRemoteSourceBadge"
        class="item-remote-source-badge"
        :title="remoteSourceTitle"
      >
        <v-icon size="14" :icon="remoteSourceIcon" />
      </div>

      <!-- VIDEO PREVIEW -->
      <div
        v-if="showVideoPreview && !playbackError"
        class="preview"
        @click.stop="handleMediaClick"
        @dblclick.stop="handlePreviewDblClick"
        @contextmenu="handlePreviewContextMenu"
      >
        <video
          ref="videoRef"
          :muted="muted"
          loop
          playsinline
          @error="handleVideoError"
          @loadeddata="handleVideoLoaded"
          @timeupdate="handleVideoTimeUpdate"
        />
      </div>

      <div
        v-if="showBigPreviewChrome"
        class="big-preview-chrome"
      >
        <div class="big-preview-chrome__top">
          <div
            v-if="bigPreviewTitle"
            class="big-preview-chrome__title"
            :title="bigPreviewTitle"
          >
            {{ bigPreviewTitle }}
          </div>
          <div v-if="hasResolution" class="big-preview-chrome__meta">
            <span
              class="big-preview-chrome__quality"
              :class="qualityTone"
            >{{ quality }}</span>
            <span class="big-preview-chrome__height">{{ height }}</span>
          </div>
        </div>
        <div class="big-preview-chrome__hint">
          {{ t('media.preview.close_hint') }}
          <span aria-hidden="true"> · </span>
          {{ t('media.preview.options_hint') }}
        </div>
      </div>

      <div
        v-if="showPlaybackTimeline"
        class="preview-playback-timeline"
        :class="{ 'preview-playback-timeline--cinema': showBigPreviewChrome }"
        @click.stop
        @mousedown.stop
        @mousemove.stop="revealChrome"
        @mouseenter="holdChrome"
        @mouseleave="releaseChrome"
      >
        <div class="preview-playback-timeline__row">
          <v-btn
            v-if="showBigPreviewChrome"
            class="preview-mute-btn"
            icon
            variant="flat"
            size="small"
            :aria-label="muted ? t('media.preview.unmute') : t('media.preview.mute')"
            @click.stop="togglePreviewMute"
          >
            <v-icon>{{ muted ? 'mdi-volume-off' : 'mdi-volume-high' }}</v-icon>
          </v-btn>
          <div
            ref="timelineTrackRef"
            class="preview-playback-timeline__track"
            @click.stop="onTimelineTrackClick"
            @mousedown.stop="onTimelineTrackMouseDown"
          >
            <div
              class="preview-playback-timeline__fill"
              :style="{ width: `${playbackTimelinePercent}%` }"
            >
              <span
                v-if="showBigPreviewChrome"
                class="preview-playback-timeline__knob"
              />
            </div>
          </div>
          <div class="preview-playback-timeline__time">
            <v-chip
              class="preview-playback-timeline__chip"
              color="black"
              density="compact"
              size="small"
              theme="dark"
              variant="flat"
            >
              {{ playbackTimelineTimeLabel }}
            </v-chip>
          </div>
        </div>
      </div>

      <!-- TIMELINE PREVIEW -->
      <div
        v-if="timelineMounted"
        :class="{ 'no-frame': !hoverFramesReady, 'timeline--leaving': timelineLeaving }"
        class="timeline"
        @click.stop="handleMediaClick"
        @dblclick.stop="handlePreviewDblClick"
      >
        <!-- Until the frames are ready the poster below stays visible. -->
        <div v-if="!timelineLeaving && !hoverGridSheetStyle && (isTaskRunning || gridLoading)"
          class="text-gen">
          <v-progress-circular
            indeterminate
            color="white">
            <v-icon size="small">mdi-image</v-icon>
          </v-progress-circular>
        </div>

        <div
          v-if="hoverFramesReady && hoverGridSheetStyle && hoverGridFrameStyle"
          class="timeline-frames"
        >
          <div
            class="grid-sprite-frame"
            :style="hoverGridFrameStyle"
          >
            <div
              class="grid-sprite-sheet"
              :style="hoverGridSheetStyle"
            />
          </div>
        </div>

        <div class="sections">
          <div
            v-for="frameIndex in GRID_FRAME_INDEXES"
            :key="frameIndex"
            class="section"
            :class="{
              'section--passed': frameIndex < hoverFrameIndex,
              'section--active': frameIndex === hoverFrameIndex,
            }"
            :style="{'--bar-index': frameIndex}"
            @mouseover="setHoverFrameIndex(frameIndex)"
          >
            <div
              class="section__seek"
              :title="getFrameSeekTitle(frameIndex)"
              @click.stop="onFrameSeekClick(frameIndex, $event)"
            />
          </div>
        </div>
      </div>
    </v-responsive>
    </Teleport>

    <!-- BIG PREVIEW ANIMATION -->
    <v-responsive
      v-if="bigPreviewAnimation && isHovered && !playbackError && !isCompactHost && !showVideoPreview"
      :aspect-ratio="containerAspect"
      class="big-preview-plug"
    >
      <v-card
        class="d-flex align-center justify-center"
        color="black"
        height="100%"
        variant="flat"
      >
        <v-progress-circular indeterminate
          color="white">
          <v-icon>mdi-play</v-icon>
        </v-progress-circular>
      </v-card>
    </v-responsive>

    <!-- TIMELINE VIEW -->
    <div v-if="isViewTimeline">
      <div
        ref="storyRef"
        v-ripple="{ class: `text-primary` }"
        class="story"
        @click="play"
        @dblclick.stop="handlePreviewDblClick"
        @mouseleave="stopScrollStory"
        @mousemove.capture="scrollStory"
      >
        <div v-if="showFramesInProgressMessage"
          class="message">
          <v-sheet>{{ t('media.preview.frames_in_progress') }}</v-sheet>
        </div>

        <div class="story-header">
          <div
            v-if="hasResolution && settingsStore.show_thumb_resolution === '1'"
            class="resolution"
            :data-quality="qualityTone"
          >
            <div
              :class="qualityTone"
              class="text"
            >
              {{ quality }}
            </div>
            <div class="value">{{ height }}</div>
          </div>
          <div
            class="story-title"
            :title="media.name"
          >
            {{ media.name }}
          </div>
        </div>

        <div
          ref="storyWrapperRef"
          :class="{ hovered: isHovered }"
          class="wrapper"
        >
          <div
            v-for="frameIndex in GRID_FRAME_INDEXES"
            :key="frameIndex"
            class="frame"
          >
            <div
              v-if="storyFrameStyles[frameIndex]"
              class="grid-sprite-frame"
              :style="storyFrameStyles[frameIndex]"
            />
            <div v-if="hasDuration" class="duration">{{ getGridFrameDuration(frameIndex) }}</div>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import {IMG_NO_TRANSITION} from '@/utils/imgTransition'
import {isRemoteMediaPath} from '@shared/remoteMedia'
import {warmDisplayImageUrl} from '@/utils/probeImageUrl'
import {resolveGridSpriteDisplayUrl} from '@/utils/thumbSource'
import {ref, computed, watch, onBeforeUnmount} from 'vue'
import type {ComponentPublicInstance} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {useSettingsStore} from '@/stores/settings'
import {useTasksStore} from '@/stores/tasks'
import {useContextMenu} from '@/stores/contextMenu'
import {useEventBus} from '@/utils/eventBus'
import {useItemsListSync} from '@/composable/itemsListSync'
import {typedApi} from '@/services/typedApi'
import {invalidateVideoThumbCaches} from '@/utils/thumbDisplayCache'
import {GRID_FRAME_INDEXES, PREVIEW_CONTAINER_ASPECT_RATIO, pickGridFrameIndex, isNearPreviewContainerAspect} from '@/utils/gridSprite'
import {setNotification} from '@/services/notificationService'
import {getReadableDuration} from '@/services/formatUtils'
import {setOption} from '@/services/settingsService'
import {isImageOnlyItemsView} from '@/utils/itemsView'
import {buildVideoGridTaskParams} from '@shared/videoPreview'
import {useHoverPreviewPlayback} from '@/composable/useHoverPreviewPlayback'
import {useBigPreviewChromeIdle} from '@/composable/useBigPreviewChrome'
import {useItemPreviewBigPreviewSession} from '@/composable/useItemPreviewBigPreviewSession'
import {useItemPreviewCardActions} from '@/composable/useItemPreviewCardActions'
import {useItemPreviewContextMenu} from '@/composable/useItemPreviewContextMenu'
import {resolveHoverMode, useItemPreviewDisplay} from '@/composable/useItemPreviewDisplay'
import {findPreviewOverlayHost, useItemPreviewHoverSession} from '@/composable/useItemPreviewHoverSession'
import {useItemPreviewLifecycle} from '@/composable/useItemPreviewLifecycle'
import {useItemPreviewTimelineFrames} from '@/composable/useItemPreviewTimelineFrames'
import {useLingering} from '@/composable/useLingering'
import {useStaticGridPoster} from '@/composable/useStaticGridPoster'
import {useVideoBigPreview} from '@/composable/useVideoBigPreview'
import {useVideoPreviewThumb} from '@/composable/useVideoPreviewThumb'
import {useMainWindowFullscreen} from '@/composable/useMainWindowFullscreen'
import {detectAppPlatform} from '@/composable/useAppPlatform'
import type {MediaItem} from '@/types/stores'
import MediaThumbPlaceholder from '@/components/items/MediaThumbPlaceholder.vue'
import type {HoverSessionTimeoutMap} from '@/composable/useItemPreviewHoverSession'

const props = withDefaults(defineProps<{
  media: MediaItem
  isFileExists: boolean
  previewHost?: 'grid' | 'embedded' | 'compact'
  inlinePlayback?: boolean
  previewActive?: boolean
  thumbUrl?: string
  previewStartTime?: number
  previewEndTime?: number | null
  playTime?: number
  /** Picture ratio set for a custom section. */
  previewAspect?: number | null
}>(), {
  previewHost: 'grid',
  previewActive: true,
  thumbUrl: undefined,
  previewEndTime: undefined,
  playTime: undefined,
  previewAspect: null,
})

const emit = defineEmits<{
  'update-big-preview': [value: boolean]
  play: []
}>()

const store = useAppStore()
const itemsStore = useItemsStore()
const settingsStore = useSettingsStore()
const tasksStore = useTasksStore()
const contextMenuStore = useContextMenu()
const eventBus = useEventBus()
const listSync = useItemsListSync()
const {t} = useI18n()
const gridBigPreview = useVideoBigPreview()

/* macOS — avoid overlapping traffic-light window controls in Electron */
const platform = detectAppPlatform()
const isDarwinElectron = computed(() => platform.isMac && platform.isElectron)
const {isFullscreen: isDarwinFullscreen} = useMainWindowFullscreen()

const isRemoteVideo = computed(() => isRemoteMediaPath(props.media.path))

// Only local files can play on hover. A saved grid can still work offline.
const gridFallbackAvailable = ref(false)
const useLocalCopy = computed(() =>
  isRemoteVideo.value && Boolean(props.media.hasCopies) && settingsStore.videoPreviewHover === 'video',
)
const hasVideoSource = computed(() => useLocalCopy.value || (props.isFileExists && !isRemoteVideo.value))
const localVideoAvailable = computed(() =>
  hasVideoSource.value && !playbackError.value,
)
const effectiveHoverMode = computed(() => resolveHoverMode(
  settingsStore.videoPreviewHover, localVideoAvailable.value, gridFallbackAvailable.value,
))
const isGridFallbackCandidate = computed(() =>
  !localVideoAvailable.value
  && (settingsStore.videoPreviewHover === 'video' || settingsStore.videoPreviewHover === 'timeline'),
)
const isGridFallbackActive = computed(() =>
  !localVideoAvailable.value && effectiveHoverMode.value === 'timeline',
)
const canHoverPreview = computed(() => effectiveHoverMode.value !== 'none')
/** Hover shows the frame strip: overlays make room for its bars. */
const hasFrameHover = computed(() => canHoverPreview.value && effectiveHoverMode.value === 'timeline')
const remoteSourceKinds = computed((): string[] => {
  try {
    const tokens = JSON.parse(props.media.sourceTokens || '[]')
    return Array.isArray(tokens)
      ? tokens.filter((token) => ['nas', 'gdrive', 'onedrive', 'dropbox', 'web'].includes(token))
      : []
  } catch {
    return []
  }
})
const showRemoteSourceBadge = computed(() =>
  settingsStore.show_remote_source_badge === '1'
  && isRemoteVideo.value && !isCompactHost.value && !isImageOnlyView.value,
)
const remoteSourceIcon = computed(() => {
  const kind = remoteSourceKinds.value[0]
  if (kind === 'gdrive') return 'mdi-google-drive'
  if (kind === 'dropbox') return 'mdi-dropbox'
  if (kind === 'onedrive') return 'mdi-microsoft-onedrive'
  if (kind === 'web') return 'mdi-web'
  return 'mdi-server-network'
})
const remoteSourceTitle = computed(() => {
  const kind = remoteSourceKinds.value[0]
  const sourceLabel = kind
    ? t(`sources.catalog.kinds.${kind}`)
    : t('sources.catalog.kinds.nas')
  const availability = props.media.availability
    ? t(`sources.catalog.states.${props.media.availability}`)
    : t('sources.catalog.states.unknown')
  return `${sourceLabel}: ${availability}`
})

const hasFixedPreviewTime = computed(() => props.previewStartTime != null)
const isEmbeddedHost = computed(() => props.previewHost === 'embedded')
const isCompactHost = computed(() => props.previewHost === 'compact')
const containerAspect = computed(() => props.previewAspect ?? PREVIEW_CONTAINER_ASPECT_RATIO)
const isImageOnlyView = computed(() => isImageOnlyItemsView(itemsStore.view))
const isViewCard = computed(() =>
  isEmbeddedHost.value
  || isCompactHost.value
  || Number(itemsStore.view) === 1
  || Number(itemsStore.view) === 5
  || isImageOnlyView.value,
)
const isViewTimeline = computed(() =>
  !isEmbeddedHost.value && Number(itemsStore.view) === 2,
)

const isMounted = ref(false)
let initTimelineFrames: (options?: {force?: boolean}) => Promise<void> = async () => {}

const {
  thumb,
  thumbDisplayKey,
  pauseOffscreenThumb,
  resolveThumbFallback,
  getStaticPreviewSubfolder,
  onThumbLoad,
  onThumbError,
  loadThumb,
  getImg,
  requestThumb,
  runImageProbe,
} = useVideoPreviewThumb({
  media: () => props.media,
  previewActive: () => props.previewActive,
  isFileExists: () => props.isFileExists,
  thumbUrl: () => props.thumbUrl,
  isViewCard: () => isViewCard.value,
  isEmbeddedHost: () => isEmbeddedHost.value,
  isMounted: () => isMounted.value,
  mediaPath: () => store.mediaPath,
  onThumbRefreshed: ({shouldRegenerate}) => {
    if (isViewTimeline.value && shouldRegenerate) {
      void initTimelineFrames({force: true})
    }
  },
})

/**
 * Match image cards: only keep VImg while the card is in the preview band.
 * Keeping it after the first show left decoded bitmaps resident for every card
 * that had entered the 800px lazy margin until RetainedItem suspended (~1600px),
 * which dominated Electron renderer RSS after long video-grid scrolls.
 */
const isThumbMissing = computed(() => Boolean(thumb.value?.includes('unavailable.png')))
const showThumbImage = computed(() => props.previewActive && Boolean(thumb.value) && !isThumbMissing.value)

const previewRef = ref<ComponentPublicInstance | null>(null)
const cardAnchorRef = ref<HTMLElement | null>(null)
const timelineTrackRef = ref<HTMLElement | null>(null)
const storyRef = ref<HTMLElement | null>(null)
const storyWrapperRef = ref<HTMLElement | null>(null)
const isHovered = ref(false)
const timeouts: HoverSessionTimeoutMap = {}
const isShrinking = ref(false)

const getPreviewEl = (): HTMLElement | null => {
  const instance = previewRef.value
  return (instance?.$el as HTMLElement | undefined) ?? null
}

const mediaWidth = computed(() => Number(props.media.width) || 0)
const mediaHeight = computed(() => Number(props.media.height) || 0)
const mediaDuration = computed(() => Number(props.media.duration) || 0)
const hasDuration = computed(() => Number.isFinite(mediaDuration.value) && mediaDuration.value > 0)
const hasResolution = computed(() =>
  Number.isFinite(mediaWidth.value) && mediaWidth.value > 0
  && Number.isFinite(mediaHeight.value) && mediaHeight.value > 0,
)
const isTaskRunning = computed(() =>
  tasksStore.list.find(task => task.key === 'generating_grid_images'),
)

const {
  videoRef,
  progress,
  playbackTime,
  playbackError,
  allowHoverVideoElement,
  hoverPreviewReady,
  hoverPreviewPending,
  changePreviewTime,
  handleVideoError,
  handleVideoLoaded,
  handleVideoTimeUpdate,
  applyPreviewTimeFromPointer,
  seekPreviewFromTimeline,
  beginTimelineScrub,
  endTimelineScrub,
  applyFixedPreviewTime,
  scheduleHoverPreviewUi,
  syncPreviewVideoPosition,
  hidePreviewVideoImmediately,
  finalizePreviewStop,
  cancelHoverPlayback,
  clearPreviewDelayTimer,
  stopPreviewLiveTranscode,
  teardownWhenPreviewHidden,
  invalidateOnPlaybackError,
} = useHoverPreviewPlayback({
  useLocalCopy,
  mediaId: () => Number(props.media.id),
  mediaDuration: () => mediaDuration.value,
  isFileExists: () => canHoverPreview.value,
  videoPreviewHover: () => effectiveHoverMode.value,
  previewStartTime: () => props.previewStartTime,
  previewEndTime: () => props.previewEndTime,
  hasFixedPreviewTime: () => hasFixedPreviewTime.value,
  isHovered: () => isHovered.value,
  isPreviewVisible: () => showVideoPreview.value,
  getPreviewEl,
  showPlaybackTimeline: () => showPlaybackTimeline.value,
  isBigPreviewVisual: () => gridBigPreview.isVisual.value,
  onHoverPreviewReady: () => scheduleBigPreviewAfterHoverReady(),
})

const pausePreviewVideoOnly = () => {
  if (videoRef.value) {
    try {
      videoRef.value.pause()
    } catch (error) {
      console.error(error)
    }
  }
}

const {
  bigPreviewAnimation,
  bigPreviewMenuActive,
  holdPreviewVideoDuringCollapse,
  collapsePreviewFading,
  isBigPreviewOpen,
  clearCinemaTimeout,
  scheduleBigPreviewAfterHoverReady,
  closeGridBigPreview,
  resetBigPreviewOpen,
  resetPreviewContainer,
  applyBigPreviewMetrics,
  shouldKeepBigPreviewOpen,
  hasActivePreviewState,
} = useItemPreviewBigPreviewSession({
  gridBigPreview,
  getPreviewEl,
  getCardAnchorEl: () => cardAnchorRef.value,
  isHovered: () => isHovered.value,
  isShrinking: () => isShrinking.value,
  isFileExists: () => props.isFileExists,
  playbackError: () => playbackError.value,
  hoverPreviewReady: () => hoverPreviewReady.value,
  isVideoPreviewEnabled: () => effectiveHoverMode.value === 'video' && canHoverPreview.value,
  mediaWidth: () => mediaWidth.value,
  mediaHeight: () => mediaHeight.value,
  isContextMenuOpen: () => contextMenuStore.show,
  hidePreviewVideoImmediately,
  pausePreviewVideoOnly,
  onBigPreviewChange: (open) => emit('update-big-preview', open),
})

const {
  handleMouseEnter,
  handleMouseMove,
  handleMouseLeave,
  stopPlayingPreview,
} = useItemPreviewHoverSession({
  mediaId: () => Number(props.media.id),
  isFileExists: () => canHoverPreview.value,
  isHovered,
  isShrinking,
  playbackError,
  gridBigPreview,
  bigPreviewAnimation,
  bigPreviewMenuActive,
  holdPreviewVideoDuringCollapse,
  collapsePreviewFading,
  timeouts,
  hasFixedPreviewTime: () => hasFixedPreviewTime.value,
  requestThumb,
  getPreviewEl,
  clearCinemaTimeout,
  clearPreviewDelayTimer,
  cancelHoverPlayback,
  hidePreviewVideoImmediately,
  stopPreviewLiveTranscode,
  finalizePreviewStop,
  scheduleHoverPreviewUi,
  applyFixedPreviewTime,
  applyPreviewTimeFromPointer,
  closeGridBigPreview,
  resetPreviewContainer,
  shouldKeepBigPreviewOpen,
  hasActivePreviewState,
  isHoverVideoArmed: () => allowHoverVideoElement.value,
  hoverPreviewReady,
  isBigPreviewOpen,
  onBigPreviewChange: (open) => emit('update-big-preview', open),
  clearContextMenu: () => {
    contextMenuStore.show = false
  },
})

const {
  muted,
  bigPreviewSize,
  quality,
  qualityTone,
  height,
  duration,
  mediaAspectRatio,
  showVideoPreview,
  showTimelinePreview,
  showPreviewUnavailableNotice,
  previewAppearStyle,
  showCardAnchor,
  useBigPreviewPortal,
  hostClasses,
  previewContainerClasses,
  showEmbeddedPlayHint,
  showBigPreviewChrome,
  showPlaybackTimeline,
  playbackTimelinePercent,
  playbackTimelineTimeLabel,
} = useItemPreviewDisplay({
  previewHost: () => props.previewHost,
  isFileExists: () => hasVideoSource.value || props.isFileExists,
  isEmbeddedHost: () => isEmbeddedHost.value,
  isViewCard: () => isViewCard.value,
  videoPreviewHover: () => effectiveHoverMode.value,
  allowTimelineWithoutFile: () => isGridFallbackActive.value,
  playSoundOnVideoPreview: () => settingsStore.play_sound_on_video_preview,
  bigVideoPreviewSize: () => settingsStore.big_video_preview_size,
  delayVideoPreview: () => settingsStore.delayVideoPreview,
  mediaWidth: () => mediaWidth.value,
  mediaHeight: () => mediaHeight.value,
  mediaDuration: () => mediaDuration.value,
  progress: () => progress.value,
  playbackTime: () => playbackTime.value,
  // Keep the poster unobstructed while probing the grid and if it is missing.
  playbackError: () => playbackError.value && !isGridFallbackActive.value && !showThumbImage.value && !showStaticGridPoster.value,
  isHovered: () => isHovered.value,
  isShrinking: () => isShrinking.value,
  hoverPreviewReady: () => hoverPreviewReady.value,
  hoverPreviewPending: () => hoverPreviewPending.value,
  allowHoverVideoElement: () => allowHoverVideoElement.value,
  holdPreviewVideoDuringCollapse: () => holdPreviewVideoDuringCollapse.value,
  collapsePreviewFading: () => collapsePreviewFading.value,
  bigPreviewAnimation: () => bigPreviewAnimation.value,
  isBigPreviewOpen: () => isBigPreviewOpen.value,
  gridBigPreview,
})

// Fill edge-to-edge when the video is close to the card ratio; letterbox the rest.
const useCoverThumb = computed(() =>
  isCompactHost.value
  || gridBigPreview.isVisual.value
  || isNearPreviewContainerAspect(mediaAspectRatio.value, containerAspect.value),
)

const {
  frameStyle: staticGridFrameStyle,
  sheetStyle: staticGridSheetStyle,
  showStaticGridPoster,
} = useStaticGridPoster({
  media: () => props.media,
  mediaPath: () => store.mediaPath,
  mediaAspectRatio: () => mediaAspectRatio.value,
  containerAspectRatio: () => containerAspect.value,
  previewActive: () => props.previewActive,
  isMounted: () => isMounted.value,
})

const bigPreviewTitle = computed(() => String(props.media.name || '').trim())

const {
  chromeHidden,
  revealChrome,
  holdChrome,
  releaseChrome,
} = useBigPreviewChromeIdle(showBigPreviewChrome)

const onPreviewMouseMove = (e: MouseEvent) => {
  handleMouseMove(e)
  changePreviewTime(e)
  revealChrome()
}

const seekCinemaTimeline = (e: Pick<MouseEvent, 'clientX'>) => {
  seekPreviewFromTimeline(e, timelineTrackRef.value, showBigPreviewChrome.value)
}

const onTimelineTrackClick = (e: MouseEvent) => {
  seekCinemaTimeline(e)
}

const onTimelineScrubMove = (e: MouseEvent) => {
  seekCinemaTimeline(e)
}

const stopTimelineScrub = () => {
  endTimelineScrub()
  window.removeEventListener('mousemove', onTimelineScrubMove)
  window.removeEventListener('mouseup', stopTimelineScrub)
}

const onTimelineTrackMouseDown = (e: MouseEvent) => {
  if (!showBigPreviewChrome.value || e.button !== 0) return
  e.preventDefault()
  beginTimelineScrub()
  seekCinemaTimeline(e)
  window.addEventListener('mousemove', onTimelineScrubMove)
  window.addEventListener('mouseup', stopTimelineScrub)
}

/** The frame layer outlives the hover to play its way out (see `.timeline--leaving`). */
const TIMELINE_LEAVE_MS = 260
const timelinePresent = useLingering(showTimelinePreview, TIMELINE_LEAVE_MS)
const timelineMounted = computed(() =>
  showTimelinePreview.value || (timelinePresent.value && !gridBigPreview.isVisual.value),
)
/** Set right on mouseleave: the hover itself ends after a grace delay, too late for the exit. */
const pointerLeftFrames = ref(false)
const timelineLeaving = computed(() =>
  timelineMounted.value && (pointerLeftFrames.value || !showTimelinePreview.value),
)
watch(showTimelinePreview, (active) => {
  if (active) pointerLeftFrames.value = false
})

const {
  hoverFrameIndex,
  hoverFramesReady,
  getGridFrameDuration,
  getGridFrameSeekTime,
  hoverGridFrameStyle,
  hoverGridSheetStyle,
  storyFrameStyles,
  gridLoading,
  showFramesInProgressMessage,
  setHoverFrameIndex,
  scrollStory,
  stopScrollStory,
  initFrames,
  clearTimelineFrames,
} = useItemPreviewTimelineFrames({
  media: () => props.media,
  isFileExists: () => canHoverPreview.value,
  isMounted: () => isMounted.value,
  isViewTimeline: () => isViewTimeline.value,
  showTimelinePreview: () => showTimelinePreview.value,
  keepHoverFrames: () => timelineMounted.value,
  mediaDuration: () => mediaDuration.value,
  durationLabel: () => duration.value,
  mediaAspectRatio: () => mediaAspectRatio.value,
  containerAspectRatio: () => containerAspect.value,
  isTaskRunning: () => isTaskRunning.value,
  mediaPath: () => store.mediaPath,
  itemsView: () => itemsStore.view,
  previewActive: () => props.previewActive,
  thumb: () => thumb.value,
  resolveThumbFallback,
  getImg,
  runImageProbe,
  warmImage: warmDisplayImageUrl,
  createGrid: (input, output) => typedApi.taskCreateGrid(buildVideoGridTaskParams(input, output)),
  getStoryEl: () => storyRef.value,
  getStoryWrapperEl: () => storyWrapperRef.value,
  onUpdateVideoFrames: (handler) => eventBus.on('updateVideoFrames', handler),
  offUpdateVideoFrames: (handler) => eventBus.off('updateVideoFrames', handler),
  onViewLeaveTimeline: () => {
    void getImg()
  },
})

initTimelineFrames = initFrames

// Grid fallback: the sprite is checked on hover (never generated — no source file).
let pointerInsidePreview = false
let gridFallbackProbe: Promise<boolean> | null = null

const checkGridFallback = (): Promise<boolean> => {
  if (!isGridFallbackCandidate.value) return Promise.resolve(false)
  if (gridFallbackAvailable.value) return Promise.resolve(true)
  if (gridFallbackProbe) return gridFallbackProbe

  const id = props.media.id
  const url = id == null ? null : resolveGridSpriteDisplayUrl(store.mediaPath, id)
  if (!url) return Promise.resolve(false)

  gridFallbackProbe = runImageProbe(url)
    .catch(() => false)
    .then((exists) => {
      if (props.media.id !== id || !isGridFallbackCandidate.value) return false
      gridFallbackAvailable.value = exists
      return exists
    })
    .finally(() => {
      gridFallbackProbe = null
    })
  return gridFallbackProbe
}

watch(() => [props.media.id, props.media.path, props.isFileExists], () => {
  gridFallbackAvailable.value = false
})

// Hover playback failed while the file exists: look for a grid to show instead.
watch(playbackError, (failed) => {
  if (failed && hasVideoSource.value) void checkGridFallback()
})

/** Start on the frame under the pointer instead of flashing the last shown one. */
const prepareHoverFrames = (e: MouseEvent) => {
  if (!hasFrameHover.value || showTimelinePreview.value) return
  const rect = getPreviewEl()?.getBoundingClientRect()
  if (!rect?.width) return
  setHoverFrameIndex(pickGridFrameIndex((e.clientX - rect.left) / rect.width * 100))
}

const onPreviewMouseEnter = (e: MouseEvent) => {
  stopOverlayHold()
  pointerInsidePreview = true
  pointerLeftFrames.value = false
  prepareHoverFrames(e)
  // Missing local files and remote paths need a grid probe before hover can start.
  const needsGridProbe = isGridFallbackCandidate.value
    && !gridFallbackAvailable.value

  if (!needsGridProbe) {
    handleMouseEnter(e)
    return
  }
  const clientX = e.clientX
  void checkGridFallback().then((exists) => {
    if (exists && pointerInsidePreview) {
      prepareHoverFrames(e)
      handleMouseEnter({clientX} as MouseEvent)
    }
  })
}

let overlayHost: HTMLElement | null = null

const stopOverlayHold = () => {
  overlayHost?.removeEventListener('mouseleave', onOverlayHostLeave)
  overlayHost = null
}

function onOverlayHostLeave() {
  stopOverlayHold()
  pointerInsidePreview = false
  pointerLeftFrames.value = true
  handleMouseLeave()
}

const onPreviewMouseLeave = (e: MouseEvent) => {
  stopOverlayHold()
  // Rating / favorite float over the frames but are siblings of the preview:
  // keep the frames until the pointer leaves the whole poster.
  if (showTimelinePreview.value) {
    overlayHost = findPreviewOverlayHost(getPreviewEl(), e.relatedTarget)
    if (overlayHost) {
      overlayHost.addEventListener('mouseleave', onOverlayHostLeave)
      return
    }
  }
  pointerInsidePreview = false
  pointerLeftFrames.value = true
  handleMouseLeave()
}

onBeforeUnmount(stopOverlayHold)

const clearPreviewResources = () => {
  // Keep the last thumb URL mounted — clearing it mid-load trips a Vuetify VImg bug.
  pauseOffscreenThumb()
  clearTimelineFrames()
}

const refreshGridPreviewIfNeeded = async () => {
  if (isRemoteVideo.value || settingsStore.videoPreviewStatic !== 'grid' || !props.media.path) return

  try {
    await typedApi.taskCreateGrid(buildVideoGridTaskParams(props.media.path, `${props.media.id}.jpg`))
    invalidateVideoThumbCaches(props.media.id)
    itemsStore.refreshThumb(props.media.id, {regenerate: true})
  } catch (error) {
    console.error(error)
  }
}

const {
  togglePreviewMute,
  handlePreviewContextMenu,
  handlePreviewMouseDown,
} = useItemPreviewContextMenu({
  media: () => props.media,
  isFileExists: () => props.isFileExists,
  gridBigPreview,
  bigPreviewMenuActive,
  bigPreviewSize: () => bigPreviewSize.value,
  muted: () => muted.value,
  playSoundOnVideoPreview: () => settingsStore.play_sound_on_video_preview,
  videoRef,
  progress,
  timeouts,
  getPreviewEl,
  getStaticPreviewSubfolder,
  loadThumb,
  applyBigPreviewMetrics,
  mediaPath: () => store.mediaPath,
  translate: t,
  setOption,
  showContextMenu: (payload) => contextMenuStore.showContextMenu(payload),
  isContextMenuOpen: () => contextMenuStore.show,
  setNotification,
  refreshThumb: (mediaId, options) => itemsStore.refreshThumb(mediaId, options),
  syncMediaItem: (mediaId) => {
    listSync.getItemsFromDb({ids: [mediaId], type: 'media'})
  },
  refreshGridPreviewIfNeeded,
})

const {
  handlePreviewClick,
  handleMediaClick,
  handleFrameSeekClick,
  handlePreviewDblClick,
  handlePreviewKeydown,
  handlePreviewBlur,
  play,
} = useItemPreviewCardActions({
  media: () => props.media,
  playTime: () => props.playTime,
  isShrinking: () => isShrinking.value,
  isBigPreviewOpen: () => isBigPreviewOpen.value,
  gridBigPreview,
  bigPreviewMenuActive,
  stopPlayingPreview,
  clearContextMenu: () => {
    contextMenuStore.show = false
  },
  playVideo: (payload) => {
    if (props.inlinePlayback) {
      emit('play')
      return itemsStore.playVideo({...payload, player: 'builtin', inline: true, videos: [payload.video]})
    }
    return itemsStore.playVideo(payload)
  },
  syncMediaItem: (mediaId) => {
    listSync.getItemsFromDb({ids: [mediaId], type: 'media'})
  },
})

const getFrameSeekTitle = (frameIndex: number) => {
  const time = getGridFrameSeekTime(frameIndex)
  if (time == null) return undefined
  return t('media.preview.play_from_frame', {time: getReadableDuration(time)})
}

const onFrameSeekClick = (frameIndex: number, event: MouseEvent) => {
  handleFrameSeekClick(getGridFrameSeekTime(frameIndex), event)
}

watch(() => gridBigPreview.isVisual.value, (visual) => {
  if (visual) {
    window.addEventListener('keydown', handlePreviewKeydown)
    return
  }
  window.removeEventListener('keydown', handlePreviewKeydown)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', handlePreviewKeydown)
  stopTimelineScrub()
})

useItemPreviewLifecycle({
  mediaId: () => Number(props.media.id),
  previewActive: () => props.previewActive,
  isFileExists: () => props.isFileExists,
  isWindowFocused: () => store.window.focused,
  isHovered: () => isHovered.value,
  isMounted,
  thumb: () => thumb.value,
  videoRef,
  playbackError,
  bigPreviewSize: () => bigPreviewSize.value,
  bigPreviewAnimation,
  bigPreviewMenuActive,
  timeouts,
  gridBigPreview,
  hasFixedPreviewTime: () => hasFixedPreviewTime.value,
  previewStartTime: () => props.previewStartTime,
  showVideoPreview: () => showVideoPreview.value,
  isBigPreviewOpen: () => isBigPreviewOpen.value,
  isContextMenuOpen: () => contextMenuStore.show,
  getPreviewEl,
  clearCinemaTimeout,
  resetBigPreviewOpen,
  applyBigPreviewMetrics,
  syncPreviewVideoPosition,
  teardownWhenPreviewHidden,
  invalidateOnPlaybackError,
  stopPlayingPreview,
  hasActivePreviewState,
  requestThumb,
  getImg,
  clearPreviewResources,
  clearContextMenu: () => {
    contextMenuStore.show = false
  },
})
</script>

<style>
.preview {
  position: relative;
}

.thumb--placeholder {
  width: 100%;
  height: 100%;
  aspect-ratio: 16 / 9;
  background-color: #7878782b;
}

.preview-unavailable-notice {
  position: absolute;
  inset: 0;
  z-index: 4;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 12px;
  box-sizing: border-box;
  background: rgba(11, 11, 11, 0.78);
  color: #e16363;
  text-align: center;
  font-size: 12px;
  line-height: 1.35;
  font-weight: 500;
  pointer-events: auto;
  cursor: pointer;
}

.big-preview-plug .v-card {
  border-bottom-left-radius: 0;
  border-bottom-right-radius: 0;
}
</style>
