<template>
  <div
    v-show="shouldShowPreview"
    :style="previewStyle"
    class="preview text-center"
    :class="{
      'preview--time-only': playerStore.isWebVideo,
      'preview--hidden': isPreviewHidden,
    }"
  >
    <div
      v-if="useTimelineFrames && gridFrameStyle"
      :key="gridFrameKey"
      class="preview-frame grid-sprite-frame"
      :style="gridFrameStyle"
    >
      <div
        v-if="gridSheetStyle"
        class="grid-sprite-sheet"
        :style="gridSheetStyle"
      />
    </div>
    <video
      v-else-if="!useTimelineFrames && !playerStore.isWebVideo"
      ref="preview"
      muted
      preload="metadata"
    />

    <div
      v-if="useTimelineFrames && showTimelineGenerating"
      class="preview-generating"
    >
      <v-progress-circular
        color="primary"
        indeterminate
        size="28"
        width="2"
      />
    </div>

    <div class="time">
      <v-chip
        color="black"
        density="compact"
        size="small"
        theme="dark"
        variant="flat"
      >{{ formattedTime }}
      </v-chip>
    </div>
  </div>
</template>

<script setup lang="ts">
import {ref, computed, watch, onBeforeUnmount} from 'vue'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {usePlayerStore} from '@/stores/player'
import {getReadableDuration} from '@/services/formatUtils'
import {typedApi} from '@/services/typedApi'
import {
  pickGridFrameIndex,
  getPlayerPreviewAspectRatio,
  shouldUseTimelineGridPreview,
} from '@/utils/playerPreviewPosition'
import {
  buildContainedThumbFallbackStyle,
  buildGridSpriteSheetStyle,
  buildGridSpriteViewportStyle,
} from '@/utils/gridSprite'
import {buildVideoGridTaskParams} from '@shared/videoPreview'
import {
  isThumbUnavailable,
  resolveGridSpriteDisplayUrl,
  resolveMediaThumbDisplayUrl,
} from '@/utils/thumbSource'
import {probeDisplayImageUrl} from '@/utils/probeImageUrl'
import {abortVideoPlayback} from '@/utils/liveTranscodeLifecycle'
import throttle from 'lodash/throttle'

const SEEK_MIN_DELTA = 0.25

const appStore = useAppStore()
const itemsStore = useItemsStore()
const playerStore = usePlayerStore()

const preview = ref<HTMLVideoElement | null>(null)
const gridGenRequestedFor = ref<number | null>(null)
const gridGenerating = ref(false)
const gridFrameCacheBust = ref(0)
const gridFrameFailed = ref(false)

// Last hover position, kept while the preview fades out.
const lastHover = ref<number | null>(null)
watch(() => playerStore.progress_hover, (value) => {
  if (value != null) lastHover.value = value
})
watch(() => playerStore.media?.id, () => {
  lastHover.value = null
})

// A hidden <video> cannot seek reliably over a copy/network stream, and with native
// mpv the player src is often a filesystem path / codec Chromium cannot decode — so
// those modes use the library grid sprite, like live transcode does.
const useTimelineFrames = computed(() =>
  shouldUseTimelineGridPreview({
    isWebVideo: playerStore.isWebVideo,
    usesLiveTranscode: playerStore.usesLiveTranscode,
    usesCopySource: playerStore.usesCopySource,
    nativeEngine: playerStore.nativeEngine,
  }),
)

const aspectRatio = computed(() =>
  getPlayerPreviewAspectRatio(playerStore.playlist, playerStore.nowPlaying),
)

const previewStyle = computed(() => {
  if (playerStore.isWebVideo) return {
    left: `clamp(40px, ${lastHover.value ?? 0}%, calc(100% - 40px))`,
    transform: 'translateX(-50%)',
  }
  const ratio = aspectRatio.value
  const hover = lastHover.value ?? 0
  const halfWidth = `calc(var(--player-timeline-preview-height, clamp(100px, 15vh, 180px)) * ${ratio} / 2 + 10px)`

  return {
    left: `clamp(${halfWidth}, ${hover}%, calc(100% - ${halfWidth}))`,
    transform: 'translateX(-50%)',
    aspectRatio: String(ratio),
  }
})

const shouldShowPreview = computed(() => {
  return Boolean(playerStore.media?.id) &&
    playerStore.is_file_exists &&
    !playerStore.webVideoLoading &&
    lastHover.value != null
})

// Mark hover / leaving the timeline fade the preview out instead of
// removing it, so it cross-fades with the mark card.
const isPreviewHidden = computed(() =>
  playerStore.progress_hover == null || playerStore.is_mark_hover,
)

const formattedTime = computed(() => {
  const hover = Number(lastHover.value ?? 0)
  let time = playerStore.duration / 100 * hover
  if (hover < 0) {
    time = 0
  }
  return getReadableDuration(time)
})

const gridFrameIndex = computed(() => {
  if (lastHover.value == null) return null
  return pickGridFrameIndex(lastHover.value)
})

const fallbackThumbUrl = computed(() => {
  const mediaId = playerStore.media?.id
  if (!mediaId) return null
  return resolveMediaThumbDisplayUrl(appStore.mediaPath, 'videos', mediaId)
})

const gridSpriteUrl = computed(() => {
  const mediaId = playerStore.media?.id
  if (!mediaId) return null

  if (gridFrameFailed.value && fallbackThumbUrl.value && !isThumbUnavailable(fallbackThumbUrl.value)) {
    return fallbackThumbUrl.value
  }

  return resolveGridSpriteDisplayUrl(
    appStore.mediaPath,
    mediaId,
    gridFrameCacheBust.value > 0,
  )
})

const useThumbFallback = computed(() =>
  Boolean(
    gridFrameFailed.value
    && fallbackThumbUrl.value
    && gridSpriteUrl.value === fallbackThumbUrl.value,
  ),
)

const gridFrameStyle = computed(() => {
  const spriteUrl = gridSpriteUrl.value
  const frameIndex = gridFrameIndex.value
  if (!spriteUrl || frameIndex == null) return null

  if (useThumbFallback.value) {
    return buildContainedThumbFallbackStyle(
      spriteUrl,
      aspectRatio.value,
      aspectRatio.value,
    )
  }

  // Viewport + transform sheet (not background-position %): the latter rounds
  // against (box − 300% image) and leaks a 1px stripe of the neighbor tile.
  return buildGridSpriteViewportStyle(aspectRatio.value, aspectRatio.value)
})

const gridSheetStyle = computed(() => {
  const spriteUrl = gridSpriteUrl.value
  const frameIndex = gridFrameIndex.value
  if (!spriteUrl || frameIndex == null || useThumbFallback.value) return null
  return buildGridSpriteSheetStyle(spriteUrl, frameIndex)
})

const gridFrameKey = computed(() => {
  const mediaId = playerStore.media?.id ?? 'none'
  const frameIndex = gridFrameIndex.value ?? 0
  return `${mediaId}-${frameIndex}-${gridFrameCacheBust.value}`
})

const showTimelineGenerating = computed(() =>
  useTimelineFrames.value && gridGenerating.value && gridFrameFailed.value,
)

const requestGridGeneration = () => {
  const media = playerStore.media
  if (!media?.id || !media.path || playerStore.isWebVideo) return
  if (gridGenRequestedFor.value === media.id) return

  const isCurrent = () => gridGenRequestedFor.value === media.id
  gridGenRequestedFor.value = media.id
  gridGenerating.value = true
  typedApi.taskCreateGrid(buildVideoGridTaskParams(media.path, `${media.id}.jpg`))
    .then(() => {
      // Broadcast so the main-window wall busts its thumb cache too (separate player window).
      itemsStore.refreshThumb(media.id, {broadcast: true})
      if (new URLSearchParams(window.location.search).get('player') && window.electronAPI?.send) {
        window.electronAPI.send('updateVideoFrames', media.id)
      }
      if (!isCurrent()) return
      gridFrameCacheBust.value++
      gridFrameFailed.value = false
    })
    .catch(() => {})
    .finally(() => {
      if (isCurrent()) gridGenerating.value = false
    })
}

const onGridFrameError = () => {
  gridFrameFailed.value = true
  requestGridGeneration()
}

const probeGridSprite = async () => {
  const mediaId = playerStore.media?.id
  const spriteUrl = resolveGridSpriteDisplayUrl(
    appStore.mediaPath,
    playerStore.media?.id ?? '',
    gridFrameCacheBust.value > 0,
  )
  if (!spriteUrl || isThumbUnavailable(spriteUrl)) {
    onGridFrameError()
    return
  }

  const exists = await probeDisplayImageUrl(spriteUrl)
  // Another video was opened meanwhile and is probed on its own.
  if (playerStore.media?.id !== mediaId) return
  if (!exists) {
    onGridFrameError()
  } else {
    gridFrameFailed.value = false
  }
}

const syncPreviewFrame = () => {
  if (useTimelineFrames.value || playerStore.isWebVideo || playerStore.progress_hover == null) return

  const video = preview.value
  const playerSrc = playerStore.player?.src
  if (!video || !playerSrc) return

  const time = playerStore.duration / 100 * Number(playerStore.progress_hover)
  if (!Number.isFinite(time)) return

  if (video.src !== playerSrc) {
    video.src = playerSrc
  }

  if (Math.abs(video.currentTime - time) >= SEEK_MIN_DELTA) {
    video.pause()
    video.currentTime = time
  }
}

const throttledSyncPreviewFrame = throttle(syncPreviewFrame, 80, {leading: true, trailing: true})

const releasePreviewVideo = () => {
  throttledSyncPreviewFrame.cancel()
  abortVideoPlayback(preview.value)
}

// Runs before the probe below, which may already mark the new video's grid as missing.
watch(() => playerStore.media?.id, () => {
  gridGenRequestedFor.value = null
  gridGenerating.value = false
  gridFrameCacheBust.value = 0
  gridFrameFailed.value = false
  releasePreviewVideo()
})

watch(
  () => (useTimelineFrames.value ? playerStore.media?.id : null),
  (mediaId) => {
    if (mediaId == null) return
    void probeGridSprite()
    requestGridGeneration()
  },
)

watch(() => playerStore.progress_hover, () => {
  if (!useTimelineFrames.value) throttledSyncPreviewFrame()
})

// A closed player must not keep the file open and a decoder busy.
watch(() => playerStore.active, (active) => {
  if (!active) releasePreviewVideo()
})

watch(
  () => itemsStore.thumbRefreshKeys[Number(playerStore.media?.id)],
  () => {
    gridFrameCacheBust.value++
    gridFrameFailed.value = false
  },
)

onBeforeUnmount(releasePreviewVideo)
</script>
