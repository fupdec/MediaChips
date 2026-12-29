import path from 'path-browserify'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {buildLocalFileUrl, createThumb} from '@/services/fileService'
import {saveWebVideoCurrentFrame} from '@/services/webVideoFrames'
import {needsPlayerFrame} from '@/services/playerFrameSource'
import {invalidateVideoThumbCaches} from '@/utils/thumbDisplayCache'
import {useI18n} from 'vue-i18n'
import {remoteMediaError, remoteSourceErrorMessage} from '@/services/remoteSourceErrors'
import {nextTick, watch, onBeforeUnmount} from 'vue'
import {abortVideoPlayback} from '@/utils/liveTranscodeLifecycle'
import {usePlayerPositionPersistence} from './usePlayerPositionPersistence'
import {disposeWebVideo} from '@/services/webVideoPlayback'
import {isRemoteMediaPath} from '@shared/remoteMedia'
import {isNasMediaPath} from '@shared/remoteMedia'
import {remoteNetworkRetryDelayMs, shouldRetryRemoteNetworkError} from '@/utils/remotePlaybackRetry'
import {typedApi} from '@/services/typedApi'
import {usePlayerStore} from '@/stores/player'
import type {UsePlayerPlaybackOptions} from '@/types/player'
import {getAbsolutePlaybackTime, isIgnorablePlaybackError} from '@/utils/playerBuffer'
import {createPlaybackProgressWatch} from '@/utils/playbackProgressWatch'
import {getContinuousNextChunkStart} from '@/utils/liveStreamChunk'
import {getSegmentEnd} from '@/utils/mediaItem'
import {resolveNasMetadataPatch} from '@/utils/nasPlaybackMetadata'
import {isPlaylistNavDisabled} from '@/composable/usePlayerTransportPlayback'
import {
  metadataNumber,
  resolveDurationOnLoadedMetadata,
  resolveEndedLiveNextStart,
  resolveLiveHandoffElapsed,
  shouldAdvanceAtSegmentEnd,
} from '@/utils/playerPlaybackResolve'
import {
  createPlayerLiveSession,
  type PlayerPlaybackSharedState,
} from '@/composable/usePlayerLiveSession'
import {createPlayerLoadSrc} from '@/composable/usePlayerLoadSrc'
import {maybeRefillSimilarRadio} from '@/services/similarRadio'
import {acquireNativeElement, isNativeElement, isNativePlayerAvailable, stopNativePlayback} from '@/services/nativePlayer'

export {
  getLiveChunkRelativeTime,
  isLoadSrcSessionStale,
  resolveLiveHandoffElapsed,
  resolvePlayableVideo,
} from '@/utils/playerPlaybackResolve'
export {createPlayerLiveSession, seekDirectPlaybackTo} from '@/composable/usePlayerLiveSession'
export {createPlayerLoadSrc} from '@/composable/usePlayerLoadSrc'
export type {PlayerPlaybackSharedState} from '@/composable/usePlayerLiveSession'

export function usePlayerPlayback({
  isReady,
  videoPlayer,
  controls,
  marks,
  isPlayerWindow,
  updateItemVideo,
  updatePlayerWindowTitle,
}: UsePlayerPlaybackOptions) {
  const playerStore = usePlayerStore()
  const {t} = useI18n()
  const state: PlayerPlaybackSharedState = {
    forceDirectPlayback: false,
    liveStreamSeekGeneration: 0,
    currentLiveMediaId: null,
    directPlaybackFallbackAttempted: false,
    directPlaybackFallbackInFlight: false,
    liveStreamCopyCompatible: false,
    liveStreamAccurateSeek: false,
    transcodeSessionId: 0,
    isAdvancingChunk: false,
    pendingNextChunkStart: null,
    directSeekStallTimer: null,
  }
  const liveSession = createPlayerLiveSession(state)
  let segmentAdvancePending = false
  const appStore = useAppStore()
  const itemsStore = useItemsStore()
  let openingGeneration = 0
  let openingThumbChecked = false
  watch(() => [playerStore.media?.id, playerStore.active] as const, () => {
    openingGeneration += 1
    openingThumbChecked = false
  }, {flush: 'sync'})

  const ensureOpeningThumb = async () => {
    const media = playerStore.media
    const video = playerStore.player
    // Native mpv already holds the source file; a parallel ffmpeg poster write races
    // get-file thumb repair and can leave the wall card without a usable poster.
    if (playerStore.nativeEngine) return
    if (openingThumbChecked || !playerStore.active || !playerStore.isLibraryMedia
      || playerStore.isAudioMode || !media?.path || !appStore.mediaPath || !video
      || video.readyState < 2 || video.seeking || !video.videoWidth || !video.videoHeight) return
    openingThumbChecked = true
    const generation = openingGeneration
    const isCurrent = () => generation === openingGeneration && playerStore.player === video
    const thumbPath = path.join(appStore.mediaPath, 'videos/thumbs', `${media.id}.jpg`)
    try {
      // Only a confirmed missing file permits automatic poster creation.
      const response = await fetch(buildLocalFileUrl(thumbPath, false, true), {method: 'HEAD'})
      if (response.status !== 404 || !isCurrent() || video.seeking) return
      const fromPlayer = await needsPlayerFrame(media)
      if (!isCurrent() || video.seeking) return
      if (fromPlayer) {
        if (!await saveWebVideoCurrentFrame({video, mediaId: media.id, mediaPath: media.path})) return
      } else {
        await createThumb(video.currentTime, media.path, thumbPath, 320, false)
      }
      invalidateVideoThumbCaches(media.id)
      itemsStore.refreshThumb(media.id, {regenerate: false})
      if (isPlayerWindow.value && window.electronAPI?.send) {
        window.electronAPI.send('updateVideoFrames', media.id)
      }
    } catch (error) {
      if (import.meta.env.DEV) console.debug('Unable to create opening video thumb', media.id, error)
    }
  }

  const finishCurrentClipSegment = () => {
    const current = playerStore.playlist[playerStore.nowPlaying]
    const segmentEnd = getSegmentEnd(current)
    if (segmentEnd == null) return false
    if (
      segmentAdvancePending
      || !playerStore.active
      || !controls.value
      || playerStore.isLiveStreamSeeking
      || state.isAdvancingChunk
    ) return false

    const stopAtSegmentEnd = () => {
      playerStore.playerPause()
      if (playerStore.player && !playerStore.usesLiveTranscode) {
        const duration = Number(playerStore.player.duration)
        const clampedEnd = Number.isFinite(duration) && duration > 0
          ? Math.min(segmentEnd, Math.max(0, duration - 0.05))
          : segmentEnd
        playerStore.player.currentTime = clampedEnd
      }
      playerStore.syncPlaybackState()
    }

    segmentAdvancePending = true
    try {
      liveSession.seekLiveStream.cancel?.()
      liveSession.maybeAdvanceLiveStreamChunk.cancel?.()
      state.liveStreamSeekGeneration += 1
      state.isAdvancingChunk = false
      state.pendingNextChunkStart = null
      const canAutoplayNext = playerStore.playlistMode.includes('autoplay')
        && !isPlaylistNavDisabled({
          playlistMode: playerStore.playlistMode,
          playlistShuffle: playerStore.playlistShuffle,
          nowPlaying: playerStore.nowPlaying,
          playlistLength: playerStore.playlist.length,
          direction: 'next',
        })
      if (canAutoplayNext) controls.value?.next?.()
      else stopAtSegmentEnd()
      return true
    } finally {
      window.setTimeout(() => {
        segmentAdvancePending = false
      }, 250)
    }
  }

  const maybeAdvanceSegmentPlaylist = () => {
    const current = playerStore.playlist[playerStore.nowPlaying]
    const segmentEnd = getSegmentEnd(current)
    if (!shouldAdvanceAtSegmentEnd({
      segmentAdvancePending,
      active: playerStore.active,
      hasControls: Boolean(controls.value),
      isLiveStreamSeeking: playerStore.isLiveStreamSeeking,
      isAdvancingChunk: state.isAdvancingChunk,
      segmentEnd,
      currentTime: Number(playerStore.currentTime),
    })) return
    finishCurrentClipSegment()
  }

  let remoteNetworkRetries = 0
  let remoteRetryKey = ''
  const handleVideoElementError = async () => {
    if (!playerStore.active || !playerStore.player?.src) return
    if (isIgnorablePlaybackError({
      usesLiveTranscode: playerStore.usesLiveTranscode,
      isLiveStreamSeeking: playerStore.isLiveStreamSeeking,
      mediaErrorCode: playerStore.player.error?.code,
    })) return
    if (!isRemoteMediaPath(playerStore.media?.path)
      && await liveSession.tryFallbackDirectToLiveTranscode(playerStore.player.error?.code)) return
    const mediaPath = playerStore.media?.path || ''
    if (remoteRetryKey !== mediaPath) { remoteRetryKey = mediaPath; remoteNetworkRetries = 0 }
    if (shouldRetryRemoteNetworkError({remote: isRemoteMediaPath(mediaPath), mediaErrorCode: playerStore.player.error?.code, attempts: remoteNetworkRetries})) {
      remoteNetworkRetries += 1
      const attempt = remoteNetworkRetries
      playerStore.isStreamWaiting = true
      await new Promise(resolve => window.setTimeout(resolve, remoteNetworkRetryDelayMs(attempt)))
      // The user may have closed or switched the player while waiting.
      if (!playerStore.active || playerStore.media?.path !== mediaPath) return
      await loadSrcSession.reloadWebVideo({fresh: true})
      return
    }
    playerStore.playbackError = true
    // With mpv the error code is not a browser MediaError: the native message is shown instead.
    if (isRemoteMediaPath(playerStore.media?.path) && !playerStore.transcodeError && !playerStore.nativeEngine) {
      playerStore.transcodeError = remoteSourceErrorMessage(remoteMediaError(playerStore.player.error), t)
    }
    playerStore.webVideoFrameReady = false
    playerStore.isStreamWaiting = false
    if (playerStore.usesLiveTranscode) {
      liveSession.failTranscode(playerStore.player.error?.message || 'Playback failed')
    }
  }

  // The handlers act on the current element. Left on the previous one they would react to it as well,
  // and binding it again later would run every handler twice (e.g. skip two videos at the end).
  let boundListeners: AbortController | null = null
  const initPlayer = () => {
    if (!playerStore.player || playerStore.player.dataset.playerBound === '1') return
    playerStore.player.dataset.playerBound = '1'
    const element = playerStore.player
    boundListeners?.abort()
    const {signal} = boundListeners = new AbortController()
    const listen = (name: string, handler: () => void) => element.addEventListener(name, handler, {signal})
    isReady.value = false
    const applyElementDuration = () => {
      const videoEl = playerStore.player
      if (!videoEl) return
      const storedDuration = metadataNumber(playerStore.metadata, 'duration')
      const duration = resolveDurationOnLoadedMetadata({
        usesLiveTranscode: playerStore.usesLiveTranscode,
        metadataDuration: storedDuration,
        elementDuration: videoEl.duration,
      })
      if (duration != null) playerStore.duration = duration
      const media = playerStore.media
      const metadata = media && isNasMediaPath(media.path) && !playerStore.usesLiveTranscode
        ? resolveNasMetadataPatch(playerStore.metadata, {duration: Number(videoEl.duration), width: videoEl.videoWidth, height: videoEl.videoHeight})
        : null
      if (media && metadata) {
        playerStore.metadata = {...playerStore.metadata, ...metadata}
        if (media.id > 0) {
          void typedApi.updateVideoMetadata(media.id, metadata)
            .then(() => updateItemVideo(media.id, metadata))
            .catch(() => {})
        }
      }
      playerStore.syncPlaybackState()
    }
    listen('loadedmetadata', applyElementDuration)
    // mpv learns the duration after the file is opened (and can refine it while streaming).
    listen('durationchange', applyElementDuration)
    // The frame size can become known even later, with the first decoded frame.
    listen('resize', applyElementDuration)
    // The element may resume after a stall without 'playing' / 'canplay' (slow NAS or
    // cloud stream, mpv cache refill): a moving position is the proof it plays again.
    const progressWatch = createPlaybackProgressWatch()
    listen('timeupdate', () => {
      const video = playerStore.player
      if (video && progressWatch.sample({
        currentTime: video.currentTime,
        paused: video.paused,
        seeking: video.seeking,
        src: video.currentSrc || video.src || '',
      }) && playerStore.isStreamWaiting && !playerStore.isLiveStreamSeeking) {
        liveSession.clearDirectSeekStallWatch()
        playerStore.isStreamWaiting = false
      }
      if (playerStore.webVideoLoading) return
      playerStore.syncPlaybackState()
      liveSession.maybeAdvanceLiveStreamChunk()
      maybeAdvanceSegmentPlaylist()
    })
    listen('progress', () => {
      playerStore.syncPlaybackState()
    })
    listen('ended', async () => {
      playerStore.isStreamWaiting = false
      if (playerStore.isWebVideo) playerStore.paused = true
      const session = state.transcodeSessionId
      const current = playerStore.playlist[playerStore.nowPlaying]
      const segmentEnd = getSegmentEnd(current)

      if (playerStore.usesLiveTranscode) {
        const continuousNextStart = getContinuousNextChunkStart(
          playerStore.liveStreamOffset,
          resolveLiveHandoffElapsed(playerStore.player),
          liveSession.getLiveFileDuration(),
        )
        const absoluteTime = getAbsolutePlaybackTime({
          usesLiveTranscode: true,
          liveStreamOffset: playerStore.liveStreamOffset,
          playerCurrentTime: playerStore.player?.currentTime,
        })
        const {nextStart, stillInsideSegment} = resolveEndedLiveNextStart({
          continuousNextStart,
          absoluteTime,
          segmentEnd,
        })
        const canContinueSegment = stillInsideSegment
          && nextStart != null
          && nextStart > Number(playerStore.liveStreamOffset) + 0.05
          && (segmentEnd == null || nextStart < segmentEnd - 0.05)
        if (canContinueSegment) {
          const advanced = await liveSession.switchLiveStreamChunk(nextStart)
          if (advanced) return
          // Closed, switched or seeked away meanwhile: this end of file no longer matters.
          if (!playerStore.active || session !== state.transcodeSessionId || playerStore.isLiveStreamSeeking) return
        }
        // EOF / failed handoff inside a ranged clip: finish the clip instead of
        // freezing on the last frame until segmentEnd (often ~tens of seconds).
        if (segmentEnd != null && finishCurrentClipSegment()) return
      } else if (segmentEnd != null && finishCurrentClipSegment()) {
        return
      }

      maybeRefillSimilarRadio()
      const canAutoplayNext = playerStore.playlistMode.includes('autoplay')
        && controls.value
        && !isPlaylistNavDisabled({
          playlistMode: playerStore.playlistMode,
          playlistShuffle: playerStore.playlistShuffle,
          nowPlaying: playerStore.nowPlaying,
          playlistLength: playerStore.playlist.length,
          direction: 'next',
        })
      if (canAutoplayNext) {
        controls.value?.next?.()
        return
      }
      // Nothing follows: show Play instead of a Pause button over a stopped picture.
      playerStore.paused = true
      clearInterval(playerStore.currentTimeTimeout)
    })
    listen('error', () => {
      void handleVideoElementError()
    })
    // A verified-copy stream (NAS/cloud) keeps its original path, so it is not a
    // "web video", but it stalls on the network just the same and needs the spinner.
    const isCopyStream = () => (playerStore.usesCopySource || playerStore.nativeEngine) && !playerStore.isWebVideo
    // True while the element has no data for the current position, i.e. playback
    // really cannot continue until the next piece arrives.
    const hasDataAhead = () => {
      const video = playerStore.player
      return Boolean(video && !video.seeking && video.readyState >= 3)
    }
    const isTimeBuffered = () => {
      const video = playerStore.player
      if (!video) return false
      for (let i = 0; i < video.buffered.length; i += 1) {
        if (video.currentTime >= video.buffered.start(i) && video.currentTime < video.buffered.end(i) - 0.05) return true
      }
      return false
    }
    listen('seeking', () => {
      progressWatch.reset()
      // A seek inside already buffered data finishes at once - no loading state for it.
      const needsData = !isTimeBuffered()
      if (isCopyStream() && needsData) playerStore.isStreamWaiting = true
      if (playerStore.isWebVideo) {
        if (needsData) playerStore.isStreamWaiting = true
        playerStore.webVideoFrameReady = false
        return
      }
      if (!playerStore.usesLiveTranscode) liveSession.armDirectSeekStallWatch()
    })
    listen('seeked', () => {
      liveSession.clearDirectSeekStallWatch()
      // Still no data after the seek: keep the loading state until 'canplay'.
      if (hasDataAhead()) playerStore.isStreamWaiting = false
      if (playerStore.isWebVideo) {
        playerStore.webVideoFrameReady = Boolean(playerStore.player && playerStore.player.readyState >= 2)
      }
    })
    const onWebFrameReady = () => {
      if (hasDataAhead()) playerStore.isStreamWaiting = false
      if (!playerStore.isWebVideo) return
      playerStore.webVideoFrameReady = Boolean(playerStore.player && playerStore.player.readyState >= 2 && !playerStore.player.seeking)
    }
    listen('loadeddata', onWebFrameReady)
    listen('canplay', onWebFrameReady)
    // Media keys, headphones and the picture-in-picture window pause and resume the element
    // directly. While a source is opening or being replaced its events say nothing about the user.
    const followsElementState = () => playerStore.active && !playerStore.webVideoLoading
      && !playerStore.playbackError && !playerStore.isLiveStreamSeeking
      && (playerStore.isWebVideo || !playerStore.mediaOpening)
    listen('pause', () => {
      const video = playerStore.player
      // 'pause' also precedes 'ended', which decides itself whether something plays next.
      if (!video?.paused || (video.ended && !playerStore.isWebVideo)) return
      if (followsElementState()) playerStore.paused = true
    })
    listen('waiting', () => {
      // 'waiting' fires only when playback stopped for lack of the next data.
      playerStore.isStreamWaiting = true
      progressWatch.reset()
      if (playerStore.isWebVideo) return
      if (!playerStore.usesLiveTranscode) {
        // The watchdog only accepts suspect codec/container plans. Normal
        // buffering on slow disks or NAS must not promote a healthy original.
        const currentTime = Number(playerStore.player?.currentTime) || 0
        if (currentTime > 2) {
          liveSession.armDirectSeekStallWatch()
        }
      }
    })
    listen('canplaythrough', () => {
      if (hasDataAhead()) playerStore.isStreamWaiting = false
    })
    listen('playing', () => {
      remoteNetworkRetries = 0
      void ensureOpeningThumb()
      liveSession.clearDirectSeekStallWatch()
      playerStore.isStreamWaiting = false
      if (playerStore.isWebVideo) {
        onWebFrameReady()
        if (!playerStore.webVideoLoading) playerStore.paused = false
      } else if (playerStore.player && !playerStore.player.paused && followsElementState()) {
        playerStore.paused = false
      }
      if (!playerStore.usesLiveTranscode) {
        // Direct path may have leftover background status from a prior live item.
        if (playerStore.backgroundStatusText) playerStore.clearBackgroundStatus()
        return
      }
      playerStore.liveTranscodeStarted = true
      playerStore.isStreamWaiting = false
      playerStore.playbackError = false
      playerStore.isLiveStreamSeeking = false
    })
  }

  const bindVideoElement = (el: HTMLVideoElement | null) => {
    if (!el) return
    // The hidden <video> mounts and re-binds on its own (ref callback, onMounted); while mpv owns
    // playback that must not replace it, or pause / seek would go to an element nobody sees.
    if (playerStore.nativeEngine && !isNativeElement(el)) return
    if (playerStore.player && playerStore.player !== el) {
      delete playerStore.player.dataset.playerBound
    }
    playerStore.player = el
    initPlayer()
  }

  const ensureVideoElement = async (options: {preferNative?: boolean} = {}) => {
    // mpv is separate-window only; never attach a native view in the main library window.
    if (options.preferNative && isPlayerWindow.value && await isNativePlayerAvailable()) {
      const native = await acquireNativeElement()
      if (native) {
        if (playerStore.player !== native) bindVideoElement(native)
        playerStore.nativeEngine = true
        return native
      }
    }
    if (playerStore.nativeEngine) {
      stopNativePlayback()
      playerStore.nativeEngine = false
      if (videoPlayer.value) bindVideoElement(videoPlayer.value)
    }
    if (playerStore.player) return playerStore.player
    await nextTick()
    bindVideoElement(videoPlayer.value)
    return playerStore.player
  }

  const loadSrcSession = createPlayerLoadSrc({
    state,
    liveSession,
    isReady,
    marks,
    isPlayerWindow,
    updateItemVideo,
    updatePlayerWindowTitle,
    ensureVideoElement,
  })

  const applyVrMode = () => { void loadSrcSession.applyVrMode() }
  playerStore.vrModeHandler = applyVrMode

  usePlayerPositionPersistence(playerStore, isReady, loadSrcSession.updatePlaybackTime)

  watch(() => playerStore.active, (active) => {
    if (!active) {
      ++state.transcodeSessionId
      loadSrcSession.disposeRemoteLoad()
      disposeWebVideo(playerStore.player)
      abortVideoPlayback(playerStore.player)
      clearInterval(playerStore.currentTimeTimeout)
      void liveSession.clearLiveTranscodeHandlers()
      // Drop native chrome with the dialog: nativeEngine alone used to keep mpv-native-* /
      // --mpv-hole on the main window and collapse the sidebar after close.
      if (playerStore.nativeEngine) {
        stopNativePlayback()
        playerStore.nativeEngine = false
      }
    }
  }, {flush: 'sync'})
  onBeforeUnmount(() => {
    if (playerStore.vrModeHandler === applyVrMode) playerStore.vrModeHandler = null
    ++state.transcodeSessionId
    loadSrcSession.disposeRemoteLoad()
    disposeWebVideo(playerStore.player)
    abortVideoPlayback(playerStore.player)
    clearInterval(playerStore.currentTimeTimeout)
    void liveSession.clearLiveTranscodeHandlers()
    if (playerStore.nativeEngine) {
      stopNativePlayback()
      playerStore.nativeEngine = false
    }
  })

  return {
    bindVideoElement,
    ensureVideoElement,
    getMarks: loadSrcSession.getMarks,
    loadSrc: loadSrcSession.loadSrc,
    reloadWebVideo: loadSrcSession.reloadWebVideo,
    updatePlaybackTime: loadSrcSession.updatePlaybackTime,
    isPositionOf: loadSrcSession.isPositionOf,
    stopLiveTranscodeSession: liveSession.stopLiveTranscodeSession,
    clearLiveTranscodeHandlers: liveSession.clearLiveTranscodeHandlers,
    changeLiveTranscodeMaxHeight: liveSession.changeLiveTranscodeMaxHeight,
    disableLiveTranscode: liveSession.disableLiveTranscode,
    initPlayingVideo: loadSrcSession.initPlayingVideo,
  }
}
