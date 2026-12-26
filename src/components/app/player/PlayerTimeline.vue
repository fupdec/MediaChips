<template>
  <v-card-actions
    @wheel.prevent="wheelSeek"
    @mousemove.capture="saveEvent($event); showPreview($event)"
    @mouseleave="clearPreviewHover"
    @pointerdown="gapSeek"
    class="timeline pa-0"
    :class="{
      'timeline--studio': player.studioMode,
      'timeline--trim': player.trimMode,
      'timeline--seekable': player.is_file_exists && !player.playbackError && !player.webVideoLoading,
    }"
    ref="slider_progress"
  >
    <Transition name="up-next-slide">
      <PlayerNeighborPreview
        v-if="showUpNext && nextItem && !isAudioMode"
        :item="nextItem"
        :thumb="nextThumb"
        :label="t('player.controls.up_next')"
        :remaining-seconds="remainingSeconds"
        variant="up-next"
        clickable
        class="neighbor-preview--up-next"
        @select="emit('playNext')"
      />
    </Transition>

    <v-slider
      :model-value="timelineTime"
      @update:model-value="handleSliderChange"
      @start="startSeeking"
      @end="seek"
      @mousedown="handleMouseSeek($event)"
      @dblclick="openMarkAtPointer"
      @wheel.prevent.stop="wheelSeek"
      :disabled="!player.is_file_exists || player.playbackError || player.webVideoLoading"
      :track-size="6"
      :class="[
        'timeline-slider pt-4',
        {
          'timeline-slider--transcode': showTranscodeTimeline,
          'timeline-slider--stream': showTranscodeTimeline && timelineDisplay.showStream,
          'timeline-slider--loading': timelineLoading,
          'timeline-slider--trim': player.trimMode,
        },
      ]"
      :style="timelineTrackStyle"
      color="white"
      :track-color="overlayDark ? 'rgba(255, 255, 255, 0.38)' : 'rgba(0, 0, 0, 0.4)'"
      :track-opacity="1"
      step="0.05"
      min="0"
      :max="player.duration"
      hide-details
    />

    <div
      v-if="player.progress_hover != null && !player.studioMode && !player.trimMode"
      class="timeline-hover"
      :style="{'--timeline-hover': `${player.progress_hover}%`, '--timeline-progress': `${timelineDisplay.progress}%`}"
    >
      <div
        v-if="player.progress_hover > timelineDisplay.progress"
        class="timeline-hover__range"
      />
      <div class="timeline-hover__dot"/>
    </div>
    <div
      v-if="skipHintSeconds != null"
      class="timeline-skip-chip"
      :style="{'--timeline-progress': `${timelineDisplay.progress}%`}"
      role="status"
      aria-live="polite"
      :aria-label="skipHintAria"
    >
      {{ formatSkipHint(skipHintSeconds) }}
    </div>
    <PlayerTrimRange :controls-width="controls_width"/>

    <PlayerAbLoopRange/>

    <PlayerMarksTrack v-if="player.studioMode" :controls_width="controls_width"/>

    <Preview v-if="!isAudioMode"/>

    <template v-if="!player.studioMode && !player.trimMode">
      <Mark
        v-for="mark in player.marks"
        @removeMark="onRemoveMark"
        :key="mark.id"
        :mark="mark"
        :controls_width="controls_width"
      />
    </template>
  </v-card-actions>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {useI18n} from 'vue-i18n'
import {usePlayerNeighborPreview} from '@/composable/usePlayerNeighborPreview'
import {formatSkipHint} from '@/utils/playerSeekHint'
import Preview from '@/components/app/player/Preview.vue'
import Mark from '@/components/app/player/Mark.vue'
import PlayerMarksTrack from '@/components/app/player/PlayerMarksTrack.vue'
import PlayerNeighborPreview from '@/components/app/player/PlayerNeighborPreview.vue'
import PlayerTrimRange from '@/components/app/player/PlayerTrimRange.vue'
import PlayerAbLoopRange from '@/components/app/player/PlayerAbLoopRange.vue'
import {usePlayerTimeline} from '@/composable/usePlayerTimeline'
import {injectPlayerOverlayDark} from '@/composable/usePlayerOverlayTheme'
import type {PlayerMark} from '@/types/player'

defineProps<{
  isAudioMode?: boolean
}>()

const emit = defineEmits<{
  showControls: []
  removeMark: [mark: PlayerMark]
  playNext: []
}>()

const {t} = useI18n()
const overlayDark = injectPlayerOverlayDark()

const {
  nextItem,
  nextThumb,
  remainingSeconds,
  showUpNext,
} = usePlayerNeighborPreview()

const {
  player,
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
} = usePlayerTimeline({emit})

const skipHintSeconds = computed(() => player.value.skipHintSeconds)

const skipHintAria = computed(() => {
  const seconds = skipHintSeconds.value
  if (seconds == null) return ''
  const count = Math.abs(Math.round(seconds))
  return seconds < 0
    ? t('player.controls.skip_hint_back', {seconds: count})
    : t('player.controls.skip_hint_forward', {seconds: count})
})

const onRemoveMark = (mark: PlayerMark) => {
  emit('removeMark', mark)
}

defineExpose({
  jumpToMark,
  wheelSeek,
  resize,
})
</script>
