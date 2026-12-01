<template>
  <div class="scene-media-thumb" :style="{width: `${width}px`, height: `${height}px`}">
    <img
      v-if="src && !failed"
      :src="src"
      loading="lazy"
      alt=""
      @error="failed = true"
    >
    <v-icon v-else size="22" class="scene-media-thumb__empty">mdi-movie-outline</v-icon>
    <slot/>
  </div>
</template>

<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import {useAppStore} from '@/stores/app'
import {resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'

const props = withDefaults(defineProps<{
  mediaId: number | string
  width?: number
  height?: number
}>(), {
  width: 96,
  height: 54,
})

const appStore = useAppStore()
const failed = ref(false)

// A file that was just scraped may get a new cover: the cache layer resolves a fresh URL.
const src = computed(() => resolveMediaThumbDisplayUrl(
  appStore.mediaPath,
  'videos',
  props.mediaId,
  'thumbs',
  {maxEdge: Math.max(props.width, props.height) * 2},
))

watch(src, () => {
  failed.value = false
})
</script>

<style scoped>
.scene-media-thumb {
  position: relative;
  display: flex;
  flex: 0 0 auto;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  border-radius: 8px;
  background: rgba(var(--v-theme-on-surface), 0.08);
}

.scene-media-thumb img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.scene-media-thumb__empty {
  opacity: 0.5;
}
</style>
