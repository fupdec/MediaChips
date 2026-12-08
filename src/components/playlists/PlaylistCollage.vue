<template>
  <div
    class="playlist-collage"
    :class="{
      [`playlist-collage--${layoutClass}`]: true,
      'playlist-collage--compact': compact,
    }"
  >
    <div
      v-for="(cell, index) in cells"
      :key="`${cell.src}-${index}`"
      class="playlist-collage__cell"
      :class="`playlist-collage__cell--${index}`"
    >
      <img
        v-if="cell.fit === 'contain'"
        class="playlist-collage__blur"
        :src="cell.src"
        alt=""
        aria-hidden="true"
        draggable="false"
      />
      <img
        class="playlist-collage__img"
        :class="`playlist-collage__img--${cell.fit}`"
        :src="cell.src"
        alt=""
        draggable="false"
        @load="onThumbLoad(index, $event)"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import {playlistCollageFit, type PlaylistCollageFit} from '@/utils/playlistCollageFit'

const props = withDefaults(defineProps<{
  thumbs: string[]
  /** `auto` picks 1/2/3/4 layouts; `grid` always uses a 2×2. */
  mode?: 'auto' | 'grid'
  compact?: boolean
}>(), {
  mode: 'auto',
  compact: false,
})

type CollageCell = {
  src: string
  fit: PlaylistCollageFit
}

const cells = ref<CollageCell[]>([])

watch(() => props.thumbs, (thumbs) => {
  cells.value = (thumbs || []).slice(0, 4).map((src) => ({
    src,
    fit: 'cover',
  }))
}, {immediate: true})

const layoutClass = computed(() => {
  if (props.mode === 'grid') return '4'
  const count = cells.value.length
  if (count <= 1) return '1'
  if (count === 2) return '2'
  if (count === 3) return '3'
  return '4'
})

function onThumbLoad(index: number, event: Event) {
  const img = event.target as HTMLImageElement | null
  const cell = cells.value[index]
  if (!img || !cell) return
  const width = img.naturalWidth
  const height = img.naturalHeight
  if (!width || !height) return
  const fit = playlistCollageFit(width / height)
  if (cell.fit === fit) return
  cells.value[index] = {...cell, fit}
}
</script>

<style lang="scss" scoped>
.playlist-collage {
  display: grid;
  width: 100%;
  height: 100%;
  gap: 2px;
  background: #0a0a0a;
}

.playlist-collage--compact {
  gap: 1px;
}

.playlist-collage--1 {
  grid-template: 1fr / 1fr;
}

.playlist-collage--2 {
  grid-template: 1fr / 1fr 1fr;
}

.playlist-collage--3 {
  grid-template-columns: 1.2fr 1fr;
  grid-template-rows: 1fr 1fr;

  .playlist-collage__cell--0 {
    grid-row: 1 / 3;
  }
}

.playlist-collage--4 {
  grid-template: 1fr 1fr / 1fr 1fr;
}

.playlist-collage__cell {
  position: relative;
  overflow: hidden;
  min-width: 0;
  min-height: 0;
  background: #121212;
}

.playlist-collage__blur {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: cover;
  filter: blur(18px) saturate(1.15) brightness(0.72);
  transform: scale(1.28);
  pointer-events: none;
  user-select: none;
}

.playlist-collage__img {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  display: block;
  pointer-events: none;
  user-select: none;
  z-index: 1;
}

.playlist-collage__img--cover {
  object-fit: cover;
}

.playlist-collage__img--contain {
  object-fit: contain;
}
</style>
