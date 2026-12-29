import {computed, onBeforeUnmount, ref, toValue, watch, type MaybeRefOrGetter, type Ref} from 'vue'
import {useItemsStore} from '@/stores/items'
import {useFsBrowseSelection, type SelectedFsEntry} from '@/stores/fsBrowseSelection'
import {usePlayerStore} from '@/stores/player'
import {useContextMenu} from '@/stores/contextMenu'
import {useFoldersBrowserFocus, type FoldersBrowserFocus} from '@/composable/useFoldersBrowserFocus'
import {applyMixedMarqueeSelection} from '@/composable/mixedGridSelection'
import {getMainScrollEl} from '@/utils/mainScroll'
import {contentHeaderCover} from '@/composable/contentHeader'
import {isBlockingOverlayOpen} from '@/utils/keyboardTarget'
import {
  canStartCardMarquee,
  cardMarqueeAutoScrollDelta,
  cardMarqueeClientBox,
  cardMarqueeHits,
  cardMarqueeMovedEnough,
  cardMarqueeRectsIntersect,
  clientPointToContent,
  collectFolderMarqueeTiles,
  collectMainMediaGridCards,
  fillMissingVirtualGridMarqueeRects,
  contentRectToClient,
  elementContentRect,
  mixedMarqueeKey,
  nextCardMarqueeTouchOrder,
  normalizeCardMarqueeRect,
  resolveMarqueeRoot,
  type CardMarqueePoint,
  type CardMarqueeRect,
} from '@/utils/cardMarquee'

type MarqueeSession = {
  pointerId: number
  toggle: boolean
  startClient: CardMarqueePoint
  currentClient: CardMarqueePoint
  startContent: CardMarqueePoint
  baseline: number[]
  baselineFs: SelectedFsEntry[]
  wasSelect: boolean
  selectedLast: number | null
  selectionAnchor: number | null
  selectionTrail: number[]
  folderFocus: FoldersBrowserFocus
  rectCache: Map<number, CardMarqueeRect>
  folderRectCache: Map<string, CardMarqueeRect>
  touchOrder: number[]
  folderTouchOrder: string[]
  dragging: boolean
}

/**
 * Drag a rectangle from empty space in the main window to select cards, tags or folder tiles.
 * Starts only with a mouse or pen. Cards keep click, file drag-out and tag-chip drag.
 * In select mode a short click on that empty space clears the selection and leaves the mode on.
 * Cmd/Ctrl inverts the cards the rectangle touches against the selection at drag start.
 */
export function useCardMarqueeSelection(options: {
  root: Ref<unknown>
  enabled: MaybeRefOrGetter<boolean>
  surface?: MaybeRefOrGetter<'items' | 'folders'>
}) {
  const itemsStore = useItemsStore()
  const fsSelection = useFsBrowseSelection()
  const playerStore = usePlayerStore()
  const contextMenuStore = useContextMenu()
  const foldersFocus = useFoldersBrowserFocus()

  function foldersSurface() {
    return toValue(options.surface) === 'folders'
  }

  const active = ref(false)
  const clientRect = ref<CardMarqueeRect | null>(null)
  const boxStyle = computed(() => clientRect.value ? cardMarqueeClientBox(clientRect.value) : null)

  let session: MarqueeSession | null = null
  let scrollFrame = 0
  let listeningRoot: HTMLElement | null = null

  function scrollEl(): HTMLElement | null {
    const el = getMainScrollEl()
    return el instanceof HTMLElement ? el : null
  }

  function cardsRoot(): HTMLElement | null {
    return resolveMarqueeRoot(options.root.value) ?? scrollEl()
  }

  function canBegin(event: PointerEvent, surface: HTMLElement): boolean {
    if (!toValue(options.enabled)) return false
    if (event.button !== 0) return false
    if (event.pointerType && event.pointerType !== 'mouse' && event.pointerType !== 'pen') return false
    if (playerStore.active || contextMenuStore.show || isBlockingOverlayOpen()) return false
    return canStartCardMarquee(event.target, surface)
  }

  function snapshotCards(root: HTMLElement, scroller: HTMLElement, cache: Map<number, CardMarqueeRect>) {
    const mounted = new Set<number>()
    for (const card of collectMainMediaGridCards(root)) {
      const id = Number(card.dataset.itemId)
      mounted.add(id)
      cache.set(id, elementContentRect(card, scroller))
    }
    for (const id of cache.keys()) {
      if (!mounted.has(id)) cache.delete(id)
    }
    fillMissingVirtualGridMarqueeRects(
      root,
      scroller,
      itemsStore.itemsOnPage.map(item => item.id),
      cache,
    )
  }

  function snapshotFolderTiles(root: HTMLElement, scroller: HTMLElement, cache: Map<string, CardMarqueeRect>) {
    const mounted = new Set<string>()
    for (const tile of collectFolderMarqueeTiles(root)) {
      mounted.add(tile.key)
      cache.set(tile.key, elementContentRect(tile.el, scroller))
    }
    for (const key of cache.keys()) {
      if (!mounted.has(key)) cache.delete(key)
    }
    fillMissingVirtualGridMarqueeRects(
      root,
      scroller,
      fsSelection.gridEntries.map(mixedMarqueeKey),
      cache,
    )
  }

  function marqueeFromSession(scroller: HTMLElement, current: MarqueeSession) {
    return normalizeCardMarqueeRect(
      current.startContent.x,
      current.startContent.y,
      clientPointToContent(current.currentClient.x, current.currentClient.y, scroller).x,
      clientPointToContent(current.currentClient.x, current.currentClient.y, scroller).y,
    )
  }

  function currentHits(root: HTMLElement, scroller: HTMLElement, current: MarqueeSession): number[] {
    snapshotCards(root, scroller, current.rectCache)
    const marquee = marqueeFromSession(scroller, current)
    const cards = [...current.rectCache.entries()].map(([id, rect]) => ({id, rect}))
    return cardMarqueeHits(marquee, cards, itemsStore.itemsOnPage.map(item => item.id))
  }

  function currentFolderHits(root: HTMLElement, scroller: HTMLElement, current: MarqueeSession) {
    snapshotFolderTiles(root, scroller, current.folderRectCache)
    const marquee = marqueeFromSession(scroller, current)
    return fsSelection.gridEntries.filter((entry) => {
      const rect = current.folderRectCache.get(mixedMarqueeKey(entry))
      return Boolean(rect && cardMarqueeRectsIntersect(marquee, rect))
    })
  }

  function paint(root: HTMLElement, scroller: HTMLElement, current: MarqueeSession) {
    const end = clientPointToContent(current.currentClient.x, current.currentClient.y, scroller)
    const content = normalizeCardMarqueeRect(
      current.startContent.x,
      current.startContent.y,
      end.x,
      end.y,
    )
    clientRect.value = contentRectToClient(content, scroller)
    const pointer = clientPointToContent(current.currentClient.x, current.currentClient.y, scroller)
    if (foldersSurface()) {
      const hits = currentFolderHits(root, scroller, current)
      current.folderTouchOrder = nextCardMarqueeTouchOrder(
        current.folderTouchOrder,
        hits.map(mixedMarqueeKey),
        pointer,
        key => current.folderRectCache.get(key),
      )
      const byKey = new Map(hits.map(entry => [mixedMarqueeKey(entry), entry]))
      applyMixedMarqueeSelection(
        hits,
        current.baseline,
        current.baselineFs,
        current.toggle,
        current.folderTouchOrder.map(key => byKey.get(key)).filter((entry): entry is NonNullable<typeof entry> => Boolean(entry)),
      )
      return
    }
    const hits = currentHits(root, scroller, current)
    current.touchOrder = nextCardMarqueeTouchOrder(
      current.touchOrder,
      hits,
      pointer,
      id => current.rectCache.get(id),
    )
    itemsStore.applyMarqueeSelection(hits, current.baseline, current.toggle, current.touchOrder)
  }

  function restore(current: MarqueeSession) {
    itemsStore.selectionRevision++
    itemsStore.selection = [...current.baseline]
    itemsStore.isSelect = current.wasSelect
    itemsStore.selected_last = current.selectedLast
    itemsStore.selectionAnchor = current.selectionAnchor
    itemsStore.selectionTrail = [...current.selectionTrail]
    if (foldersSurface()) {
      fsSelection.setSelectedEntries([...current.baselineFs])
      foldersFocus.setFocus(current.folderFocus)
    }
  }

  function stopAutoScroll() {
    if (scrollFrame) cancelAnimationFrame(scrollFrame)
    scrollFrame = 0
  }

  function tickAutoScroll() {
    scrollFrame = 0
    if (!session?.dragging) return
    const scroller = scrollEl()
    const root = cardsRoot()
    if (!scroller || !root) return
    const box = scroller.getBoundingClientRect()
    const delta = cardMarqueeAutoScrollDelta(
      session.currentClient.y,
      box.top + contentHeaderCover.value,
      box.bottom,
    )
    if (delta) {
      scroller.scrollTop += delta
      paint(root, scroller, session)
    }
    scrollFrame = requestAnimationFrame(tickAutoScroll)
  }

  function suppressNextClick() {
    const stop = (event: MouseEvent) => {
      event.preventDefault()
      event.stopPropagation()
      window.removeEventListener('click', stop, true)
    }
    window.addEventListener('click', stop, true)
    window.setTimeout(() => window.removeEventListener('click', stop, true), 0)
  }

  function detachWindow() {
    window.removeEventListener('pointermove', onPointerMove, true)
    window.removeEventListener('pointerup', onPointerUp, true)
    window.removeEventListener('pointercancel', onPointerCancel, true)
    window.removeEventListener('keydown', onKeyDown, true)
    window.removeEventListener('keyup', onKeyUp, true)
    window.removeEventListener('scroll', onScroll, true)
    window.removeEventListener('dragstart', onDragStart, true)
  }

  function finish(commit: boolean) {
    const current = session
    session = null
    active.value = false
    clientRect.value = null
    stopAutoScroll()
    detachWindow()
    document.body.classList.remove('is-card-marquee')
    if (!current) return
    if (!commit) {
      if (current.dragging) restore(current)
    } else if (current.dragging) {
      suppressNextClick()
    } else if (current.wasSelect) {
      // A short click on empty space clears the set and leaves select mode on.
      itemsStore.clearSelectionKeepMode()
      if (foldersSurface()) fsSelection.clearSelection()
    }
    const surface = scrollEl()
    if (surface?.hasPointerCapture?.(current.pointerId)) surface.releasePointerCapture(current.pointerId)
  }

  function readToggle(event: {ctrlKey: boolean, metaKey: boolean}) {
    return event.ctrlKey || event.metaKey
  }

  function repaint() {
    const root = cardsRoot()
    const scroller = scrollEl()
    if (session && root && scroller) paint(root, scroller, session)
  }

  function onPointerMove(event: PointerEvent) {
    if (!session || event.pointerId !== session.pointerId) return
    session.currentClient = {x: event.clientX, y: event.clientY}
    session.toggle = readToggle(event)
    if (!session.dragging) {
      if (!cardMarqueeMovedEnough(session.startClient, session.currentClient)) return
      session.dragging = true
      active.value = true
      document.body.classList.add('is-card-marquee')
      scrollEl()?.setPointerCapture?.(session.pointerId)
      scrollFrame = requestAnimationFrame(tickAutoScroll)
    }
    event.preventDefault()
    const root = cardsRoot()
    const scroller = scrollEl()
    if (root && scroller) paint(root, scroller, session)
  }

  function onPointerUp(event: PointerEvent) {
    if (!session || event.pointerId !== session.pointerId) return
    session.currentClient = {x: event.clientX, y: event.clientY}
    session.toggle = readToggle(event)
    if (session.dragging) {
      const root = cardsRoot()
      const scroller = scrollEl()
      if (root && scroller) paint(root, scroller, session)
    }
    finish(true)
  }

  function onPointerCancel(event: PointerEvent) {
    if (!session || event.pointerId !== session.pointerId) return
    finish(false)
  }

  function onScroll() {
    if (!session?.dragging) return
    const root = cardsRoot()
    const scroller = scrollEl()
    if (root && scroller) paint(root, scroller, session)
  }

  function onDragStart(event: DragEvent) {
    if (!session) return
    event.preventDefault()
    event.stopPropagation()
  }

  function onKeyDown(event: KeyboardEvent) {
    if (!session) return
    if (event.key === 'Escape') {
      event.preventDefault()
      finish(false)
      return
    }
    if (!session.dragging) return
    // Cmd/Ctrl can join or leave the drag; other shortcuts wait until the button is released.
    if (event.key === 'Meta' || event.key === 'Control') {
      session.toggle = true
      repaint()
      return
    }
    if (event.key === 'Shift' || event.key === 'Alt') return
    event.preventDefault()
    event.stopPropagation()
  }

  function onKeyUp(event: KeyboardEvent) {
    if (!session?.dragging) return
    if (event.key !== 'Meta' && event.key !== 'Control') return
    session.toggle = readToggle(event)
    repaint()
  }

  function onPointerDown(event: PointerEvent) {
    const scroller = scrollEl()
    if (!scroller || session || !canBegin(event, scroller)) return
    session = {
      pointerId: event.pointerId,
      toggle: event.ctrlKey || event.metaKey,
      startClient: {x: event.clientX, y: event.clientY},
      currentClient: {x: event.clientX, y: event.clientY},
      startContent: clientPointToContent(event.clientX, event.clientY, scroller),
      baseline: [...itemsStore.selection],
      baselineFs: [...fsSelection.selectedEntries],
      wasSelect: itemsStore.isSelect,
      selectedLast: itemsStore.selected_last,
      selectionAnchor: itemsStore.selectionAnchor,
      selectionTrail: [...itemsStore.selectionTrail],
      folderFocus: foldersFocus.focused.value,
      rectCache: new Map(),
      folderRectCache: new Map(),
      touchOrder: [],
      folderTouchOrder: [],
      dragging: false,
    }
    window.addEventListener('pointermove', onPointerMove, true)
    window.addEventListener('pointerup', onPointerUp, true)
    window.addEventListener('pointercancel', onPointerCancel, true)
    window.addEventListener('keydown', onKeyDown, true)
    window.addEventListener('keyup', onKeyUp, true)
    window.addEventListener('scroll', onScroll, true)
    window.addEventListener('dragstart', onDragStart, true)
  }

  function bindRoot(root: HTMLElement | null) {
    if (listeningRoot === root) return
    listeningRoot?.removeEventListener('pointerdown', onPointerDown, true)
    listeningRoot = root
    listeningRoot?.addEventListener('pointerdown', onPointerDown, true)
  }

  watch(
    () => [options.root.value, toValue(options.enabled)] as const,
    () => bindRoot(toValue(options.enabled) ? scrollEl() : null),
    {immediate: true},
  )

  watch(
    () => toValue(options.enabled),
    (enabled) => {
      if (!enabled && session) finish(false)
    },
  )

  onBeforeUnmount(() => {
    finish(false)
    bindRoot(null)
  })

  return {active, boxStyle}
}
