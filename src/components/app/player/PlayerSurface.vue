<template>
  <v-theme-provider :theme="overlayTheme">
  <div
    @mousedown="stopSmoothScroll($event)"
    @mousemove="moveOverPlayer"
    @mouseleave="leavePlayer"
    :class="{
      fullscreen: player.fullscreen,
      'no-cursor': hideCursor,
      'player--window': isPlayerWindow,
    }"
    class="player"
    ref="player"
    id="player"
  >
    <SystemBarPlayer
      v-if="isPlayerWindow && !hasNativeFrame"
      v-show="!player.fullscreen"
    />

    <div
      class="player-body"
      :class="{
        'player-body--marks': player.marksVisible,
        'player-body--playlist': player.playlistVisible && player.playlist.length > 1,
      }"
    >
      <Marks
        @removeMark="removeMark"
        @editMark="editMark"
        :ref="setMarksRef"
      />

      <div class="player-main">
        <v-btn
          :aria-label="t('common.close')"
          v-if="!isPlayerWindow && !player.fullscreen"
          @click="closePlayer"
          class="player-close-btn"
          variant="text"
          color="white"
          icon
        >
          <v-icon>mdi-close</v-icon>
        </v-btn>

        <div
          :ref="bindSurfaceEl"
          @click.capture="panClickCapture"
          @click="onSurfaceClick"
          @dblclick="onSurfaceDblClick"
          @click.middle="toggleFullscreen"
          @mousedown="clickOnVideo($event)"
          @pointerdown="onSurfacePointerDown($event); panPointerDown($event)"
          @pointermove="onSurfacePointerMove"
          @pointerup="onSurfacePointerUp"
          @pointercancel="onSurfacePointerCancel"
          @wheel="onVideoWheel"
          tabindex="-1"
          :class="{
            'playback-error': showPlaybackError,
            'audio-mode': isAudioMode,
            'video-wrapper--zoomed': playerStore.zoom > 1,
            'video-wrapper--panning': panning,
          }"
          class="video-wrapper"
        >
          <svg class="player-filter-defs" width="0" height="0" aria-hidden="true" focusable="false">
            <filter :id="PLAYER_GAMMA_FILTER_ID" color-interpolation-filters="sRGB">
              <feComponentTransfer>
                <feFuncR type="gamma" :exponent="gammaFilterExponent"/>
                <feFuncG type="gamma" :exponent="gammaFilterExponent"/>
                <feFuncB type="gamma" :exponent="gammaFilterExponent"/>
              </feComponentTransfer>
            </filter>
            <filter :id="PLAYER_SHARPEN_FILTER_ID" color-interpolation-filters="sRGB">
              <feConvolveMatrix order="3" :kernelMatrix="sharpenKernelMatrix" divisor="1" preserveAlpha="true"/>
            </filter>
          </svg>

          <div
            v-if="playerStore.nativeEngine"
            ref="nativeHostEl"
            class="native-video-host"
            aria-hidden="true"
          />

          <video
            v-show="!playerStore.nativeEngine"
            :ref="setVideoPlayerRef"
            :style="videoStyle"
            :class="{ 'audio-hidden': isAudioMode }"
            :autoplay="!player.usesLiveTranscode && !player.paused"
            :poster="videoPoster"
            preload="metadata"
            playsinline
          />

          <!-- Cover the previous file until the opening one has a frame of its own. -->
          <img
            v-if="openingPosterVisible && videoPoster && !isAudioMode && !showPlaybackError"
            :key="videoPoster"
            :src="videoPoster"
            class="player-video-poster"
            alt=""
            draggable="false"
          >
          <div
            v-else-if="openingPosterVisible && !isAudioMode && !showPlaybackError"
            class="player-video-poster"
            aria-hidden="true"
          />

          <PlayerSubtitles v-if="!isAudioMode" :surface-height="surfaceSize.height"/>
          <PlayerAreaSelect v-if="!isAudioMode" :size="surfaceSize"/>

          <div v-if="isAudioMode && !showPlaybackError" class="audio-overlay">
            <v-img
              v-if="audioThumb"
              :src="audioThumb"
              class="audio-cover"
              cover
            />
            <div class="audio-info">
              <v-icon class="audio-icon" size="48">mdi-music-circle</v-icon>
              <div class="audio-title" :title="currentPlaying">{{ currentPlaying }}</div>
              <div
                v-if="audioMetaLine"
                class="audio-meta text-caption"
              >
                {{ audioMetaLine }}
              </div>
            </div>
          </div>

          <div v-if="showPlaybackError" class="video-error">
            <div class="video-error__message" role="alert">
              <div class="video-error__title">
                <v-icon size="20">mdi-alert-circle-outline</v-icon>
                {{ t('common.error') }}
              </div>
              <div class="video-error__filename" :title="currentPlaying" v-text="t('player.file') + ' ' + currentPlaying"></div>
              <div v-if="currentSource" class="video-error__source">
                <v-icon size="16" aria-hidden="true">{{ currentSource.icon }}</v-icon>
                <span v-text="t('player.error_source', { source: currentSourceLabel })"></span>
              </div>
              <div v-if="player.is_file_exists">
                {{ formatErrorMessage }}
                <div v-if="fileExtension" class="video-error__detail">
                  {{ t('player.error_extension', { ext: fileExtension }) }}
                </div>
                <div v-if="player.metadata.codec" class="video-error__detail">
                  {{ t('player.error_codec', { codec: player.metadata.codec }) }}
                </div>
              </div>
              <div v-else>{{ t('player.file_is_missing') }}</div>
            </div>
            <div class="video-error__actions">
              <div v-if="canOfferSeparatePlayer" class="video-error__separate">
                <v-btn color="primary" variant="flat" @click.stop="openInSeparateWindow()">
                  <v-icon start>mdi-dock-window</v-icon>
                  <span>{{ t('player.open_in_separate_window') }}</span>
                </v-btn>
                <v-switch
                  class="video-error__always"
                  density="compact"
                  hide-details
                  inset
                  color="primary"
                  :label="t('player.always_open_in_separate_window')"
                  :model-value="false"
                  @click.stop
                  @update:model-value="(enabled) => { if (enabled) void openInSeparateWindow({always: true}) }"
                />
              </div>
              <v-btn v-if="player.isWebVideo && !player.webVideoLoading" @click.stop="reloadWebVideo({fresh: true})">
                <v-icon start>mdi-refresh</v-icon>
                <span>{{ t('player.controls.web_video_refresh') }}</span>
              </v-btn>
              <v-btn v-if="isNasMediaPath(player.media?.path) && nasDownloadUrl" :href="nasDownloadUrl"
                :download="currentPlaying" @click.stop>
                <v-icon start>mdi-download</v-icon>
                <span>{{ t('actions.download') }}</span>
              </v-btn>
              <v-btn v-if="driveViewUrl" @click.stop="openDrivePlayer">
                <v-icon start>mdi-google-drive</v-icon>
                <span>{{ t('drive.open_in_drive') }}</span>
              </v-btn>
              <v-btn
                v-if="player.is_file_exists && !isNasMediaPath(player.media?.path) && !isDriveMediaPath(player.media?.path) && !isCloudMediaPath(player.media?.path)"
                @click.stop="openPath"
              >
                <v-icon start>mdi-play-circle-outline</v-icon>
                <span>{{ t(isWebVideoPath(player.media?.path) ? 'media.adding.web_video_open' : 'actions.open_system_player') }}</span>
              </v-btn>
              <v-btn v-if="canPlayNext" @click.stop="nextVideo">
                <v-icon start>mdi-skip-next</v-icon>
                <span>{{ t('actions.play_next_video') }}</span>
              </v-btn>
            </div>
          </div>

          <div
            v-show="showTranscodeSpinner || player.displayStatusText"
            role="status"
            aria-live="polite"
            class="status-text"
            :class="{
              [`v-theme--${overlayTheme}`]: true,
              'status-text--timed': !showTranscodeSpinner && player.statusProgress != null,
              'status-text--title': !showTranscodeSpinner && player.statusLarge,
              'status-text--detailed': showTranscodeSpinner ? !!currentSource : !!player.statusDetails,
              'status-text--captioned': !showTranscodeSpinner && !!player.statusSubtitleKey && player.statusProgress == null,
            }"
          >
            <div class="status-text__content">
              <v-progress-circular
                v-if="showTranscodeSpinner"
                class="status-text__spinner"
                indeterminate
                size="20"
                width="2"
                color="primary"
              />
              <v-icon
                v-else-if="player.displayStatusIcon && player.statusProgress == null"
                start
                :style="player.statusColor ? {color: player.statusColor} : undefined"
              >
                mdi-{{ player.displayStatusIcon }}
              </v-icon>
              <span class="status-text__label" :title="playbackStatusText">
                {{ playbackStatusText }}
              </span>
            </div>
            <v-progress-linear
              v-if="!showTranscodeSpinner && player.statusProgress != null"
              class="status-text__progress"
              :model-value="player.statusProgress"
              color="primary"
              :height="3"
              rounded
              bg-opacity="0.25"
            />
            <div v-if="showTranscodeSpinner && currentSource" class="status-text__source">
              <v-icon size="16" aria-hidden="true">{{ currentSource.icon }}</v-icon>
              <span>{{ currentSourceLabel }}</span>
            </div>
            <div v-else-if="!showTranscodeSpinner && player.statusDetails" class="status-text__details">
              {{ player.statusDetails }}
            </div>
            <div v-if="!showTranscodeSpinner && player.statusSubtitleKey" class="status-text__subtitle">
              {{ t(player.statusSubtitleKey) }}
            </div>
          </div>

          <Controls
            @toggleFullscreen="toggleFullscreen"
            @togglePictureInPicture="togglePictureInPicture"
            @play="playVideoObject($event)"
            @changeVolume="changeVolume($event)"
            @showControls="showControls"
            @addMark="openAddingMark"
            @saveMark="addMark($event)"
            @removeMark="removeMark"
            @close="closePlayer"
            @updateVideo="updateItemVideo"
            :ref="setControlsRef"
          />
        </div>
      </div>

      <Playlist @play="playVideoObject($event)"/>
    </div>
  </div>
  </v-theme-provider>
</template>

<script setup lang="ts">
import {computed, inject, onBeforeUnmount, ref, shallowRef, watch} from 'vue'
import {providePlayerOverlayTheme} from '@/composable/usePlayerOverlayTheme'
import {useNativeVideoRect} from '@/composable/useNativeVideoRect'
import {useNativePlayerProps} from '@/composable/useNativePlayerProps'
import {useRemotePlaybackSpeed} from '@/composable/useRemotePlaybackSpeed'
import {useAppStore} from '@/stores/app'
import {resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'
import {
  createPlayerOpeningPosterGate,
  readPlayerOpeningSrc,
  resolvePlayerOpeningPosterUrl,
} from '@/utils/playerOpeningPoster'
import {isWebVideoPath} from '@shared/webVideo'
import {isCloudMediaPath} from '@shared/cloudAccounts'
import {driveFileViewUrl, isDriveMediaPath} from '@shared/cloudDrive'
import {openExternal} from '@/services/shellService'
import {isNasMediaPath} from '@shared/remoteMedia'
import {useI18n} from 'vue-i18n'
import Controls from '@/components/app/player/Controls.vue'
import Playlist from '@/components/app/player/Playlist.vue'
import Marks from '@/components/app/player/Marks.vue'
import SystemBarPlayer from '@/components/app/SystemBarPlayer.vue'

const hasNativeFrame = document.documentElement.classList.contains('native-frame')
import {PLAYER_SESSION_KEY} from '@/composable/usePlayerSession'
import {usePlayerSurfaceGestures} from '@/composable/usePlayerSurfaceGestures'
import {usePlayerVideoGeometry} from '@/composable/usePlayerVideoGeometry'
import {usePlayerVideoPan} from '@/composable/usePlayerVideoPan'
import {usePlayerAbLoop} from '@/composable/usePlayerAbLoop'
import {usePlayerEqualizer} from '@/composable/usePlayerEqualizer'
import PlayerSubtitles from '@/components/app/player/PlayerSubtitles.vue'
import PlayerAreaSelect from '@/components/app/player/PlayerAreaSelect.vue'
import {PLAYER_GAMMA_FILTER_ID, PLAYER_SHARPEN_FILTER_ID} from '@/utils/playerVideoFilters'
import {getTranscodePlayerStatus, isTranscodeBusy} from '@/utils/playerTranscodeStatus'
import {playbackSource} from '@/utils/playbackSource'
import {
  getRemainingPlaybackSeconds,
  isPlaylistNavDisabled,
  shouldShowUpNextPreview,
} from '@/composable/usePlayerTransportPlayback'
import {shouldHidePlayerCursor} from '@/utils/playerControlsVisibility'
import {isMpvNativeChromeActive} from '@/utils/mpvNativeChrome'

const {t} = useI18n()
const overlayTheme = providePlayerOverlayTheme()
const session = inject(PLAYER_SESSION_KEY)!

const {
  player,
  playerStore,
  isPlayerWindow,
  videoPlayer,
  controls,
  marks,
  bindVideoElement,
  currentPlaying,
  isAudioMode,
  audioThumb,
  audioMetaLine,
  fileExtension,
  formatErrorMessage,
  showPlaybackError,
  canOfferSeparatePlayer,
  openInSeparateWindow,
  closePlayer,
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
  reloadWebVideo,
  updateItemVideo,
} = session

const canPlayNext = computed(() => !isPlaylistNavDisabled({
  playlistMode: player.value.playlistMode,
  playlistShuffle: player.value.playlistShuffle,
  nowPlaying: player.value.nowPlaying,
  playlistLength: player.value.playlist.length,
  direction: 'next',
}))

const showUpNextOverlay = computed(() => shouldShowUpNextPreview({
  remainingSeconds: getRemainingPlaybackSeconds(player.value.currentTime, player.value.duration),
  hasNext: canPlayNext.value,
}))

const appStore = useAppStore()
const videoPoster = computed(() => {
  const item = player.value.playlist[player.value.nowPlaying]
  const mediaId = item?.id ?? player.value.media?.id
  return resolvePlayerOpeningPosterUrl({
    audio: isAudioMode.value,
    playlistThumb: item?.thumb,
    mediaId,
    resolveThumb: (id) => resolveMediaThumbDisplayUrl(appStore.mediaPath, 'videos', id),
  })
})
const nasDownloadUrl = computed(() => {
  const src = player.value.player?.src
  if (!src || !isNasMediaPath(player.value.media?.path)) return undefined
  const url = new URL(src, window.location.href)
  url.searchParams.set('download', '1')
  return url.href
})

const driveViewUrl = computed(() => driveFileViewUrl(player.value.media?.path))
const currentSource = computed(() => playbackSource(player.value.media, player.value.playbackSourceInfo))
const currentSourceLabel = computed(() => {
  const source = currentSource.value
  if (!source) return ''
  const label = source.name || t(`sources.catalog.kinds.${source.kind}`)
  return source.offline ? t('player.source_offline', {source: label}) : label
})
async function openDrivePlayer() {
  if (driveViewUrl.value) await openExternal(driveViewUrl.value)
}

const showTranscodeSpinner = computed(() => !player.value.playbackError && (
  isTranscodeBusy(player.value) || player.value.webVideoLoading
  || ((player.value.isWebVideo || player.value.usesCopySource || player.value.nativeEngine) && player.value.isStreamWaiting && !player.value.paused)
))

const hideCursor = computed(() => shouldHidePlayerCursor({
  controlsVisible: player.value.isControlsVisible,
  hasStatusOverlay: !!(showTranscodeSpinner.value || player.value.displayStatusText),
  hasUpNext: showUpNextOverlay.value,
}))

const remoteDownloadSpeed = useRemotePlaybackSpeed(
  computed(() => player.value.player),
  computed(() => player.value.active && (player.value.isWebVideo || player.value.usesCopySource)),
)
const remoteDownloadSpeedText = computed(() => {
  const speed = remoteDownloadSpeed.value
  if (speed == null) return ''
  const unit = speed >= 1024 * 1024 ? 'MB' : 'KB'
  const value = speed / (unit === 'MB' ? 1024 * 1024 : 1024)
  return `${value.toFixed(1)} ${unit}/s`
})

const remoteConnectionStatus = computed(() => {
  if (player.value.webVideoLoading) return t('player.remote_connecting')
  if ((player.value.isWebVideo || player.value.usesCopySource || player.value.nativeEngine) && player.value.isStreamWaiting && !player.value.paused) {
    return t('player.remote_buffering') + (remoteDownloadSpeedText.value ? ` · ${remoteDownloadSpeedText.value}` : '')
  }
  return ''
})

const playbackStatusText = computed(() => showTranscodeSpinner.value
  ? remoteConnectionStatus.value || getTranscodePlayerStatus(player.value, t)?.text || t('player.transcode_preparing')
  : player.value.displayStatusText)

const {
  setSurfaceEl,
  onPointerDown: onSurfacePointerDown,
  onPointerMove: onSurfacePointerMove,
  onPointerUp: onSurfacePointerUp,
  onPointerCancel: onSurfacePointerCancel,
  onClick: onSurfaceClick,
  onDblClick: onSurfaceDblClick,
} = usePlayerSurfaceGestures({
  playerStore,
  controls,
  togglePause,
  toggleFullscreen,
  showControls,
})

const surfaceEl = shallowRef<HTMLElement | null>(null)
const bindSurfaceEl = (el: unknown) => {
  surfaceEl.value = (el as HTMLElement | null) ?? null
  setSurfaceEl(el)
}
const {videoStyle, gammaFilterExponent, sharpenKernelMatrix, size: surfaceSize} = usePlayerVideoGeometry(playerStore, surfaceEl)
const {panning, onPointerDown: panPointerDown, onClickCapture: panClickCapture} = usePlayerVideoPan(playerStore, surfaceSize)
usePlayerAbLoop(playerStore)
usePlayerEqualizer(playerStore)

// Native mpv draws below the web layer in the separate player window only.
// Never punch --mpv-hole / mpv-native-embedded into the main window (sidebar collapse).
const nativeHostEl = ref<HTMLElement | null>(null)
const nativeChromeOn = computed(() => isMpvNativeChromeActive({
  nativeEngine: playerStore.nativeEngine,
  playerActive: playerStore.active,
  standaloneWindow: isPlayerWindow.value,
}))
useNativeVideoRect(
  nativeHostEl,
  computed(() => nativeChromeOn.value && !isAudioMode.value),
)
useNativePlayerProps(playerStore, surfaceSize)

// Until the opened file shows its first frame, HTML5 and mpv still hold the previous picture.
const openingPosterGate = createPlayerOpeningPosterGate()
const openingPosterVisible = ref(false)
let posterRevealTimer = 0
let detachPosterListeners: (() => void) | null = null
const hideOpeningPoster = () => {
  window.clearTimeout(posterRevealTimer)
  openingPosterVisible.value = false
  playerStore.mediaOpening = false
}
const scheduleOpeningPosterCheck = () => {
  window.clearTimeout(posterRevealTimer)
  posterRevealTimer = window.setTimeout(() => {
    tryRevealOpeningPoster()
  }, 250)
}
const tryRevealOpeningPoster = () => {
  const el = playerStore.player
  const src = readPlayerOpeningSrc(el)
  openingPosterGate.noteSrc(src)
  if (!openingPosterVisible.value && !playerStore.mediaOpening) return
  if (!openingPosterGate.canReveal({
    src,
    readyState: el?.readyState ?? 0,
    seeking: Boolean(el?.seeking),
    webVideoLoading: playerStore.webVideoLoading,
    playbackError: playerStore.playbackError,
  })) {
    if (playerStore.mediaOpening) scheduleOpeningPosterCheck()
    return
  }
  window.clearTimeout(posterRevealTimer)
  // mpv reports loadeddata a hair before the picture is actually on screen.
  const delay = playerStore.nativeEngine ? 200 : 0
  if (delay > 0) posterRevealTimer = window.setTimeout(hideOpeningPoster, delay)
  else hideOpeningPoster()
}
watch(() => playerStore.mediaOpening, (opening) => {
  window.clearTimeout(posterRevealTimer)
  if (!opening) {
    if (!playerStore.webVideoLoading) openingPosterVisible.value = false
    return
  }
  openingPosterGate.begin(readPlayerOpeningSrc(playerStore.player))
  openingPosterVisible.value = true
  tryRevealOpeningPoster()
}, {flush: 'sync', immediate: true})
watch(() => [playerStore.webVideoLoading, playerStore.playbackError] as const, () => {
  tryRevealOpeningPoster()
})
watch(() => playerStore.player, (el) => {
  detachPosterListeners?.()
  detachPosterListeners = null
  if (!el) return
  const onReady = () => tryRevealOpeningPoster()
  const onError = () => hideOpeningPoster()
  el.addEventListener('playing', onReady)
  el.addEventListener('loadeddata', onReady)
  el.addEventListener('canplay', onReady)
  el.addEventListener('seeked', onReady)
  el.addEventListener('error', onError)
  detachPosterListeners = () => {
    el.removeEventListener('playing', onReady)
    el.removeEventListener('loadeddata', onReady)
    el.removeEventListener('canplay', onReady)
    el.removeEventListener('seeked', onReady)
    el.removeEventListener('error', onError)
  }
  tryRevealOpeningPoster()
}, {immediate: true})
onBeforeUnmount(() => {
  window.clearTimeout(posterRevealTimer)
  detachPosterListeners?.()
})
// Separate player window only. Drop any leftover embedded hole from older sessions / HMR.
watch([nativeChromeOn, isPlayerWindow], ([on, standalone]) => {
  const root = document.documentElement
  const classes = root.classList
  const windowChrome = on && standalone
  classes.toggle('mpv-native-active', windowChrome)
  classes.toggle('mpv-native-window', windowChrome)
  classes.remove('mpv-native-embedded')
  root.style.removeProperty('--mpv-hole')
}, {immediate: true})
onBeforeUnmount(() => {
  const root = document.documentElement
  root.classList.remove('mpv-native-active', 'mpv-native-window', 'mpv-native-embedded')
  root.style.removeProperty('--mpv-hole')
})

const setVideoPlayerRef = (el: unknown) => {
  const video = el as HTMLVideoElement | null
  videoPlayer.value = video
  bindVideoElement(video)
}

const setControlsRef = (el: unknown) => {
  controls.value = el as typeof controls.value
}

const setMarksRef = (el: unknown) => {
  marks.value = el as typeof marks.value
}
</script>
