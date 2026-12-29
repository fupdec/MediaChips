import {remoteSourceErrorMessage, remoteMediaError} from '@/services/remoteSourceErrors'
import {nextTick} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {usePlayerStore} from '@/stores/player'
import {useSettingsStore} from '@/stores/settings'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsStore} from '@/stores/items'
import {useEventBus} from '@/utils/eventBus'
import {
  findMediaTypeById,
  getDefaultMediaTypeId,
  isAudioFilePath,
  isAudioMediaType,
} from '@/utils/mediaType'
import {buildApiUrl} from '@/services/apiClient'
import {typedApi} from '@/services/typedApi'
import {buildLocalFileUrl, checkFileExists} from '@/services/fileService'
import {setNotification} from '@/services/notificationService'
import {ensureMarkThumb, getMarkImagePath} from '@/utils/markThumb'
import {isIgnorablePlaybackError} from '@/utils/playerBuffer'
import {hasUnsupportedBrowserAudio, hasUnsupportedBrowserContainer, hasUnsupportedBrowserVideo} from '@/utils/browserPlaybackSupport'
import {
  buildLiveStreamUrl,
  buildVideoStreamUrl,
  fetchPlayableInfo,
  UnsupportedPlaybackError,
} from '@/services/transcodeService'
import {abortVideoPlayback, markLiveTranscodeSession} from '@/utils/liveTranscodeLifecycle'
import type {MediaItem, PlayerPlaylistItem} from '@/types/stores'
import type {UsePlayerPlaybackOptions} from '@/types/player'
import {
  getSegmentStart,
  isClipPlaylistItem,
  mergeClipFields,
  playlistItemKey,
} from '@/utils/mediaItem'
import {resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'
import {createShuffledPlaylistIndexes, promotePlaylistIndex} from '@/composable/playerPlaylist'
import {playerPictureKey} from '@/utils/playerOpeningPoster'
import {isRemoteMediaPath} from '@shared/remoteMedia'

import {isNativePlayerAvailable, startNativeAt} from '@/services/nativePlayer'
import {loadPlayerFileView} from '@/utils/playerFileView'
import {automaticVrMode} from '@/utils/playerVrDetect'
import {PLAYER_VR_MODES, type PlayerVrMode} from '@/utils/playerVr'
import {shouldPreferNativePlayer} from '@/utils/mpvNativeChrome'
import {attachNativeWebVideo, attachWebVideo, disposeWebVideo, prepareWebVideoPlayback} from '@/services/webVideoPlayback'
import {
  isLoadSrcSessionStale,
  metadataNumber,
  normalizeTranscodeMaxHeight,
  parseExplicitPlaybackStart,
  playbackErrorMessage,
  resolvePlaybackStartTime,
  resolvePlayableVideo,
  resolveSemanticPlaybackStart,
  resolveVideoSourcePlan,
  shouldSeekDirectOnLoadSrc,
} from '@/utils/playerPlaybackResolve'
import {
  createPlayerLiveSession,
  seekDirectPlaybackTo,
  type PlayerPlaybackSharedState,
} from '@/composable/usePlayerLiveSession'

const usesCopyOrRemoteSource = (media: Pick<MediaItem, 'path' | 'hasCopies'>) => Boolean(media.hasCopies) || isRemoteMediaPath(media.path)

/** The separate window waits this long for the VR metadata before it picks mpv or HTML5. */
const VR_PROBE_WAIT_MS = 700

type PlayerLiveSession = ReturnType<typeof createPlayerLiveSession>

interface PlayerLoadSrcOptions extends Pick<
  UsePlayerPlaybackOptions,
  'isReady' | 'marks' | 'isPlayerWindow' | 'updateItemVideo' | 'updatePlayerWindowTitle'
> {
  state: PlayerPlaybackSharedState
  liveSession: PlayerLiveSession
  ensureVideoElement: (options?: {preferNative?: boolean}) => Promise<HTMLVideoElement | null>
}

export function createPlayerLoadSrc({
  state,
  liveSession,
  isReady,
  marks,
  isPlayerWindow,
  updateItemVideo,
  updatePlayerWindowTitle,
  ensureVideoElement,
}: PlayerLoadSrcOptions) {
  const appStore = useAppStore()
  const playerStore = usePlayerStore()
  const settingsStore = useSettingsStore()
  const dialogsStore = useDialogsStore()
  const itemsStore = useItemsStore()
  const eventBus = useEventBus()
  const {t} = useI18n()
  let remoteLoadController: AbortController | null = null
  /** Where a switch between mpv and HTML5 has to continue; valid until another load of its own. */
  let engineSwitch: {id: number; time: number; paused: boolean} | null = null

  const disposeRemoteLoad = () => {
    remoteLoadController?.abort()
    remoteLoadController = null
    playerStore.cancelRemoteLoadHandler = null
    playerStore.resumeRemoteLoadHandler = null
  }

  /** `whenPlaying` postpones only the thumbs, so extracting them does not compete with the opening file. */
  const getMarks = async (media: MediaItem, whenPlaying?: Promise<void>) => {
    const session = state.transcodeSessionId
    const isStale = () => isLoadSrcStale(session) || playerStore.media?.id !== media.id
    if (media.id <= 0) { playerStore.marks = []; return }
    try {
      const res = await typedApi.getMarksForVideo(media.id)
      if (isStale()) return
      playerStore.marks = res.data
      if (usesCopyOrRemoteSource(media)) return
      if (!media?.id || !appStore.mediaPath) return
      await whenPlaying
      if (isStale()) return
      for (const mark of res.data) {
        if (isStale()) return
        if (mark.id == null) continue
        const imgPath = getMarkImagePath(appStore.mediaPath, mark.id)
        const exists = await checkFileExists(imgPath)
        if (isStale()) return
        if (exists) {
          eventBus.emit('updateMarkImage', mark.id)
          continue
        }
        try {
          await ensureMarkThumb({
            mark,
            videoPath: media.path,
            mediaPath: appStore.mediaPath,
            mediaId: media.id,
            onUpdated: (markId: number | string) => { if (!isStale()) eventBus.emit('updateMarkImage', markId) },
          })
        } catch (e) {
          console.error('Failed to create mark thumb:', e)
        }
      }
      if (isStale()) return
      eventBus.emit('refreshMarkThumbs')
      if (marks.value?.getThumbs) await marks.value.getThumbs()
    } catch (e) {
      console.error('Failed to load marks:', e)
    }
  }

  const getMetadata = async (media: MediaItem, isStale = () => false) => {
    if (media.id <= 0) {
      const samePath = playerStore.media?.path === media.path
      if (!samePath) playerStore.metadata = {}
      playerStore.media = media
      playerStore.duration = metadataNumber(playerStore.metadata, 'duration') || media.duration || 1
      return
    }
    const res = await typedApi.getVideoMetadata(media.id)
    if (isStale()) return
    playerStore.metadata = res.data
    playerStore.media = media
  }

  /** Same state reset as the native branch of `resolveVideoSource`, for a file mpv opens by path. */
  const prepareNativeLocalSource = async (filePath: string) => {
    await liveSession.clearLiveTranscodeHandlers()
    liveSession.resetTranscodeState()
    playerStore.usesLiveTranscode = false
    playerStore.liveTranscodeStarted = false
    playerStore.isLiveStreamSeeking = false
    playerStore.isStreamWaiting = false
    playerStore.clearBackgroundStatus()
    state.liveStreamAccurateSeek = false
    state.forceDirectPlayback = true
    playerStore.liveTranscodeDisabled = true
    playerStore.liveTranscodeOfferable = false
    return filePath
  }

  const publishDetectedVr = (mediaId: number, info: Awaited<ReturnType<typeof fetchPlayableInfo>>) => {
    const mode = (info.playability as {vrMode?: PlayerVrMode | null} | undefined)?.vrMode
    if (mode && PLAYER_VR_MODES.includes(mode)) playerStore.vrDetected = {id: mediaId, mode}
  }

  /**
   * mpv cannot show VR, so the separate window has to know the projection before it picks the engine.
   * A slow answer is dropped: the video is already playing in mpv then.
   */
  const probeVrBeforeOpening = async (media: MediaItem) => {
    if (media.id <= 0 || usesCopyOrRemoteSource(media) || isAudioFilePath(media.path || '')) return
    if (playerStore.vrDetected?.id === media.id || savedVrMode(media.id)) return
    let timer: ReturnType<typeof setTimeout> | undefined
    const timeout = new Promise<null>(resolve => { timer = setTimeout(() => resolve(null), VR_PROBE_WAIT_MS) })
    try {
      const info = await Promise.race([fetchPlayableInfo(media.id), timeout])
      if (info) publishDetectedVr(media.id, info)
    } catch {
      // Without metadata the name still decides.
    } finally {
      clearTimeout(timer)
    }
  }

  const savedVrMode = (mediaId: number): PlayerVrMode | null => {
    try { return loadPlayerFileView(window.localStorage, mediaId)?.vrMode ?? null } catch { return null }
  }

  const resolveVideoSource = async (
    mediaId: number,
    startTime = 0,
    _options: {accurateStart?: boolean} = {},
  ) => {
    await liveSession.clearLiveTranscodeHandlers()
    if (playerStore.nativeEngine) {
      // mpv opens the original over HTTP, so no remux, transcode or fallback is involved.
      liveSession.resetTranscodeState()
      playerStore.usesLiveTranscode = false
      playerStore.liveTranscodeStarted = false
      playerStore.isLiveStreamSeeking = false
      playerStore.isStreamWaiting = false
      playerStore.clearBackgroundStatus()
      state.liveStreamAccurateSeek = false
      state.forceDirectPlayback = true
      playerStore.liveTranscodeDisabled = true
      playerStore.liveTranscodeOfferable = false
      return buildVideoStreamUrl(buildApiUrl, mediaId, 'direct')
    }
    const playable = await fetchPlayableInfo(mediaId).catch(() => ({mode: 'direct'} as Awaited<ReturnType<typeof fetchPlayableInfo>>))
    publishDetectedVr(mediaId, playable)
    const playability = playable.playability as {playable?: boolean; needsRemux?: boolean; videoCodec?: string | null; audioCodec?: string | null; container?: string | null} | undefined
    state.directPlaybackFallbackCandidate = playability?.playable === false
      || playable.reason === 'container_layout' || playability?.needsRemux === true
    const plan = resolveVideoSourcePlan({
      playableMode: playable.mode || 'unsupported',
      transcodeRequired: Boolean(playable.transcodeRequired),
      remuxCopy: playable.remuxCopy,
      reason: playable.reason,
      needsRemux: playability?.needsRemux === true,
      startTime,
      forceDirectPlayback: state.forceDirectPlayback,
      liveTranscodeDisabled: playerStore.liveTranscodeDisabled,
      transcodeUnsupportedFormatsEnabled: settingsStore.transcodeUnsupportedFormats === '1',
      audioUnsupported: Boolean(playerStore.player && hasUnsupportedBrowserAudio(playerStore.player, playability?.audioCodec)),
      videoUnsupported: Boolean(playerStore.player && hasUnsupportedBrowserVideo(playerStore.player, playability?.videoCodec)),
      containerUnsupported: Boolean(playerStore.player && hasUnsupportedBrowserContainer(playerStore.player, playability?.container)),
    })
    if (plan.kind === 'unsupported') throw new UnsupportedPlaybackError()
    playerStore.liveTranscodeOfferable = plan.liveTranscodeOfferable
    if (plan.kind === 'direct') {
      liveSession.resetTranscodeState()
      playerStore.usesLiveTranscode = false
      playerStore.liveTranscodeStarted = false
      playerStore.isLiveStreamSeeking = false
      playerStore.isStreamWaiting = false
      playerStore.clearBackgroundStatus()
      state.liveStreamAccurateSeek = false
      if (plan.lockForcedDirect) {
        playerStore.liveTranscodeDisabled = true
        playerStore.liveTranscodeOfferable = true
        state.forceDirectPlayback = true
      }
      return buildVideoStreamUrl(buildApiUrl, mediaId, plan.streamMode)
    }
    state.currentLiveMediaId = mediaId
    state.liveStreamCopyCompatible = plan.copyCompatible
    state.liveStreamAccurateSeek = false
    playerStore.usesLiveTranscode = true
    playerStore.liveTranscodeDisabled = false
    playerStore.liveTranscodeOfferable = true
    playerStore.liveTranscodeMediaId = mediaId
    playerStore.liveTranscodeMaxHeight = normalizeTranscodeMaxHeight(settingsStore.transcodeMaxHeight)
    playerStore.transcodeStatus = 'stream'
    playerStore.liveStreamSeekHandler = (time: number) => {
      playerStore.currentTime = time
      liveSession.seekLiveStream(time)
    }
    playerStore.liveStreamOffset = plan.streamStart
    liveSession.resetTranscodeState()
    playerStore.transcodeStatus = 'stream'
    markLiveTranscodeSession(mediaId)
    return buildLiveStreamUrl(
      buildApiUrl,
      mediaId,
      plan.streamStart,
      playerStore.liveTranscodeMaxHeight,
      liveSession.liveStreamUrlOptions(),
    )
  }

  const isLoadSrcStale = (session: number) => isLoadSrcSessionStale(
    session,
    state.transcodeSessionId,
    playerStore.active,
  )

  /** The store still holds the previous video's mode here, unless this very video is being reloaded. */
  const opensInVr = (media: MediaItem) => {
    if (playerStore.media?.id === media.id && (playerStore.vrModeChosen || playerStore.vrMode !== 'off')) {
      return playerStore.vrMode !== 'off'
    }
    return (savedVrMode(media.id) ?? automaticVrMode(media, playerStore.vrDetected)) !== 'off'
  }

  const loadSrc = async (media: MediaItem, start_time?: number, options: {
    webQuality?: number | null; webFresh?: boolean; preservePlayback?: boolean; paused?: boolean
  } = {}) => {
    const session = ++state.transcodeSessionId
    if (!options.preservePlayback) engineSwitch = null
    disposeRemoteLoad()
    const remoteController = new AbortController()
    remoteLoadController = remoteController
    playerStore.mediaOpening = true
    if (usesCopyOrRemoteSource(media)) {
      playerStore.cancelRemoteLoadHandler = () => {
        if (isLoadSrcStale(session)) return
        ++state.transcodeSessionId
        disposeRemoteLoad()
        disposeWebVideo(playerStore.player)
        abortVideoPlayback(playerStore.player)
        clearInterval(playerStore.currentTimeTimeout)
        playerStore.webVideoLoading = false
        playerStore.webVideoFrameReady = false
        playerStore.mediaOpening = false
        playerStore.paused = true
        playerStore.currentTime = 0
        playerStore.bufferedRanges = []
        playerStore.isStreamWaiting = false
        playerStore.playbackError = false
        isReady.value = true
        playerStore.resumeRemoteLoadHandler = () => {
          void loadSrc(media, 0, {...options, paused: false})
        }
      }
    }
    clearInterval(playerStore.currentTimeTimeout)
    playerStore.webVideoLoading = usesCopyOrRemoteSource(media)
    playerStore.webVideoFrameReady = false
    playerStore.paused = Boolean(options.paused)
    playerStore.bufferedRanges = []
    playerStore.isStreamWaiting = false
    if (!options.preservePlayback) playerStore.marks = []
    let marksRequested = Boolean(options.preservePlayback)
    let playbackStarted = () => {}
    if (!options.preservePlayback) {
      playerStore.webVideoQualities = []
      playerStore.webVideoQuality = null
      playerStore.webVideoAdaptive = false
      playerStore.playbackSourceInfo = null
    }
    try {
      disposeWebVideo(playerStore.player)
      // Drop the previous file immediately so a slow stream cannot keep its last frame
      // (or keep playing) while the next source is still being prepared.
      if (playerStore.player) {
        playerStore.player.pause()
        // mpv keeps the last frame until the next file decodes, which is wanted within one video.
        const keepNativeFrame = playerStore.nativeEngine
          && playerPictureKey(playerStore.media) === playerPictureKey(media)
        if (!keepNativeFrame) {
          playerStore.player.removeAttribute('src')
          playerStore.player.load()
        }
      }
      liveSession.resetTranscodeState()
      state.directPlaybackFallbackAttempted = false
      state.directPlaybackFallbackInFlight = false
      state.directPlaybackFallbackCandidate = false
      state.liveStreamCopyCompatible = false
      state.liveStreamAccurateSeek = false
      state.forceDirectPlayback = false
      playerStore.liveTranscodeDisabled = false
      playerStore.liveTranscodeOfferable = false
      liveSession.clearDirectSeekStallWatch()
      await liveSession.clearLiveTranscodeHandlers()
      if (isLoadSrcStale(session)) return

      playerStore.liveTranscodeStarted = false
      isReady.value = false
      playerStore.playbackError = false
      const resolved = await resolvePlayableVideo(
        playerStore.playlist,
        media,
        (filePath) => checkFileExists(filePath),
      )
      if (isLoadSrcStale(session)) return
      if (!resolved) {
        console.error('Player: No playable video found in playlist:', media?.path)
        playerStore.is_file_exists = false
        playerStore.playbackError = true
        playerStore.mediaOpening = false
        isReady.value = true
        return
      }

      if (isPlayerWindow.value && await isNativePlayerAvailable()) {
        await probeVrBeforeOpening(resolved.video)
        if (isLoadSrcStale(session)) return
      }
      const isVr = opensInVr(resolved.video)
      state.loadedForVr = isVr
      const videoEl = await ensureVideoElement({
        // Embedded main-window dialog stays on HTML5; mpv only in the separate window.
        preferNative: shouldPreferNativePlayer({
          standaloneWindow: isPlayerWindow.value,
          isAudio: isAudioFilePath(media.path || ''),
          isVr,
        }),
      })
      if (isLoadSrcStale(session)) return
      if (!videoEl) {
        console.error('Player: Video element is not available')
        playerStore.playbackError = true
        playerStore.mediaOpening = false
        isReady.value = true
        return
      }

      const requestedMedia = media
      const requestedClip = isClipPlaylistItem(requestedMedia)
      const requestedSegmentStart = getSegmentStart(requestedMedia)
      const explicitStart = parseExplicitPlaybackStart(start_time)
      media = mergeClipFields(resolved.video, requestedMedia)
      const mediaType = findMediaTypeById(appStore.mediaTypes, media.mediaTypeId)
      playerStore.isAudioMode = isAudioMediaType(mediaType) || isAudioFilePath(media.path)
      playerStore.is_file_exists = Boolean(media.hasCopies) || (media.path ? await checkFileExists(media.path) : false)
      if (isLoadSrcStale(session)) return
      if (playerStore.playlist.length > 0) {
        // The playlist may have lost an item (deleted video) while the file was being checked.
        const currentIndex = playerStore.playlist.findIndex((item) => item.key != null && item.key === resolved.video.key)
        playerStore.nowPlaying = currentIndex >= 0 ? currentIndex : resolved.index
      }
      // Publish before metadata awaits so the grid "now playing" plaque tracks next/prev immediately.
      playerStore.media = media

      await getMetadata(media, () => isLoadSrcStale(session))
      if (isLoadSrcStale(session)) return
      const metadataDuration = metadataNumber(playerStore.metadata, 'duration')
      if (metadataDuration != null && metadataDuration > 0) {
        playerStore.duration = metadataDuration
        // Marks need only the duration, so the timeline shows them while the stream is still opening.
        if (!marksRequested) {
          marksRequested = true
          void getMarks(media, new Promise<void>(resolve => { playbackStarted = resolve }))
        }
      }
      const playingClip = requestedClip || isClipPlaylistItem(media)
      const segmentStart = getSegmentStart(media) ?? requestedSegmentStart
      const semanticTileIndex = Number(
        (media as MediaItem).semanticTileIndex
        ?? (requestedMedia as MediaItem).semanticTileIndex,
      )
      const hasSemanticTile = Number.isFinite(semanticTileIndex) && semanticTileIndex >= 0
      // Seek-only (Find scene / mix): recompute from tile + clamp to real duration.
      // Ranged marker clips keep the normal start/end path.
      const semanticStart = (!playingClip && (hasSemanticTile || segmentStart != null))
        ? resolveSemanticPlaybackStart({
          explicitStart,
          segmentStart,
          semanticTileIndex: hasSemanticTile ? semanticTileIndex : null,
          durationSec: (() => {
            if (metadataDuration != null && metadataDuration > 0) return metadataDuration
            const fromMedia = Number(media.duration)
            return Number.isFinite(fromMedia) && fromMedia > 0 ? fromMedia : null
          })(),
        })
        : undefined
      const targetStartTime = semanticStart != null
        ? semanticStart
        : resolvePlaybackStartTime({
          explicitStart,
          segmentStart,
          playingClip,
          restorePlaybackTime: settingsStore.restorePlaybackTime == '1',
          metaTime: metadataNumber(playerStore.metadata, 'time'),
          metadataDuration,
        })
      playerStore.media = media
      playerStore.currentTime = targetStartTime

      try {
        // Native mpv opens at the saved position itself (see MpvMediaElement.startAt).
        if (playerStore.nativeEngine) startNativeAt(videoEl, targetStartTime)
        if (usesCopyOrRemoteSource(media)) {
          videoEl.autoplay = !options.paused
          const source = await prepareWebVideoPlayback(media.id, {quality: options.webQuality, fresh: options.webFresh,
            signal: remoteController?.signal, path: media.path, copies: Boolean(media.hasCopies)})
          if (isLoadSrcStale(session)) return
          playerStore.webVideoQualities = source.qualities
          playerStore.webVideoQuality = source.quality
          playerStore.webVideoAdaptive = source.adaptive
          playerStore.playbackSourceInfo = source.source ?? null
          playerStore.usesLiveTranscode = false
          playerStore.liveStreamOffset = 0
          if (playerStore.nativeEngine) {
            attachNativeWebVideo(videoEl, source)
          } else {
            await attachWebVideo(videoEl, source, () => isLoadSrcStale(session), (error) => {
              if (isLoadSrcStale(session)) return
              playerStore.transcodeError = remoteSourceErrorMessage(error, t)
              playerStore.playbackError = true
              playerStore.mediaOpening = false
              isReady.value = true
            }, targetStartTime)
          }
        } else {
          // Electron opens the page on localhost and the stream on 127.0.0.1: without CORS the VR view
          // may not read the frames. The server allows the app's own origins.
          videoEl.crossOrigin = 'anonymous'
          // mpv reads a local file straight from disk: over HTTP ffmpeg turns every small seek
          // while probing the container into a separate request (dozens per jump).
          const nativeLocalPath = playerStore.nativeEngine && media.id > 0 && playerStore.is_file_exists
            && media.path && media.path.startsWith('/') ? media.path : ''
          const source = nativeLocalPath
            ? await prepareNativeLocalSource(nativeLocalPath)
            : media.id === 0
              ? buildLocalFileUrl(media.path || '', true)
              : await resolveVideoSource(media.id, targetStartTime)
          if (isLoadSrcStale(session)) return
          videoEl.src = source
          if (media.id > 0 && !playerStore.usesLiveTranscode && !playerStore.nativeEngine) liveSession.armDirectSeekStallWatch()
        }
      } catch (error) {
        if (isLoadSrcStale(session)) return
        if (!usesCopyOrRemoteSource(media)) console.error('Player: Failed to prepare video source:', error)
        await liveSession.clearLiveTranscodeHandlers()
        liveSession.resetTranscodeState()
        if (error instanceof UnsupportedPlaybackError) {
          playerStore.playbackError = true
        } else {
          liveSession.failTranscode(usesCopyOrRemoteSource(media) ? remoteSourceErrorMessage(error, t) : playbackErrorMessage(error, 'Failed to prepare video source'))
        }
        playerStore.mediaOpening = false
        isReady.value = true
        return
      }
      if (isLoadSrcStale(session)) {
        await liveSession.clearLiveTranscodeHandlers()
        return
      }

      playerStore.trackCurrentTime()
      videoEl.playbackRate = playerStore.speed
      videoEl.volume = playerStore.volume
      videoEl.muted = playerStore.muted
      if (!playerStore.usesLiveTranscode) {
        if (shouldSeekDirectOnLoadSrc({explicitStart, targetStartTime, segmentStart})) {
          await seekDirectPlaybackTo(videoEl, targetStartTime, () => isLoadSrcStale(session), remoteController.signal)
          if (isLoadSrcStale(session)) {
            await liveSession.clearLiveTranscodeHandlers()
            return
          }
          playerStore.currentTime = targetStartTime
        }
      } else {
        playerStore.liveStreamOffset = targetStartTime
        playerStore.currentTime = targetStartTime
        playerStore.bufferedRanges = []
      }

      // countViewNumber already patches views/viewedAt onto the wall card; a bare
      // updateItemVideo refetch here raced posters while the separate mpv window played.
      if (!options.preservePlayback && media.id > 0) await itemsStore.countViewNumber(media, 'media')
      if (isLoadSrcStale(session)) {
        await liveSession.clearLiveTranscodeHandlers()
        return
      }
      if (playerStore.playbackError) {
        playerStore.mediaOpening = false
        isReady.value = true
        return
      }
      if (!options.preservePlayback) dialogsStore.closeMarkAdding()
      if (isPlayerWindow.value) updatePlayerWindowTitle(media)
      playerStore.changePlayerStatusText({
        text: `${playerStore.nowPlaying + 1}. ${media.name}`,
        icon: 'format-list-bulleted',
        large: true,
      })
      try {
        if (options.paused) {
          videoEl.pause()
        } else if (playerStore.usesLiveTranscode) {
          await liveSession.playCurrentLiveStream(true)
          if (isLoadSrcStale(session)) return
          playerStore.currentTime = targetStartTime
          playerStore.syncPlaybackState()
        } else {
          await videoEl.play()
        }
        if (isLoadSrcStale(session)) return
        playerStore.paused = Boolean(options.paused)
      } catch (e) {
        if (isLoadSrcStale(session)) return
        if (
          !playerStore.usesLiveTranscode
          || !isIgnorablePlaybackError({
            usesLiveTranscode: playerStore.usesLiveTranscode,
            isLiveStreamSeeking: playerStore.isLiveStreamSeeking,
            mediaErrorCode: videoEl.error?.code,
          })
        ) {
          if (playerStore.usesLiveTranscode) {
            liveSession.failTranscode(playbackErrorMessage(e, 'Live transcode playback failed'))
          }
          if (!usesCopyOrRemoteSource(media)) console.log(e)
          if (usesCopyOrRemoteSource(media) && (e as {name?: string})?.name !== 'NotAllowedError') {
            playerStore.playbackError = true
            playerStore.transcodeError = remoteSourceErrorMessage(remoteMediaError(videoEl.error), t)
            playerStore.paused = Boolean(options.paused)
            playerStore.mediaOpening = false
          } else playerStore.paused = true
        }
      }
      if (isLoadSrcStale(session)) return
      isReady.value = true
      playbackStarted()
      // Unknown duration: marks could not be placed before the file itself reported it.
      if (!marksRequested) void getMarks(media)
    } catch (error) {
      if (isLoadSrcStale(session)) return
      playerStore.playbackError = true
      playerStore.transcodeError = usesCopyOrRemoteSource(media) ? remoteSourceErrorMessage(error, t) : playbackErrorMessage(error, t('media.adding.web_video_playback_error'))
      playerStore.mediaOpening = false
      isReady.value = true
    } finally {
      if (!isLoadSrcStale(session)) {
        disposeRemoteLoad()
        playerStore.webVideoLoading = false
        playerStore.webVideoFrameReady = !playerStore.playbackError && Boolean(playerStore.player
          && playerStore.player.readyState >= 2 && !playerStore.player.seeking)
      }
    }
  }

  const reloadWebVideo = async (options: {quality?: number | null; fresh?: boolean} = {}) => {
    const media = playerStore.media
    if (!media || !usesCopyOrRemoteSource(media) || playerStore.webVideoLoading) return
    const time = playerStore.currentTime
    const paused = playerStore.paused
    await loadSrc(media, time, {webQuality: options.quality === undefined ? playerStore.webVideoQuality : options.quality,
      webFresh: options.fresh, preservePlayback: true, paused})
  }

  /** The separate window plays flat video in mpv and VR in HTML5: reopen the file in the other one. */
  const applyVrMode = async () => {
    if (!isPlayerWindow.value || !await isNativePlayerAvailable()) return
    const media = playerStore.media
    if (!playerStore.active || !media || playerStore.isAudioMode) return
    if (Boolean(state.loadedForVr) === (playerStore.vrMode !== 'off')) return
    // The store has the position only of an opened file. Toggled again before the other player
    // opened it, continue from where the first switch started.
    const from = isPositionOf(media)
      ? {id: media.id, time: playerStore.currentTime, paused: playerStore.paused}
      : engineSwitch?.id === media.id ? engineSwitch : null
    engineSwitch = from
    await loadSrc(media, from?.time, {
      webQuality: playerStore.webVideoQuality, preservePlayback: Boolean(from), paused: Boolean(from?.paused),
    })
  }

  const positionWrites = new Map<number, Promise<boolean>>()
  const updatePlaybackTime = async (media: MediaItem, position = playerStore.currentTime): Promise<boolean> => {
    if (media.id <= 0) return false
    const time = Number(position)
    if (!Number.isFinite(time) || time < 0) return false
    // Serialize checkpoints and the final close write for each media item.
    const write = (positionWrites.get(media.id) || Promise.resolve()).then(async () => {
      try {
        await typedApi.updateVideoMetadata(media.id, {time})
        updateItemVideo(media.id, {time})
        return true
      } catch (error) {
        console.warn('Failed to save playback time:', error)
        return false
      }
    })
    positionWrites.set(media.id, write)
    const saved = await write
    if (positionWrites.get(media.id) === write) positionWrites.delete(media.id)
    return saved
  }

  /** The store's position belongs to `media` only once its own file has opened and until it is closed. */
  const isPositionOf = (media: Pick<MediaItem, 'id'> | null | undefined) => Boolean(media)
    && playerStore.active && !playerStore.mediaOpening && playerStore.media?.id === media?.id

  const initPlayingVideo = async (
    media: MediaItem,
    videos: MediaItem[],
    time?: number,
  ) => {
    if (!media || !videos) {
      setNotification({
        type: 'error',
        title: t('player.invalid_video_data'),
        text: t('player.could_not_play_video'),
      })
      return
    }
    // The separate window gets the next video while the previous one is still playing.
    const previous = playerStore.media
    if (playerStore.active && previous && previous.id !== media.id && isPositionOf(previous)) {
      void updatePlaybackTime(previous)
    }
    if (media.id <= 0) {
      playerStore.metadata = {}
      playerStore.marks = []
      playerStore.marksVisible = false
      playerStore.studioMode = false
      playerStore.trimMode = false
      playerStore.selectedMarkId = null
    }
    playerStore.playlist = videos.map((item, index): PlayerPlaylistItem => {
      let thumb = item.thumb
        ? (item.thumb.startsWith('http') ? item.thumb : buildApiUrl(item.thumb))
        : ''
      if (!thumb || thumb === '/images/unavailable.png') {
        const mediaType = findMediaTypeById(appStore.mediaTypes, item.mediaTypeId)
        if (isAudioMediaType(mediaType) || isAudioFilePath(item.path)) {
          thumb = resolveMediaThumbDisplayUrl(appStore.mediaPath, 'audios', item.id)
            || '/images/unavailable.png'
        } else {
          thumb = item.id > 0
            ? (resolveMediaThumbDisplayUrl(appStore.mediaPath, 'videos', item.id) || '/images/unavailable.png')
            : '/images/unavailable.png'
        }
      }
      return {
        ...item,
        key: playlistItemKey(item, index),
        thumb,
      }
    })
    isReady.value = false
    playerStore.playbackError = false
    // Before the dialog shows up: an audio player is lower, and resizing it once open looks like a flicker.
    playerStore.isAudioMode = isAudioMediaType(findMediaTypeById(appStore.mediaTypes, media.mediaTypeId))
      || isAudioFilePath(media.path)
    playerStore.active = true
    const foundIndex = playerStore.playlist.findIndex((item) => {
      if (media.key && item.key) return item.key === media.key
      if (media.markId != null && item.markId != null) return Number(item.markId) === Number(media.markId)
      return Number(item.id) === Number(media.id)
    })
    if (foundIndex >= 0) playerStore.nowPlaying = foundIndex
    if (playerStore.playlistMode.includes('shuffle')) {
      // Shuffle outlives the playlist it was switched on for; its old order points at other items.
      playerStore.playlistShuffle = promotePlaylistIndex(
        createShuffledPlaylistIndexes(playerStore.playlist.length),
        playerStore.nowPlaying,
      )
    }
    // After the index: the opening picture depends on which video it is.
    playerStore.mediaOpening = true
    updatePlayerWindowTitle(media)
    await nextTick()
    const startTime = time != null && Number.isFinite(Number(time))
      ? Number(time)
      : getSegmentStart(media)
    await loadSrc(media, startTime)
    if (media.id <= 0) return
    const mediaTypeId = media.mediaTypeId || getDefaultMediaTypeId(appStore.mediaTypes)
    try {
      const res = await typedApi.getAllMetaInMediaType({mediaTypeId})
      itemsStore.assigned = res.data
    } catch (e) {
      console.log('Error loading metadata:', e)
    }
  }

  return {
    applyVrMode,
    disposeRemoteLoad,
    getMarks,
    getMetadata,
    initPlayingVideo,
    isPositionOf,
    loadSrc,
    reloadWebVideo,
    resolveVideoSource,
    updatePlaybackTime,
  }
}
