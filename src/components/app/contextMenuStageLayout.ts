/**
 * Layout for the "staged" context menu: the target card is lifted, enlarged and placed next to the
 * menu so it is obvious which item the menu belongs to. Returns null when the pair does not fit the
 * viewport without shrinking the card — the caller then keeps the plain cursor-anchored menu.
 */

export interface StageRect {
  left: number
  top: number
  width: number
  height: number
}

export interface StageLayoutInput {
  card: StageRect
  menu: {width: number, height: number}
  viewport: {width: number, height: number}
  /** Distance kept from the viewport edges. */
  pad?: number
  /** Gap between the card and the menu. */
  gap?: number
  /** Width the enlarged card aims for (it never grows past maxScale). */
  targetCardWidth?: number
  maxScale?: number
  /**
   * Full height of what ends up on stage at the final scale when it is taller than the scaled card
   * (the card plus the detail body under it). Only vertical placement uses it; anything taller than
   * the viewport is cut to it and scrolls.
   */
  stageHeight?: number
  /**
   * Where the menu was asked for. The menu stays at the cursor like the plain menu (so its actions
   * are a short move away) and the card takes whichever side of it has room. Defaults to the card
   * centre.
   */
  cursor?: {x: number, y: number}
}

export interface StageLayout {
  scale: number
  card: StageRect
  menu: {left: number, top: number}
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

  if (!(card.width > 0) || !(card.height > 0) || !(menu.width > 0) || !(menu.height > 0)) return null

  const availWidth = viewport.width - pad * 2 - gap - menu.width
  const availHeight = viewport.height - pad * 2
  const scale = Math.min(
    maxScale,
    Math.max(1, targetCardWidth / card.width),
    availWidth / card.width,
    availHeight / card.height,
  )
  // Never shrink the card: without room for at least its real size there is nothing to show off.
  if (!(scale >= 1) || menu.height > availHeight) return null

  const cardWidth = card.width * scale
  const cardHeight = card.height * scale
  const cursor = input.cursor ?? {x: card.left + card.width / 2, y: card.top + card.height / 2}
  const minLeft = pad
  const maxRight = viewport.width - pad

  // The menu first, exactly where the plain menu would open: right of the cursor, flipped left
  // when it does not fit.
  let menuLeft = cursor.x + menu.width > maxRight ? cursor.x - menu.width : cursor.x
  menuLeft = clamp(menuLeft, minLeft, maxRight - menu.width)

  // The card goes to the roomier side of the menu. Only when neither side has room for it does the
  // menu move away from the cursor — by just as much as the card needs.
  const roomLeft = menuLeft - gap - minLeft
  const roomRight = maxRight - (menuLeft + menu.width + gap)
  const cardSide: 'left' | 'right' = roomLeft >= cardWidth && roomRight >= cardWidth
    ? (roomLeft >= roomRight ? 'left' : 'right')
    : roomLeft >= cardWidth ? 'left'
      : roomRight >= cardWidth ? 'right'
        : roomLeft >= roomRight ? 'left' : 'right'
  if (cardSide === 'left' && roomLeft < cardWidth) menuLeft = minLeft + cardWidth + gap
  if (cardSide === 'right' && roomRight < cardWidth) menuLeft = maxRight - cardWidth - gap - menu.width

  // The card sits right against its side of the menu. Its old horizontal place does not matter: for
  // wide targets (widgets, rows) it is far from the click and would leave a gap across the page.
  const cardLeft = cardSide === 'left'
    ? clamp(menuLeft - gap - cardWidth, minLeft, maxRight - cardWidth)
    : clamp(menuLeft + menu.width + gap, minLeft, maxRight - cardWidth)

  const stageHeight = Math.min(Math.max(cardHeight, input.stageHeight ?? 0), availHeight)
  // The menu opens below the cursor, flipped up when it does not fit — like the plain menu.
  const menuTop = clamp(
    cursor.y + menu.height > viewport.height - pad ? cursor.y - menu.height : cursor.y,
    pad,
    viewport.height - pad - menu.height,
  )
  // The card's top lines up with the menu's; a stage too tall for that is lifted just enough to fit.
  const cardTop = clamp(menuTop, pad, viewport.height - pad - stageHeight)

  return {
    scale,
    card: {left: cardLeft, top: cardTop, width: cardWidth, height: cardHeight},
    menu: {left: menuLeft, top: menuTop},
    cardSide,
    stageHeight,
  }
}
