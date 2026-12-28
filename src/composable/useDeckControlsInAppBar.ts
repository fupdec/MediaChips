import {computed, inject, nextTick, onMounted, onUnmounted, provide, ref, shallowRef, watch, type InjectionKey, type Ref} from 'vue'
import {trackAppBarPanel} from '@/composable/appBarPanels'
import {contentHeaderCover} from '@/composable/contentHeader'
import {observeScrollEdge} from '@/utils/scrollEdge'

/** Place in the app bar where a scrolled-away control deck puts its buttons; null without a bar. */
export const appBarDeckHost = shallowRef<HTMLElement | null>(null)

/** Room from which the deck's buttons show their labels, like the other app bar buttons. */
export const APP_BAR_LABELS_MIN_ROOM = 1280

/** Width the app bar has for its buttons: the header (not the window) without the part kept for tabs. */
export const appBarButtonsRoom = shallowRef(0)

/** `togglePanel` of the deck on the open page, for toggles outside its slot. */
let currentTogglePanel: ((open: boolean) => boolean) | null = null

/** Next open state of a deck panel toggled by a hotkey or a command: the same as a click on its button. */
export function toggleDeckPanel(open: boolean): boolean {
  return currentTogglePanel ? currentTogglePanel(open) : !open
}

const controlsInAppBarKey: InjectionKey<Readonly<Ref<boolean>>> = Symbol('deckControlsInAppBar')

/**
 * Open state of a menu on a deck button. It closes when the buttons change hands (deck <-> app bar):
 * the new owner starts with nothing open. Outside a deck it is a plain ref.
 */
export function useDeckMenu(): Ref<boolean> {
  const open = ref(false)
  const inAppBar = inject(controlsInAppBarKey, null)
  // Sync: closed before the button moves or is replaced by the wide field.
  if (inAppBar) {
    watch(inAppBar, () => { open.value = false }, {flush: 'sync'})
    trackAppBarPanel(() => open.value && inAppBar.value)
  }
  return open
}

/** Deck blocks besides the header that are not panels: hidden while only the panels are shown. */
const FIXED_PART_SELECTOR = '.items-control-deck__fixed-part'

/**
 * Moves the deck's buttons into the app bar while the deck header is scrolled out of view.
 *
 * They leave when half of the header is covered and come back only once all of it is visible, so
 * the buttons are always reachable in one place and don't flicker around a single scroll position.
 *
 * Whoever holds the buttons owns their active state. Scrolling down hands it to the app bar, where
 * a panel left open in the deck does not count; scrolling back up hands it to the deck again.
 *
 * A panel opened from up there (filters, appearance) sticks under the app bar on its own: the
 * rest of the deck is hidden and the buttons stay in the bar until the page is back near the top.
 */
export function useDeckControlsInAppBar(options: {
  enabled: () => boolean
  panelOpen: () => boolean
  /** Closes the panels left open in the deck when another one is opened from the app bar. */
  closePanels?: () => void
  /** Element at the deck's own place in the page; it never sticks, unlike the panels. */
  sentinel: Ref<HTMLElement | null>
}) {
  const {sentinel} = options
  const deckHeader = ref<HTMLElement | null>(null)
  const deckAway = ref(false)
  /** The header and the other fixed blocks are all out of view: the panels may stick without them. */
  const fixedPartsAway = ref(false)
  /** The user opened (or asked to see) a panel while the buttons were in the app bar. */
  const panelsWanted = ref(false)
  /** Height of the blocks hidden in panels-only mode: kept as a margin so the page does not shift. */
  const hiddenHeight = ref(0)
  let headerHeight = 0
  let stops: Array<() => void> = []
  let sizeObserver: ResizeObserver | null = null
  let mounted = false

  const controlsInAppBar = computed(() => (
    options.enabled() && deckAway.value && appBarDeckHost.value !== null
  ))
  provide(controlsInAppBarKey, controlsInAppBar)
  /** Buttons in the app bar are full ones with labels. */
  const labelsInAppBar = computed(() => controlsInAppBar.value && appBarButtonsRoom.value >= APP_BAR_LABELS_MIN_ROOM)
  const panelsOnly = computed(() => (
    controlsInAppBar.value && fixedPartsAway.value && panelsWanted.value && options.panelOpen()
  ))

  trackAppBarPanel(() => controlsInAppBar.value && panelsWanted.value && options.panelOpen())

  function fixedParts(): HTMLElement[] {
    return [...deckHeader.value?.parentElement?.querySelectorAll<HTMLElement>(FIXED_PART_SELECTOR) ?? []]
  }

  /** False when nothing changed; the last real sizes are kept while the blocks are hidden. */
  function measure(): boolean {
    const height = deckHeader.value?.offsetHeight ?? 0
    if (height === 0) return false
    const total = fixedParts().reduce((sum, el) => sum + el.offsetHeight, height)
    if (height === headerHeight && total === hiddenHeight.value) return false
    headerHeight = height
    hiddenHeight.value = total
    return true
  }

  function stopEdges() {
    for (const stop of stops) stop()
    stops = []
  }

  function observeEdges() {
    stopEdges()
    const el = sentinel.value
    if (!el) return
    const cover = contentHeaderCover.value
    // The sentinel is above the deck header, so it goes that much further before the header is covered.
    stops = [
      observeScrollEdge(el, cover - headerHeight / 2, (above) => { if (above) deckAway.value = true }),
      observeScrollEdge(el, cover, (above) => { if (!above) deckAway.value = false }),
      observeScrollEdge(el, cover - hiddenHeight.value, (above) => { fixedPartsAway.value = above }),
    ]
  }

  function teardown() {
    stopEdges()
    sizeObserver?.disconnect()
    sizeObserver = null
  }

  function setup() {
    teardown()
    if (!mounted) return
    const header = deckHeader.value
    if (!options.enabled() || !header) {
      deckAway.value = false
      fixedPartsAway.value = false
      return
    }
    measure()
    observeEdges()
    if (typeof ResizeObserver === 'undefined') return
    sizeObserver = new ResizeObserver(() => { if (measure()) observeEdges() })
    for (const el of [header, ...fixedParts()]) sizeObserver.observe(el)
  }

  /** Whether the button of a panel looks active for the current owner of the buttons. */
  function panelActive(open: boolean): boolean {
    return open && (!controlsInAppBar.value || panelsWanted.value)
  }

  /**
   * Next open state of a panel after a click on its button. A panel left open in the deck is not
   * active in the app bar, so the first click there takes it over (or opens the clicked one alone).
   */
  function togglePanel(open: boolean): boolean {
    if (!controlsInAppBar.value || panelsWanted.value) return !open
    if (!open && options.panelOpen()) options.closePanels?.()
    panelsWanted.value = true
    return true
  }

  onMounted(() => {
    mounted = true
    currentTogglePanel = togglePanel
    void nextTick(setup)
  })
  onUnmounted(() => {
    mounted = false
    // The next page's deck may have mounted already.
    if (currentTogglePanel === togglePanel) currentTogglePanel = null
    teardown()
  })
  watch(options.enabled, () => {
    panelsWanted.value = false
    void nextTick(setup)
  })
  watch(contentHeaderCover, () => { if (sizeObserver || stops.length) observeEdges() })
  // Near the top the whole deck is in its own place again, whether or not a panel is open.
  watch(controlsInAppBar, (inAppBar) => { if (!inAppBar) panelsWanted.value = false })
  // Also covers the panels opened by a hotkey or the command palette.
  watch(options.panelOpen, (open) => { panelsWanted.value = open && controlsInAppBar.value })

  return {deckHeader, controlsInAppBar, labelsInAppBar, panelsOnly, hiddenHeight, panelActive, togglePanel}
}
