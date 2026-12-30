<template>
  <div
    ref="headerEl"
    class="dialog-header"
    @pointerdown="startDrag"
    @pointermove="moveDrag"
    @lostpointercapture="endDrag"
    :class="{
      'dialog-header--compact': isCompact,
      'dialog-header--scrolled': scrolled,
      'dialog-header--no-kbd': fitLevel >= 1,
      'dialog-header--traffic-lights': needsTrafficLightsInset,
      'dialog-header--win-caption': needsWinCaptionInset,
    }"
    :style="{'--dh-tone': `var(--v-theme-${tone})`}"
  >
    <div
      ref="contentEl"
      class="content"
      :style="iconInset != null ? {paddingLeft: `${iconInset}px`} : undefined"
    >
      <div class="headline">
        <span
          v-if="icon"
          ref="iconEl"
          class="headline__icon"
          aria-hidden="true"
        >
          <v-icon
            :size="isCompact ? 18 : 20"
            :icon="`mdi-${icon}`"
          />
        </span>

        <div
          v-if="subheader"
          class="headline__text"
        >
          <div
            :id="titleId"
            class="headline__title"
            :title="header"
          >
            <span
              v-if="dirty"
              class="headline__dirty"
              :title="t('editing.unsaved_changes')"
            />{{ header }}
          </div>
          <div class="headline__subheader text-medium-emphasis">
            <template
              v-for="(crumb, crumbIndex) in breadcrumbs"
              :key="crumbIndex"
            >
              <span class="headline__crumb">{{ crumb }}</span>
              <v-icon
                class="headline__crumb-sep"
                icon="mdi-chevron-right"
                size="14"
              />
            </template>
            <span
              class="headline__subheader-text"
              :class="{'headline__subheader-text--wrap': subheaderWrap}"
              :title="subheader"
            >{{ subheader }}</span>
            <v-btn
              v-if="subheaderCopyText"
              class="headline__copy"
              variant="text"
              icon
              size="x-small"
              :title="subheaderCopyTitle || t('common.copy_name')"
              @click.stop="copySubheader"
            >
              <v-icon
                icon="mdi-content-copy"
                size="small"
              />
            </v-btn>
          </div>
        </div>

        <span
          v-else
          :id="titleId"
          class="headline__title"
          :title="header"
        >
          <span
            v-if="dirty"
            class="headline__dirty"
            :title="t('editing.unsaved_changes')"
          />{{ header }}
        </span>
      </div>

      <div
        v-if="buttonsOrdered.length"
        class="actions"
      >
        <v-btn
          v-for="{btn, index, items} in actionEntries"
          :key="index"
          :color="btn.color"
          :variant="variantOf(btn)"
          :size="isCompact ? 'small' : undefined"
          :disabled="items ? items.every(item => item.disabled) : btn.disabled"
          :loading="items ? items.some(item => item.loading) : btn.loading"
          :title="items ? undefined : btn.text ? (btn.title || btn.text) : undefined"
          :aria-label="items ? (btn.text || btn.title) : (btn.title || btn.text)"
          :class="{
            'dialog-header__action--icon-only': !!btn.icon,
            'dialog-header__action--quiet': kindOf(btn) === 'quiet' && !!btn.icon,
            'dialog-header__action--collapsed': isCollapsed(btn),
            ...(items ? {} : groupClasses(index)),
          }"
          @click="items ? undefined : run(btn)"
        >
          <v-icon
            v-if="btn.icon"
            :icon="`mdi-${btn.icon}`"
            :size="isCompact ? 18 : undefined"
            start
          />
          <span
            v-if="btn.text"
            class="dialog-header__action-text"
          >{{ btn.text }}</span>
          <kbd
            v-if="btn.shortcut"
            class="dialog-header__kbd"
          >{{ formatShortcut(btn.shortcut) }}</kbd>
          <v-tooltip
            v-if="!items && !btn.text && (btn.title || isCollapsed(btn))"
            activator="parent"
            location="bottom"
          >{{ btn.title }}</v-tooltip>
          <template v-if="items">
            <v-icon
              class="dialog-header__menu-arrow"
              icon="mdi-menu-down"
              :size="isCompact ? 18 : 20"
            />
            <v-menu
              activator="parent"
              location="bottom end"
              offset="4"
            >
              <v-list
                class="dialog-header__menu"
                density="compact"
                rounded="lg"
              >
                <v-list-item
                  v-for="(item, itemIndex) in items"
                  :key="itemIndex"
                  :prepend-icon="item.icon ? `mdi-${item.icon}` : undefined"
                  :title="item.title || item.text"
                  :disabled="item.disabled || item.loading"
                  @click="run(item)"
                />
              </v-list>
            </v-menu>
          </template>
        </v-btn>
      </div>

      <v-btn
        v-if="closable"
        class="dialog-header__close"
        icon
        variant="text"
        :size="isCompact ? 'small' : undefined"
        :disabled="closeDisabled"
        :aria-label="closeLabel || t('common.close')"
        :title="closeTitle"
        @click="emit('close')"
      >
        <v-icon
          icon="mdi-close"
          :size="isCompact ? 18 : undefined"
        />
      </v-btn>
    </div>

    <v-progress-linear
      v-if="loading"
      class="dialog-header__progress"
      indeterminate
      absolute
      location="bottom"
      height="2"
      :color="tone"
    />
  </div>
</template>

<script setup lang="ts">
import {computed, getCurrentInstance, nextTick, onBeforeUnmount, onMounted, ref, useId, watch} from 'vue'
import type { ComponentInternalInstance, PropType } from 'vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import sortBy from 'lodash/sortBy'
import {
  dialogHeaderNeedsTrafficLightsInset,
  dialogHeaderNeedsWinCaptionInset,
  useWindowChromeInsets,
} from '@/composable/useWindowChromeInsets'
import {useDialogHotkeys} from '@/composable/useDialogHotkeys'
import {copyToClipboard} from '@/utils/copyToClipboard'
import {isMacOS} from '@/utils/playerWheel'
import type {DialogHeaderButton, DialogHeaderButtonKind, DialogHeaderTone} from './dialogHeaderTypes'

const emit = defineEmits(['close'])

const props = defineProps({
  icon: String,
  header: {
    type: String,
    required: true,
  },
  subheader: String,
  subheaderCopyText: String,
  subheaderCopyTitle: String,
  /** Show the whole subheader on several lines instead of cutting it (sentences, not paths). */
  subheaderWrap: Boolean,
  buttons: {
    type: Array as PropType<DialogHeaderButton[]>,
    default: () => [],
  },
  closable: Boolean,
  closeDisabled: Boolean,
  /** Esc acts like the close button in persistent dialogs too. Turn off where closing by accident costs work. */
  escCloses: {
    type: Boolean,
    default: true,
  },
  /** Ctrl/⌘+S for dialogs whose save button is not in the header. */
  saveAction: Function as PropType<() => unknown>,
  closeLabel: String,
  compact: Boolean,
  /** Accent for background tint and icon tile: error for destructive dialogs, warning for risky ones. */
  tone: {
    type: String as PropType<DialogHeaderTone>,
    default: 'primary',
  },
  /** Path shown before the subheader: ['Video'] → "Video › file.mp4". */
  breadcrumbs: {
    type: Array as PropType<string[]>,
    default: () => [],
  },
  /** Unsaved changes marker next to the title. */
  dirty: Boolean,
  /** Thin indeterminate progress line along the bottom edge. */
  loading: Boolean,
})

const {t} = useI18n()
const {xs} = useDisplay()
const {trafficLightsVisible, winCaptionVisible} = useWindowChromeInsets()
const needsTrafficLightsInset = ref(false)
const needsWinCaptionInset = ref(false)
const isCompact = computed(() => props.compact && xs.value)

const buttonsOrdered = computed(() =>
  sortBy(props.buttons, 'order'),
)

/*
 * Auto hierarchy when several buttons share the header: only one stays filled
 * (the last non-destructive one, usually Save), destructive ones go quiet,
 * everything else becomes tonal. An explicit `kind` always wins.
 */
const mainButton = computed(() => {
  const candidates = buttonsOrdered.value.filter(b => !b.kind && b.color !== 'error')
  return candidates.filter(b => !b.outlined).at(-1) ?? candidates.at(-1)
})

const groupClasses = (index: number) => {
  const list = buttonsOrdered.value
  const group = list[index].group
  if (!group) return {}
  const joinedPrev = list[index - 1]?.group === group
  const joinedNext = list[index + 1]?.group === group
  return {
    'dialog-header__action--joined-prev': joinedPrev,
    'dialog-header__action--joined-next': joinedNext,
  }
}

const kindOf = (btn: DialogHeaderButton): DialogHeaderButtonKind => {
  if (btn.kind) return btn.kind
  if (props.buttons.length < 2) return btn.outlined ? 'tonal' : 'primary'
  if (btn.color === 'error') return 'quiet'
  return btn === mainButton.value ? 'primary' : 'tonal'
}

const variantOf = (btn: DialogHeaderButton) => {
  const kind = kindOf(btn)
  if (kind === 'quiet') return 'text'
  if (kind === 'tonal') return 'tonal'
  return 'flat'
}

/* Shadow only once content has scrolled under the header. */
const headerEl = ref<HTMLElement | null>(null)
const scrolled = ref(false)
const scrolledEls = new Set<Element>()
let scrollRoot: HTMLElement | null = null

function onContentScroll(event: Event) {
  const target = event.target
  if (!(target instanceof Element) || headerEl.value?.contains(target)) return
  if (target.scrollTop > 2) scrolledEls.add(target)
  else scrolledEls.delete(target)
  scrolled.value = scrolledEls.size > 0
}

/* Left inset of the icon tile = its top inset, so the tile sits in an even frame. */
const contentEl = ref<HTMLElement | null>(null)
const iconEl = ref<HTMLElement | null>(null)
const iconInset = ref<number | null>(null)
let insetObserver: ResizeObserver | null = null

function updateIconInset() {
  const box = contentEl.value
  const tile = iconEl.value
  if (!box || !tile || !tile.offsetHeight) {
    iconInset.value = null
    return
  }
  const inset = Math.round(tile.getBoundingClientRect().top - box.getBoundingClientRect().top)
  if (inset > 0 && inset !== iconInset.value) iconInset.value = inset
}

onMounted(() => {
  scrollRoot = headerEl.value?.parentElement ?? null
  scrollRoot?.addEventListener('scroll', onContentScroll, {capture: true, passive: true})

  if (contentEl.value) {
    insetObserver = new ResizeObserver(updateIconInset)
    insetObserver.observe(contentEl.value)
    updateIconInset()
  }
})

/*
 * Keep every action visible: when the row overflows, step down —
 * 1) hide hotkey badges, 2) fold button groups into dropdown menus,
 * 3) secondary buttons icon-only, 4) all buttons icon-only.
 * Labels stay in title / aria-label.
 */
const MAX_FIT_LEVEL = 4
const fitLevel = ref(0)
let fitObserver: ResizeObserver | null = null
let fitWidth = -1
let fitting = false

const isCollapsed = (btn: DialogHeaderButton) => {
  if (!btn.icon) return false
  if (fitLevel.value >= MAX_FIT_LEVEL) return true
  return fitLevel.value >= 3 && kindOf(btn) !== 'primary'
}

/* On phones the actions wrap instead of overflowing, so groups are always folded there. */
const groupsFolded = computed(() => xs.value || fitLevel.value >= 2)

interface ActionEntry {
  btn: DialogHeaderButton
  /** Position in buttonsOrdered. */
  index: number
  /** Set when the entry is a whole group shown as one button with a menu. */
  items?: DialogHeaderButton[]
}

const actionEntries = computed(() => {
  const list = buttonsOrdered.value
  const entries: ActionEntry[] = []
  for (let index = 0; index < list.length; index++) {
    const btn = list[index]
    let end = index + 1
    if (groupsFolded.value && btn.group) {
      while (list[end]?.group === btn.group) end++
    }
    if (end - index > 1) entries.push({btn, index, items: list.slice(index, end)})
    else entries.push({btn, index})
    index = end - 1
  }
  return entries
})

const overflows = () => {
  const box = contentEl.value
  return !!box && box.scrollWidth > box.clientWidth + 1
}

async function fitActions() {
  if (fitting) return
  fitting = true
  try {
    fitLevel.value = 0
    await nextTick()
    while (overflows() && fitLevel.value < MAX_FIT_LEVEL) {
      fitLevel.value++
      await nextTick()
    }
  } finally {
    fitting = false
  }
}

function onHeaderResize() {
  const width = headerEl.value?.clientWidth ?? 0
  if (width === fitWidth) return
  fitWidth = width
  void fitActions()
}

watch(() => props.buttons.map(b => `${b.text}|${b.icon}|${b.kind}|${b.shortcut}|${b.group}`).join(), () => {
  void fitActions()
})

onMounted(() => {
  if (!headerEl.value) return
  fitObserver = new ResizeObserver(onHeaderResize)
  fitObserver.observe(headerEl.value)
})

onBeforeUnmount(() => {
  fitObserver?.disconnect()
  fitObserver = null
  insetObserver?.disconnect()
  insetObserver = null
  scrollRoot?.removeEventListener('scroll', onContentScroll, {capture: true})
  scrollRoot = null
  scrolledEls.clear()
})

/* Vuetify closes only non-persistent dialogs on Esc; the header does it for the persistent ones. */
function findDialog(): ComponentInternalInstance | null {
  let parent = getCurrentInstance()?.parent ?? null
  while (parent && (parent.type as {name?: string}).name !== 'VDialog') parent = parent.parent
  return parent
}
const dialog = findDialog()
const isPersistent = computed(() => Boolean(dialog?.props.persistent))

const closeTitle = computed(() => {
  const label = props.closeLabel || t('common.close')
  const escWorks = dialog && !props.closeDisabled && (props.escCloses || !isPersistent.value)
  return escWorks ? `${label} (Esc)` : label
})

/* Screen readers announce the dialog by its title unless the dialog names itself. */
const titleId = useId()
onMounted(() => {
  const root = headerEl.value?.closest('[role="dialog"]')
  if (!root || root.hasAttribute('aria-label') || root.hasAttribute('aria-labelledby')) return
  root.setAttribute('aria-labelledby', titleId)
})

useDialogHotkeys({
  element: () => headerEl.value,
  canEscape: () => isPersistent.value && props.escCloses && props.closable && !props.closeDisabled,
  onEscape: () => emit('close'),
  save: () => {
    if (props.saveAction) return () => { void props.saveAction?.() }
    const button = props.buttons.find(btn => btn.shortcut === 'mod+s')
    if (!button) return undefined
    return () => { if (!button.disabled && !button.loading) run(button) }
  },
})

const isMac = isMacOS()
const formatShortcut = (shortcut: string) => shortcut
  .split('+')
  .map(part => {
    const key = part.trim().toLowerCase()
    if (key === 'mod') return isMac ? '⌘' : 'Ctrl+'
    if (key === 'shift') return isMac ? '⇧' : 'Shift+'
    if (key === 'alt') return isMac ? '⌥' : 'Alt+'
    return key.length === 1 ? key.toUpperCase() : key
  })
  .join('')

const run = (btn: DialogHeaderButton) => {
  btn.function ? btn.function() : btn.action?.()
}

const copySubheader = () => {
  if (!props.subheaderCopyText) return
  void copyToClipboard(props.subheaderCopyText, {
    successText: t('common.copied'),
  })
}

const INTERACTIVE_SELECTOR = 'button, a, input, textarea, select, [contenteditable], [role="button"], .v-btn, .v-selection-control'

let content: HTMLElement | null = null
let overlay: HTMLElement | null = null
let observer: ResizeObserver | null = null
let chromeInsetObserver: ResizeObserver | null = null
let originalTranslate = ''
let offsetX = 0
let offsetY = 0
let drag: {pointerId: number; x: number; y: number; offsetX: number; offsetY: number} | null = null

function updateChromeInsets() {
  const header = headerEl.value
  if (!header?.getClientRects().length) {
    needsTrafficLightsInset.value = false
    needsWinCaptionInset.value = false
    return
  }
  const rect = header.getBoundingClientRect()
  needsTrafficLightsInset.value = dialogHeaderNeedsTrafficLightsInset({
    trafficLightsVisible: trafficLightsVisible.value,
    headerTop: rect.top,
    headerLeft: rect.left,
  })
  needsWinCaptionInset.value = dialogHeaderNeedsWinCaptionInset({
    winCaptionVisible: winCaptionVisible.value,
    headerTop: rect.top,
    headerRight: rect.right,
    windowWidth: window.innerWidth,
  })
}

function positionDialog(x: number, y: number) {
  if (!content || !overlay || !content.getClientRects().length) return

  const rect = content.getBoundingClientRect()
  const bounds = overlay.getBoundingClientRect()
  const minX = Math.max(0, bounds.left) - (rect.left - offsetX)
  const minY = Math.max(0, bounds.top) - (rect.top - offsetY)
  const maxX = Math.min(window.innerWidth, bounds.right) - (rect.right - offsetX)
  const maxY = Math.min(window.innerHeight, bounds.bottom) - (rect.bottom - offsetY)

  offsetX = Math.max(minX, Math.min(x, maxX))
  offsetY = Math.max(minY, Math.min(y, maxY))
  content.style.translate = `${offsetX}px ${offsetY}px`
  updateChromeInsets()
}

function constrainPosition() {
  positionDialog(offsetX, offsetY)
}

function resetPosition() {
  observer?.disconnect()
  observer = null
  window.removeEventListener('resize', constrainPosition)
  if (content) content.style.translate = originalTranslate
  content = null
  overlay = null
  offsetX = 0
  offsetY = 0
  drag = null
  updateChromeInsets()
}

function startDrag(event: PointerEvent) {
  if (event.button !== 0 || drag || !(event.target instanceof Element)) return
  if (event.target.closest(INTERACTIVE_SELECTOR)) return

  const header = event.currentTarget as HTMLElement
  const dialogContent = header.closest<HTMLElement>('.v-overlay__content')
  const dialogOverlay = dialogContent?.parentElement
  if (!dialogContent || !dialogOverlay?.matches('.v-overlay:not(.v-dialog--fullscreen)')) return

  if (content !== dialogContent) {
    resetPosition()
    content = dialogContent
    overlay = dialogOverlay
    originalTranslate = content.style.translate
    observer = new ResizeObserver(constrainPosition)
    observer.observe(content)
    observer.observe(overlay)
    window.addEventListener('resize', constrainPosition)
  }

  constrainPosition()
  drag = {pointerId: event.pointerId, x: event.clientX, y: event.clientY, offsetX, offsetY}
  header.setPointerCapture(event.pointerId)
  event.preventDefault()
}

function moveDrag(event: PointerEvent) {
  if (drag?.pointerId !== event.pointerId) return
  positionDialog(drag.offsetX + event.clientX - drag.x, drag.offsetY + event.clientY - drag.y)
}

function endDrag(event: PointerEvent) {
  if (drag?.pointerId === event.pointerId) drag = null
}

watch([trafficLightsVisible, winCaptionVisible], () => {
  updateChromeInsets()
})

onMounted(() => {
  void nextTick(() => {
    updateChromeInsets()
    if (!headerEl.value) return
    chromeInsetObserver = new ResizeObserver(() => updateChromeInsets())
    chromeInsetObserver.observe(headerEl.value)
    window.addEventListener('resize', updateChromeInsets)
  })
})

onBeforeUnmount(() => {
  chromeInsetObserver?.disconnect()
  chromeInsetObserver = null
  window.removeEventListener('resize', updateChromeInsets)
  resetPosition()
})
</script>

<style scoped lang="scss">
.dialog-header {
  -webkit-app-region: no-drag;
  cursor: grab;
  touch-action: none;
  z-index: 1;
  --dh-tone: var(--v-theme-primary);
  position: relative;
  background: linear-gradient(
    110deg,
    rgba(var(--dh-tone), 0.1),
    rgba(var(--dh-tone), 0.025)
  );
  box-shadow: 0 0 0 transparent;
  border-bottom: 1px solid transparent;
  transition: box-shadow .2s ease, border-color .2s ease;
  user-select: none;

  &--scrolled {
    box-shadow: 0 2px 10px #0000002b;
    border-bottom-color: rgba(var(--v-border-color), var(--v-border-opacity));
  }

  &:active {
    cursor: grabbing;
  }

  .content {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 16px 12px 12px;
    min-width: 0;
  }

  .headline {
    display: flex;
    align-items: center;
    gap: 16px;
    /* Shrinks first so action buttons keep a single row */
    flex: 1 1 0;
    min-width: 12rem;
    overflow: hidden;

    &__icon {
      flex-shrink: 0;
      display: grid;
      place-items: center;
      width: 36px;
      height: 36px;
      border-radius: 11px;
      color: rgb(var(--dh-tone));
      background: rgba(var(--dh-tone), 0.14);
      box-shadow: inset 0 0 0 1px rgba(var(--dh-tone), 0.18);
    }

    &__text {
      display: flex;
      flex-direction: column;
      justify-content: center;
      gap: 1px;
      min-width: 0;
      flex: 1 1 auto;
      overflow: hidden;
    }

    /* Copy button must not make the subheader line taller than its text. */
    &__copy {
      flex-shrink: 0;
      width: 20px;
      height: 20px;
      margin-block: -3px;
    }

    &__title {
      font-size: 1rem;
      font-weight: 600;
      letter-spacing: 0.01em;
      line-height: 1.35;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    &__subheader {
      display: flex;
      align-items: center;
      gap: 2px;
      min-width: 0;
      max-width: 100%;
      font-size: 0.75rem;
      line-height: 1.3;
    }

    &__dirty {
      display: inline-block;
      width: 8px;
      height: 8px;
      margin-inline-end: 8px;
      border-radius: 50%;
      vertical-align: middle;
      background: rgb(var(--v-theme-warning));
    }

    &__crumb {
      flex-shrink: 0;
      max-width: 40%;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    &__crumb-sep {
      flex-shrink: 0;
      opacity: 0.6;
    }

    &__subheader-text {
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;

      &--wrap {
        white-space: normal;
      }
    }
  }

  .actions {
    display: flex;
    align-items: center;
    flex: 0 0 auto;
    flex-wrap: nowrap;
    gap: 8px;
    min-width: 0;

    .v-btn {
      border-radius: 10px;
    }

    /* Segmented group: square the inner corners and pull neighbours together. */
    .v-btn.dialog-header__action--joined-next {
      border-start-end-radius: 3px;
      border-end-end-radius: 3px;
    }

    .v-btn.dialog-header__action--joined-prev {
      border-start-start-radius: 3px;
      border-end-start-radius: 3px;
      margin-inline-start: -6px;
    }
  }

  &__kbd {
    margin-inline-start: 8px;
    padding: 0 4px;
    border: 1px solid currentColor;
    border-radius: 4px;
    font-family: inherit;
    font-size: 0.65rem;
    font-weight: 500;
    line-height: 1.4;
    letter-spacing: 0;
    opacity: 0.75;
  }

  &--no-kbd .dialog-header__kbd {
    display: none;
  }

  &__action--quiet,
  &__action--collapsed {
    min-width: 40px;
    padding-inline: 10px;

    :deep(.v-btn__content) {
      gap: 0;
    }

    :deep(.v-icon) {
      margin-inline: 0 !important;
    }

    .dialog-header__action-text {
      display: none;
    }
  }

  &__menu-arrow {
    margin-inline: 2px -6px;
  }

  &__close {
    flex: 0 0 auto;
  }

  &--compact {
    .content {
      gap: 10px;
      padding: 10px 14px 10px 10px;
      min-height: 52px;
    }

    .headline {
      gap: 14px;

      &__icon {
        width: 32px;
        height: 32px;
        border-radius: 10px;
      }

      &__title {
        font-size: 1.125rem;
        line-height: 1.3;
      }

      &__subheader {
        font-size: 0.75rem;
      }
    }

    .actions {
      gap: 6px;
      min-height: var(--edit-deck-control-h, 40px);
    }

    .actions .v-btn {
      min-height: var(--edit-deck-control-h, 40px);
      font-size: 0.8125rem;
    }

    .dialog-header__close {
      width: var(--edit-deck-control-h, 40px);
      height: var(--edit-deck-control-h, 40px);
    }
  }
}

:global(.v-dialog--fullscreen .dialog-header) {
  cursor: default;
  touch-action: auto;
}

/* Narrow phones: title + close on first row, actions wrap on the second. */
@media (prefers-reduced-motion: reduce) {
  .dialog-header {
    transition: none;
  }
}

@media (max-width: 600px) {
  .dialog-header .content {
    flex-wrap: wrap;
    row-gap: 8px;
    padding: 10px 12px 10px 8px;
    gap: 8px;
  }

  .dialog-header .headline {
    order: 1;
    flex: 1 1 0;
    min-width: 0;
  }

  .dialog-header__close {
    order: 2;
  }

  .dialog-header__kbd {
    display: none;
  }

  .dialog-header .actions {
    order: 3;
    flex: 1 1 100%;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 6px;
  }

  /* Prefer icon-only when an icon exists — keeps Delete / TPDB / TMDB / Save on one row. */
  .dialog-header .actions .dialog-header__action--icon-only {
    min-width: var(--edit-deck-control-h, 40px);
    padding-inline: 10px;

    :deep(.v-btn__content) {
      gap: 0;
    }

    :deep(.v-icon) {
      margin-inline: 0 !important;
    }

    .dialog-header__action-text {
      display: none;
    }
  }

  .dialog-header--compact .content {
    padding: 8px 12px 8px 8px;
    gap: 8px;
    min-height: 0;
  }
}

/* Clear frameless chrome when the header overlaps the top corners (fullscreen or dragged). */
.dialog-header--traffic-lights .content {
  padding-inline-start: calc(var(--mac-traffic-lights-width, 78px) + 12px);
}

.dialog-header--win-caption .content {
  padding-inline-end: 170px;
}
</style>
