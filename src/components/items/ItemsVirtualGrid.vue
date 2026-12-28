<template>
  <div
    ref="layoutRef"
    class="items-virtual-grid"
    :class="{ 'list-grid': listGrid }"
    :style="rootStyle"
    :data-row-height="rowHeight"
    :data-column-count="columnCount"
    :data-total-height="totalGridHeight"
    :data-total-count="totalCount"
    :data-start-top="dataStartTop"
    :data-end-top="dataEndTop"
    :data-window-start="windowStart"
    :data-loaded-count="items.length"
  >
    <div
      class="virtual-grid-spacer"
      :style="{ height: `${topSpacer}px` }"
      aria-hidden="true"
    />

    <!-- Image tiles sit in one flat keyed grid: a card that moves to another row after a
         removal is moved, not remounted, so its picture does not blink. -->
    <div
      v-if="flatTiles && flatCells.length"
      :class="gridClasses"
      :style="flatGridStyle"
      class="virtual-grid-row"
    >
      <template
        v-for="cell in flatCells"
        :key="cell.key"
      >
        <Item
          v-if="cell.item"
          :type="itemsType"
          :item="cell.item"
          :meta="meta"
          :media-type="mediaType"
          :reg="reg"
          :x="cell.x"
          lean
          eager-preview
        />
        <div
          v-else
          class="virtual-grid-placeholder"
          aria-hidden="true"
        />
      </template>
    </div>

    <div
      v-for="row in (flatTiles ? [] : visibleRows)"
      :key="row.index"
      :class="[gridClasses, { 'virtual-grid-row--natural': !lockRowHeight }]"
      :style="styleForRow(row)"
      class="virtual-grid-row"
      :data-row-index="row.index"
    >
      <div
        v-for="n in (row.placeholdersBefore || 0)"
        :key="`before-${n}`"
        class="virtual-grid-placeholder"
        aria-hidden="true"
      />
      <Item
        v-for="(item, idx) in row.items"
        :key="item.id"
        :type="itemsType"
        :item="item"
        :meta="meta"
        :media-type="mediaType"
        :reg="reg"
        :x="row.startIndex + (row.placeholdersBefore || 0) + idx"
        :lean="lockRowHeight"
        eager-preview
      />
      <div
        v-for="n in (row.placeholdersAfter || 0)"
        :key="`after-${n}`"
        class="virtual-grid-placeholder"
        aria-hidden="true"
      />
    </div>

    <div
      class="virtual-grid-spacer virtual-grid-spacer--tail"
      :style="{ height: `${bottomSpacer}px` }"
      aria-hidden="true"
    />

    <!-- Anchors load-more at the end of loaded data, not the filtered phantom tail. -->
    <div
      class="virtual-grid-data-end"
      :style="{ transform: `translateY(${dataEndTop}px)` }"
    >
      <slot name="after-data" />
    </div>
  </div>
</template>

<script setup lang="ts">
import {computed, ref, watch, onBeforeUnmount, type HTMLAttributes} from 'vue'
import Item from '@/components/items/Item.vue'
import {useResponsiveGridLayout} from '@/composable/useResponsiveGridLayout'
import {useVirtualGridWindow} from '@/composable/useVirtualGridWindow'
import {useSettingsStore} from '@/stores/settings'
import {setVisibleItemIds, clearVisibleItemIds} from '@/utils/visibleItemsWindow'
import {hasFixedGridRows, getLayoutGap, type GridLayoutOptions} from '@/utils/gridLayout'
import type {MediaType} from '@/types/media'
import type {MediaItem, Meta} from '@/types/stores'

const props = withDefaults(defineProps<{
  items?: MediaItem[]
  itemsType?: 'media' | 'tag'
  meta?: Meta | null
  mediaType?: MediaType | null
  reg?: boolean
  size?: number | string
  view?: number | string
  gapSize?: string
  gridClasses?: HTMLAttributes['class']
  gridLayoutOptions?: GridLayoutOptions
  imageGrid?: boolean
  wideImage?: boolean
  lineGrid?: boolean
  listGrid?: boolean
  chipsGrid?: boolean
  imageAspectRatio?: number
  /** Absolute index of items[0] in the full filtered list. */
  windowStart?: number
  /** Full filtered list length for scrollbar extent. */
  totalCount?: number
}>(), {
  items: () => [],
  itemsType: 'media',
  meta: null,
  mediaType: null,
  reg: true,
  size: 3,
  view: 1,
  gapSize: 'default',
  gridClasses: undefined,
  gridLayoutOptions: undefined,
  imageGrid: false,
  wideImage: false,
  lineGrid: false,
  listGrid: false,
  chipsGrid: false,
  windowStart: 0,
  totalCount: 0,
})

const layoutRef = ref<HTMLElement | null>(null)
const settingsStore = useSettingsStore()

/** Same conditions as the rating/favorite row in Item.vue's description. */
const showRatingRow = computed(() => {
  if (settingsStore.ratingAndFavoriteInCard != '1') return false
  return props.itemsType === 'tag'
    ? Boolean(props.meta?.rating || props.meta?.favorite)
    : true
})
const itemsSource = computed(() => props.items)

const resolvedLayoutOptions = computed<GridLayoutOptions>(() => ({
  size: Number(props.size),
  gapSize: props.gapSize ?? 'default',
  imageGrid: props.imageGrid ?? false,
  wideImage: props.wideImage ?? false,
  lineGrid: props.lineGrid ?? false,
  listGrid: props.listGrid ?? false,
  chipsGrid: props.chipsGrid ?? false,
  imageAspectRatio: props.imageAspectRatio,
  ...props.gridLayoutOptions,
}))

const { gridStyle, containerWidth } = useResponsiveGridLayout(layoutRef, resolvedLayoutOptions)

// Card metadata wraps and expands, so use the same measured rows as the list and timeline.
const lockRowHeight = computed(() => hasFixedGridRows(resolvedLayoutOptions.value))

const layoutOptions = computed(() => ({
  size: Number(props.size),
  gapSize: props.gapSize ?? 'default',
  imageGrid: props.imageGrid ?? false,
  wideImage: props.wideImage ?? false,
  lineGrid: props.lineGrid ?? false,
  listGrid: props.listGrid ?? false,
  chipsGrid: props.chipsGrid ?? false,
  imageOnly: Boolean(resolvedLayoutOptions.value.imageOnly),
  leanCards: lockRowHeight.value,
  leanRatingRow: showRatingRow.value,
  // Image cards use a fixed 16:9 estimate so locked row heights stay jump-free.
  imageAspectRatio: props.imageAspectRatio
    ?? resolvedLayoutOptions.value.imageAspectRatio
    ?? (props.imageGrid ? 16 / 9 : undefined),
  lockRowHeight: lockRowHeight.value,
  windowStart: Number(props.windowStart) || 0,
  totalCount: Number(props.totalCount) || 0,
}))

const {
  visibleRows,
  topSpacer,
  bottomSpacer,
  dataStartTop,
  dataEndTop,
  totalGridHeight,
  rowHeight,
  columnCount,
} = useVirtualGridWindow(itemsSource, layoutRef, layoutOptions)

const windowStart = computed(() => Number(props.windowStart) || 0)

const rootStyle = computed(() => ({
  ...gridStyle.value,
  position: 'relative' as const,
  minHeight: `${totalGridHeight.value}px`,
}))

const lockedContentHeight = computed(() => {
  const gapY = getLayoutGap({...resolvedLayoutOptions.value, containerWidth: containerWidth.value}).y
  return Math.max(1, rowHeight.value - gapY)
})

const flatTiles = computed(() => lockRowHeight.value && Boolean(resolvedLayoutOptions.value.imageOnly))

type FlatCell = {key: string; x: number; item?: MediaItem}

const flatCells = computed<FlatCell[]>(() => {
  if (!flatTiles.value) return []
  return visibleRows.value.flatMap((row) => {
    const before = row.placeholdersBefore || 0
    const total = before + row.items.length + (row.placeholdersAfter || 0)
    return Array.from({length: total}, (_, offset): FlatCell => {
      const x = row.startIndex + offset
      const item = row.items[offset - before]
      return item ? {key: `item-${item.id}`, x, item} : {key: `empty-${x}`, x}
    })
  })
})

const flatGridStyle = computed(() => ({
  display: 'grid',
  gridTemplateColumns: `repeat(${columnCount.value}, var(--card-width, 160px))`,
  gridAutoRows: `${lockedContentHeight.value}px`,
  rowGap: `${rowHeight.value - lockedContentHeight.value}px`,
}))

const styleForRow = (row: { contentMinHeight?: number }) => {
  if (lockRowHeight.value) {
    return {
      height: `${lockedContentHeight.value}px`,
      minHeight: `${lockedContentHeight.value}px`,
    }
  }
  // Natural cards/timeline: prior measured height avoids collapse→grow on remount.
  if (row.contentMinHeight != null && row.contentMinHeight > 0) {
    return { minHeight: `${row.contentMinHeight}px` }
  }
  return undefined
}

watch(
  visibleRows,
  (rows) => {
    setVisibleItemIds(rows.flatMap((row) => row.items.map((item) => item.id)))
  },
  { immediate: true },
)

onBeforeUnmount(() => {
  clearVisibleItemIds()
})
</script>

<style scoped>
.items-virtual-grid {
  width: 100%;
  overflow-anchor: none;
}

.virtual-grid-spacer {
  width: 100%;
  pointer-events: none;
}

.virtual-grid-row {
  box-sizing: border-box;
  overflow-anchor: none;
}

/* Equal-height rules: item.scss (.virtual-grid-row--natural.card-grid). */

/* Slot of a card that is not loaded yet (scrollbar seek / window edge). */
.virtual-grid-placeholder {
  flex: 0 0 var(--card-width, 160px);
  width: var(--card-width, 160px);
  max-width: 100%;
  height: 100%;
  box-sizing: border-box;
  border-radius: 17px;
  background: rgba(var(--v-theme-on-surface), 0.06);
  animation: virtual-grid-placeholder-pulse 1.4s ease-in-out infinite;
}

@keyframes virtual-grid-placeholder-pulse {
  50% { opacity: 0.55; }
}

@media (prefers-reduced-motion: reduce) {
  .virtual-grid-placeholder {
    animation: none;
  }
}

.virtual-grid-data-end {
  position: absolute;
  left: 0;
  /* Offset with a transform, not `top`: the end-of-data block moves every time a
     page loads, and moving `top` is counted as a layout shift. */
  top: 0;
  width: 100%;
  z-index: 1;
}
</style>
