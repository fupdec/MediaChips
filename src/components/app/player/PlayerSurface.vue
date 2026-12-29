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
            'video-wrapper--zoomed': playerStore.zoom > 1 || vrActive,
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
            preload="metadata"
            playsinline
          />

          <PlayerVrView v-if="vrActive && !showPlaybackError" :size="surfaceSize"/>

          <!-- Same video, new source (transcode, seek, quality): keep its last frame (a VR view keeps its own). -->
          <div
            v-show="heldFrameVisible && !vrActive && !isAudioMode && !showPlaybackError"
            class="player-video-poster player-held-frame"
            aria-hidden="true"
          >
            <canvas ref="heldFrameEl" :style="videoStyle"/>
          </div>
          <!-- Another video: cover the previous one until the opening one has a frame of its own. -->
          <img
            v-if="posterVisible && videoPoster && !isAudioMode && !showPlaybackError"
            :key="videoPoster"
            :src="videoPoster"
            class="player-video-poster"
            alt=""
            draggable="false"
          >
          <div
            v-else-if="posterVisible && !isAudioMode && !showPlaybackError"
            class="player-video-poster"
            aria-hidden="true"
          />

          <PlayerSubtitles v-if="!isAudioMode" :surface-height="surfaceSize.height"/>
          <PlayerAreaSelect v-if="!isAudioMode" :size="surfaceSize"/>

          <div v-if="isAudioMode && !showPlaybackError" class="audio-overlay">
            <v-img
              v-if="showAudioCover"
              :src="audioThumb"
              class="audio-cover"
              cover
              @error="failedCover = audioThumb"
            />
            <div class="audio-info">
              <v-icon v-if="!showAudioCover" class="audio-icon" size="72">mdi-music-circle</v-icon>
              <div class="audio-title" :title="currentPlaying">
                <span v-if="numberedPlayingTitle" class="numbered-title" :aria-label="currentPlaying">
                  <span>{{ numberedPlayingTitle.prefix }}</span>
                  <span>{{ numberedPlayingTitle.number }}</span>
                  <span>{{ numberedPlayingTitle.suffix }}</span>
                </span>
                <template v-else>{{ currentPlaying }}</template>
              </div>
              <div v-if="audioDuration" class="audio-duration">{{ audioDuration }}</div>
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
              <div class="video-error__header">
                <div class="video-error__icon" aria-hidden="true">
                  <v-icon size="24">mdi-alert-circle-outline</v-icon>
                </div>
                <div class="video-error__heading">
                  <div class="video-error__title">
                    {{ t(isAudioMode ? 'common.error' : 'player.could_not_play_video') }}
                  </div>
                  <div class="video-error__filename" :title="currentPlaying">{{ currentPlaying }}</div>
                </div>
              </div>
              <div class="video-error__reason">
                {{ player.is_file_exists ? formatErrorMessage : missingFileMessage }}
              </div>
              <div v-if="showErrorDetails" class="video-error__details">
                <span v-if="currentSource" class="video-error__detail" :title="currentSourceLabel">
                  <v-icon size="14" aria-hidden="true">{{ currentSource.icon }}</v-icon>
                  <span>{{ t('player.error_source', { source: currentSourceLabel }) }}</span>
                </span>
                <span v-if="player.is_file_exists && fileExtension" class="video-error__detail">
                  <span>{{ t('player.error_extension', { ext: fileExtension.toLowerCase() }) }}</span>
                </span>
                <span v-if="player.is_file_exists && player.metadata.codec" class="video-error__detail">
                  <span>{{ t('player.error_codec', { codec: player.metadata.codec }) }}</span>
                </span>
              </div>
            </div>
            <div v-if="canOfferSeparatePlayer" class="video-error__group">
              <v-btn color="primary" variant="flat" @click.stop="openInSeparateWindow()">
                <v-icon start>mdi-dock-window</v-icon>
                <span>{{ t('player.open_in_separate_window') }}</span>
              </v-btn>
              <v-switch
                v-model="alwaysOpenInSeparateWindow"
                class="video-error__setting"
                density="compact"
                hide-details
                inset
                color="primary"
                :label="t('player.always_open_in_separate_window')"
                @click.stop
              />
              <v-switch
                v-model="openUnsupportedInSeparateWindow"
                :disabled="alwaysOpenInSeparateWindow"
                class="video-error__setting"
                density="compact"
                hide-details
                inset
                color="primary"
                :label="t('settings_labels.video_player.open_unsupported_separate')"
                @click.stop
              />
            </div>
            <div v-if="canOpenInSystemPlayer" class="video-error__group">
              <v-btn @click.stop="openPath">
                <v-icon start>mdi-play-circle-outline</v-icon>
                <span>{{ t('actions.open_system_player') }}</span>
              </v-btn>
              <v-switch
                v-if="showSystemPlayerSetting"
                v-model="alwaysOpenInSystemPlayer"
                class="video-error__setting"
                density="compact"
                hide-details
                inset
                color="primary"
                :label="t('player.always_open_in_system_player')"
                @click.stop
              />
              <v-switch
                v-if="showSystemPlayerSetting"
                v-model="openUnsupportedInSystemPlayer"
                :disabled="alwaysOpenInSystemPlayer"
                class="video-error__setting"
                density="compact"
                hide-details
                inset
                color="primary"
                :label="t('settings_labels.video_player.open_unsupported_system')"
                @click.stop
              />
            </div>
            <div class="video-error__actions">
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
              <v-btn v-if="player.is_file_exists && isWebVideoPath(player.media?.path)" @click.stop="openPath">
                <v-icon start>mdi-play-circle-outline</v-icon>
                <span>{{ t('media.adding.web_video_open') }}</span>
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
                <span v-if="numberedStatusTitle" class="numbered-title" :aria-label="playbackStatusText">
                  <span>{{ numberedStatusTitle.prefix }}</span>
                  <span>{{ numberedStatusTitle.number }}</span>
                  <span>{{ numberedStatusTitle.suffix }}</span>
                </span>
                <template v-else>{{ playbackStatusText }}</template>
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
import {getReadableDuration} from '@/services/formatUtils'
import {resolvePlayerOpeningPosterUrl} from '@/utils/playerOpeningPoster'
import {usePlayerOpeningPicture} from '@/composable/usePlayerOpeningPicture'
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
import PlayerVrView from '@/components/app/player/PlayerVrView.vue'
import {isVrActive} from '@/utils/playerVr'
import PlayerAreaSelect from '@/components/app/player/PlayerAreaSelect.vue'
import {PLAYER_GAMMA_FILTER_ID, PLAYER_SHARPEN_FILTER_ID} from '@/utils/playerVideoFilters'
import {getRemoteConnectionStatus, getTranscodePlayerStatus, isTranscodeBusy} from '@/utils/playerTranscodeStatus'
import {playbackSource} from '@/utils/playbackSource'
import {
  getRemainingPlaybackSeconds,
  isPlaylistNavDisabled,
  shouldShowUpNextPreview,
} from '@/composable/usePlayerTransportPlayback'
import {shouldHidePlayerCursor} from '@/utils/playerControlsVisibility'
import {isMpvNativeChromeActive} from '@/utils/mpvNativeChrome'
import {splitNumberedTitle} from '@/utils/numberedTitle'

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
  showSystemPlayerSetting,
  openUnsupportedInSystemPlayer,
  openUnsupportedInSeparateWindow,
  alwaysOpenInSystemPlayer,
  alwaysOpenInSeparateWindow,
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
// Every audio file has a cover address, but only files with embedded art have the picture behind it.
const failedCover = ref('')
const showAudioCover = computed(() => Boolean(audioThumb.value) && audioThumb.value !== failedCover.value)
// The store holds 1 until the length of the file is known.
const audioDuration = computed(() => playerStore.duration > 1 ? getReadableDuration(playerStore.duration) : '')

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
const canOpenInSystemPlayer = computed(() => {
  const mediaPath = player.value.media?.path
  return player.value.is_file_exists && !isWebVideoPath(mediaPath)
    && !isNasMediaPath(mediaPath) && !isDriveMediaPath(mediaPath) && !isCloudMediaPath(mediaPath)
})
// "File:" is a field label elsewhere; without its colon the two strings read as one sentence.
const missingFileMessage = computed(() =>
  `${t('player.file').replace(/\s*[:：]\s*$/, '')} ${t('player.file_is_missing')}`)
const showErrorDetails = computed(() => Boolean(currentSource.value) || (
  player.value.is_file_exists && Boolean(fileExtension.value || player.value.metadata.codec)
))
async function openDrivePlayer() {
  if (driveViewUrl.value) await openExternal(driveViewUrl.value)
}

const remoteDownloadSpeed = useRemotePlaybackSpeed(
  computed(() => player.value.player),
  computed(() => player.value.active && (player.value.isWebVideo || player.value.usesCopySource)),
)
const remoteConnectionStatus = computed(() => getRemoteConnectionStatus(player.value, remoteDownloadSpeed.value, t))
const showTranscodeSpinner = computed(() => !player.value.playbackError && (
  isTranscodeBusy(player.value) || Boolean(remoteConnectionStatus.value)
))

const hideCursor = computed(() => shouldHidePlayerCursor({
  controlsVisible: player.value.isControlsVisible,
  hasStatusOverlay: !!(showTranscodeSpinner.value || player.value.displayStatusText),
  hasUpNext: showUpNextOverlay.value,
}))

const playbackStatusText = computed(() => showTranscodeSpinner.value
  ? remoteConnectionStatus.value || getTranscodePlayerStatus(player.value, t)?.text || t('player.transcode_preparing')
  : player.value.displayStatusText)
const numberedPlayingTitle = computed(() => splitNumberedTitle(currentPlaying.value || ''))
// Titles only: the digits of a download speed must not be split like an episode number.
const numberedStatusTitle = computed(() => !showTranscodeSpinner.value && player.value.statusLarge
  ? splitNumberedTitle(playbackStatusText.value || '')
  : null)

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
const vrActive = computed(() => isVrActive(playerStore))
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

const heldFrameEl = ref<HTMLCanvasElement | null>(null)
const {heldFrameVisible, posterVisible} = usePlayerOpeningPicture(playerStore, heldFrameEl)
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
