import {remoteMediaError, remoteSourceErrorMessage} from '@/services/remoteSourceErrors'
import {ref, computed, onMounted, onBeforeUnmount, watch, nextTick, toRaw, type InjectionKey} from 'vue'
import type { Handler } from 'mitt'
import {useI18n} from 'vue-i18n'
import { debounce } from '@/utils/debounce'
import path from 'path-browserify'
import { buildApiUrl } from '@/services/apiClient'
import { typedApi } from '@/services/typedApi'
import {useAppStore} from '@/stores/app'
import {usePlayerStore} from '@/stores/player'
import {useDialogsStore} from '@/stores/dialogs'
import {useRegistrationStore} from '@/stores/registration'
import {useSettingsStore} from '@/stores/settings'
import {useEventBus} from '@/utils/eventBus'
import {buildMarkPayload} from '@/utils/markAdding'
import {formatMarkTimeRange, getMarkTimelineColor, getMarkTimelineIcon} from '@/composable/playerMarkDisplay'
import {getReadableDuration} from '@/services/formatUtils'
import {getMarkImagePath} from '@/utils/markThumb'
import {saveWebVideoCurrentFrame} from '@/services/webVideoFrames'
import {needsPlayerFrame} from '@/services/playerFrameSource'
import {invalidateFileExistsCache} from '@/services/fileService'
import {isWinElectronUi} from '@/utils/electronUi'
import {clearStashedPlayVideo, takeStashedPlayVideo} from '@/utils/playerShellState'
import {togglePlayerFullscreen} from '@/utils/playerFullscreen'
import {usePlayerHotkeys} from '@/composable/usePlayerHotkeys'
import {usePlayerKeyboardRating} from '@/composable/usePlayerKeyboardRating'
import {usePlayerWindowBridge} from '@/composable/usePlayerWindowBridge'
import {useNativePlayerPointer} from '@/composable/useNativePlayerPointer'
import {usePlayerPlayback} from '@/composable/usePlayerPlayback'
import {handlePlayerVideoWheel} from '@/utils/playerHotkeys'
import {
  getRemainingPlaybackSeconds,
  isPlaylistNavDisabled,
  shouldShowUpNextPreview,
} from '@/composable/usePlayerTransportPlayback'
import {getTranscodePlayerStatus} from '@/utils/playerTranscodeStatus'
import {setNotification} from '@/services/notificationService'
import {openPath as openFilePath, openExternal} from '@/services/shellService'
import {canOpenSeparatePlayer, openSeparatePlayer} from '@/utils/playerWindow'
import {
  canOfferSeparatePlayerFromHtmlError,
  canOfferSystemPlayerSetting,
  isUnsupportedFormatFailure,
} from '@/utils/playerSeparateWindowOffer'
import {hasUnsupportedBrowserVideo} from '@/utils/browserPlaybackSupport'
import {setAlwaysUsePlayer, setUnsupportedVideoPlayer} from '@/services/unsupportedVideoPlayer'
import {isWebVideoPath} from '@shared/webVideo'
import {isRemoteMediaPath, isNasMediaPath, parseNasMediaPath} from '@shared/remoteMedia'
import {
  loadPlayerVolumePrefs,
  persistPlayerMuted,
  persistPlayerVolume,
} from '@/services/playerVolumePrefs'
import {
  abortVideoPlayback,
  cleanupOrphanedLiveTranscode,
  getMarkedLiveTranscodeMediaId,
  installLiveTranscodeUnloadGuard,
} from '@/utils/liveTranscodeLifecycle'
import type { MediaItem } from '@/types/stores'
import type { PlayVideoSwitch, PlayerControlsRef, PlayerMark, PlayerMarksComponentRef } from '@/types/player'
import {getSegmentStart, isClipPlaylistItem} from '@/utils/mediaItem'
import {resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'
import {
  canAutoHidePlayerControls,
  isPlayerChromeMenuOpen,
  isPointerOverPlayerControls,
} from '@/utils/playerControlsVisibility'
import {
  createDelayedClose,
  createOutsideDoubleClickCloser,
  PLAYER_CLICK_SHAKE_MS,
  shouldCloseHtmlPlayerOnOutsideClick,
} from '@/utils/playerOutsideClose'
import {createPlayerCloseTransition} from '@/utils/playerCloseTransition'
import {useOutsideCloseHint} from '@/composable/useOutsideCloseHint'

export function usePlayerSession() {
  const appStore = useAppStore()
  const playerStore = usePlayerStore()
  const dialogsStore = useDialogsStore()
  const registrationStore = useRegistrationStore()
  const settingsStore = useSettingsStore()
  const eventBus = useEventBus()
  const {t} = useI18n()

  const {
    isPlayerWindow,
    updateItemVideo,
    updatePlayerWindowTitle,
    resetPlayerWindowTitle,
    exitElectronFullscreenIfNeeded,
    requestWindowClose,
    attach: attachPlayerWindowBridge,
    detach: detachPlayerWindowBridge,
  } = usePlayerWindowBridge({
    onInvalidPlayData: () => {
      setNotification({
        type: 'error',
        title: t('player.error_title'),
        text: t('player.invalid_video_data'),
      })
    },
  })

  const isReady = ref<boolean | null>(null)
  const videoPlayer = ref<HTMLVideoElement | null>(null)
  const controls = ref<PlayerControlsRef | null>(null)
  const marks = ref<PlayerMarksComponentRef | null>(null)
  const timeoutControls = ref<ReturnType<typeof setTimeout> | number>(-1)

  const {
    bindVideoElement,
    getMarks,
    loadSrc,
    reloadWebVideo,
    updatePlaybackTime,
    isPositionOf,
    clearLiveTranscodeHandlers,
    changeLiveTranscodeMaxHeight,
    disableLiveTranscode,
    initPlayingVideo,
  } = usePlayerPlayback({
    isReady,
    videoPlayer,
    controls,
    marks,
    isPlayerWindow,
    updateItemVideo,
    updatePlayerWindowTitle,
  })

  const player = computed(() => playerStore)
  const isActive = computed(() => isPlayerWindow.value || playerStore.active)
  const playerDialogClass = computed(() => {
    if (!isPlayerWindow.value) return 'dialog-player'
    return isWinElectronUi() ? 'player-standalone--win' : ''
  })
  const reg = computed(() => registrationStore.reg)
  const video = computed(() => playerStore.playlist[playerStore.nowPlaying])
  const currentPlaying = computed(() => video.value ? video.value.name : '')
  const isAudioMode = computed(() => playerStore.isAudioMode)
  const audioThumb = computed(() => {
    const item = video.value
    if (!item) return ''
    if (item.thumb && item.thumb !== '/images/unavailable.png') return item.thumb
    const id = item.id
    if (id == null || !appStore.mediaPath) return ''
    return resolveMediaThumbDisplayUrl(appStore.mediaPath, 'audios', id) || ''
  })
  const audioMetaLine = computed(() => {
    const parts: string[] = []
    const artist = String((video.value as {artist?: string | null} | undefined)?.artist || '').trim()
    const album = String((video.value as {album?: string | null} | undefined)?.album || '').trim()
    if (artist) parts.push(artist)
    if (album) parts.push(album)
    const codec = String(
      playerStore.metadata?.codec
      || (video.value as {codec?: string | null} | undefined)?.codec
      || '',
    ).trim()
    if (codec) parts.push(codec.toUpperCase())
    const bitrate = Number(
      playerStore.metadata?.bitrate
      ?? (video.value as {bitrate?: number | string | null} | undefined)?.bitrate
      ?? 0,
    )
    if (Number.isFinite(bitrate) && bitrate > 0) {
      const kbps = bitrate >= 1000 ? Math.round(bitrate / 1000) : Math.round(bitrate)
      if (kbps > 0) parts.push(`${kbps} kbps`)
    }
    return parts.join(' · ')
  })
  const fileExtension = computed(() => {
    if (!video.value?.path) return ''
    const ext = path.extname(parseNasMediaPath(video.value.path)?.relativePath || video.value.path)
    return ext ? ext.slice(1).toUpperCase() : ''
  })
  const canOfferSeparatePlayer = computed(() => canOfferSeparatePlayerFromHtmlError({
    canOpenSeparatePlayer: canOpenSeparatePlayer(),
    isPlayerWindow: isPlayerWindow.value,
    isAudioMode: isAudioMode.value,
    fileExists: playerStore.is_file_exists,
    playbackError: playerStore.playbackError,
  }))

  const showSystemPlayerSetting = computed(() => canOfferSystemPlayerSetting({
    isPlayerWindow: isPlayerWindow.value,
    isAudioMode: isAudioMode.value,
    isRemote: isRemoteMediaPath(playerStore.media?.path),
    fileExists: playerStore.is_file_exists,
    playbackError: playerStore.playbackError,
  }))
  const alwaysOpenInSystemPlayer = computed({
    get: () => settingsStore.isPlayVideoInSystemPlayer === '1',
    set: (enabled: boolean) => setAlwaysUsePlayer('system', enabled),
  })
  const alwaysOpenInSeparateWindow = computed({
    get: () => settingsStore.open_player_in_separate_window === '1',
    set: (enabled: boolean) => setAlwaysUsePlayer('separate', enabled),
  })
  // "Always" includes unsupported videos, so their switch shows as on (and is disabled in the card).
  const openUnsupportedInSystemPlayer = computed({
    get: () => alwaysOpenInSystemPlayer.value || settingsStore.openUnsupportedVideoInSystemPlayer === '1',
    set: (enabled: boolean) => setUnsupportedVideoPlayer('system', enabled),
  })
  const openUnsupportedInSeparateWindow = computed({
    get: () => settingsStore.openUnsupportedVideoInSeparateWindow === '1'
      || (alwaysOpenInSeparateWindow.value && !openUnsupportedInSystemPlayer.value),
    set: (enabled: boolean) => setUnsupportedVideoPlayer('separate', enabled),
  })

  const formatErrorMessage = computed(() => {
    // mpv plays any container and never transcodes, so the browser-oriented advice below does not apply.
    if (playerStore.nativeEngine && !playerStore.transcodeError) {
      const reason = String(playerStore.player?.error?.message || '').trim()
      return reason ? `${t('player.native_playback_failed')} (${reason})` : t('player.native_playback_failed')
    }

    // Electron HTML dialog: explain that the separate mpv window can play this codec,
    // even when the failure arrived via live transcoding or a remote source.
    if (canOfferSeparatePlayer.value && !isAudioMode.value) {
      return t('player.video_format_try_separate_window')
    }

    if (isRemoteMediaPath(playerStore.media?.path)) {
      return playerStore.transcodeError || remoteSourceErrorMessage(remoteMediaError(playerStore.player?.error || null), t)
    }
    if (playerStore.transcodeError) {
      return `${t('player.transcode_error')}: ${playerStore.transcodeError}`
    }

    const transcodeEnabled = settingsStore.transcodeUnsupportedFormats === '1'

    if (transcodeEnabled && playerStore.usesLiveTranscode) {
      return isAudioMode.value
        ? t('player.audio_playback_failed')
        : t('player.video_playback_failed')
    }

    return isAudioMode.value
      ? t('player.audio_format_not_supported')
      : t('player.video_format_not_supported')
  })
  const showPlaybackError = computed(() =>
    playerStore.active && isReady.value && playerStore.playbackError
  )

  const syncTranscodeBackgroundStatus = () => {
    if (!playerStore.active || playerStore.playbackError) {
      playerStore.clearBackgroundStatus()
      return
    }

    const status = getTranscodePlayerStatus(playerStore, t)
    if (status) {
      playerStore.setBackgroundStatus(status)
    } else {
      playerStore.clearBackgroundStatus()
    }
  }

  watch(
    () => [
      playerStore.active,
      playerStore.playbackError,
      playerStore.usesLiveTranscode,
      playerStore.liveTranscodeStarted,
      playerStore.isLiveStreamSeeking,
      playerStore.isStreamWaiting,
      playerStore.transcodeStatus,
      playerStore.transcodeError,
    ],
    syncTranscodeBackgroundStatus,
    {immediate: true},
  )

  const outsideDoubleClick = createOutsideDoubleClickCloser()
  const outsideCloseHint = useOutsideCloseHint()
  const closeAfterShake = createDelayedClose({
    delayMs: PLAYER_CLICK_SHAKE_MS,
    close: () => {
      void closePlayer()
    },
  })

  const closeTransition = createPlayerCloseTransition()

  const closePlayer = async () => {
    // Already animating out: that call finishes the job.
    if (closeTransition.closing.value) return
    // Before the first await: the playlist and the position may change while closing. A video that
    // is still opening has no position of its own yet, the store holds the previous video's one.
    const mediaToSave = isPositionOf(video.value) ? video.value : null
    const savedCurrentTime = playerStore.currentTime

    // Stop media immediately so audio does not keep playing while async cleanup runs
    // (separate player window is hidden with backgroundThrottling: false).
    playerStore.player?.pause()
    const {stopSimilarRadio} = await import('@/services/similarRadio')
    stopSimilarRadio({silent: true})

    // A hidden dialog would stay fullscreen as a black screen.
    if (!isPlayerWindow.value && document.fullscreenElement) {
      await document.exitFullscreen().catch(() => {})
      playerStore.fullscreen = false
    }
    if (document.pictureInPictureElement) {
      try {
        await document.exitPictureInPicture()
      } catch {
        // ignore
      }
    }

    // The separate window is hidden by its main process; the dialog keeps its picture until it has left.
    if (!isPlayerWindow.value && playerStore.active) {
      closeAfterShake.cancel()
      outsideCloseHint.hide()
      if (!await closeTransition.start()) return
    }

    abortVideoPlayback(playerStore.player)
    outsideDoubleClick.reset()
    outsideCloseHint.hide()
    closeAfterShake.cancel()
    playerStore.active = false
    closeTransition.reset()
    playerStore.playbackError = false
    playerStore.transcodeStatus = 'none'
    playerStore.transcodeError = null
    playerStore.usesLiveTranscode = false
    playerStore.liveTranscodeStarted = false
    playerStore.liveTranscodeMediaId = null
    playerStore.liveTranscodeMaxHeight = '1080'
    playerStore.liveTranscodeOfferable = false
    playerStore.liveTranscodeDisabled = false
    playerStore.liveStreamSeekHandler = null
    playerStore.liveStreamOffset = 0
    playerStore.bufferedRanges = []
    playerStore.isLiveStreamSeeking = false
    playerStore.isStreamWaiting = false
    playerStore.webVideoLoading = false
    playerStore.webVideoQualities = []
    playerStore.webVideoQuality = null
    playerStore.webVideoAdaptive = false
    playerStore.playbackSourceInfo = null
    playerStore.webVideoFrameReady = false
    playerStore.mediaOpening = false
    playerStore.clearBackgroundStatus()
    isReady.value = false

    clearInterval(playerStore.currentTimeTimeout)
    playerStore.isAudioMode = false
    playerStore.paused = false
    detachHotkeys()
    resetPlayerWindowTitle()

    if (mediaToSave) await updatePlaybackTime(mediaToSave, savedCurrentTime)
    // Reopened while the position was being saved: the rest belongs to the new video.
    if (playerStore.active) return

    await clearLiveTranscodeHandlers()
    if (!playerStore.active) playerStore.currentTime = 0
  }

  /** Close by the user. The separate window has to go away too: its main process stops playback and hides it. */
  const requestClose = () => {
    if (!requestWindowClose()) void closePlayer()
  }

  const openInSeparateWindow = async () => {
    if (!canOfferSeparatePlayer.value) return
    const current = video.value
    if (!current) return

    const opened = openSeparatePlayer({
      video: toRaw(current),
      videos: playerStore.playlist.map((item) => toRaw(item)),
      time: playerStore.currentTime,
    })
    if (!opened) return
    await closePlayer()
  }

  // Videos the check before opening cannot cover: remote files, unknown codecs, the next playlist item.
  // The codec may arrive after the error, so both are watched.
  watch(
    [canOfferSeparatePlayer, () => playerStore.metadata?.codec],
    ([offered, codec]) => {
      if (!offered || settingsStore.openUnsupportedVideoInSeparateWindow !== '1') return
      const media = playerStore.player
      if (!isUnsupportedFormatFailure({
        errorCode: media?.error?.code,
        codecUnsupported: hasUnsupportedBrowserVideo(document.createElement('video'), codec ? String(codec) : null),
        isRemote: isRemoteMediaPath(playerStore.media?.path),
      })) return
      void openInSeparateWindow()
    },
  )

  const onPlayerClickOutside = () => {
    const isDoubleClick = outsideDoubleClick.registerClick()
    if (!shouldCloseHtmlPlayerOnOutsideClick({
      paused: playerStore.paused,
      fullscreen: playerStore.fullscreen,
      isDoubleClick,
    })) {
      if (!playerStore.paused && !playerStore.fullscreen) outsideCloseHint.show()
      return
    }
    outsideCloseHint.hide()
    // click:outside runs before Vuetify starts the 150ms shake; wait so it can finish.
    closeAfterShake.request()
  }

  const playerWrapperProps = computed(() => {
    if (isPlayerWindow.value) {
      return {
        class: ['player-standalone', playerDialogClass.value].filter(Boolean),
      }
    }

    return {
      'onUpdate:modelValue': closePlayer,
      'onClick:outside': onPlayerClickOutside,
      onAfterLeave: closeTransition.finish,
      modelValue: isActive.value && !closeTransition.closing.value,
      // Keep the dialog while playing or fullscreen so a single scrim/Escape click does
      // not abort playback; paused + windowed still allows closing via the overlay.
      // A double-click on the scrim still closes while playing (see onPlayerClickOutside).
      // Leave click animation on: Vuetify shakes the content on a blocked scrim click.
      persistent: !playerStore.paused || playerStore.fullscreen,
      contentClass: playerDialogClass.value,
      width: 2000,
      eager: true,
      // Root overflow is already locked; Vuetify's default `block` scroll strategy would
      // set `html { position: fixed }` and collapse the vibrancy sidebar under the dark scrim.
      scrollStrategy: 'none',
    }
  })

  const openPath = () => {
    if (!video.value?.path || isNasMediaPath(video.value.path)) return
    if (isWebVideoPath(video.value.path)) {
      void openExternal(video.value.path)
      return
    }
    openFilePath(video.value.path, false)
  }

  const stopSmoothScroll = (event: MouseEvent) => {
    if (event.button != 1) return
    event.preventDefault()
    event.stopPropagation()
  }

  const showControls = () => {
    playerStore.isControlsVisible = true
    clearTimeout(timeoutControls.value)
  }

  const getControlsEl = () => document.getElementById('player')?.querySelector('.controls') ?? null

  /** Chrome has pointer-events:none gaps; derive hover from geometry + open player menus. */
  const syncControlsHover = (clientX?: number, clientY?: number) => {
    const overChrome = clientX != null && clientY != null
      && isPointerOverPlayerControls(clientX, clientY, getControlsEl())
    playerStore.mouseOverControls = overChrome || isPlayerChromeMenuOpen()
  }

  const canHideControls = () => canAutoHidePlayerControls({
    active: playerStore.active,
    paused: playerStore.paused,
    mouseOverControls: playerStore.mouseOverControls,
    trimMode: playerStore.trimMode,
    studioMode: playerStore.studioMode,
    markAdding: dialogsStore.markAdding.show,
    fullscreen: playerStore.fullscreen,
    // Transparent window hit-testing can drop mousemove and leave hidden chrome stuck off.
    // Fullscreen uses an OS cursor fallback when native mpv swallows DOM mouse events.
    fragilePointerSurface: isPlayerWindow.value || playerStore.nativeEngine,
  })

  const scheduleHideControls = () => {
    clearTimeout(timeoutControls.value)
    if (!canHideControls()) return
    timeoutControls.value = window.setTimeout(() => {
      // Menus / pause / editing can start after this timer was scheduled.
      if (isPlayerChromeMenuOpen()) {
        playerStore.mouseOverControls = true
        return
      }
      if (!canHideControls()) return
      const hasNext = !isPlaylistNavDisabled({
        playlistMode: playerStore.playlistMode,
        playlistShuffle: playerStore.playlistShuffle,
        nowPlaying: playerStore.nowPlaying,
        playlistLength: playerStore.playlist.length,
        direction: 'next',
      })
      if (shouldShowUpNextPreview({
        remainingSeconds: getRemainingPlaybackSeconds(playerStore.currentTime, playerStore.duration),
        hasNext,
      })) return

      playerStore.isControlsVisible = false
    }, 3000)
  }

  const bumpChrome = () => {
    showControls()
    scheduleHideControls()
  }

  const {setRating: setKeyboardRating} = usePlayerKeyboardRating()
  const {attach: attachHotkeys, detach: detachHotkeys} = usePlayerHotkeys(() => ({
    playerStore,
    setRating: (rating: number) => { void setKeyboardRating(rating) },
    controls: controls.value,
    togglePause,
    toggleFullscreen,
    changeVolume,
    openAddingMark,
    closePlayer: requestClose,
    showControls: bumpChrome,
  }))

  watch(canHideControls, (canHide) => {
    if (canHide) scheduleHideControls()
    else showControls()
  }, {immediate: true})

  const toggleFullscreen = async () => {
    showControls()
    controls.value?.resize?.()

    await togglePlayerFullscreen({
      isFullscreen: () => playerStore.fullscreen,
      setFullscreen: (value) => { playerStore.fullscreen = value },
      enter: async () => {
        const entering = document.getElementById('player')?.requestFullscreen()
        if (!playerStore.isAudioMode && screen.orientation?.lock) {
          screen.orientation.lock('landscape').catch(() => {})
        }
        await entering
      },
      exit: async () => {
        try {
          screen.orientation.unlock()
          await document.exitFullscreen()
        } catch (e) {
          exitElectronFullscreenIfNeeded()
          console.log(e)
        }
      },
    })
  }

  const togglePictureInPicture = async () => {
    if (playerStore.nativeEngine) return
    showControls()
    try {
      if (playerStore.fullscreen) {
        await document.exitFullscreen()
        playerStore.fullscreen = false
      }

      if (document.pictureInPictureElement) {
        await document.exitPictureInPicture()
      } else if (document.pictureInPictureEnabled && playerStore.player) {
        await playerStore.player.requestPictureInPicture()
      }
    } catch (error) {
      // The browser refuses while the video has no picture yet.
      console.warn('Failed to toggle picture-in-picture', error)
    }
  }

  const changeVolume = (e: WheelEvent | { volume?: number; deltaY?: number }) => {
    if (!playerStore.player) return

    let volume: number
    if (e.deltaY !== undefined) {
      volume = Number((playerStore.player.volume + e.deltaY / 1000 / 2).toFixed(2))
    } else if ('volume' in e && e.volume !== undefined) {
      volume = e.volume
    } else {
      return
    }

    if (volume < 0) volume = 0
    if (volume > 1) volume = 1

    // Same as the volume slider: turning the sound up also unmutes.
    if (playerStore.muted && volume > playerStore.volume) playerStore.muted = false
    playerStore.player.volume = volume
    playerStore.volume = volume
    persistPlayerVolume(volume)
    playerStore.showVolumeHint()
  }

  const onVideoWheel = (event: WheelEvent) => {
    if (!playerStore.active) return
    handlePlayerVideoWheel(event, {
      controls: controls.value,
      changeVolume,
      playerStore,
    })
  }

  const clickOnVideo = (e: MouseEvent) => {
    switch (e.button) {
      case 3:
        controls.value?.prev?.()
        break
      case 4:
        controls.value?.next?.()
        break
    }
  }

  let playRequest = 0
  const playVideoObject = async (videos: PlayVideoSwitch) => {
    const {n, o} = videos
    const request = ++playRequest
    // Skipping quickly through the playlist: a video that has not opened has no position to save.
    if (o && isPositionOf(o)) {
      const saving = updatePlaybackTime(o)
      // Only a replay of the same video reads this position back; another one opens at once.
      if (o.id === n.id) {
        await saving
        if (request !== playRequest || !playerStore.active) return
      }
    }

    const nextIndex = playerStore.playlist.findIndex((item) => {
      if (n.key && item.key) return item.key === n.key
      if (n.markId != null && item.markId != null) return Number(item.markId) === Number(n.markId)
      return false
    })
    if (nextIndex >= 0) {
      playerStore.nowPlaying = nextIndex
    }

    const start = getSegmentStart(n)
    const sameMedia = Boolean(o && n?.id != null && o.id === n.id)
    // Same-file browser seeks land on the previous keyframe and leave the playhead
    // before the mark. Always reload clip items so live/accurate start can apply.
    const canSeekSameMedia = sameMedia
      && start != null
      && !isClipPlaylistItem(n)
      && !playerStore.usesLiveTranscode
      && playerStore.player

    if (canSeekSameMedia) {
      const videoEl = playerStore.player
      playerStore.mediaOpening = false
      playerStore.playerJumpTo(start)
      playerStore.changePlayerStatusText({
        text: `${playerStore.nowPlaying + 1}. ${n.name}`,
        icon: 'format-list-bulleted',
        large: true,
      })
      if (playerStore.paused && videoEl) {
        try {
          await videoEl.play()
          playerStore.paused = false
        } catch {
          // ignore autoplay failures
        }
      }
      return
    }

    playerStore.mediaOpening = true
    await loadSrc(n, start)
  }

  const togglePause = () => {
    controls.value?.togglePause?.()
  }

  const moveOverPlayer = debounce((e: MouseEvent) => {
    if (!playerStore.active) return
    // Hidden chrome drops pointer-events; revival must accept zero-movement mousemove
    // (common over the transparent native player surface).
    if (playerStore.isControlsVisible && !e.movementX && !e.movementY) return
    syncControlsHover(e.clientX, e.clientY)
    showControls()
    scheduleHideControls()
  }, 5)

  const leavePlayer = () => {
    playerStore.mouseOverControls = isPlayerChromeMenuOpen()
    if (!playerStore.active) return
    scheduleHideControls()
  }

  // Poll the OS cursor when DOM mousemove is unreliable: fullscreen always, and any time
  // chrome has already faded out on the transparent native surface (revival path).
  useNativePlayerPointer(
    computed(() => (
      playerStore.active
      && playerStore.nativeEngine
      && (playerStore.fullscreen || !playerStore.isControlsVisible)
    )),
    ({x, y}) => {
      syncControlsHover(x, y)
      showControls()
      scheduleHideControls()
    },
  )

  const openAddingMark = (type?: string) => {
    if (!playerStore.isLibraryMedia) return
    playerStore.studioMode = true
    playerStore.selectedMarkId = null
    dialogsStore.openMarkAdding({
      time: playerStore.currentTime,
      type: type || 'favorite',
    })
  }

  const addTagToMedia = async (tagId: number | string, metaId?: number | string) => {
    if (!video.value?.id) return

    const response = await typedApi.createTagsInMediaOne({
      mediaId: video.value.id,
      tagId,
      metaId: metaId ?? appStore.getTagById(Number(tagId))?.metaId,
    })

    if (response.data?.[1]) {
      setNotification({
        title: t('player.tag_added_to_video'),
        type: 'success',
        icon: 'tag',
      })
    }

    updateItemVideo(video.value.id)
  }

  const addMarkTagToMedia = async (tagId: number | string, metaId?: number | string) => {
    try {
      await addTagToMedia(tagId, metaId)
    } catch (e) {
      // The server links the marker's tag when the marker is saved, so a failure here is not fatal.
      console.warn('Failed adding marker tag to media', e)
    }
  }

  const restorePlayhead = (resume: {time: number; at: number; playing: boolean}) => {
    if (!playerStore.player || playerStore.webVideoLoading) return
    const expected = resume.time + (resume.playing ? (Date.now() - resume.at) / 1000 : 0)
    if (Math.abs(playerStore.currentTime - expected) <= 2) return
    playerStore.playerJumpTo(expected, {silent: true})
  }

  const getMarkStatusInfo = (mark: PlayerMark | null | undefined, fallback: {icon: string}) => {
    if (!mark) return {icon: fallback.icon, color: null as string | null, details: null as string | null}
    const typeLabel = mark.type === 'favorite'
      ? t('meta.default_names.favorite')
      : mark.type === 'meta'
        ? t('player.mark_dialog.tag_type')
        : t('meta.default_names.bookmark')
    const title = mark.type === 'meta'
      ? (mark.tag?.name || mark['tag.name'] || '')
      : (mark.text || '')
    const head = [typeLabel, String(title || '').trim()].filter(Boolean).join(' · ')
    const time = formatMarkTimeRange(mark, (duration) => getReadableDuration(duration))
    const videoName = video.value?.name || ''
    return {
      icon: getMarkTimelineIcon(mark) === 'tooltip' ? 'tag' : getMarkTimelineIcon(mark),
      color: getMarkTimelineColor(mark),
      details: [`${head} · ${time}`, videoName].filter(Boolean).join('\n'),
    }
  }

  const addMark = async (data: Record<string, unknown> = {}) => {
    const media = video.value
    if (!media?.id) return
    // Saving takes a few requests; the playlist may move on to another video meanwhile.
    const isStillOpen = () => playerStore.active && playerStore.media?.id === media.id

    const adding = dialogsStore.markAdding
    const editId = Number(adding.editId)
    const isEditing = Number.isFinite(editId) && editId > 0
    dialogsStore.setMarkAddingSubmitting(true)
    // Saving must never move the playhead: remember where it is to put it back if anything seeks.
    const resume = {time: playerStore.currentTime, at: Date.now(), playing: !playerStore.paused}

    const mark = buildMarkPayload({
      adding,
      data,
      mediaId: media.id,
    }) as {
      type: string
      time: number
      end: number | null
      mediaId: number
      tagId?: number | string | null
      text?: string | null
    }

    try {
      let savedId = isEditing ? editId : null

      // The media gets the marker's tag first (the server links it too, so this is only a fast path with a notice).
      if (mark.tagId) await addMarkTagToMedia(mark.tagId, Number(adding.meta?.id) || undefined)

      if (isEditing) {
        await typedApi.updateMark(editId, mark)
        try {
          if (await needsPlayerFrame(media)) {
            if (isStillOpen()) await saveWebVideoCurrentFrame({video: playerStore.player, mediaId: media.id, mediaPath: media.path,
              markId: editId, expectedTime: mark.time})
          } else await typedApi.createMarkThumb({
            markId: editId,
            mediaId: media.id,
            overwrite: true,
          })
          if (appStore.mediaPath) {
            invalidateFileExistsCache(getMarkImagePath(appStore.mediaPath, editId))
          }
          eventBus.emit('updateMarkImage', editId)
        } catch (thumbError) {
          console.warn('Failed refreshing mark thumb after edit', thumbError)
        }
      } else {
        const created = await typedApi.createMark(mark)
        savedId = Number(created.data?.id) || null
        if (savedId && await needsPlayerFrame(media) && isStillOpen()) {
          try {
            if (await saveWebVideoCurrentFrame({video: playerStore.player, mediaId: media.id, mediaPath: media.path,
              markId: savedId, expectedTime: mark.time})) {
              invalidateFileExistsCache(getMarkImagePath(appStore.mediaPath, savedId))
              eventBus.emit('updateMarkImage', savedId)
            }
          } catch { /* A marker is useful even when its image cannot be captured. */ }
        }
      }

      if (isStillOpen()) {
        await getMarks(media)
        if (isStillOpen()) restorePlayhead(resume)
      }
      // Marker/tag edits belong on the wall card too (main + separate player window via IPC).
      updateItemVideo(media.id)
      if (!isStillOpen()) return
      const savedMark = savedId != null
        ? playerStore.marks.find((item) => Number(item.id) === savedId)
        : null
      const status = getMarkStatusInfo(savedMark, {icon: isEditing ? 'content-save' : 'tooltip-plus'})
      playerStore.changePlayerStatusText({
        text: t(isEditing ? 'player.mark_updated' : 'player.mark_added'),
        icon: status.icon,
        color: status.color,
        details: status.details,
      })
      if (playerStore.studioMode) {
        const saved = savedId != null
          ? playerStore.marks.find((item) => Number(item.id) === savedId)
          : null
        if (saved) {
          playerStore.selectedMarkId = Number(saved.id)
          dialogsStore.openMarkEditing(saved)
        } else {
          playerStore.selectedMarkId = null
          dialogsStore.openMarkAdding({ time: playerStore.currentTime })
        }
      } else {
        dialogsStore.closeMarkAdding()
      }
    } catch (e: unknown) {
      console.error(e)
      const err = e as { response?: { data?: { message?: string } }; message?: string }
      setNotification({
        type: 'error',
        title: isEditing
          ? t('player.mark_dialog.save_failed')
          : t('player.mark_dialog.add_failed'),
        text: err?.response?.data?.message || err?.message,
      })
    } finally {
      dialogsStore.setMarkAddingSubmitting(false)
    }
  }

  const editMark = (mark: PlayerMark) => {
    if (!playerStore.isLibraryMedia) return
    if (
      dialogsStore.markAdding.show
      && Number(dialogsStore.markAdding.editId) === Number(mark.id)
    ) return
    playerStore.studioMode = true
    playerStore.marksVisible = true
    if (mark.id != null) playerStore.selectedMarkId = mark.id
    dialogsStore.openMarkEditing(mark)
  }

  const removeMark = async (mark: PlayerMark) => {
    if (!playerStore.isLibraryMedia || !mark.id) return
    try {
      await typedApi.deleteMark(mark.id)
      await getMarks(video.value)
      if (video.value?.id) updateItemVideo(video.value.id)
    } catch (e) {
      console.log(e)
    }
  }

  const nextVideo = () => {
    controls.value?.next?.()
  }

  const openVideo: typeof initPlayingVideo = (...args) => {
    // Picked while the previous video was still animating out: keep the dialog.
    closeTransition.cancel()
    return initPlayingVideo(...args)
  }

  const handlePlayVideoEvent: Handler = (event) => {
    clearStashedPlayVideo()
    const payload = event as {
      video?: MediaItem
      videos?: MediaItem[]
      time?: number
    }
    if (payload?.video) {
      const {video: media, videos, time} = payload
      void openVideo(media, videos ?? [], time)
    }
  }

  const exitHandler = () => {
    const legacyDoc = document as Document & {
      webkitIsFullScreen?: boolean
      mozFullScreen?: boolean
      msFullscreenElement?: Element | null
    }
    if (!legacyDoc.webkitIsFullScreen && !legacyDoc.mozFullScreen && !legacyDoc.msFullscreenElement) {
      playerStore.fullscreen = false
    }
  }

  let removeLiveTranscodeUnloadGuard: (() => void) | null = null

  onMounted(async () => {
    await cleanupOrphanedLiveTranscode({
      buildStopUrl: (mediaId: number | string) => buildApiUrl(`/api/video/${mediaId}/transcode/stream`),
      stopAllUrl: buildApiUrl('/api/transcode/streams'),
    })

    removeLiveTranscodeUnloadGuard = installLiveTranscodeUnloadGuard({
      getMediaId: () => playerStore.liveTranscodeMediaId || getMarkedLiveTranscodeMediaId(),
      buildStopUrl: (mediaId: number | string) => buildApiUrl(`/api/video/${mediaId}/transcode/stream`),
      stopAllUrl: buildApiUrl('/api/transcode/streams'),
      abortPlayback: () => abortVideoPlayback(playerStore.player),
    })

    await nextTick()
    const prefs = loadPlayerVolumePrefs()
    playerStore.volume = prefs.volume
    playerStore.muted = prefs.muted
    if (playerStore.player) {
      playerStore.player.volume = prefs.volume
      playerStore.player.muted = prefs.muted
    }
    bindVideoElement(videoPlayer.value)

    eventBus.on('playVideo', handlePlayVideoEvent)
    const stashedPlay = takeStashedPlayVideo()
    if (stashedPlay) handlePlayVideoEvent(stashedPlay)

    attachPlayerWindowBridge({
      onPlayVideo: openVideo,
      onStopPlaying: closePlayer,
    })

    if (document.addEventListener) {
      document.addEventListener('fullscreenchange', exitHandler, false)
      document.addEventListener('mozfullscreenchange', exitHandler, false)
      document.addEventListener('MSFullscreenChange', exitHandler, false)
      document.addEventListener('webkitfullscreenchange', exitHandler, false)
    }
  })

  onBeforeUnmount(() => {
    removeLiveTranscodeUnloadGuard?.()
    removeLiveTranscodeUnloadGuard = null
    eventBus.off('playVideo', handlePlayVideoEvent)
    detachPlayerWindowBridge()
    clearTimeout(timeoutControls.value)
    closeAfterShake.cancel()
    closeTransition.cancel()
    document.removeEventListener('fullscreenchange', exitHandler)
    document.removeEventListener('mozfullscreenchange', exitHandler)
    document.removeEventListener('MSFullscreenChange', exitHandler)
    document.removeEventListener('webkitfullscreenchange', exitHandler)
  })

  // The hint is only true while a single scrim click is blocked.
  watch(() => playerStore.paused || playerStore.fullscreen, (hintObsolete) => {
    if (hintObsolete) outsideCloseHint.hide()
  })

  watch(() => playerStore.active, (active) => {
    if (active) attachHotkeys()
    else detachHotkeys()
  }, {immediate: true})

  watch(() => playerStore.volume, (newValue, oldValue) => {
    if (newValue !== oldValue && playerStore.player) {
      playerStore.player.volume = newValue
    }
    if (newValue !== oldValue) {
      persistPlayerVolume(newValue)
    }
  })

  watch(() => playerStore.muted, (muted) => {
    if (playerStore.player) {
      playerStore.player.muted = muted
    }
    persistPlayerMuted(muted)
  })

  return {
    player,
    playerStore,
    dialogsStore,
    isPlayerWindow,
    isActive,
    playerWrapperProps,
    outsideCloseHintVisible: outsideCloseHint.visible,
    reg,
    videoPlayer,
    bindVideoElement,
    controls,
    marks,
    currentPlaying,
    isAudioMode,
    audioThumb,
    audioMetaLine,
    fileExtension,
    formatErrorMessage,
    showPlaybackError,
    canOfferSeparatePlayer,
    openInSeparateWindow,
    showSystemPlayerSetting,
    openUnsupportedInSystemPlayer,
    openUnsupportedInSeparateWindow,
    alwaysOpenInSystemPlayer,
    alwaysOpenInSeparateWindow,
    closePlayer: requestClose,
    reloadWebVideo,
    changeLiveTranscodeMaxHeight,
    disableLiveTranscode,
    stopSmoothScroll,
    moveOverPlayer,
    leavePlayer,
    togglePause,
    toggleFullscreen,
    togglePictureInPicture,
    onVideoWheel,
    clickOnVideo,
    playVideoObject,
    changeVolume,
    showControls,
    openAddingMark,
    addMark,
    editMark,
    removeMark,
    openPath,
    nextVideo,
    updateItemVideo,
  }
}

export type PlayerSessionContext = ReturnType<typeof usePlayerSession>

export const PLAYER_SESSION_KEY: InjectionKey<PlayerSessionContext> = Symbol('playerSession')
