import {replacePageSelection} from '@/utils/itemsSelectionRange'

export type CardMarqueeRect = {
  left: number
  top: number
  right: number
  bottom: number
}

export type CardMarqueePoint = {
  x: number
  y: number
}

export const CARD_MARQUEE_THRESHOLD_PX = 5
export const CARD_MARQUEE_EDGE_PX = 48
export const CARD_MARQUEE_MAX_SCROLL_PX = 28

const MARQUEE_BLOCK_SELECTOR = [
  '.item',
  '.retained-item',
  '.folder-browse-tile',
  '.folder-browse-tile-wrapper',
  '.folder-pending-tile',
  '.folder-pending-tile-wrapper',
  '.folders-virtual-grid__cell',
  '.folder-missing-row',
  'button',
  'a',
  'input',
  'textarea',
  'select',
  '[contenteditable="true"]',
  '[role="button"]',
  '[role="menuitem"]',
  '[role="slider"]',
  // Clickable chips are plain spans; a drag started on one would swallow its click.
  '.v-chip',
  '.v-overlay',
  '.v-menu',
  '.v-slider',
  '.items-pagination',
  '.preview-playback-timeline',
  '.item-rating-native',
  '.scroll-top-after-items',
].join(',')

export function normalizeCardMarqueeRect(
  x1: number,
  y1: number,
  x2: number,
  y2: number,
): CardMarqueeRect {
  return {
    left: Math.min(x1, x2),
    top: Math.min(y1, y2),
    right: Math.max(x1, x2),
    bottom: Math.max(y1, y2),
  }
}

export function cardMarqueeRectsIntersect(a: CardMarqueeRect, b: CardMarqueeRect): boolean {
  return a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

export function cardMarqueeMovedEnough(
  start: CardMarqueePoint,
  current: CardMarqueePoint,
  threshold = CARD_MARQUEE_THRESHOLD_PX,
): boolean {
  return Math.hypot(current.x - start.x, current.y - start.y) >= threshold
}

/** Cards that touch the marquee, kept in the displayed page order. */
export function cardMarqueeHits(
  marquee: CardMarqueeRect,
  cards: Array<{id: number, rect: CardMarqueeRect}>,
  order: number[],
): number[] {
  const hit = new Set<number>()
  for (const card of cards) {
    if (cardMarqueeRectsIntersect(marquee, card.rect)) hit.add(card.id)
  }
  return order.filter(id => hit.has(id))
}

/** Distance from a point to a rectangle; 0 when the point is inside. */
export function cardMarqueePointerDistance(point: CardMarqueePoint, rect: CardMarqueeRect): number {
  const dx = point.x < rect.left ? rect.left - point.x : point.x > rect.right ? point.x - rect.right : 0
  const dy = point.y < rect.top ? rect.top - point.y : point.y > rect.bottom ? point.y - rect.bottom : 0
  return Math.hypot(dx, dy)
}

/**
 * Hits in the order the rectangle reached them.
 * Cards that stay keep their place; newly covered cards are appended with the one nearest the pointer last.
 */
export function nextCardMarqueeTouchOrder<T>(
  previous: readonly T[],
  currentHits: readonly T[],
  pointer: CardMarqueePoint,
  rectOf: (hit: T) => CardMarqueeRect | undefined,
): T[] {
  const current = new Set(currentHits)
  const kept = previous.filter(hit => current.has(hit))
  const keptSet = new Set(kept)
  const added = currentHits.filter(hit => !keptSet.has(hit))
  added.sort((left, right) => {
    const leftRect = rectOf(left)
    const rightRect = rectOf(right)
    const leftDist = leftRect ? cardMarqueePointerDistance(pointer, leftRect) : Number.POSITIVE_INFINITY
    const rightDist = rightRect ? cardMarqueePointerDistance(pointer, rightRect) : Number.POSITIVE_INFINITY
    return rightDist - leftDist
  })
  return [...kept, ...added]
}

/** Invert hit ids against the selection captured when the drag started. */
export function toggleMarqueeHits<T>(baseline: T[], hits: T[]): T[] {
  const hit = new Set(hits)
  const selected = new Set(baseline)
  return [
    ...baseline.filter(item => !hit.has(item)),
    ...hits.filter(item => !selected.has(item)),
  ]
}

export function applyCardMarqueeSelection(options: {
  baseline: number[]
  page: Array<{id: number}>
  hits: number[]
  toggle: boolean
  /** Drop the whole previous set, including items that are not on this page. */
  replaceAll?: boolean
}): number[] {
  const {baseline, page, hits, toggle, replaceAll} = options
  if (toggle) return toggleMarqueeHits(baseline, hits)
  if (replaceAll) return [...new Set(hits)]
  return replacePageSelection(baseline, page, hits)
}

export function resolveMarqueeRoot(value: unknown): HTMLElement | null {
  if (value instanceof HTMLElement) return value
  const el = (value as {$el?: unknown} | null)?.$el
  return el instanceof HTMLElement ? el : null
}

export function canStartCardMarquee(target: EventTarget | null, surface: HTMLElement): boolean {
  if (!(target instanceof Element) || !surface.contains(target)) return false
  return !target.closest(MARQUEE_BLOCK_SELECTOR)
}

export function clientPointToContent(
  clientX: number,
  clientY: number,
  scrollEl: HTMLElement,
): CardMarqueePoint {
  const box = scrollEl.getBoundingClientRect()
  return {
    x: clientX - box.left + scrollEl.scrollLeft,
    y: clientY - box.top + scrollEl.scrollTop,
  }
}

export function elementContentRect(el: HTMLElement, scrollEl: HTMLElement): CardMarqueeRect {
  const rect = el.getBoundingClientRect()
  const box = scrollEl.getBoundingClientRect()
  return {
    left: rect.left - box.left + scrollEl.scrollLeft,
    top: rect.top - box.top + scrollEl.scrollTop,
    right: rect.right - box.left + scrollEl.scrollLeft,
    bottom: rect.bottom - box.top + scrollEl.scrollTop,
  }
}

export function contentRectToClient(
  rect: CardMarqueeRect,
  scrollEl: HTMLElement,
): CardMarqueeRect {
  const box = scrollEl.getBoundingClientRect()
  return {
    left: rect.left - scrollEl.scrollLeft + box.left,
    top: rect.top - scrollEl.scrollTop + box.top,
    right: rect.right - scrollEl.scrollLeft + box.left,
    bottom: rect.bottom - scrollEl.scrollTop + box.top,
  }
}

export function cardMarqueeClientBox(rect: CardMarqueeRect): {
  left: string
  top: string
  width: string
  height: string
} {
  return {
    left: `${rect.left}px`,
    top: `${rect.top}px`,
    width: `${Math.max(0, rect.right - rect.left)}px`,
    height: `${Math.max(0, rect.bottom - rect.top)}px`,
  }
}

/** Positive delta scrolls down; speed grows as the pointer nears the edge. */
export function cardMarqueeAutoScrollDelta(
  clientY: number,
  viewportTop: number,
  viewportBottom: number,
  edge = CARD_MARQUEE_EDGE_PX,
  maxSpeed = CARD_MARQUEE_MAX_SCROLL_PX,
): number {
  if (clientY < viewportTop + edge) {
    const depth = Math.min(edge, viewportTop + edge - clientY)
    return -Math.ceil((depth / edge) * maxSpeed)
  }
  if (clientY > viewportBottom - edge) {
    const depth = Math.min(edge, clientY - (viewportBottom - edge))
    return Math.ceil((depth / edge) * maxSpeed)
  }
  return 0
}

export function collectMainMediaGridCards(root: HTMLElement): HTMLElement[] {
  const seen = new Set<number>()
  const cards: HTMLElement[] = []
  for (const el of root.querySelectorAll<HTMLElement>('.items-page-grid [data-item-id]')) {
    const id = Number(el.dataset.itemId)
    if (!Number.isFinite(id) || seen.has(id)) continue
    seen.add(id)
    cards.push(el)
  }
  return cards
}

function cssPx(value: string): number {
  const parsed = parseFloat(value)
  return Number.isFinite(parsed) ? parsed : 0
}

function cssGap(style: CSSStyleDeclaration, property: 'columnGap' | 'rowGap', cssVar: string): number {
  const direct = cssPx(style[property])
  if (direct > 0) return direct
  return cssPx(style.getPropertyValue(cssVar))
}

export function mixedMarqueeKey(entry: {kind: string, id?: number, path?: string}): string {
  if (entry.kind === 'media') return `media:${entry.id}`
  if (entry.kind === 'folder') return `folder:${entry.path}`
  return `file:${entry.path}`
}

export function collectFolderMarqueeTiles(root: HTMLElement): Array<{key: string, el: HTMLElement}> {
  const seen = new Set<string>()
  const tiles: Array<{key: string, el: HTMLElement}> = []
  const nodes = root.querySelectorAll<HTMLElement>(
    '.items-page-grid [data-item-id], .items-page-grid [data-folder-path], .items-page-grid [data-pending-path]',
  )
  for (const el of nodes) {
    const key = el.dataset.folderPath
      ? `folder:${el.dataset.folderPath}`
      : el.dataset.pendingPath
        ? `file:${el.dataset.pendingPath}`
        : Number.isFinite(Number(el.dataset.itemId))
          ? `media:${el.dataset.itemId}`
          : ''
    if (!key || seen.has(key)) continue
    seen.add(key)
    tiles.push({key, el})
  }
  return tiles
}

/**
 * Virtual rows keep layout slots for cards that are not mounted.
 * Fill those slots from the grid metrics so a marquee can hit them.
 */
export function fillMissingVirtualGridMarqueeRects<K>(
  root: HTMLElement,
  scroller: HTMLElement,
  pageKeys: K[],
  cache: Map<K, CardMarqueeRect>,
) {
  const grid = root.querySelector<HTMLElement>('.items-virtual-grid[data-column-count]')
  if (!grid || !pageKeys.length) return
  // Tag chips keep their own width, so an unmounted chip cannot be placed from the column count.
  if (grid.classList.contains('chips-grid') || grid.querySelector('.chips-grid')) return
  if (pageKeys.every(key => cache.has(key))) return

  const cols = Number(grid.dataset.columnCount)
  const stride = Number(grid.dataset.rowHeight)
  if (!(cols > 0) || !(stride > 0)) return

  const windowStart = Math.max(0, Number(grid.dataset.windowStart) || 0)
  const gridRect = elementContentRect(grid, scroller)
  const style = getComputedStyle(grid)
  const gapX = cssGap(style, 'columnGap', '--grid-gap-x')
  const gapY = cssGap(style, 'rowGap', '--grid-gap-y')
  let cardWidth = cssPx(style.getPropertyValue('--card-width'))
  if (!(cardWidth > 0)) {
    const sample = pageKeys.map(key => cache.get(key)).find(Boolean)
    cardWidth = sample
      ? sample.right - sample.left
      : (gridRect.right - gridRect.left - gapX * Math.max(0, cols - 1)) / cols
  }
  if (!(cardWidth > 0)) return

  const cardHeight = Math.max(1, stride - gapY)
  pageKeys.forEach((key, index) => {
    if (cache.has(key)) return
    const abs = windowStart + index
    const col = abs % cols
    const row = Math.floor(abs / cols)
    const left = gridRect.left + col * (cardWidth + gapX)
    const top = gridRect.top + row * stride
    cache.set(key, {
      left,
      top,
      right: left + cardWidth,
      bottom: top + cardHeight,
    })
  })
}
