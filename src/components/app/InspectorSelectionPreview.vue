<template>
  <div
    class="inspector-selection"
    role="img"
    :aria-label="t('originals.selected_count', {count})"
  >
    <div
      ref="stackRef"
      class="inspector-selection__stack"
      :class="`inspector-selection__stack--${cells.length}`"
      :style="{height: `${stackHeight}px`}"
    >
      <div
        v-for="(cell, index) in cells"
        :key="cell.id"
        class="inspector-selection__sticker"
        :class="`inspector-selection__sticker--${index}`"
        :title="cell.name"
        :style="stickerStyle(index)"
      >
        <img
          v-if="cell.src"
          class="inspector-selection__img"
          :src="cell.src"
          alt=""
          draggable="false"
          @error="onThumbError(cell.id)"
        >
        <div
          v-else
          class="inspector-selection__fallback"
        >
          <v-icon size="28" color="medium-emphasis">{{ cell.icon }}</v-icon>
        </div>
      </div>
      <div class="inspector-selection__count">
        {{ count }}
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import {computed, onMounted, onUnmounted, ref, watch} from 'vue'
import path from 'path-browserify'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {buildLocalFileUrl} from '@/services/fileService'
import {
  findMediaTypeById,
  getMediaDeleteAssetFolder,
  isAudioMediaType,
  isComicMediaType,
  isImageMediaType,
  isTextMediaType,
} from '@/utils/mediaType'
import {
  isThumbUnavailable,
  resolveMediaThumbDisplayUrl,
  resolveTagThumbDisplayUrl,
} from '@/utils/thumbSource'
import {inspectorSelectionStack} from '@/utils/inspectorSelectionStack'
import {
  inspectorStickerAspect,
  inspectorStickerPileLayout,
  inspectorTagAspectRatio,
} from '@/utils/inspectorStickerAspect'
import {selectionPileSeed} from '@/utils/selectionPile'
import type {MediaItem, Meta, Tag} from '@/types/stores'

/** Stickers are narrower than the inspector column. */
const STACK_THUMB_MAX_EDGE = 360

type StackCell = {
  id: number
  name: string
  src: string | null
  icon: string
  aspect: number
}

const {t} = useI18n()
const appStore = useAppStore()
const itemsStore = useItemsStore()

const failedIds = ref(new Set<number>())
const cells = ref<StackCell[]>([])
const stackRef = ref<HTMLElement | null>(null)
const stackWidth = ref(0)
let stackObserver: ResizeObserver | null = null

const count = computed(() => itemsStore.selection.length)
const stack = computed(() => inspectorSelectionStack(count.value))
const pile = computed(() =>
  inspectorStickerPileLayout(
    stackWidth.value,
    cells.value.map((cell) => cell.aspect),
    selectionPileSeed(itemsStore.selection),
  ),
)
const stackHeight = computed(() => pile.value.height)

function stickerStyle(index: number): Record<string, string> {
  const sticker = pile.value.stickers[index]
  const aspect = cells.value[index]?.aspect ?? 16 / 9
  if (!sticker) return {aspectRatio: String(aspect), width: '70%'}
  return {
    width: `${sticker.width}px`,
    height: `${sticker.height}px`,
    left: `${sticker.left}px`,
    top: `${sticker.top}px`,
    aspectRatio: String(aspect),
    filter: `brightness(${sticker.brightness})`,
    transform: `rotate(${sticker.rotate}deg)`,
  }
}

function measureStack(): void {
  stackWidth.value = stackRef.value?.clientWidth ?? 0
}

onMounted(() => {
  measureStack()
  if (!stackRef.value || typeof ResizeObserver === 'undefined') return
  stackObserver = new ResizeObserver(measureStack)
  stackObserver.observe(stackRef.value)
})

onUnmounted(() => {
  stackObserver?.disconnect()
  stackObserver = null
})

function metaForTag(tag?: Tag): Meta | null {
  const metaId = tag?.metaId ?? itemsStore.meta?.id
  const fromApp = (appStore.meta as Meta[] | undefined)?.find((meta) => meta.id === metaId)
  return fromApp ?? itemsStore.meta ?? null
}

function stickerAspect(id: number): number {
  if (itemsStore.type === 'tag') {
    const tag = itemsStore.getItemById(id) as Tag | undefined
    return inspectorStickerAspect({
      itemType: 'tag',
      view: Number(itemsStore.view),
      tagAspectRatio: inspectorTagAspectRatio(metaForTag(tag)),
    })
  }

  const media = itemsStore.getItemById(id) as MediaItem | undefined
  return inspectorStickerAspect({
    itemType: 'media',
    view: Number(itemsStore.view),
    mediaType: findMediaTypeById(appStore.mediaTypes, media?.mediaTypeId),
    media,
  })
}

function itemName(id: number): string {
  const item = itemsStore.getItemById(id)
  const name = String(item?.name || '').trim()
  return name || t('browser_layout.untitled')
}

function fallbackIcon(id: number): string {
  if (itemsStore.type === 'tag') return 'mdi-tag-outline'
  const item = itemsStore.getItemById(id) as MediaItem | undefined
  const mediaType = findMediaTypeById(appStore.mediaTypes, item?.mediaTypeId)
  if (isImageMediaType(mediaType ?? undefined)) return 'mdi-image-outline'
  if (isAudioMediaType(mediaType ?? undefined)) return 'mdi-music-note'
  if (isTextMediaType(mediaType ?? undefined)) return 'mdi-file-document-outline'
  if (isComicMediaType(mediaType ?? undefined)) return 'mdi-book-open-page-variant-outline'
  return 'mdi-video-outline'
}

function thumbSrc(id: number): string | null {
  if (failedIds.value.has(id)) return null

  const bust = itemsStore.thumbRefreshKeys[id] ?? 0

  if (itemsStore.type === 'tag') {
    const tag = itemsStore.getItemById(id) as Tag | undefined
    const metaId = tag?.metaId ?? itemsStore.meta?.id
    if (!appStore.dbPath || metaId == null) return null
    const src = resolveTagThumbDisplayUrl({
      dbPath: appStore.dbPath,
      metaId,
      tagId: id,
      type: 'main',
      cacheBust: bust || false,
    })
    return isThumbUnavailable(src) ? null : src
  }

  if (!appStore.mediaPath) return null
  const item = itemsStore.getItemById(id) as MediaItem | undefined
  const mediaType = findMediaTypeById(appStore.mediaTypes, item?.mediaTypeId)
  const folder = getMediaDeleteAssetFolder(mediaType) || 'videos'

  if (bust) {
    return buildLocalFileUrl(
      path.join(appStore.mediaPath, folder, 'thumbs', `${id}.jpg`),
      false,
      bust,
      {maxEdge: STACK_THUMB_MAX_EDGE},
    )
  }

  const url = resolveMediaThumbDisplayUrl(
    appStore.mediaPath,
    folder,
    id,
    'thumbs',
    {maxEdge: STACK_THUMB_MAX_EDGE},
  )
  return url && !isThumbUnavailable(url) ? url : null
}

function rebuildCells(): void {
  // Farthest first, so the first selected card sits on top of the pile.
  const ids = itemsStore.selection.slice(0, stack.value.visible).reverse()
  cells.value = ids.map((id) => ({
    id,
    name: itemName(id),
    src: thumbSrc(id),
    icon: fallbackIcon(id),
    aspect: stickerAspect(id),
  }))
}

watch(
  () => [
    itemsStore.selection.join(','),
    itemsStore.type,
    itemsStore.view,
    itemsStore.thumbRefreshKeys,
    appStore.mediaPath,
    appStore.dbPath,
    appStore.mediaTypes,
    appStore.meta,
    itemsStore.meta?.id,
    itemsStore.meta?.imageAspectRatio,
  ] as const,
  () => {
    const selected = new Set(itemsStore.selection)
    if ([...failedIds.value].some((id) => !selected.has(id))) {
      failedIds.value = new Set([...failedIds.value].filter((id) => selected.has(id)))
    }
    rebuildCells()
  },
  {immediate: true, deep: true},
)

function onThumbError(id: number) {
  if (failedIds.value.has(id)) return
  failedIds.value = new Set([...failedIds.value, id])
  rebuildCells()
}
</script>

<style scoped lang="scss">
.inspector-selection {
  flex-shrink: 0;
  padding: 8px 8px 4px;
}

.inspector-selection__stack {
  position: relative;
  width: 100%;
  min-height: 132px;
}

.inspector-selection__sticker {
  position: absolute;
  box-sizing: border-box;
  left: 15%;
  top: 0;
  width: 70%;
  overflow: hidden;
  border-radius: 14px;
  background: #161616;
  border: 3px solid rgb(var(--v-theme-surface));
  box-shadow:
    0 1px 0 rgba(255, 255, 255, 0.08) inset,
    0 2px 6px rgba(0, 0, 0, 0.24),
    0 1px 2px rgba(0, 0, 0, 0.14);
  transform-origin: 50% 50%;
}

.inspector-selection__img,
.inspector-selection__fallback {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
}

.inspector-selection__img {
  display: block;
  object-fit: cover;
  pointer-events: none;
  user-select: none;
}

.inspector-selection__fallback {
  display: flex;
  align-items: center;
  justify-content: center;
  background: rgba(var(--v-theme-on-surface), 0.08);
}

.inspector-selection__count {
  position: absolute;
  right: 10px;
  bottom: 10px;
  z-index: 5;
  min-width: 28px;
  height: 28px;
  padding: 0 8px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border-radius: 999px;
  background: rgb(var(--v-theme-primary));
  color: rgb(var(--v-theme-on-primary));
  font-size: 0.8125rem;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
  line-height: 1;
  box-shadow: 0 2px 5px rgba(0, 0, 0, 0.35);
  pointer-events: none;
}
</style>
