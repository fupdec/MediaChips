import { ref, computed, onMounted, onBeforeUnmount, watch, nextTick } from 'vue'
import { usePlayerStore } from '@/stores/player'
import { useDialogsStore } from '@/stores/dialogs'
import {
  getPrimaryWheelDelta,
  getSeekSecondsFromWheel,
  preventWheelDefault,
} from '@/utils/playerWheel'
import {
  getTimelinePercents,
  shouldShowTranscodeTimeline,
} from '@/utils/playerBuffer'
import {
  getRemainingPlaybackSeconds,
  shouldDisableTimelineHoverPreview,
} from '@/composable/usePlayerTransportPlayback'
import {computeTimelineHoverPercent} from '@/utils/playerPreviewPosition'
import orderBy from 'lodash/orderBy'
import type { PlayerMark } from '@/types/player'

export function findMarkToJump(
  marks: PlayerMark[],
  currentTime: number,
  type: 'prev' | 'next',
): PlayerMark | null {
  const ordered = type === 'prev'
    ? orderBy(marks, 'time', ['desc'])
    : marks

  const threshold = type === 'prev' ? currentTime - 5 : currentTime

  for (const mark of ordered) {
    if (type === 'prev' && mark.time < threshold) return mark
    if (type === 'next' && mark.time > threshold) return mark
  }

  return null
}

export function getMarkStatusLabel(mark: PlayerMark | null | undefined): string {
  if (!mark) return ''
  if (mark.type === 'meta') return String(mark['tag.name'] || '')
  return String(mark.name || '')
}

/** Seconds on the timeline under `clientX`, clamped to the track; null when there is nothing to map to. */
export function getTimelineTimeAt(
  clientX: number,
  trackRect: { left: number; width: number },
  duration: number,
): number | null {
  if (!trackRect.width || !Number.isFinite(duration) || duration <= 0) return null
  const ratio = Math.min(1, Math.max(0, (clientX - trackRect.left) / trackRect.width))
  return ratio * duration
}

// Parts of the timeline block that handle the pointer themselves.
const TIMELINE_OWN_POINTER_TARGETS = '.v-slider__container, .mark, .neighbor-preview, .marks-track, .timeline-trim, button, a, input'

/**
 * The hover dot shows anywhere over the timeline block, while the slider only takes clicks on its
 * own thin control; a press elsewhere in the block must seek too ("if you see the dot, you can click").
 */
export function isTimelineGapSeekTarget(target: EventTarget | null): boolean {
  return target instanceof Element && !target.closest(TIMELINE_OWN_POINTER_TARGETS)
}

interface SliderProgressRef {
  $el?: HTMLElement
}

interface UsePlayerTimelineOptions {
  emit: {
    (event: 'showControls'): void
    (event: 'removeMark', mark: PlayerMark): void
    (event: 'playNext'): void
  }
}

export function usePlayerTimeline({ emit }: UsePlayerTimelineOptions) {
  const playerStore = usePlayerStore()
  const dialogsStore = useDialogsStore()
  const player = computed(() => playerStore)

  const slider_progress = ref<SliderProgressRef | null>(null)
  const is_mounted = ref(false)
  const resized = ref(0)
  const preview_event_target = ref<HTMLElement | null>(null)
  const preview_show = ref(true)

  let previewRafId: number | null = null
  let previewPendingX: number | null = null
  let timelineResizeObserver: ResizeObserver | null = null

  const controls_width = computed(() => {
    if (is_mounted.value && resized.value > -1 && slider_progress.value) {
      return slider_progress.value?.$el?.clientWidth || 0
    }
    return 0
  })

  const timelineTime = computed(() =>
    player.value.seeking ? player.value.seekTime : player.value.currentTime,
  )

  const showTranscodeTimeline = computed(() =>
    shouldShowTranscodeTimeline({
      usesLiveTranscode: player.value.usesLiveTranscode || player.value.isWebVideo,
    }),
  )

  const timelineDisplay = computed(() => {
    const state = player.value
    return getTimelinePercents({
      currentTime: timelineTime.value,
      duration: state.duration,
      bufferedRanges: state.bufferedRanges,
      usesLiveTranscode: state.usesLiveTranscode || state.isWebVideo,
      isLiveStreamSeeking: state.isLiveStreamSeeking,
      isStreamWaiting: state.isStreamWaiting,
    })
  })

  /** The stream / transcode is actively fetching: first load, a seek into unbuffered data, or a stall. */
  const timelineLoading = computed(() => (
    showTranscodeTimeline.value
    && (player.value.webVideoLoading || player.value.isLiveStreamSeeking || player.value.isStreamWaiting)
  ) || (
    // A card played through a verified copy (NAS / cloud) keeps its original path, so it is not a "web video"
    // for the timeline, yet it is fetched over the network on the first load too.
    player.value.usesCopySource && (player.value.webVideoLoading || player.value.isStreamWaiting)
  ) || (
    // Any other source: only while playback is really stopped for lack of the next piece
    // (a 'waiting' stall) or a seek into unbuffered data is pending - never while the user paused.
    player.value.isStreamWaiting && (!player.value.paused || Boolean(player.value.player?.seeking))
  ))

  const timelineTrackStyle = computed(() => {
    if (!showTranscodeTimeline.value) {
      return timelineLoading.value
        ? {'--timeline-progress': `${timelineDisplay.value.progress}%`}
        : undefined
    }

    return {
      '--timeline-buffer': `${timelineDisplay.value.buffer}%`,
      '--timeline-progress': `${timelineDisplay.value.progress}%`,
    }
  })

  const jumpTo = (time: number) => {
    playerStore.playerJumpTo(time)
  }

  const jumpToSeconds = (time: number) => {
    jumpTo(player.value.currentTime + time)
  }

  const jumpToMark = (type: 'prev' | 'next') => {
    const mark = findMarkToJump(player.value.marks, player.value.currentTime, type)
    if (!mark) return

    jumpTo(mark.time)
    playerStore.changePlayerStatusText({
      text: getMarkStatusLabel(mark),
      icon: 'tooltip',
    })
  }

  const startSeeking = (time: number) => {
    playerStore.seeking = true
    playerStore.seekTime = time
  }

  const seek = (time: number) => {
    playerStore.seeking = false
    jumpTo(time)
  }

  const handleSliderChange = (value: number) => {
    if (player.value.seeking) {
      playerStore.seekTime = value
    }
  }

  const wheelSeek = (e: WheelEvent) => {
    if (!player.value.is_file_exists || player.value.playbackError || player.value.webVideoLoading) return

    preventWheelDefault(e)
    emit('showControls')

    if (e.altKey) {
      getPrimaryWheelDelta(e) > 0 ? jumpToMark('prev') : jumpToMark('next')
      return
    }

    const seconds = getSeekSecondsFromWheel(e)
    if (!seconds) return

    jumpToSeconds(seconds)
  }

  const handleMouseSeek = (e: MouseEvent) => {
    switch (e.button) {
      case 3:
        jumpToMark('prev')
        break
      case 4:
        jumpToMark('next')
        break
    }
  }

  const timelineTrackRect = () => {
    const el = (slider_progress.value?.$el || slider_progress.value) as HTMLElement | null
    const track = el?.querySelector?.('.timeline-slider .v-slider-track') as HTMLElement | null
    return track?.getBoundingClientRect() ?? null
  }

  let stopGapSeek: (() => void) | null = null

  // Press-and-drag seek from the part of the timeline block above/below the slider control.
  const gapSeek = (e: PointerEvent) => {
    if (e.button !== 0 || !e.isPrimary || playerStore.studioMode || playerStore.trimMode) return
    if (!playerStore.is_file_exists || playerStore.playbackError || playerStore.webVideoLoading) return
    if (!isTimelineGapSeekTarget(e.target)) return
    const rect = timelineTrackRect()
    if (!rect) return
    const timeAt = (clientX: number) => getTimelineTimeAt(clientX, rect, playerStore.duration)
    const time = timeAt(e.clientX)
    if (time == null) return
    e.preventDefault()
    stopGapSeek?.()
    startSeeking(time)
    const onMove = (ev: PointerEvent) => {
      const next = timeAt(ev.clientX)
      if (next != null) playerStore.seekTime = next
    }
    const onUp = () => {
      stopGapSeek?.()
      seek(playerStore.seekTime)
    }
    const onCancel = () => {
      stopGapSeek?.()
      playerStore.seeking = false
    }
    stopGapSeek = () => {
      window.removeEventListener('pointermove', onMove)
      window.removeEventListener('pointerup', onUp)
      window.removeEventListener('pointercancel', onCancel)
      stopGapSeek = null
    }
    window.addEventListener('pointermove', onMove)
    window.addEventListener('pointerup', onUp)
    window.addEventListener('pointercancel', onCancel)
  }

  // Double-click on the timeline opens the mark editor at the clicked point
  // (the first click of the pair has already seeked there).
  const openMarkAtPointer = (e: MouseEvent) => {
    if (!playerStore.isLibraryMedia || playerStore.trimMode) return
    if (!playerStore.is_file_exists || playerStore.playbackError) return
    const el = (slider_progress.value?.$el || slider_progress.value) as HTMLElement | null
    const track = el?.querySelector?.('.timeline-slider .v-slider-track') as HTMLElement | null
    if (!track) return
    const time = getTimelineTimeAt(e.clientX, track.getBoundingClientRect(), playerStore.duration)
    if (time == null) return
    e.preventDefault()
    playerStore.studioMode = true
    playerStore.selectedMarkId = null
    dialogsStore.openMarkAdding({ time })
  }

  const saveEvent = (e: MouseEvent) => {
    preview_show.value = true
    preview_event_target.value = e.currentTarget as HTMLElement
  }

  const showPreview = (e: MouseEvent) => {
    if (playerStore.studioMode) {
      const target = e.target
      if (
        playerStore.markDraft
        || (target instanceof Element && target.closest('.marks-track'))
      ) {
        if (playerStore.progress_hover != null) playerStore.progress_hover = null
        return
      }
    }

    if (!preview_show.value || !preview_event_target.value) return

    const remaining = getRemainingPlaybackSeconds(playerStore.currentTime, playerStore.duration)
    if (shouldDisableTimelineHoverPreview(remaining)) {
      if (playerStore.progress_hover != null) playerStore.progress_hover = null
      return
    }

    previewPendingX = e.clientX
    if (previewRafId) return

    previewRafId = requestAnimationFrame(() => {
      previewRafId = null
      const clientX = previewPendingX
      if (clientX == null || !preview_event_target.value) return

      const remainingNow = getRemainingPlaybackSeconds(playerStore.currentTime, playerStore.duration)
      if (shouldDisableTimelineHoverPreview(remainingNow)) {
        if (playerStore.progress_hover != null) playerStore.progress_hover = null
        return
      }

      const currentTargetRect = preview_event_target.value.getBoundingClientRect()
      const width = currentTargetRect.width
      if (!width) return

      const hoverPercent = computeTimelineHoverPercent(clientX, currentTargetRect)
      if (hoverPercent == null) return

      playerStore.progress_hover = hoverPercent
    })
  }

  const clearPreviewHover = () => {
    playerStore.progress_hover = null
    preview_show.value = false
  }

  // Marks are positioned from the timeline bottom; measure where the real
  // slider track sits so they line up with it exactly.
  const syncTrackOffset = () => {
    const el = (slider_progress.value?.$el || slider_progress.value) as HTMLElement | null
    if (!el?.querySelector) return
    const track = el.querySelector('.timeline-slider .v-slider-track')
    if (!track) return
    const elRect = el.getBoundingClientRect()
    const trackRect = track.getBoundingClientRect()
    if (!elRect.height || !trackRect.height) return
    const offset = elRect.bottom - (trackRect.top + trackRect.height / 2)
    // Ignore a collapsed or mid-animation measure so marks stay on the track.
    if (!Number.isFinite(offset) || offset < 8 || offset > 48) return
    el.style.setProperty('--player-timeline-track-offset', `${Math.round(offset * 2) / 2}px`)
  }

  const resize = () => {
    ++resized.value
    syncTrackOffset()
  }

  const observeTimelineResize = () => {
    const el = slider_progress.value?.$el || slider_progress.value
    if (!el || typeof ResizeObserver === 'undefined') return

    timelineResizeObserver?.disconnect()
    timelineResizeObserver = new ResizeObserver(() => {
      resize()
    })
    timelineResizeObserver.observe(el as Element)
  }

  onMounted(() => {
    is_mounted.value = true
    window.addEventListener('resize', resize)
    nextTick(() => {
      observeTimelineResize()
      syncTrackOffset()
    })
  })

  onBeforeUnmount(() => {
    window.removeEventListener('resize', resize)
    stopGapSeek?.()
    timelineResizeObserver?.disconnect()
    timelineResizeObserver = null
    if (previewRafId) {
      cancelAnimationFrame(previewRafId)
    }
  })

  watch(
    () => [playerStore.marksVisible, playerStore.playlistVisible],
    () => nextTick(resize),
  )

  watch(
    () => getRemainingPlaybackSeconds(playerStore.currentTime, playerStore.duration),
    (remaining) => {
      if (shouldDisableTimelineHoverPreview(remaining) && playerStore.progress_hover != null) {
        playerStore.progress_hover = null
      }
    },
  )

  return {
    player,
    playerStore,
    slider_progress,
    controls_width,
    showTranscodeTimeline,
    timelineLoading,
    timelineDisplay,
    timelineTime,
    timelineTrackStyle,
    startSeeking,
    seek,
    handleSliderChange,
    wheelSeek,
    handleMouseSeek,
    gapSeek,
    openMarkAtPointer,
    saveEvent,
    showPreview,
    clearPreviewHover,
    jumpToMark,
    resize,
  }
}
