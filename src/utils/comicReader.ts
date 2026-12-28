import type {ComicDirection, ComicLayout} from '@shared/comics'

export type ComicFit = 'screen' | 'width' | 'original'
export type PageSize = {width: number; height: number}

/** A scan of two facing pages in one image. */
export const isWidePage = (size: PageSize | undefined): boolean => Boolean(size && size.width > size.height * 1.15)

/**
 * Pages shown together. In the two-page layout by default the cover stands alone, as in a printed book, and so does every scan
 * that already holds two pages.
 */
export function buildSpreads(pageCount: number, layout: ComicLayout, isWide: (page: number) => boolean, separateCover = true): number[][] {
  const spreads: number[][] = []
  for (let page = 0; page < pageCount; page += 1) {
    const pairs = layout === 'double' && (!separateCover || page > 0) && page + 1 < pageCount && !isWide(page) && !isWide(page + 1)
    spreads.push(pairs ? [page, page + 1] : [page])
    if (pairs) page += 1
  }
  return spreads
}

export function spreadIndexOf(spreads: number[][], page: number): number {
  const index = spreads.findIndex((spread) => spread.includes(page))
  return index < 0 ? 0 : index
}

/** Pixel sizes of the pages of one spread; side by side they share a height. */
export function fitSpread(sizes: PageSize[], stage: PageSize, fit: ComicFit, zoom: number): PageSize[] {
  if (!sizes.length || sizes.some((size) => size.width <= 0 || size.height <= 0)) return []
  const aspects = sizes.map((size) => size.width / size.height)
  const aspect = aspects.reduce((sum, value) => sum + value, 0)
  const byWidth = stage.width / aspect
  const base = fit === 'original'
    ? Math.max(...sizes.map((size) => size.height))
    : fit === 'width' ? byWidth : Math.min(byWidth, stage.height)
  // Rounded down, so a page that fits exactly never adds a scrollbar.
  const height = base * zoom
  return aspects.map((value) => ({width: Math.floor(value * height), height: Math.floor(height)}))
}

export type ComicCommand =
  | 'next' | 'previous' | 'first' | 'last'
  | 'zoom-in' | 'zoom-out' | 'zoom-reset'
  | 'fullscreen' | 'direction' | 'layout' | 'pages'

/** Letters by physical key, so shortcuts work in every keyboard layout. */
export function comicCommand(
  event: Pick<KeyboardEvent, 'key' | 'code' | 'shiftKey' | 'ctrlKey' | 'metaKey' | 'altKey'>,
  direction: ComicDirection,
): ComicCommand | null {
  if (event.ctrlKey || event.metaKey || event.altKey) return null
  switch (event.key) {
    case 'ArrowRight': return direction === 'rtl' ? 'previous' : 'next'
    case 'ArrowLeft': return direction === 'rtl' ? 'next' : 'previous'
    case 'PageDown': return 'next'
    case 'PageUp': return 'previous'
    case ' ': return event.shiftKey ? 'previous' : 'next'
    case 'Home': return 'first'
    case 'End': return 'last'
    case '+':
    case '=': return 'zoom-in'
    case '-': return 'zoom-out'
    case '0': return 'zoom-reset'
  }
  switch (event.code) {
    case 'KeyF': return 'fullscreen'
    case 'KeyR': return 'direction'
    case 'KeyD': return 'layout'
    case 'KeyT': return 'pages'
  }
  return null
}

/** What a click at `x` (0 is the left edge, 1 the right one) does: turn at the sides, controls in the middle. */
export function clickZone(x: number, direction: ComicDirection): 'next' | 'previous' | 'chrome' {
  if (x >= 0.3 && x <= 0.7) return 'chrome'
  return (x > 0.7) === (direction === 'ltr') ? 'next' : 'previous'
}

/** The page under the middle of the window in the vertical layout. `tops` are ascending offsets of the pages. */
export function pageAtOffset(tops: number[], offset: number): number {
  let low = 0
  let high = tops.length - 1
  while (low < high) {
    const middle = Math.ceil((low + high) / 2)
    if (tops[middle] <= offset) low = middle
    else high = middle - 1
  }
  return Math.max(0, low)
}

export const clampZoom = (zoom: number) => Math.round(Math.min(5, Math.max(0.25, zoom)) * 100) / 100

// Drive both fades from the gesture so a cancelled turn reverses them exactly.
export function pageReveal(progress: number, opensSpread: boolean) {
  const fade = (start: number, end: number) => {
    const t = Math.max(0, Math.min(1, (progress - start) / (end - start)))
    return 1 - t * t * (3 - 2 * t)
  }
  return {
    backdrop: opensSpread ? fade(0, .55) : 0,
    leaf: fade(opensSpread ? .58 : .68, 1),
  }
}

// OpenComic's opposing half-pages, with a moving crease instead of a rigid hinge.
// https://github.com/ollm/OpenComic/blob/master/scripts/reading/page-transitions/rough-page-turn.js
export function pageFold(width: number, height: number, progress: number, grip = 1) {
  const lift = 4 * progress * (1 - progress)
  const edge = width * (1 - progress)
  const tilt = width * .35 * lift * (1 - progress) * Math.max(-1, Math.min(1, grip))
  const angle = Math.atan2(2 * tilt, height)
  const top = edge + tilt
  const bottom = edge - tilt
  // The reverse is already mirrored about the spine. A second reflection
  // around the crease is a rotation by twice its angle plus a translation.
  const distance = edge * Math.cos(angle)
  const x = 2 * distance * Math.cos(angle)
  const y = 2 * distance * Math.sin(angle)
  const band = Math.min(90, width * .24) * lift
  const center = `calc(50% + ${distance - width / 2 * Math.cos(angle)}px)`
  return {
    front: {
      clipPath: `polygon(0 0, ${top}px 0, ${bottom}px 100%, 0 100%)`,
    },
    back: {
      clipPath: `polygon(0 0, calc(100% - ${top}px) 0, calc(100% - ${bottom}px) 100%, 0 100%)`,
      transform: `translate(${x}px, ${y}px) rotate(${2 * angle}rad)`,
    },
    shade: {
      opacity: lift,
      background: `linear-gradient(${3 * Math.PI / 2 - angle}rad, #0009 ${center}, #fff5 calc(${center} + ${band * .28}px), #0003 calc(${center} + ${band * .75}px), transparent calc(${center} + ${band}px))`,
    },
    shadow: `drop-shadow(${-band / 8}px 4px ${band / 5}px rgba(0,0,0,${.55 * lift}))`,
  }
}
