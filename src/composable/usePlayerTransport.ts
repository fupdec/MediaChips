import {ref, computed, watch, inject, onMounted, onBeforeUnmount} from 'vue'
import {useI18n} from 'vue-i18n'
import {useRoute} from 'vue-router'
import {useDisplay} from 'vuetify'
import path from 'path-browserify'
import {typedApi} from '@/services/typedApi'
import {useAppStore} from '@/stores/app'
import {usePlayerStore} from '@/stores/player'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsStore} from '@/stores/items'
import {useEventBus} from '@/utils/eventBus'
import {useItemsListSync} from '@/composable/itemsListSync'
import {getDefaultMediaTypeId} from '@/utils/mediaType'
import {isStandalonePlayerRoute} from '@/utils/playerWindow'
import {createThumb} from '@/services/fileService'
import {isRemoteMediaPath, isNasMediaPath, parseNasMediaPath} from '@shared/remoteMedia'
import {isWebVideoPath} from '@shared/webVideo'
import {saveWebVideoCurrentFrame} from '@/services/webVideoFrames'
import {needsPlayerFrame} from '@/services/playerFrameSource'
import {openExternal} from '@/services/shellService'
import {invalidateVideoThumbCaches} from '@/utils/thumbDisplayCache'
import {getReadableDuration} from '@/services/formatUtils'
import {setNotification} from '@/services/notificationService'
import {
  getVolumeDeltaFromWheel,
  preventWheelDefault,
} from '@/utils/playerWheel'
import {
  isPlaylistNavDisabled,
  playerTransportDensity,
  resolvePlaylistIndex,
} from '@/composable/usePlayerTransportPlayback'
import {playlistStateAfterRemoval} from '@/composable/playerPlaylist'
import {PLAYER_SESSION_KEY, type PlayerSessionContext} from '@/composable/usePlayerSession'
import {usePlayerTrim} from '@/composable/usePlayerTrim'
import {maybeRefillSimilarRadio} from '@/services/similarRadio'
import {useShowInLibrary} from '@/composable/useShowInLibrary'
import type { MediaItem } from '@/types/stores'
import type { PlayerMark, PlayVideoSwitch } from '@/types/player'

interface VideoEditComponentRef {
  save?: () => Promise<boolean>
  isDirty?: () => boolean
  syncMediaFile?: (patch: Partial<MediaItem>) => void
}

interface UsePlayerTransportOptions {
  emit: {
    (event: 'showControls'): void
    (event: 'play', payload: PlayVideoSwitch): void
    (event: 'changeVolume', payload: { deltaY?: number; volume?: number }): void
    (event: 'addMark'): void
    (event: 'removeMark', mark: PlayerMark): void
    (event: 'updateVideo', id: number | string): void
    (event: 'close'): void
  }
  jumpToMark: (type: 'prev' | 'next') => void
}

export function usePlayerTransport({emit, jumpToMark}: UsePlayerTransportOptions) {
  const session = inject<PlayerSessionContext | null>(PLAYER_SESSION_KEY, null)
  const appStore = useAppStore()
  const playerStore = usePlayerStore()
  const dialogsStore = useDialogsStore()
  const itemsStore = useItemsStore()
  const eventBus = useEventBus()
  const listSync = useItemsListSync()
  const route = useRoute()
  const {xs, xl, mdAndDown, smAndDown} = useDisplay()
  const {t} = useI18n()
  const {showInLibrary: openInLibrary} = useShowInLibrary()
  const trim = usePlayerTrim(session)

  const editingComponent = ref<VideoEditComponentRef | null>(null)
  const speeds = ref([0.25, 0.5, 0.75, 1, 1.25, 1.5, 1.75, 2])
  const transcodeHeights = ['0', '1080', '720', '480'] as const
  const video_editing = ref<MediaItem | null>(null)
  const dialog_video_edit = ref(false)

  const player = computed(() => playerStore)
  const is_separate_window = computed(() => isStandalonePlayerRoute(route))
  const video = computed(() => player.value.playlist[player.value.nowPlaying])
  const isAudioMode = computed(() => playerStore.isAudioMode)
  const isWebVideo = computed(() => isRemoteMediaPath(video.value?.path))
  const canCaptureFrame = computed(() => !isAudioMode.value && !playerStore.webVideoLoading && !playerStore.playbackError
    && (!isWebVideo.value || playerStore.nativeEngine || playerStore.webVideoFrameReady))

  const refreshWebVideo = () => session?.reloadWebVideo({fresh: true})
  const changeWebVideoQuality = (quality: number | null) => session?.reloadWebVideo({quality})
  const canOpenSourcePage = computed(() => isWebVideoPath(video.value?.path))
  const openWebVideoPage = () => canOpenSourcePage.value && video.value?.path && openExternal(video.value.path)

  const coarsePointer = ref(typeof window !== 'undefined' && window.matchMedia?.('(pointer: coarse)').matches)
  let coarsePointerMedia: MediaQueryList | null = null
  const syncCoarsePointer = () => {
    coarsePointer.value = !!coarsePointerMedia?.matches
  }
  onMounted(() => {
    coarsePointerMedia = window.matchMedia('(pointer: coarse)')
    syncCoarsePointer()
    coarsePointerMedia.addEventListener('change', syncCoarsePointer)
  })
  onBeforeUnmount(() => {
    coarsePointerMedia?.removeEventListener('change', syncCoarsePointer)
  })

  const density = computed(() => playerTransportDensity({
    smAndDown: smAndDown.value,
    mdAndDown: mdAndDown.value,
    coarsePointer: !!coarsePointer.value,
  }))

  const isPrevDisabled = computed(() => isPlaylistNavDisabled({
    playlistMode: player.value.playlistMode,
    playlistShuffle: player.value.playlistShuffle,
    nowPlaying: player.value.nowPlaying,
    playlistLength: player.value.playlist.length,
    direction: 'prev',
  }))

  const isNextDisabled = computed(() => isPlaylistNavDisabled({
    playlistMode: player.value.playlistMode,
    playlistShuffle: player.value.playlistShuffle,
    nowPlaying: player.value.nowPlaying,
    playlistLength: player.value.playlist.length,
    direction: 'next',
  }))

  const volumeIcon = computed(() => {
    if (player.value.muted) return 'volume-mute'
    if (player.value.volume > 0.7) return 'volume-high'
    if (player.value.volume > 0.3) return 'volume-medium'
    return 'volume-low'
  })

  const msToTime = (time: number) => getReadableDuration(time)

  const play = () => {
    emit('showControls')
    playerStore.playerPlay()
  }

  const pause = () => {
    emit('showControls')
    playerStore.playerPause()
  }

  const stop = () => {
    emit('showControls')
    playerStore.playerStop()
  }

  const togglePause = () => {
    emit('showControls')
    player.value.paused ? play() : pause()
  }

  const navigatePlaylist = async (direction: 'prev' | 'next') => {
    const disabled = direction === 'prev' ? isPrevDisabled.value : isNextDisabled.value
    if (disabled) return

    playerStore.paused = false
    const current = video.value
    if (!current) return

    const nextIndex = resolvePlaylistIndex({
      playlistMode: player.value.playlistMode,
      playlistShuffle: player.value.playlistShuffle,
      nowPlaying: player.value.nowPlaying,
      playlistLength: player.value.playlist.length,
      direction,
    })
    if (nextIndex == null) return

    playerStore.nowPlaying = nextIndex

    emit('play', {n: video.value!, o: current})
    if (player.value.playlistVisible) {
      eventBus.emit('scrollToNowPlaying')
    }
    maybeRefillSimilarRadio()
  }

  const prev = () => navigatePlaylist('prev')
  const next = () => navigatePlaylist('next')

  const togglePlaylist = () => {
    if (player.value.playlist.length <= 1) return
    player.value.playlistVisible = !player.value.playlistVisible
    if (!player.value.playlistVisible) return
    eventBus.emit('scrollToNowPlaying')
  }

  const toggleMarks = () => {
    if (!playerStore.isLibraryMedia) return
    playerStore.marksVisible = !playerStore.marksVisible
  }

  const exitStudioLayer = () => {
    if (playerStore.trimMode) {
      trim.exitTrimMode()
      return
    }
    if (playerStore.studioMode) {
      playerStore.studioMode = false
    }
  }

  const toggleStudioMode = () => {
    if (!playerStore.isLibraryMedia) return
    if (playerStore.studioMode) {
      playerStore.studioMode = false
      return
    }
    playerStore.studioMode = true
    playerStore.selectedMarkId = null
    dialogsStore.openMarkAdding({ time: playerStore.currentTime })
  }

  const toggleMute = () => {
    if (!player.value.player) return

    player.value.player.muted = !player.value.player.muted
    playerStore.muted = player.value.player.muted
    playerStore.showVolumeHint()
  }

  const changeVolume = (e: { deltaY?: number; volume?: number }) => {
    emit('changeVolume', e)
  }

  const handleVolumeWheel = (e: WheelEvent, {slider = false}: { slider?: boolean } = {}) => {
    if (e.altKey) return

    preventWheelDefault(e)
    emit('showControls')

    changeVolume({
      deltaY: getVolumeDeltaFromWheel(e, {slider}),
    })
  }

  const handleVolumeSliderWheel = (e: WheelEvent) => {
    handleVolumeWheel(e, {slider: true})
  }

  const changeSpeed = (speed: number) => {
    playerStore.speed = speed
    if (player.value.player) {
      player.value.player.playbackRate = speed
    }

    playerStore.changePlayerStatusText({
      text: t('player.playback_speed', {
        speed: speed === 1 ? t('common.normal').toLowerCase() : speed,
      }),
      icon: 'play-speed',
    })
  }

  const transcodeQualityLabel = (height: string) => {
    if (height === '0') return t('player.controls.transcode_quality_original')
    return t(`player.controls.transcode_quality_${height}`)
  }

  const changeTranscodeMaxHeight = async (maxHeight: string | number) => {
    if (!session?.changeLiveTranscodeMaxHeight) return

    await session.changeLiveTranscodeMaxHeight(maxHeight)

    playerStore.changePlayerStatusText({
      text: transcodeQualityLabel(String(maxHeight)),
      icon: 'high-definition-box',
    })
  }

  const disableLiveTranscode = async () => {
    if (!session?.disableLiveTranscode) return
    await session.disableLiveTranscode()
  }

  const addMark = () => {
    if (!playerStore.isLibraryMedia) return
    if (playerStore.studioMode) {
      playerStore.selectedMarkId = null
      dialogsStore.openMarkAdding({ time: playerStore.currentTime })
      return
    }
    emit('addMark')
  }

  const removeMark = (mark: PlayerMark) => {
    emit('removeMark', mark)
  }

  const setAsThumb = async () => {
    const current = video.value
    if (!playerStore.isLibraryMedia || !current?.path || !canCaptureFrame.value) return
    const fromPlayer = await needsPlayerFrame(current)
    // The playlist may have moved on while the file was being checked.
    if (video.value?.id !== current.id || !canCaptureFrame.value) return

    const imgPath = path.join(
      appStore.mediaPath || '',
      'videos/thumbs',
      `${current.id}.jpg`
    )

    const time = player.value.currentTime

    try {
      if (fromPlayer) {
        if (!await saveWebVideoCurrentFrame({video: playerStore.player, mediaId: current.id, mediaPath: current.path})) {
          // Never fail silently: the frame was not available (still loading, seeking or no picture).
          playerStore.changePlayerStatusText({text: t('player.video_thumb_not_updated'), icon: 'image-off', color: '#ef5350'})
          setNotification({title: t('player.video_thumb_not_updated'), icon: 'image', type: 'error'})
          return
        }
      } else await createThumb(time, current.path, imgPath, 320, true)
      emit('updateVideo', current.id)
      invalidateVideoThumbCaches(current.id)
      itemsStore.refreshThumb(current.id, {regenerate: !fromPlayer})
      if (is_separate_window.value && window.electronAPI?.send) {
        window.electronAPI.send('updateVideoFrames', current.id)
      }
      // App notifications can sit under the native mpv picture: the player's own status line always shows.
      playerStore.changePlayerStatusText({text: t('player.video_thumb_updated'), icon: 'image-check'})
      setNotification({
        title: t('player.video_thumb_updated'),
        text: isNasMediaPath(current.path) ? current.name || parseNasMediaPath(current.path)?.relativePath || '' : current.path,
        icon: 'image',
        type: 'success',
      })
    } catch (e) {
      console.log(e)
      playerStore.changePlayerStatusText({text: t('player.video_thumb_not_updated'), icon: 'image-off', color: '#ef5350'})
      setNotification({
        title: t('player.video_thumb_not_updated'),
        text: String(e),
        filePath: fromPlayer ? undefined : current.path,
        icon: 'image',
        type: 'error',
      })
    }
  }

  const getVideo = async (): Promise<MediaItem | null> => {
    if (!playerStore.isLibraryMedia || !video.value) return null

    const mediaTypeId = video.value.mediaTypeId ?? getDefaultMediaTypeId(appStore.mediaTypes) ?? undefined
    const query = {
      mediaTypeId,
      filters: [],
      sortBy: 'createdAt',
      direction: 'asc',
      find_duplicates: false,
      ids: [video.value.id],
    }

    try {
      const res = await typedApi.getMediaItems(query)
      return res.data.items?.[0] ?? null
    } catch (e) {
      console.log(e)
      return null
    }
  }

  const editVideo = async () => {
    if (!playerStore.isLibraryMedia) return
    video_editing.value = await getVideo()
    dialog_video_edit.value = true
  }

  const showInLibrary = async () => {
    const current = video.value
    if (!current?.id) return

    const id = Number(current.id)
    if (!Number.isFinite(id) || id <= 0) return

    const request = {
      id,
      ...(current.mediaTypeId != null ? {mediaTypeId: Number(current.mediaTypeId)} : {}),
      ...(current.name ? {name: String(current.name)} : {}),
    }

    // Navigating here would turn the player window into a main window that never boots
    // (endless splash). Electron shows the card in the real one and closes this window.
    if (is_separate_window.value) {
      window.electronAPI?.send('showInLibrary', request)
      return
    }

    emit('close')
    await openInLibrary(request)
  }

  const updateVideoInfo = async () => {
    if (!editingComponent.value?.save) return

    // Not saved: keep the dialog open with the user's edits.
    if (!await editingComponent.value.save()) return
    const videoData = await getVideo()

    if (videoData) {
      player.value.playlist[player.value.nowPlaying] = {
        ...videoData,
        key: String(videoData.id),
      }
    }

    dialog_video_edit.value = false
    if (video.value) {
      emit('updateVideo', video.value.id)
    }
  }

  const deleteVideo = async (with_file: boolean) => {
    if (!playerStore.isLibraryMedia || !video.value) return

    const video_edit = {...video.value}
    if (isRemoteMediaPath(video_edit.path)) with_file = false

    // With loop on, "next" of the only item is the very video being deleted.
    if (player.value.playlist.length <= 1) {
      emit('close')
    } else if (isNextDisabled.value) {
      if (!isPrevDisabled.value) {
        await prev()
      } else {
        emit('close')
      }
    } else if (video.value.id === video_edit.id) {
      await next()
    }

    const index = player.value.playlist.map((item) => item.id).indexOf(video_edit.id)
    if (index > -1) {
      player.value.playlist.splice(index, 1)
      Object.assign(playerStore, playlistStateAfterRemoval({
        nowPlaying: playerStore.nowPlaying,
        playlistShuffle: playerStore.playlistShuffle,
      }, index))
    }

    setTimeout(async () => {
      try {
        await typedApi.deleteMediaOne({
          type: 'videos',
          id: video_edit.id,
          with_file,
          permanent: with_file,
          path: video_edit.path,
        })

        if (is_separate_window.value && window.electronAPI?.send) {
          window.electronAPI.send('removeEntitiesFromState', {
            ids: [video_edit.id],
            type: 'media',
          })
        } else {
          listSync.removeEntitiesFromState({
            detail: {
              ids: [video_edit.id],
              type: 'media',
            },
          })
        }
      } catch (e) {
        console.log(e)
      }
    }, 1000)
  }

  watch(dialog_video_edit, (value) => {
    playerStore.setKeyboardBlocked('edit', value)
  })

  watch(
    () => [dialogsStore.markAdding.show, playerStore.studioMode] as const,
    () => {
      playerStore.setKeyboardBlocked('mark', false)
    },
  )

  watch(() => playerStore.studioMode, (active) => {
    if (active) {
      if (!dialogsStore.markAdding.show) {
        playerStore.selectedMarkId = null
        dialogsStore.openMarkAdding({ time: playerStore.currentTime })
      }
      return
    }
    playerStore.selectedMarkId = null
    playerStore.markDraft = null
    playerStore.creatingMarkDraft = null
    playerStore.studioSnapTime = null
    if (dialogsStore.markAdding.show && !dialogsStore.markAdding.submitting) {
      dialogsStore.closeMarkAdding()
    }
  })

  return {
    player,
    playerStore,
    dialogsStore,
    editingComponent,
    speeds,
    transcodeHeights,
    video_editing,
    dialog_video_edit,
    video,
    isAudioMode,
    isWebVideo,
    canCaptureFrame,
    refreshWebVideo,
    changeWebVideoQuality,
    openWebVideoPage,
    canOpenSourcePage,
    density,
    xs,
    xl,
    isPrevDisabled,
    isNextDisabled,
    volumeIcon,
    msToTime,
    togglePause,
    play,
    pause,
    stop,
    prev,
    next,
    togglePlaylist,
    toggleMarks,
    toggleStudioMode,
    exitStudioLayer,
    toggleMute,
    changeVolume,
    handleVolumeWheel,
    handleVolumeSliderWheel,
    changeSpeed,
    transcodeQualityLabel,
    changeTranscodeMaxHeight,
    disableLiveTranscode,
    addMark,
    removeMark,
    setAsThumb,
    editVideo,
    showInLibrary,
    updateVideoInfo,
    deleteVideo,
    jumpToMark,
    canTrim: trim.canTrim,
    canOpenTrim: trim.canOpenTrim,
    trimDuration: trim.trimDuration,
    toggleTrimMode: trim.toggleTrimMode,
    exitTrimMode: trim.exitTrimMode,
    setTrimPoint: trim.setTrimPoint,
    applyTrim: trim.applyTrim,
  }
}
