/**
 * Layout for the "staged" context menu: the target card is lifted, enlarged and shown beside the
 * menu so it is obvious which item the menu belongs to.
 *
 * The model, in order of priority:
 *  1. The menu is the thing the user acts on: it opens at the cursor exactly like the plain menu
 *     (right of / below it, flipped when it does not fit) and is shown at once. The card never moves
 *     it, so the actions stay a zero-distance move away and the menu does not jump when the card lands.
 *  2. The menu splits the window into two free bands, left and right of it. The card goes to the band
 *     where it can be shown biggest (up to the size it aims for). When both bands fit it at full size
 *     it keeps the side it already is on, so it flies the shortest way and keeps its place in the
 *     user's mental map of the grid.
 *  3. Inside its band the card sits right against the menu, a fixed gap away: the eye goes from the
 *     menu to its item in one short hop, and the card never covers the menu. The bands span the whole
 *     window, sidebar included.
 *  4. Vertically the card (plus the details unfolded under it) lines up with the menu's top and is
 *     lifted just enough to stay on screen.
 *  5. When the roomier band cannot show the card at a useful size, there is no stage (returns null)
 *     and the plain menu stays.
 */

export interface StageRect {
  left: number
  top: number
  width: number
  height: number
}

export interface StageSize {
  width: number
  height: number
}

export interface StagePoint {
  x: number
  y: number
}

/** Distance the plain menu keeps from the window edges. */
export const MENU_VIEWPORT_PAD = 8

/**
 * Where the plain context menu opens: right of and below the cursor, flipped to the other side of it
 * when it does not fit, and kept inside the window.
 */
export function placeContextMenu(
  cursor: StagePoint,
  menu: StageSize,
  viewport: StageSize,
  pad = MENU_VIEWPORT_PAD,
): {left: number, top: number} {
  const axis = (at: number, size: number, room: number) => {
    let start = at + size > room - pad ? at - size : at
    if (start < pad) start = pad
    if (start + size > room - pad) start = Math.max(pad, room - size - pad)
    return start
  }
  return {left: axis(cursor.x, menu.width, viewport.width), top: axis(cursor.y, menu.height, viewport.height)}
}

/** Widths of the free bands left and right of the menu, where a staged card can go. */
export function contextMenuStageBands(
  menu: StageRect,
  viewport: StageSize,
  pad = 16,
  gap = 16,
): {left: number, right: number} {
  return {
    left: Math.max(0, menu.left - gap - pad),
    right: Math.max(0, viewport.width - pad - (menu.left + menu.width + gap)),
  }
}

export interface StageLayoutInput {
  card: StageRect
  /** The menu as it is already placed (see placeContextMenu); the layout never moves it. */
  menu: StageRect
  viewport: StageSize
  /** Distance kept from the viewport edges. */
  pad?: number
  /** Distance between the card and the menu. */
  gap?: number
  /** Width the enlarged card aims for (it never grows past maxScale). */
  targetCardWidth?: number
  maxScale?: number
  /**
   * Height of the card's picture at scale 1 and the most it may be on stage: tall pictures stop
   * there so the details under them stay on screen.
   */
  previewHeight?: number
  maxPreviewHeight?: number
  /**
   * Lets the card shrink below its real size to reach the target width / picture height, so it looks
   * the same whatever the grid card size is. Off for wide targets (widgets, rows).
   */
  fitToTarget?: boolean
  /**
   * Full height of what ends up on stage at the final scale when it is taller than the scaled card
   * (the card plus the detail body under it). Only vertical placement uses it; anything taller than
   * the viewport is cut to it and scrolls.
   */
  stageHeight?: number
  /**
   * Share of its aimed size the card may lose to a narrow band before the stage is given up: a card
   * squeezed further no longer reads as "this item, bigger".
   */
  minFit?: number
}

export interface StageLayout {
  scale: number
  card: StageRect
  /** Side of the menu the card ends up on. */
  cardSide: 'left' | 'right'
  /** Height available on stage from `card.top` (the stageHeight capped to the viewport). */
  stageHeight: number
}

const clamp = (value: number, min: number, max: number): number =>
  Math.min(Math.max(value, min), Math.max(min, max))

export function computeContextMenuStageLayout(input: StageLayoutInput): StageLayout | null {
  const {card, menu, viewport} = input
  const pad = input.pad ?? 16
  const gap = input.gap ?? 16
  const targetCardWidth = input.targetCardWidth ?? 380
  const maxScale = input.maxScale ?? 2
  const minFit = input.minFit ?? 0.75

  if (!(card.width > 0) || !(card.height > 0) || !(menu.width > 0) || !(menu.height > 0)) return null

  const availHeight = viewport.height - pad * 2
  if (!(availHeight > 0)) return null

  // With fitToTarget the size aimed for does not depend on how big cards are in the grid: small
  // cards grow to it (up to maxScale), large ones shrink to it. Otherwise cards only ever grow.
  const floor = input.fitToTarget ? 0 : 1
  const previewCap = Number(input.previewHeight) > 0 && Number(input.maxPreviewHeight) > 0
    ? input.maxPreviewHeight! / input.previewHeight!
    : Infinity
  const desired = Math.max(floor, Math.min(maxScale, previewCap, targetCardWidth / card.width))

  // The biggest the card can be in each band: its aimed size, or less if the band is too narrow or
  // the window too low.
  const bands = contextMenuStageBands(menu, viewport, pad, gap)
  const fitIn = (band: number) => Math.min(desired, band / card.width, availHeight / card.height)
  const leftScale = fitIn(bands.left)
  const rightScale = fitIn(bands.right)

  // Equal (both reach the aimed size): stay on the side the card already is on. Otherwise the band
  // that shows it bigger; a tie there goes to the wider band.
  const EPS = 1e-6
  let cardSide: 'left' | 'right'
  if (Math.abs(leftScale - rightScale) < EPS) {
    const cardCenter = card.left + card.width / 2
    const menuCenter = menu.left + menu.width / 2
    cardSide = Math.abs(cardCenter - menuCenter) > EPS
      ? (cardCenter < menuCenter ? 'left' : 'right')
      : (bands.left >= bands.right ? 'left' : 'right')
  } else {
    cardSide = leftScale > rightScale ? 'left' : 'right'
  }
  const scale = cardSide === 'left' ? leftScale : rightScale
  // Squeezed well below both its real and its aimed size: nothing left to show off.
  if (!(scale > 0) || scale < Math.min(1, desired) * minFit) return null

  const cardWidth = card.width * scale
  const cardHeight = card.height * scale
  const cardLeft = cardSide === 'left' ? menu.left - gap - cardWidth : menu.left + menu.width + gap

  const stageHeight = Math.min(Math.max(cardHeight, input.stageHeight ?? 0), availHeight)
  const cardTop = clamp(menu.top, pad, viewport.height - pad - stageHeight)

  return {
    scale,
    card: {left: cardLeft, top: cardTop, width: cardWidth, height: cardHeight},
    cardSide,
    stageHeight,
  }
}
