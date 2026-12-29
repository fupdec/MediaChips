<template>
  <div class="inspector-card-preview">
    <div
      v-if="kind === 'video'"
      class="video-preview-container inspector-card-preview__media"
    >
      <img
        v-if="src"
        class="thumb inspector-card-preview__img"
        :class="{'thumb--cover': fit === 'cover'}"
        :src="src"
        alt=""
        draggable="false"
        @load="emit('load', $event)"
        @error="emit('error', $event)"
      >
      <MediaThumbPlaceholder
        v-else
        type="video"
        :file-path="path"
        class="thumb"
      />
    </div>
    <div
      v-else-if="kind === 'image'"
      class="image-preview-wrap inspector-card-preview__media"
    >
      <div class="image-preview-container inspector-card-preview__media">
        <img
          v-if="src"
          class="thumb thumb-img inspector-card-preview__img"
          :class="fit === 'cover' ? 'thumb-img--cover' : 'thumb-img--contain thumb-img--loaded'"
          :src="src"
          alt=""
          draggable="false"
          @load="emit('load', $event)"
          @error="emit('error', $event)"
        >
        <MediaThumbPlaceholder
          v-else
          type="image"
          :file-path="path"
          class="thumb"
        />
      </div>
    </div>
    <div
      v-else-if="kind === 'tag'"
      class="inspector-card-preview__media"
    >
      <img
        v-if="src"
        class="main-img inspector-card-preview__img inspector-card-preview__img--cover"
        :src="src"
        alt=""
        draggable="false"
        @load="emit('load', $event)"
        @error="emit('error', $event)"
      >
      <div
        v-else
        class="main-img tag-thumb-placeholder inspector-card-preview__fallback"
      >
        <div class="tag-thumb-placeholder__inner">
          <span class="tag-thumb-placeholder__initials inspector-card-preview__initials">{{ initials }}</span>
        </div>
      </div>
    </div>
    <div
      v-else
      class="inspector-card-preview__media"
      :class="{
        'audio-preview-container': kind === 'audio',
        'comic-preview-container': kind === 'comic',
        'text-preview-container': kind === 'text',
      }"
    >
      <img
        v-if="src"
        class="inspector-card-preview__img"
        :class="`inspector-card-preview__img--${fit}`"
        :src="src"
        alt=""
        draggable="false"
        @load="emit('load', $event)"
        @error="emit('error', $event)"
      >
      <MediaThumbPlaceholder
        v-else-if="mediaKind"
        :type="mediaKind"
        :file-path="path"
      />
      <div
        v-else
        class="inspector-card-preview__fallback"
      >
        <v-icon
          class="inspector-card-preview__fallback-icon"
          icon="mdi-file-document-outline"
        />
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import MediaThumbPlaceholder from '@/components/items/MediaThumbPlaceholder.vue'
import type {InspectorStickerThumbFit} from '@/utils/inspectorStickerAspect'

export type InspectorCardPreviewKind = 'video' | 'image' | 'audio' | 'comic' | 'text' | 'tag'
export type InspectorCardPreviewMediaKind = 'image' | 'video' | 'audio' | 'comic'

withDefaults(defineProps<{
  src?: string | null
  kind: InspectorCardPreviewKind
  fit: InspectorStickerThumbFit
  path?: string | null
  initials?: string | null
  mediaKind?: InspectorCardPreviewMediaKind | null
}>(), {
  src: null,
  path: null,
  initials: null,
  mediaKind: null,
})

const emit = defineEmits<{
  load: [event: Event]
  error: [event: Event]
}>()
</script>

<style scoped lang="scss">
.inspector-card-preview {
  position: relative;
  width: 100%;
  height: 100%;
  overflow: hidden;
  background-color: #7878782b;
}

.inspector-card-preview__media,
.inspector-card-preview__img,
.inspector-card-preview__fallback,
.inspector-card-preview :deep(.media-thumb-placeholder) {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
}

/* Card sheets size these frames with v-responsive. Here the children are
   absolute, and the card reset (`height: auto !important`) would collapse
   the frame to nothing. */
.inspector-card-preview :deep(.video-preview-container:not(.video-preview-container--expanded)),
.inspector-card-preview :deep(.image-preview-wrap),
.inspector-card-preview :deep(.image-preview-container),
.inspector-card-preview :deep(.audio-preview-container),
.inspector-card-preview :deep(.comic-preview-container),
.inspector-card-preview :deep(.text-preview-container) {
  position: absolute !important;
  inset: 0 !important;
  width: 100% !important;
  height: 100% !important;
  flex: none;
}

.inspector-card-preview :deep(.tag-thumb-placeholder) {
  background:
    radial-gradient(circle at 30% 20%, rgba(var(--v-theme-primary), 0.14), transparent 60%),
    rgba(var(--v-theme-on-surface), 0.06);
}

.inspector-card-preview :deep(.tag-thumb-placeholder__inner) {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 100%;
  height: 100%;
}

.inspector-card-preview__initials {
  font-size: 3.4em;
  font-weight: 700;
  letter-spacing: 0.02em;
  color: rgba(var(--v-theme-primary), 0.35);
  user-select: none;
}

/* Card sheets style VImg internals; the inspector uses a plain img with the same crop. */
.inspector-card-preview img.thumb,
.inspector-card-preview__img {
  display: block;
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: contain;
  background-color: #000;
  pointer-events: none;
  user-select: none;
}

.inspector-card-preview img.thumb--cover,
.inspector-card-preview img.thumb-img--cover,
.inspector-card-preview__img--cover {
  object-fit: cover;
  background-color: transparent;
}

.inspector-card-preview__img--fill {
  object-fit: fill;
  background-color: transparent;
}

.inspector-card-preview__img--contain {
  object-fit: contain;
}

.inspector-card-preview__fallback {
  display: flex;
  align-items: center;
  justify-content: center;
}

.inspector-card-preview__fallback-icon {
  font-size: 3.4em;
  color: rgba(var(--v-theme-primary), 0.35);
  user-select: none;
}

.inspector-card-preview :deep(.thumb .media-thumb-placeholder),
.inspector-card-preview :deep(.media-thumb-placeholder) {
  position: absolute;
  inset: 0;
}
</style>
