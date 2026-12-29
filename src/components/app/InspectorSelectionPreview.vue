<template>
  <div
    class="inspector-selection"
    role="img"
    :aria-label="t('originals.selected_count', {count})"
  >
    <div
      ref="stackRef"
      class="inspector-selection__stack"
      :class="[
        `inspector-selection__stack--${cells.length}`,
        {'inspector-selection__stack--draggable': canDragStack},
      ]"
      :style="{height: `${stackHeight}px`}"
      :draggable="canDragStack"
      @contextmenu="onStackContextMenu"
      @dragstart="onStackDragStart"
      @dragend="onStackDragEnd"
    >
      <div
        v-for="(cell, index) in cells"
        :key="cell.id"
        class="inspector-selection__sticker"
        :class="[
          `inspector-selection__sticker--${index}`,
          {'inspector-selection__sticker--appear': appearingIds.has(cell.id)},
        ]"
        :data-item-id="cell.id"
        :title="cell.name"
        :style="stickerStyle(index)"
        @animationend="onAppearEnd(cell.id)"
      >
        <InspectorCardPreview
          v-if="cell.picture"
          class="inspector-selection__preview"
          :src="cell.src"
          :kind="cell.kind"
          :fit="cell.fit"
          :path="cell.path"
          :initials="cell.initials"
          :media-kind="cell.mediaKind"
          @error="onThumbError(cell.id)"
        />
        <div
          v-else
          class="inspector-selection__fill"
          :style="{background: cell.fill ?? undefined}"
        />
      </div>
      <div
        class="inspector-selection__count"
        :style="{zIndex: INSPECTOR_SELECTION_STACK_LIMIT + 1}"
      >
        {{ count }}
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import {computed, onMounted, onUnmounted, ref, watch} from 'vue'
import {selectionThumbSrc} from '@/composable/selectionThumb'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {openSelectionPileContextMenu} from '@/composable/openItemContextMenu'
import {
  canNativeMediaDragOut,
  collectMediaDragPaths,
  startNativeMediaDragOut,
} from '@/utils/mediaDragOut'
import {writeSessionFocusTagsDrag, clearActiveDraggedTagIds} from '@/utils/sessionFocusDrag'
import {clearMediaTagDrag} from '@/utils/mediaTagDrag'
import {selectionDragIds, sessionFocusTagsFromIds} from '@/utils/selectionCardDrag'
import {
  buildSelectionDragGhostDataUrl,
  selectionDragGhostStickers,
  setSelectionDragImage,
} from '@/utils/selectionDragGhost'
import {
  findMediaTypeById,
  isAudioMediaType,
  isComicMediaType,
  isImageMediaType,
  isTextMediaType,
} from '@/utils/mediaType'
import InspectorCardPreview, {
  type InspectorCardPreviewKind,
  type InspectorCardPreviewMediaKind,
} from '@/components/app/InspectorCardPreview.vue'
import {
  INSPECTOR_SELECTION_STACK_LIMIT,
  inspectorSelectionPileIds,
  inspectorSelectionStack,
  inspectorSelectionStickerHasPicture,
  inspectorStickerAppearIds,
  inspectorStickerFillGradient,
} from '@/utils/inspectorSelectionStack'
import {
  inspectorStickerAspect,
  inspectorStickerPileAdvance,
  inspectorStickerThumbFit,
  inspectorTagAspectRatio,
  type InspectorStickerPileMemory,
  type InspectorStickerThumbFit,
} from '@/utils/inspectorStickerAspect'
import {getTagInitials} from '@/utils/tagInitials'
import type {MediaItem, Meta, Tag} from '@/types/stores'

type StackCell = {
  id: number
  name: string
  picture: boolean
  fill: string | null
  src: string | null
  initials: string | null
  mediaKind: InspectorCardPreviewMediaKind | null
  path: string | null
  aspect: number
  kind: InspectorCardPreviewKind
  fit: InspectorStickerThumbFit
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
const canDragStack = computed(() => {
  if (count.value < 2) return false
  if (itemsStore.type === 'tag') return true
  return itemsStore.type === 'media' && canNativeMediaDragOut()
})
const pile = ref<InspectorStickerPileMemory>({width: 0, height: 132, stickers: []})
const stackHeight = computed(() => pile.value.height)
const appearingIds = ref(new Set<number>())
let seenPileIds: number[] = []

function motionReduced(): boolean {
  return typeof window !== 'undefined'
    && Boolean(window.matchMedia?.('(prefers-reduced-motion: reduce)').matches)
}

function syncAppear(): void {
  const nextIds = cells.value.map((cell) => cell.id)
  const incoming = motionReduced() ? [] : inspectorStickerAppearIds(seenPileIds, nextIds)
  seenPileIds = nextIds
  const next = new Set([...appearingIds.value].filter((id) => nextIds.includes(id)))
  for (const id of incoming) next.add(id)
  appearingIds.value = next
}

function onAppearEnd(id: number): void {
  if (!appearingIds.value.has(id)) return
  const next = new Set(appearingIds.value)
  next.delete(id)
  appearingIds.value = next
}

function relayoutPile(): void {
  if (!cells.value.length) {
    pile.value = {width: stackWidth.value, height: 132, stickers: []}
    return
  }
  if (!stackWidth.value) return
  pile.value = inspectorStickerPileAdvance(
    stackWidth.value,
    cells.value.map((cell) => ({id: cell.id, aspect: cell.aspect})),
    pile.value.stickers.length ? pile.value : null,
  )
}

function stickerStyle(index: number): Record<string, string> {
  const sticker = pile.value.stickers[index]
  const cell = cells.value[index]
  const aspect = cell?.aspect ?? 16 / 9
  const depth = cells.value.length - 1 - index
  const opacity = cell?.picture ? '1' : String(0.1 + 0.9 * 0.92 ** depth)
  if (!sticker) return {opacity, aspectRatio: String(aspect), width: '70%'}
  return {
    opacity,
    width: `${sticker.width}px`,
    height: `${sticker.height}px`,
    left: `${sticker.left}px`,
    top: `${sticker.top}px`,
    aspectRatio: String(aspect),
    filter: `brightness(${sticker.brightness})`,
    transform: `rotate(${sticker.rotate}deg)`,
    zIndex: String(index + 1),
  }
}

function measureStack(): void {
  stackWidth.value = stackRef.value?.clientWidth ?? 0
  relayoutPile()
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

function mediaPlaceholderKind(id: number): InspectorCardPreviewMediaKind | null {
  const item = itemsStore.getItemById(id) as MediaItem | undefined
  const mediaType = findMediaTypeById(appStore.mediaTypes, item?.mediaTypeId)
  if (isImageMediaType(mediaType ?? undefined)) return 'image'
  if (isAudioMediaType(mediaType ?? undefined)) return 'audio'
  if (isComicMediaType(mediaType ?? undefined)) return 'comic'
  if (isTextMediaType(mediaType ?? undefined)) return null
  return 'video'
}

function stickerKind(id: number): InspectorCardPreviewKind {
  if (itemsStore.type === 'tag') return 'tag'
  return mediaPlaceholderKind(id) ?? 'text'
}

function stickerFit(id: number): InspectorStickerThumbFit {
  if (itemsStore.type === 'tag') {
    return inspectorStickerThumbFit({itemType: 'tag', view: Number(itemsStore.view)})
  }
  const media = itemsStore.getItemById(id) as MediaItem | undefined
  return inspectorStickerThumbFit({
    itemType: 'media',
    view: Number(itemsStore.view),
    mediaType: findMediaTypeById(appStore.mediaTypes, media?.mediaTypeId),
    media,
  })
}

function mediaPath(id: number): string | null {
  const item = itemsStore.getItemById(id) as MediaItem | undefined
  const filePath = String(item?.path || '').trim()
  return filePath || null
}

function thumbSrc(id: number): string | null {
  if (failedIds.value.has(id)) return null

  return selectionThumbSrc(id)
}

function rebuildCells(): void {
  // Farthest first, so the last selected card sits on top of the pile.
  const ids = inspectorSelectionPileIds(
    itemsStore.selection,
    itemsStore.selected_last,
    stack.value.visible,
    itemsStore.selectionTrail,
  )
  cells.value = ids.map((id, index) => {
    const name = itemName(id)
    const tag = itemsStore.type === 'tag'
    const picture = inspectorSelectionStickerHasPicture(index, ids.length)
    return {
      id,
      name,
      picture,
      fill: picture ? null : inspectorStickerFillGradient(id),
      src: picture ? thumbSrc(id) : null,
      initials: picture && tag ? getTagInitials(name) : null,
      mediaKind: picture && !tag ? mediaPlaceholderKind(id) : null,
      path: picture && !tag ? mediaPath(id) : null,
      aspect: stickerAspect(id),
      kind: stickerKind(id),
      fit: stickerFit(id),
    }
  })
}

watch(
  () => [
    itemsStore.selection.join(','),
    (itemsStore.selectionTrail ?? []).join(','),
    itemsStore.selected_last,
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
    relayoutPile()
    syncAppear()
  },
  {immediate: true, deep: true},
)

function onThumbError(id: number) {
  if (failedIds.value.has(id)) return
  failedIds.value = new Set([...failedIds.value, id])
  rebuildCells()
}

function pileTopItem() {
  const ids = inspectorSelectionPileIds(
    itemsStore.selection,
    itemsStore.selected_last,
    stack.value.visible,
    itemsStore.selectionTrail,
  )
  const topId = ids[ids.length - 1] ?? itemsStore.selection[0]
  return topId == null ? null : itemsStore.getItemById(topId) ?? null
}

function pileMenuMeta() {
  if (itemsStore.type !== 'tag') return itemsStore.meta ?? null
  const item = pileTopItem() as Tag | null
  return metaForTag(item ?? undefined)
}

function onStackContextMenu(event: MouseEvent) {
  const item = pileTopItem()
  if (!item) return
  const type = itemsStore.type === 'tag' ? 'tag' : 'media'
  openSelectionPileContextMenu(event, item, type, pileMenuMeta())
}

function dragStickers() {
  return selectionDragGhostStickers(
    itemsStore.selection,
    itemsStore.selected_last,
    itemsStore.selectionTrail,
    itemsStore.type === 'tag' ? 1 : 16 / 9,
  )
}

function onStackDragStart(event: DragEvent) {
  if (!canDragStack.value) {
    event.preventDefault()
    return
  }

  if (itemsStore.type === 'tag') {
    const last = Number(itemsStore.selected_last)
    const anchor = itemsStore.selectedIds.has(last) ? last : Number(itemsStore.selection[0])
    const ids = selectionDragIds(
      anchor,
      itemsStore.selection,
      itemsStore.selected_last,
      itemsStore.selectionTrail,
    )
    const metaId = Number(itemsStore.meta?.id)
    const icon = itemsStore.meta?.icon ? String(itemsStore.meta.icon) : null
    const tags = sessionFocusTagsFromIds(
      ids,
      id => itemsStore.getItemById(id) as Tag | undefined,
      metaId,
      icon,
    )
    if (!writeSessionFocusTagsDrag(event, tags)) {
      event.preventDefault()
      return
    }
    setSelectionDragImage(event, dragStickers(), itemsStore.selection.length)
    return
  }

  event.preventDefault()
  const seed = itemsStore.selection
    .map(id => itemsStore.getItemById(id) as MediaItem | undefined)
    .find(item => item?.path)
  if (!seed) return
  const paths = collectMediaDragPaths(seed, itemsStore.selection, {
    getItemById: itemsStore.getItemById,
    itemsOnPage: itemsStore.itemsOnPage,
    entities: itemsStore.entities,
  })
  if (!paths.length) return
  const stickers = dragStickers()
  startNativeMediaDragOut(paths, {
    iconDataUrl: buildSelectionDragGhostDataUrl(stickers, itemsStore.selection.length),
    title: seed.name,
    count: paths.length,
  })
}

function onStackDragEnd() {
  if (itemsStore.type === 'tag') {
    clearMediaTagDrag()
    clearActiveDraggedTagIds()
  }
}
</script>

<style scoped lang="scss">
.inspector-selection {
  flex-shrink: 0;
  padding: 0 8px 4px;
}

.inspector-selection__stack {
  position: relative;
  width: 100%;
  min-height: 132px;
  cursor: context-menu;
}

.inspector-selection__stack--draggable {
  cursor: grab;
}

.inspector-selection__stack--draggable:active {
  cursor: grabbing;
}

.inspector-selection__sticker {
  position: absolute;
  box-sizing: border-box;
  left: 15%;
  top: 0;
  width: 70%;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  border-radius: 17px;
  background: rgb(var(--v-theme-surface));
  border: 3px solid rgb(var(--v-theme-surface));
  box-shadow: 0 4px 13px 0 #0000002b;
  transform-origin: 50% 50%;
  pointer-events: none;
}

.inspector-selection__preview,
.inspector-selection__fill {
  flex: 1 1 auto;
  min-height: 0;
  width: 100%;
  height: 100%;
}

.inspector-selection__sticker--appear {
  animation: inspector-sticker-appear 0.14s ease-out;
}

@keyframes inspector-sticker-appear {
  from {
    opacity: 0;
  }
}

@media (prefers-reduced-motion: reduce) {
  .inspector-selection__sticker--appear {
    animation: none;
  }
}

.inspector-selection__count {
  position: absolute;
  right: 10px;
  bottom: 10px;
  z-index: 31;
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
