<template>
  <v-btn-group variant="tonal"
      :density="density"
      rounded="xl"
      style="overflow: visible"
      class="px-0 mr-2">
      <v-btn :aria-label="player.fullscreen ? t('player.controls.exit_fullscreen') : t('player.controls.fullscreen')" @click="emit('toggleFullscreen')" icon>
        <v-icon v-if="player.fullscreen">mdi-fullscreen-exit</v-icon>
        <v-icon v-else>mdi-fullscreen</v-icon>
        <div class="tip">
          <span
            class="mr-2"
            v-html="player.fullscreen ? t('player.controls.exit_fullscreen') : t('player.controls.fullscreen')"
          />
          <v-hotkey keys="f"/>
        </div>
      </v-btn>
    </v-btn-group>

    <v-btn-group @wheel.prevent="handleVolumeWheel"
      variant="tonal"
      :density="density"
      rounded="xl"
      style="overflow: visible"
      class="volume px-0">
      <v-btn :aria-label="t('player.controls.mute')" @click="toggleMute" icon>
        <v-icon>mdi-{{ volumeIcon }}</v-icon>
        <div class="tip">
          <span class="mr-2" v-html="t('player.controls.mute')"/>
          <v-hotkey keys="m"/>
        </div>
      </v-btn>
      <div class="volume-slider-wrap">
        <v-slider
          v-model="displayVolume"
          @wheel.prevent.stop="handleVolumeSliderWheel"
          class="volume-slider ma-0 pl-2 pr-6"
          color="white"
          :track-color="overlayDark ? 'rgba(255, 255, 255, 0.38)' : 'rgba(0, 0, 0, 0.4)'"
          :track-opacity="1"
          width="100"
          min="0"
          step="0.05"
          max="1"
          :track-size="6"
          hide-details
        />
        <div
          v-if="playerStore.volumeHintPercent != null"
          class="volume-hint-chip"
          :style="{'--volume-progress': `${playerStore.volumeHintPercent}%`}"
          role="status"
          aria-live="polite"
          :aria-label="t('player.controls.volume_hint', {percent: playerStore.volumeHintPercent})"
        >
          {{ t('player.controls.volume_hint', {percent: playerStore.volumeHintPercent}) }}
        </div>
      </div>
    </v-btn-group>
</template>

<script setup lang="ts">
import {computed, inject} from 'vue'
import {useI18n} from 'vue-i18n'
import {PLAYER_TRANSPORT_KEY} from '@/composable/playerTransportKey'
import {injectPlayerOverlayDark} from '@/composable/usePlayerOverlayTheme'

const {t} = useI18n()
const overlayDark = injectPlayerOverlayDark()
const {
  player,
  playerStore,
  density,
  volumeIcon,
  toggleMute,
  handleVolumeWheel,
  handleVolumeSliderWheel,
  emit,
} = inject(PLAYER_TRANSPORT_KEY)!

const displayVolume = computed({
  get: () => playerStore.muted ? 0 : playerStore.volume,
  set: (volume: number) => {
    playerStore.volume = volume
    if (volume > 0) playerStore.muted = false
    playerStore.showVolumeHint()
  },
})
</script>
