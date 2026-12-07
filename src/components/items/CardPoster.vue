<template>
  <div class="card-poster" :class="{'card-poster--cover': cover}" :style="aspectRatio ? {aspectRatio: String(aspectRatio)} : undefined">
    <!-- Keep the shared poster class used by hover, cover and expanded-preview styles. -->
    <img
      :src="src"
      alt=""
      decoding="async"
      loading="eager"
      draggable="false"
      class="v-img__img"
      @load="$emit('load')"
      @error="$emit('error')"
    >
  </div>
</template>

<script setup lang="ts">
defineProps<{
  src?: string
  aspectRatio?: number
  cover?: boolean
}>()
defineEmits<{
  load: []
  error: []
}>()
</script>

<style scoped>
.card-poster {
  position: relative;
  overflow: hidden;
}

.card-poster > img {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: contain;
}

.card-poster--cover > img {
  object-fit: cover;
}
</style>
