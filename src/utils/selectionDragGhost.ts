import {inspectorSelectionPileIds, inspectorStickerFillGradient} from '@/utils/inspectorSelectionStack'
import {inspectorStickerPileLayout} from '@/utils/inspectorStickerAspect'
import {selectionPileSeed} from '@/utils/selectionPile'

/** Compact pile used as the HTML5 / canvas drag image. */
export const SELECTION_DRAG_GHOST_WIDTH = 148
/** How many stickers the drag ghost draws, including the card on top. */
export const SELECTION_DRAG_GHOST_LIMIT = 8

export interface SelectionDragGhostSticker {
  id: number
  src: string | null
  fill: string
  aspect: number
}

export interface SelectionDragGhostStickerInput {
  id: number
  src?: string | null
  aspect?: number | null
}

function loadedImageSrc(img: HTMLImageElement | null): string | null {
  const src = img?.currentSrc || img?.src
  return src ? String(src) : null
}

/** Picture already painted for this card: inspector sticker first, then the grid card. */
export function loadedCardThumbSrc(id: number): string | null {
  if (typeof document === 'undefined') return null
  const key = String(Number(id))
  return loadedImageSrc(document.querySelector(
    `.inspector-selection__sticker[data-item-id="${key}"] img`,
  )) || loadedImageSrc(document.querySelector(
    `.item[data-item-id="${key}"] img`,
  ))
}

function stickerAspectFromDom(id: number, fallback: number): number {
  if (typeof document === 'undefined') return fallback
  const sticker = document.querySelector(
    `.inspector-selection__sticker[data-item-id="${Number(id)}"]`,
  ) as HTMLElement | null
  const fromStyle = Number.parseFloat(sticker?.style.aspectRatio || '')
  if (Number.isFinite(fromStyle) && fromStyle > 0) return fromStyle
  return fallback
}

/** Stickers for the drag pile, farthest first, capped so the ghost stays compact. */
export function selectionDragGhostStickers(
  ids: readonly number[],
  selectedLast?: number | null,
  trail?: readonly number[] | null,
  fallbackAspect = 16 / 9,
): SelectionDragGhostSticker[] {
  const pile = inspectorSelectionPileIds(
    [...ids],
    selectedLast,
    SELECTION_DRAG_GHOST_LIMIT,
    trail ? [...trail] : null,
  )
  return pile.map((id) => ({
    id,
    src: loadedCardThumbSrc(id),
    fill: inspectorStickerFillGradient(id),
    aspect: stickerAspectFromDom(id, fallbackAspect),
  }))
}

function css(el: HTMLElement, style: Partial<CSSStyleDeclaration>): HTMLElement {
  Object.assign(el.style, style)
  return el
}

/** Standalone sticker pile for setDragImage. */
export function buildSelectionDragGhost(
  stickers: SelectionDragGhostSticker[],
  count: number,
): HTMLElement | null {
  if (!stickers.length || typeof document === 'undefined') return null

  const layout = inspectorStickerPileLayout(
    SELECTION_DRAG_GHOST_WIDTH,
    stickers.map(sticker => sticker.aspect),
    selectionPileSeed(stickers.map(sticker => sticker.id)),
  )
  if (!layout.stickers.length) return null

  const wrapper = css(document.createElement('div'), {
    position: 'fixed',
    top: '-10000px',
    left: '-10000px',
    width: `${SELECTION_DRAG_GHOST_WIDTH}px`,
    height: `${layout.height}px`,
    pointerEvents: 'none',
    background: 'transparent',
    zIndex: '-1',
  })
  wrapper.className = 'selection-drag-ghost'

  stickers.forEach((sticker, index) => {
    const pose = layout.stickers[index]
    if (!pose) return
    const card = css(document.createElement('div'), {
      position: 'absolute',
      left: `${pose.left}px`,
      top: `${pose.top}px`,
      width: `${pose.width}px`,
      height: `${pose.height}px`,
      overflow: 'hidden',
      borderRadius: '12px',
      border: '2px solid #fff',
      boxShadow: '0 4px 10px rgba(0, 0, 0, 0.28)',
      background: sticker.fill,
      filter: `brightness(${pose.brightness})`,
      transform: `rotate(${pose.rotate}deg)`,
      transformOrigin: '50% 50%',
      boxSizing: 'border-box',
    })
    card.className = 'selection-drag-ghost__sticker'
    if (sticker.src) {
      const img = document.createElement('img')
      img.src = sticker.src
      img.alt = ''
      css(img, {
        width: '100%',
        height: '100%',
        objectFit: 'cover',
        display: 'block',
      })
      card.appendChild(img)
    }
    wrapper.appendChild(card)
  })

  const total = Math.max(count, stickers.length)
  if (total > 1) {
    const badge = css(document.createElement('div'), {
      position: 'absolute',
      right: '8px',
      bottom: '8px',
      minWidth: '22px',
      height: '22px',
      padding: '0 6px',
      display: 'inline-flex',
      alignItems: 'center',
      justifyContent: 'center',
      borderRadius: '999px',
      background: '#1976d2',
      color: '#fff',
      font: '700 12px/1 system-ui, -apple-system, "Segoe UI", Roboto, sans-serif',
      boxShadow: '0 2px 5px rgba(0, 0, 0, 0.35)',
    })
    badge.className = 'selection-drag-ghost__count'
    badge.textContent = total > 99 ? '99+' : String(total)
    wrapper.appendChild(badge)
  }

  return wrapper
}

/** Hand the pile to the drag and drop it from the DOM right after. */
export function setSelectionDragImage(
  event: DragEvent,
  stickers: SelectionDragGhostSticker[],
  count: number,
): boolean {
  const transfer = event.dataTransfer
  if (!transfer?.setDragImage) return false
  const ghost = buildSelectionDragGhost(stickers, count)
  if (!ghost) return false
  document.body.appendChild(ghost)
  const width = ghost.offsetWidth || SELECTION_DRAG_GHOST_WIDTH
  const height = ghost.offsetHeight || 132
  transfer.setDragImage(ghost, Math.round(width / 2), Math.round(height / 2))
  setTimeout(() => ghost.remove(), 0)
  return true
}

function roundRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
) {
  const radius = Math.min(r, w / 2, h / 2)
  ctx.beginPath()
  ctx.moveTo(x + radius, y)
  ctx.arcTo(x + w, y, x + w, y + h, radius)
  ctx.arcTo(x + w, y + h, x, y + h, radius)
  ctx.arcTo(x, y + h, x, y, radius)
  ctx.arcTo(x, y, x + w, y, radius)
  ctx.closePath()
}

function drawCover(
  ctx: CanvasRenderingContext2D,
  image: CanvasImageSource,
  x: number,
  y: number,
  w: number,
  h: number,
  sourceWidth: number,
  sourceHeight: number,
) {
  if (!sourceWidth || !sourceHeight) return
  const scale = Math.max(w / sourceWidth, h / sourceHeight)
  const sw = w / scale
  const sh = h / scale
  ctx.drawImage(image, (sourceWidth - sw) / 2, (sourceHeight - sh) / 2, sw, sh, x, y, w, h)
}

function loadStickerImage(src: string | null): HTMLImageElement | null {
  if (!src || typeof Image === 'undefined') return null
  const img = new Image()
  img.src = src
  if (!img.complete || img.naturalWidth <= 0 || img.naturalHeight <= 0) return null
  return img
}

/**
 * PNG data-URL of the same sticker pile, for Electron native drag-out.
 * Must stay synchronous (called from dragstart).
 */
export function buildSelectionDragGhostDataUrl(
  stickers: SelectionDragGhostSticker[],
  count: number,
): string | null {
  if (!stickers.length || typeof document === 'undefined') return null

  const layout = inspectorStickerPileLayout(
    SELECTION_DRAG_GHOST_WIDTH,
    stickers.map(sticker => sticker.aspect),
    selectionPileSeed(stickers.map(sticker => sticker.id)),
  )
  if (!layout.stickers.length) return null

  const dpr = typeof window !== 'undefined' ? Math.max(2, Math.min(3, window.devicePixelRatio || 2)) : 2
  const canvas = document.createElement('canvas')
  canvas.width = Math.round(SELECTION_DRAG_GHOST_WIDTH * dpr)
  canvas.height = Math.round(layout.height * dpr)
  const ctx = canvas.getContext('2d')
  if (!ctx || typeof ctx.fillRect !== 'function') return null
  ctx.scale(dpr, dpr)

  stickers.forEach((sticker, index) => {
    const pose = layout.stickers[index]
    if (!pose) return
    const image = loadStickerImage(sticker.src)
    ctx.save()
    ctx.translate(pose.left + pose.width / 2, pose.top + pose.height / 2)
    ctx.rotate((pose.rotate * Math.PI) / 180)
    ctx.filter = `brightness(${pose.brightness})`
    ctx.shadowColor = 'rgba(0, 0, 0, 0.28)'
    ctx.shadowBlur = 8
    ctx.shadowOffsetY = 3
    roundRect(ctx, -pose.width / 2, -pose.height / 2, pose.width, pose.height, 12)
    ctx.fillStyle = sticker.fill.startsWith('linear-gradient') ? '#6d6d76' : sticker.fill
    ctx.fill()
    ctx.shadowColor = 'transparent'
    ctx.shadowBlur = 0
    ctx.shadowOffsetY = 0
    ctx.clip()
    if (image) {
      drawCover(
        ctx,
        image,
        -pose.width / 2,
        -pose.height / 2,
        pose.width,
        pose.height,
        image.naturalWidth,
        image.naturalHeight,
      )
    }
    ctx.restore()

    ctx.save()
    ctx.translate(pose.left + pose.width / 2, pose.top + pose.height / 2)
    ctx.rotate((pose.rotate * Math.PI) / 180)
    roundRect(ctx, -pose.width / 2 + 1, -pose.height / 2 + 1, pose.width - 2, pose.height - 2, 11)
    ctx.strokeStyle = '#fff'
    ctx.lineWidth = 2
    ctx.stroke()
    ctx.restore()
  })

  const total = Math.max(count, stickers.length)
  if (total > 1) {
    const label = total > 99 ? '99+' : String(total)
    ctx.font = '700 12px system-ui, -apple-system, "Segoe UI", sans-serif'
    const textW = ctx.measureText(label).width
    const badgeH = 22
    const badgeW = Math.max(22, textW + 12)
    const x = SELECTION_DRAG_GHOST_WIDTH - badgeW - 8
    const y = layout.height - badgeH - 8
    roundRect(ctx, x, y, badgeW, badgeH, badgeH / 2)
    ctx.fillStyle = '#1976d2'
    ctx.fill()
    ctx.fillStyle = '#fff'
    ctx.textAlign = 'center'
    ctx.textBaseline = 'middle'
    ctx.fillText(label, x + badgeW / 2, y + badgeH / 2)
  }

  try {
    const dataUrl = canvas.toDataURL('image/png')
    return typeof dataUrl === 'string' && dataUrl.startsWith('data:image/png') ? dataUrl : null
  } catch {
    return null
  }
}
