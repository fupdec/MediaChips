<template>
  <!-- Detail card next to the menu: the body under a lifted card, or a whole tag card for a chip. -->
  <Teleport to="body">
    <Transition name="context-menu-detail">
      <div
        v-if="detail"
        ref="detailRoot"
        class="context-menu-detail"
        :class="[
          `context-menu-detail--${detail.mode}`,
          {'context-menu-detail--measuring': detail.measuring, 'context-menu-detail--glide': detail.glide},
        ]"
        :style="detailStyle"
        @mousedown.stop
        @contextmenu.prevent.stop
      >
        <ContextMenuDetailCard
          :source="detail.source"
          :width="detail.width"
          :with-header="detail.mode === 'chip'"
          :surface="detail.surface"
          :max-height="detail.maxHeight"
        />
      </div>
    </Transition>
  </Teleport>

  <v-bottom-sheet
    v-if="xs"
    v-model="contextMenu.show"
    content-class="bottom-menu-mobile"
    width="500"
    :z-index="20000"
  >
    <v-card max-height="80vh" class="menu">
      <v-list density="compact" class="px-2">
        <v-list-subheader v-if="selectionCount">{{ t('originals.selected_count', {count: selectionCount}) }}</v-list-subheader>
        <template v-for="(item, i) in menu.content" :key="i">
          <v-list-item
            v-if="item.type == 'item'"
            @mousedown="activationGuard.press($event)"
            @mouseup="activate(item.action, $event)"
            :disabled="item.disabled"
            class="pr-1"
            link
          >
            <template v-slot:prepend>
              <v-icon :color="item.color"> mdi-{{ item.icon }}</v-icon>
            </template>

            <v-list-item-title v-html="sanitizeInlineHtml(item.name)" class="text-subtitle-1"/>
          </v-list-item>

          <div
            v-else-if="item.type == 'divider'"
            class="context-menu__divider"
            role="separator"
          />

          <ContextMenuHint
            v-else-if="item.type == 'hint'"
            :text="item.name"
            :icon="item.icon || 'information-outline'"
          />

          <ContextMenuNested
            v-else-if="item.type == 'menu'"
            :item="item"
          />
        </template>
      </v-list>
    </v-card>
  </v-bottom-sheet>

  <!--
    Use a body Teleport + fixed panel instead of v-menu.
    v-menu lives in Vuetify's overlay stack and loses to body-teleported
    big-preview (z-index 3000) when a modal dialog is also open.
  -->
  <Teleport v-else to="body">
    <div
      v-if="contextMenu.show"
      ref="menuRoot"
      class="app-context-menu"
      :style="menuStyle"
      @mousedown.stop
      @contextmenu.prevent.stop
    >
      <v-list density="compact" class="context-menu" :lines="false" nav rounded="lg" elevation="8">
        <div class="wrapper">
          <v-list-subheader v-if="selectionCount">{{ t('originals.selected_count', {count: selectionCount}) }}</v-list-subheader>
          <template v-for="(item, i) in menu.content" :key="i">
            <v-list-item
              v-if="item.type == 'item'"
              @mouseover="hideNested"
              @mousedown="activationGuard.press($event)"
              @mouseup="activate(item.action, $event)"
              :disabled="item.disabled"
              class="pr-3"
              link
            >
              <v-list-item-title>
                <v-icon class="mr-3" :color="item.color">
                  mdi-{{ item.icon }}
                </v-icon>
                {{ item.name }}
                <div class="px-3"></div>
              </v-list-item-title>
            </v-list-item>

            <div
              v-else-if="item.type == 'divider'"
              class="context-menu__divider"
              role="separator"
            />

            <ContextMenuHint
              v-else-if="item.type == 'hint'"
              :text="item.name"
              :icon="item.icon || 'information-outline'"
            />

            <ContextMenuNested
              v-else-if="item.type == 'menu'"
              :item="item"
              @close-siblings="hideNested"
            />
          </template>
        </div>
      </v-list>
    </div>
  </Teleport>
</template>

<script setup lang="ts">
import {useI18n} from 'vue-i18n'
import {sanitizeInlineHtml} from '@/utils/sanitizeHtml'
import {computed, nextTick, onBeforeUnmount, ref, watch} from 'vue'
import {useDisplay} from 'vuetify'
import {useContextMenu} from '@/stores/contextMenu'
import ContextMenuNested from '@/components/elements/ContextMenuNested.vue'
import ContextMenuHint from '@/components/elements/ContextMenuHint.vue'
import type {ContextMenuEntry} from '@/types/stores'
import {
  MENU_VIEWPORT_PAD,
  computeContextMenuStageLayout,
  contextMenuStageBands,
  placeContextMenu,
  type StageLayout,
  type StageRect,
} from './contextMenuStageLayout'
import {createContextMenuStage, type StageSelection} from './contextMenuStage'
import {selectionThumbSrc} from '@/composable/selectionThumb'
import {inspectorSelectionPileIds} from '@/utils/inspectorSelectionStack'
import {SELECTION_PILE_BEHIND_LIMIT, selectionPileSeed} from '@/utils/selectionPile'
import ContextMenuDetailCard from './ContextMenuDetailCard.vue'
import {createContextMenuActivationGuard} from './contextMenuActivation'
import {
  CARD_PREVIEW_MAX_HEIGHT,
  TAG_CHIP_DETAIL_MIN_WIDTH,
  opaqueCardBackground,
  tagChipDetailWidth,
  tagDetailSourceFromMenu,
  type ContextMenuDetailSource,
} from './contextMenuDetail'
import {useSettingsStore} from '@/stores/settings'
import {useItemsStore} from '@/stores/items'
import {useAppStore} from '@/stores/app'
import {loadPinnedChildMetaForHover, loadTagForHover} from '@/services/tagHoverCache'
import {loadMediaForHover} from '@/services/mediaHoverCache'
import type {MediaItem, Tag} from '@/types/stores'

const {t} = useI18n()
const selectionCount = computed(() => contextMenu.selectionCount)

interface DetailState {
  mode: 'card' | 'chip'
  source: ContextMenuDetailSource
  width: number
  surface: string | null
  left: number
  top: number
  minHeight: number
  maxHeight: number | null
  /** Rendered invisibly at the final width to learn its height before anything is placed. */
  measuring: boolean
  /** Point (relative to the card) a chip's tag card grows out of. */
  originX: number
  originY: number
  /** Animate `top`: only when a placed card is lifted, never on the jump from the measuring spot. */
  glide?: boolean
}

const CONTEXT_MENU_Z_INDEX = 30000

const {xs} = useDisplay()
const contextMenu = useContextMenu()
const menuRoot = ref<HTMLElement | null>(null)
const adjustedPos = ref({x: 0, y: 0})
const isPositioned = ref(false)

const menu = computed(() => contextMenu)
const itemsStore = useItemsStore()
const appStore = useAppStore()
const settingsStore = useSettingsStore()
const cardPreviewEnabled = computed(() => settingsStore.contextMenuCardPreview !== '0')
const stage = createContextMenuStage()
/** Side the lifted card sits on next to the menu; null while the menu is in its plain cursor mode. */
const stagedSide = ref<'left' | 'right' | null>(null)
const detail = ref<DetailState | null>(null)
const detailRoot = ref<HTMLElement | null>(null)
let stageToken = 0

const detailStyle = computed(() => {
  const state = detail.value
  if (!state) return {}
  return {
    left: `${state.left}px`,
    top: `${state.top}px`,
    width: `${state.width}px`,
    minHeight: state.minHeight ? `${state.minHeight}px` : undefined,
    '--ctx-detail-origin': `${state.originX}px ${state.originY}px`,
  }
})

// A grid card to lift. A nested tag chip shows its own tag card instead.
const hasCardTarget = computed(() =>
  contextMenu.targetItemId != null && contextMenu.targetNestedTagId == null,
)

const menuStyle = computed(() => ({
  left: `${adjustedPos.value.x}px`,
  top: `${adjustedPos.value.y}px`,
  zIndex: CONTEXT_MENU_Z_INDEX,
  visibility: (isPositioned.value ? 'visible' : 'hidden') as 'visible' | 'hidden',
}))

const activationGuard = createContextMenuActivationGuard()

const activate = (originalFunction: unknown, event: MouseEvent) => {
  if (!activationGuard.release(event)) return
  if (typeof originalFunction === 'function') {
    (originalFunction as () => void)()
  }
  menu.value.show = false
}

const hideNested = () => {
  for (const item of (menu.value.content ?? []) as ContextMenuEntry[]) {
    if (item.type == 'menu') {
      contextMenu.setEntryShown(item, false)
    }
  }
}

const VIEWPORT_PAD = 16
const TAG_LOAD_WAIT_MS = 300

/** The live item behind the target card, when it belongs to the current list. */
const findTargetItem = (id: number): MediaItem | Tag | null =>
  (itemsStore.itemsOnPage.find((item) => Number(item.id) === id)
    ?? itemsStore.entities.find((item) => Number(item.id) === id)
    ?? null) as MediaItem | Tag | null

/** The media item the menu was opened with, when it is the target (cards outside the items list). */
const menuDetailMedia = (): MediaItem | null => {
  const media = contextMenu.detailMedia
  return media && Number(media.id) === Number(contextMenu.targetItemId) ? media : null
}

const cardDetailSource = (item: MediaItem | Tag): ContextMenuDetailSource | null => {
  if (itemsStore.type === 'media') return {kind: 'media', item: item as MediaItem}
  const metaId = Number((item as Tag).metaId ?? itemsStore.meta?.id)
  if (!Number.isFinite(metaId) || metaId <= 0) return null
  return {kind: 'tag', tagId: Number(item.id), metaId, item: item as Tag}
}

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value))

/** Renders the detail card invisibly at its final width and returns its natural height. */
const measureDetail = async (state: Omit<DetailState, 'measuring'>): Promise<number> => {
  detail.value = {...state, measuring: true}
  await nextTick()
  return detailRoot.value?.offsetHeight ?? 0
}

/**
 * Lifts the target card next to the menu and unfolds its details under the preview when there is
 * room; otherwise (list rows, small windows) returns null and the menu stays at the cursor.
 */
const tryStageCard = async (token: number, menuRect: StageRect): Promise<StageLayout | null> => {
  if (!hasCardTarget.value) return null
  const el = document.querySelector('.item.item--context-target') as HTMLElement | null
  const wrapper = el?.querySelector('.item_wrapper') as HTMLElement | null
  if (!el || !wrapper || el.classList.contains('item-view-5')) return null

  const box = el.getBoundingClientRect()
  const vw = window.innerWidth
  const vh = window.innerHeight
  if (box.bottom <= 0 || box.top >= vh || box.right <= 0 || box.left >= vw) return null

  const origin = {left: box.left, top: box.top, width: box.width, height: box.height}
  // The details replace everything under the preview, so they start at its bottom edge.
  const previewBox = el.querySelector('.item_preview')?.getBoundingClientRect()
  const bodyOffset = previewBox && previewBox.height > 0
    ? Math.min(Math.max(previewBox.bottom - box.top, 0), box.height)
    : box.height
  const input = {
    card: origin,
    menu: menuRect,
    viewport: {width: vw, height: vh},
    pad: VIEWPORT_PAD,
    // Tall pictures (portrait categories) would push the details off screen at full scale.
    previewHeight: bodyOffset,
    maxPreviewHeight: CARD_PREVIEW_MAX_HEIGHT,
    // Same size on stage whatever the grid card size is.
    fitToTarget: true,
  }
  let layout = computeContextMenuStageLayout(input)
  if (!layout) return null

  const media = menuDetailMedia()
  const item = contextMenu.targetItemId == null ? null : findTargetItem(contextMenu.targetItemId)
  const source: ContextMenuDetailSource | null = media
    ? {kind: 'media', item: media}
    : item ? cardDetailSource(item) : null
  if (source) {
    const scale = layout.scale
    const coverHeight = (box.height - bodyOffset) * scale
    const state = {
      mode: 'card' as const,
      source,
      width: layout.card.width,
      surface: opaqueCardBackground(window.getComputedStyle(wrapper).backgroundColor),
      left: 0,
      top: 0,
      minHeight: coverHeight,
      maxHeight: null,
      originX: 0,
      originY: 0,
    }
    const bodyHeight = await measureDetail(state)
    if (token !== stageToken) return null
    layout = computeContextMenuStageLayout({
      ...input,
      stageHeight: bodyOffset * scale + Math.max(bodyHeight, coverHeight),
    }) ?? layout
    const bodyTop = layout.card.top + bodyOffset * scale
    detail.value = {
      ...state,
      left: layout.card.left,
      top: bodyTop,
      // Room down to the window edge, not just the measured height: tag counts arrive later.
      maxHeight: Math.max(coverHeight, vh - VIEWPORT_PAD - bodyTop),
      measuring: false,
    }
  } else {
    detail.value = null
  }

  stage.open(el, origin, layout, selectionStack(el), detail.value ? box.height - bodyOffset : 0)
  fitStageShadow()
  return layout
}

/**
 * Targets with no grid card to lift (tag chips, tabs, search results, widgets, folder rows): the
 * item's card grows out of the clicked element next to the menu.
 */
const tryStageStandalone = async (token: number, menuRect: StageRect): Promise<StageLayout | null> => {
  const anchor = contextMenu.anchorRect
  const media = menuDetailMedia()
  const source: ContextMenuDetailSource | null = tagDetailSourceFromMenu(contextMenu.tagMeta, contextMenu.targetNestedTagId)
    ?? (media ? {kind: 'media', item: media} : null)
  if (!anchor || !source) return null

  const vw = window.innerWidth
  const vh = window.innerHeight
  const imageAspectRatio = source.kind === 'tag' ? appStore.getMetaById(source.metaId)?.imageAspectRatio : 16 / 9
  // The card takes one band beside the menu whole: as wide as it likes, or as the roomier band allows.
  const bands = contextMenuStageBands(menuRect, {width: vw, height: vh}, VIEWPORT_PAD)
  const width = Math.min(tagChipDetailWidth(imageAspectRatio), Math.max(bands.left, bands.right))
  if (width < TAG_CHIP_DETAIL_MIN_WIDTH) return null

  // Measure with the chips and fields in place, not just the name: usually they are cached from the
  // hover preview; otherwise wait a moment (the card re-fits if they arrive later).
  const loading = source.kind === 'tag'
    ? Promise.all([loadTagForHover(source.metaId, source.tagId), loadPinnedChildMetaForHover(source.metaId)])
    : source.item.tags?.length || !(Number(source.item.mediaTypeId) > 0)
      ? Promise.resolve()
      : loadMediaForHover(Number(source.item.mediaTypeId), source.item.id)
  await Promise.race([loading, new Promise((resolve) => setTimeout(resolve, TAG_LOAD_WAIT_MS))])
  if (token !== stageToken) return null

  const state = {
    mode: 'chip' as const,
    source,
    width,
    surface: null,
    left: 0,
    top: 0,
    minHeight: 0,
    maxHeight: null,
    originX: 0,
    originY: 0,
  }
  const height = await measureDetail(state)
  if (token !== stageToken) return null

  const centerX = anchor.left + anchor.width / 2
  const centerY = anchor.top + anchor.height / 2
  const cardHeight = Math.min(height, vh - VIEWPORT_PAD * 2)
  const layout = computeContextMenuStageLayout({
    card: {left: centerX - width / 2, top: centerY - cardHeight / 2, width, height: cardHeight},
    menu: menuRect,
    viewport: {width: vw, height: vh},
    pad: VIEWPORT_PAD,
    targetCardWidth: width,
    maxScale: 1,
    stageHeight: height,
  })
  if (!layout) {
    detail.value = null
    return null
  }

  detail.value = {
    ...state,
    left: layout.card.left,
    top: layout.card.top,
    // The tag may still be loading; let the card grow down to the window edge when it arrives.
    maxHeight: vh - VIEWPORT_PAD - layout.card.top,
    // Grow out of the click itself: wide rows (search results, folder lists) are centred far from it.
    originX: clamp(contextMenu.x, anchor.left, anchor.left + anchor.width) - layout.card.left,
    originY: clamp(contextMenu.y, anchor.top, anchor.top + anchor.height) - layout.card.top,
    measuring: false,
  }
  stage.openBackdrop()
  return layout
}

/**
 * A chip's tag card can grow after it is shown (its data arrives late). Lift it so it stays whole on
 * screen; it only scrolls inside when it is taller than the window.
 */
const refitChipDetail = () => {
  const state = detail.value
  const card = detailRoot.value?.firstElementChild as HTMLElement | null
  if (!state || state.mode !== 'chip' || state.measuring || !card) return
  const vh = window.innerHeight
  const height = Math.min(card.scrollHeight, vh - VIEWPORT_PAD * 2)
  const top = Math.min(state.top, vh - VIEWPORT_PAD - height)
  if (Math.abs(top - state.top) < 1) return
  // Keep the grow origin on the chip: it is relative to the card, which just moved.
  detail.value = {
    ...state,
    top,
    maxHeight: vh - VIEWPORT_PAD - top,
    originY: state.originY + state.top - top,
    glide: true,
  }
}

/** The shadow under a lifted card reaches down to the bottom of the details unfolded under it. */
const fitStageShadow = () => {
  const state = detail.value
  const root = detailRoot.value
  if (!state || state.mode !== 'card' || state.measuring || !root) return
  stage.fitShadow(state.top + root.offsetHeight)
}

let detailObserver: ResizeObserver | null = null
watch(detailRoot, (el) => {
  detailObserver?.disconnect()
  detailObserver = null
  const card = el?.firstElementChild
  if (!card || typeof ResizeObserver === 'undefined') return
  detailObserver = new ResizeObserver(() => {
    refitChipDetail()
    fitStageShadow()
  })
  // Observe the content too: the card itself is capped by max-height and stops growing.
  detailObserver.observe(card)
  for (const child of Array.from(card.children)) detailObserver.observe(child)
})

/**
 * Lifts the target's card beside the menu, which is already open at the cursor and stays there: the
 * stage only ever adds the card, so the menu is usable from the first frame.
 */
const stageBesideMenu = async (menuRect: StageRect) => {
  if (!cardPreviewEnabled.value) return
  const token = ++stageToken
  // The opener marks the target card in the same tick it opens the menu; let that render first.
  await nextTick()
  await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()))
  if (token !== stageToken || !contextMenu.show) return
  // A grid card is lifted when there is one; otherwise the item's card grows out of the click.
  let layout = hasCardTarget.value ? await tryStageCard(token, menuRect) : null
  if (!layout && token === stageToken) layout = await tryStageStandalone(token, menuRect)
  if (token !== stageToken || !contextMenu.show) return
  if (!layout) {
    leaveStage()
    return
  }
  stagedSide.value = layout.cardSide
}

/** In select mode the menu acts on the whole selection: show the other selected cards behind. */
const selectionStack = (el: HTMLElement): StageSelection | null => {
  if (!itemsStore.isSelect || itemsStore.selection.length < 2) return null
  const targetId = Number(contextMenu.targetItemId)
  const others = inspectorSelectionPileIds(
    itemsStore.selection, itemsStore.selected_last, SELECTION_PILE_BEHIND_LIMIT + 1, itemsStore.selectionTrail,
  ).reverse().filter(id => id !== targetId).slice(0, SELECTION_PILE_BEHIND_LIMIT).map(id => {
    const card = document.querySelector<HTMLElement>(`.item[data-item-id="${id}"]`)
    const picture = card?.querySelector<HTMLImageElement>('.item_preview img.thumb, .item_preview img.main-img')
    return picture?.currentSrc || picture?.src || selectionThumbSrc(id)
      || (card && card !== el && card.querySelector('.item_wrapper') ? card : null)
  })
  return {others, count: itemsStore.selection.length, seed: selectionPileSeed(itemsStore.selection)}
}

const leaveStage = () => {
  // Drops a stage still being laid out too.
  stageToken++
  stage.close()
  stagedSide.value = null
  detail.value = null
}

/** Opens the menu at the cursor at once, then lifts the target card beside it. */
const placeMenu = async () => {
  isPositioned.value = false
  leaveStage()

  // Measure at a safe origin so fixed shrink-to-fit is not crushed against the edge.
  adjustedPos.value = {x: MENU_VIEWPORT_PAD, y: MENU_VIEWPORT_PAD}
  await nextTick()

  const el = menuRoot.value
  if (!el) {
    isPositioned.value = true
    return
  }

  const size = {width: el.offsetWidth, height: el.offsetHeight}
  const pos = placeContextMenu(
    {x: menu.value.x || 0, y: menu.value.y || 0},
    size,
    {width: window.innerWidth, height: window.innerHeight},
  )
  adjustedPos.value = {x: pos.left, y: pos.top}
  isPositioned.value = true
  if (cardPreviewEnabled.value) void stageBesideMenu({...pos, ...size})
}

const onPointerDownOutside = (event: PointerEvent) => {
  if (!contextMenu.show || xs.value) return
  const target = event.target
  // Nested submenus are separate body Teleports (.app-context-menu--nested),
  // so they are not inside menuRoot — treat any context-menu panel as inside.
  if (target instanceof Element && target.closest('.app-context-menu, .context-menu-detail')) return
  if (target instanceof Node && menuRoot.value?.contains(target)) return
  contextMenu.show = false
}

const onKeyDown = (event: KeyboardEvent) => {
  if (event.key === 'Escape' && contextMenu.show) {
    contextMenu.show = false
  }
}

/** A click in another app (or outside the window) never reaches the page; the window losing focus is the only signal. */
const onWindowBlur = () => {
  if (contextMenu.show) contextMenu.show = false
}

const onResize = () => {
  // The lifted card is laid out for one window size; close rather than reshuffle it mid-resize.
  if (contextMenu.show && stagedSide.value) {
    contextMenu.show = false
  }
}

watch(
  () => contextMenu.show,
  async (show) => {
    if (!show) {
      isPositioned.value = false
      contextMenu.targetItemId = null
      contextMenu.targetNestedTagId = null
      contextMenu.anchorRect = null
      contextMenu.detailMedia = null
      leaveStage()
    }
    // Opening is handled by the watcher below: it sees `show` too, and laying out twice at once
    // would restart the stage animations.
  },
)

watch(
  () => [
    contextMenu.x,
    contextMenu.y,
    contextMenu.show,
    contextMenu.targetItemId,
    contextMenu.targetNestedTagId,
    cardPreviewEnabled.value,
  ] as const,
  async ([, , show]) => {
    if (!show) return
    // Each (re)open restarts the grace period before an item can be activated.
    activationGuard.opened()
    if (xs.value) return
    await placeMenu()
  },
)

if (typeof window !== 'undefined') {
  window.addEventListener('pointerdown', onPointerDownOutside, true)
  window.addEventListener('keydown', onKeyDown)
  window.addEventListener('resize', onResize)
  window.addEventListener('blur', onWindowBlur)
}

onBeforeUnmount(() => {
  if (typeof window === 'undefined') return
  window.removeEventListener('pointerdown', onPointerDownOutside, true)
  window.removeEventListener('keydown', onKeyDown)
  window.removeEventListener('resize', onResize)
  window.removeEventListener('blur', onWindowBlur)
  detailObserver?.disconnect()
  stage.finish()
})
</script>

<style>
.v-list-item:hover {
  background-color: rgb(var(--v-theme-primary), 10%) !important;
  color: rgb(var(--v-theme-primary)) !important;
}

.app-context-menu {
  position: fixed;
  width: max-content;
  min-width: 180px;
  max-width: min(320px, calc(100vw - 16px));
  pointer-events: auto;
}

/* Staged mode: the target card is lifted and enlarged next to the menu over a blurred (not dimmed) page. */
.context-menu-stage-backdrop {
  position: fixed;
  inset: 0;
  z-index: 29980;
  background: transparent;
  backdrop-filter: blur(6px) saturate(0.9);
  opacity: 0;
  transition: opacity 0.22s ease;
}

.context-menu-stage-backdrop.is-open {
  opacity: 1;
}

.context-menu-stage-card {
  position: fixed;
  z-index: 29990;
  pointer-events: none;
  transform-origin: 0 0;
  transition: transform 0.28s cubic-bezier(0.2, 0.8, 0.2, 1), opacity 0.2s ease;
}

/*
 * A card whose file is missing has a grayed-out thumb in the grid; on stage show its real colors,
 * and gray it again on the way home so it lands matching the grid card.
 */
.context-menu-stage-card .no-file :is(.thumb, img, .v-img__img, canvas) {
  filter: none !important;
  animation: none !important;
  transition: filter 0.28s ease !important;
}

.context-menu-stage-card.is-closing .no-file :is(.thumb, img, .v-img__img, canvas) {
  filter: saturate(0.45) opacity(75%) !important;
}

/*
 * On the way home drop below everything: a dialog the menu action just opened must not have the card
 * (or the fading dim) fly over it. The backdrop comes first in the DOM, so the card stays above it.
 */
.context-menu-stage-card.is-closing,
.context-menu-stage-backdrop:not(.is-open) {
  z-index: 0;
}

/*
 * The stage casts its shadow from its own layer (below), not from the card.
 * Favorite pink glow (`.item.favorite > .item_wrapper` / image-only `.item_preview`)
 * is more specific than a plain `.item .item_wrapper` rule, so clear those too.
 */
.context-menu-stage-card > .item .item_wrapper,
.context-menu-stage-card > .item.favorite .item_wrapper,
.context-menu-stage-card > .item.favorite .item_preview {
  box-shadow: none !important;
  transition: box-shadow 0.28s ease;
}

/*
 * One shadow for the lifted card and the details under it. It lives in the card's scaled space, so
 * the bottom corners are divided by the scale to match the details' real 17px. It grows with the
 * details' unfold (same delay and curve) and shrinks back on the way home.
 */
.context-menu-stage-shadow {
  position: absolute;
  top: 0;
  left: 0;
  width: 100%;
  border-radius: 17px 17px calc(17px / var(--stage-scale, 1)) calc(17px / var(--stage-scale, 1));
  box-shadow: 0 18px 48px rgba(0, 0, 0, 0.45), 0 0 0 1px rgba(255, 255, 255, 0.06);
  pointer-events: none;
  transition: height 0.34s cubic-bezier(0.2, 0.8, 0.2, 1) 0.2s, opacity 0.2s ease;
}

.context-menu-stage-card.is-closing > .context-menu-stage-shadow {
  opacity: 0;
  transition: height 0.28s cubic-bezier(0.2, 0.8, 0.2, 1), opacity 0.2s ease;
}

.context-menu-detail {
  position: fixed;
  z-index: 29995;
  display: flex;
  flex-direction: column;
}

.context-menu-detail > * {
  flex: 1 1 auto;
}

.context-menu-detail--measuring {
  visibility: hidden;
  left: 0 !important;
  top: 0 !important;
  pointer-events: none;
}

/* Card details unfold downward from the preview once the card has landed. */
.context-menu-detail--card:not(.context-menu-detail--measuring) {
  animation: ctx-detail-unfold 0.34s cubic-bezier(0.2, 0.8, 0.2, 1) 0.2s both;
}

/* A chip's tag card grows out of the chip (and glides up if its content arrives late). */
.context-menu-detail--chip:not(.context-menu-detail--measuring) {
  transform-origin: var(--ctx-detail-origin, 50% 50%);
  animation: ctx-detail-grow 0.3s cubic-bezier(0.2, 0.8, 0.2, 1) both;
}

/* Not on the base rule: the card would slide in from the top-left measuring spot. */
.context-menu-detail--glide {
  transition: top 0.25s cubic-bezier(0.2, 0.8, 0.2, 1);
}

.context-menu-detail-leave-active {
  transition: opacity 0.14s ease;
}

.context-menu-detail-leave-to {
  opacity: 0;
}

@keyframes ctx-detail-unfold {
  /* Sides and bottom reach past the box so the shadow is not cut; the top edge meets the preview. */
  from {
    clip-path: inset(0 -60px 100% -60px);
  }
  to {
    clip-path: inset(0 -60px -60px -60px);
  }
}

@keyframes ctx-detail-grow {
  from {
    opacity: 0;
    transform: scale(0.35);
  }
}

/*
 * A clean picture on stage: file badges and buttons of the preview are hidden, the detail card under
 * it carries duration, resolution and the rest. Rating and favorite stay where the settings put
 * them on grid cards — on the preview, or in the description (then the detail card shows them).
 */
.context-menu-stage-card:not(.is-closing) .item_preview > :is(.bookmark, .custom1-img-button, .custom2-img-button),
.context-menu-stage-card:not(.is-closing) .item_preview :is(.duration, .resolution, .image-resolution),
.context-menu-stage-card:not(.is-closing) .item-menu-btn,
.context-menu-stage-card:not(.is-closing) .bookmark {
  display: none !important;
}

/* On the way home they fade back in, so the copy already looks like the grid card when it lands. */
.context-menu-stage-card.is-closing .item_preview > :is(.bookmark, .custom1-img-button, .custom2-img-button),
.context-menu-stage-card.is-closing .item_preview :is(.duration, .resolution, .image-resolution),
.context-menu-stage-card.is-closing .item-menu-btn,
.context-menu-stage-card.is-closing .bookmark {
  animation: ctx-stage-badge-in 0.24s ease both;
}

@keyframes ctx-stage-badge-in {
  from {
    opacity: 0;
  }
}

/*
 * The details unfold right under the preview, so its bottom corners stay square on stage. Where the
 * preview fills the whole card (image cards, the image-only view) the card itself rounds and clips
 * them in the grid, so it is squared too; they come back on the way home. A card with a body under
 * the preview keeps its own rounded corners: the body shows until the details have unfolded, and
 * square corners there peeked out past the rounded detail card at the end of the animation.
 */
.context-menu-stage-card:not(.is-closing) > .context-menu-stage-top:not(.context-menu-stage-top--body),
.context-menu-stage-card:not(.is-closing) > .context-menu-stage-top:not(.context-menu-stage-top--body) .item_wrapper,
.context-menu-stage-card:not(.is-closing) > .context-menu-stage-top:not(.context-menu-stage-top--body) .item_wrapper > :is(.v-card__overlay, .v-card__underlay),
.context-menu-stage-card:not(.is-closing) .context-menu-stage-top .item_preview,
.context-menu-stage-card:not(.is-closing) .context-menu-stage-top .item_preview :is(
  .image-preview-wrap, .image-preview-container, .v-responsive, .v-img, .thumb, img, canvas,
  .video-preview-host, .video-preview-container
) {
  border-bottom-left-radius: 0 !important;
  border-bottom-right-radius: 0 !important;
}

/* The lifted card on top of the selection stack. */
.context-menu-stage-card > .context-menu-stage-top {
  position: relative;
  z-index: 1;
  clip-path: inset(-200px);
}

/*
 * The part of the copy under the preview has square bottom corners and ends where the rounded detail
 * card ends, so its corners showed past the rounded ones. Cut it off once the details have unfolded
 * (their 0.2s delay + 0.34s unfold); on the way home the whole card is back at once.
 */
.context-menu-stage-card.is-open:not(.is-closing) > .context-menu-stage-top {
  clip-path: inset(-200px -200px var(--stage-body-cut, 0px) -200px);
  transition: clip-path 0s linear 0.54s;
}

/* The Windows title bar stays above the dimmed page, so its window buttons can be seen and used. */
body.context-menu-stage-open .system-bar-custom.v-system-bar {
  /* Above the lifted card (29990) and its details (29995), under the menu itself (30000). */
  z-index: 29999 !important;
}

/* Other selected cards fanned out behind it: pictures only, so titles do not peek out below. */
.context-menu-stage-stack {
  position: absolute;
  top: 0;
  left: 0;
  width: 100%;
  height: var(--stage-stack-height, 100%);
  box-sizing: border-box;
  overflow: hidden;
  border-radius: 17px;
  background: rgb(var(--v-theme-surface));
  border: 3px solid rgb(var(--v-theme-surface));
  transform-origin: 50% 100%;
  transition: transform 0.36s cubic-bezier(0.2, 0.8, 0.2, 1) 0.06s, filter 0.36s ease;
  filter: brightness(0.9);
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.35);
}

.context-menu-stage-stack > .item {
  pointer-events: none;
  height: 100%;
}

.context-menu-stage-stack .description,
.context-menu-stage-stack .item-playback-progress {
  display: none !important;
}

/* Grid pictures square their bottom edge for the title band; a stacked picture is a whole card.
   The 3px rim sits outside the picture, so the inner radius follows the rim. */
.context-menu-stage-stack .item_wrapper,
.context-menu-stage-stack .item_preview,
.context-menu-stage-stack .item_preview :is(
  .image-preview-wrap, .image-preview-container, .v-responsive, .v-img, .thumb, img, canvas,
  .video-preview-host, .video-preview-container
) {
  border-radius: 14px !important;
}

.context-menu-stage-stack--blank {
  background: rgb(var(--v-theme-surface));
}

.context-menu-stage-card.is-open .context-menu-stage-stack {
  transform: rotate(var(--pile-rotate, -4deg)) translate(var(--pile-x, -3%), var(--pile-y, -2%));
  filter: brightness(var(--pile-brightness, 0.9));
}

.context-menu-stage-card.is-closing .context-menu-stage-stack {
  transform: none;
  /* Fold back within the card's own return, not after it has landed. */
  transition-duration: 0.24s;
  transition-delay: 0s;
}

/* How many cards the menu acts on, on the lifted card's corner. */
.context-menu-stage-count {
  position: absolute;
  top: calc(10px / var(--stage-scale, 1));
  left: calc(10px / var(--stage-scale, 1));
  z-index: 2;
  display: inline-flex;
  align-items: center;
  gap: calc(4px / var(--stage-scale, 1));
  padding: calc(4px / var(--stage-scale, 1)) calc(10px / var(--stage-scale, 1));
  border-radius: 999px;
  background: rgb(var(--v-theme-primary));
  color: rgb(var(--v-theme-on-primary));
  font-size: calc(13px / var(--stage-scale, 1));
  font-weight: 600;
  line-height: 1.2;
  box-shadow: 0 2px 8px rgba(0, 0, 0, 0.35);
  pointer-events: none;
}

.context-menu-stage-card.is-closing .context-menu-stage-count {
  opacity: 0;
  transition: opacity 0.12s ease;
}

.context-menu-stage-card.is-closing > .item .item_wrapper,
.context-menu-stage-card.is-closing > .item.favorite .item_wrapper,
.context-menu-stage-card.is-closing > .item.favorite .item_preview {
  box-shadow: none !important;
}

/*
 * Inner parts of the card (preview containers, rating…) have `transition: all`, which also catches
 * the inherited visibility: they would stay visible for the length of their transition, so the card
 * left the grid only as the lifted copy landed. Hide it at once.
 */
.item[data-context-lifted],
.item[data-context-lifted] * {
  visibility: hidden;
  transition: none !important;
}

@media (prefers-reduced-motion: reduce) {
  .context-menu-stage-backdrop,
  .context-menu-stage-shadow,
  .context-menu-stage-card,
  .context-menu-stage-stack,
  .context-menu-detail {
    transition: none;
    animation: none;
  }
}
</style>
