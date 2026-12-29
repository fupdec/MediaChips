import type {StageLayout, StageRect} from './contextMenuStageLayout'
import {opaqueCardBackground} from './contextMenuDetail'
import {
  SELECTION_PILE_BEHIND_LIMIT,
  selectionPileBehindPoses,
  selectionPileTransform,
} from '@/utils/selectionPile'

/**
 * Lifts the context-menu target card above a dimmed backdrop: a visual copy of the card flies from its
 * place in the grid to the spot the layout picked next to the menu, and flies back on close. The copy
 * is inert (no pointer events); the real card is only hidden meanwhile, never moved or re-rendered.
 */

const CLOSE_DURATION_MS = 300
const SETTLE_FADE_MS = 120
const LIFTED_ATTR = 'data-context-lifted'
/**
 * Set on <body> while the backdrop is up. A class instead of `body:has(.context-menu-stage-backdrop.is-open)`:
 * a :has() anchor on <body> makes Chrome re-style the whole page on every DOM change once the menu was used.
 */
export const STAGE_OPEN_BODY_CLASS = 'context-menu-stage-open'

const setBodyStageOpen = (open: boolean) => document.body.classList.toggle(STAGE_OPEN_BODY_CLASS, open)
const TRANSIENT_ITEM_CLASSES = [
  'item--keyboard-cursor',
  'item--inspector-focused',
  'item--tag-drop-target',
  'item--context-target',
  'item--selecting',
]

/** Selected cards fanned out behind the lifted one when the menu acts on a selection. */
export interface StageSelection {
  /** Thumbnail URLs or rendered cards, nearest first. Null leaves a plain layer. */
  others: Array<string | HTMLElement | null>
  /** How many cards the menu acts on. */
  count: number
  /** Seed for the shared selection-pile fan. */
  seed?: number
}

const MAX_STACKED = SELECTION_PILE_BEHIND_LIMIT

/**
 * Card sizing the grid hands down through custom properties on its container (see getGridLayoutStyle in
 * utils/gridLayout.ts and `.items-page-grid` in item.scss). A copy appended to <body> loses them and
 * falls back to the per-size defaults: bigger text and chips, a different title cut, chips wrapping
 * elsewhere — and a jump when the real card replaces it.
 */
const INHERITED_CARD_VARS = [
  '--card-width',
  '--card-flag-scale',
  '--card-font-size',
  '--card-description-font-size',
  '--card-description-height',
  '--card-rating-icon',
  '--card-fav-icon',
  '--card-star-gap',
  '--card-title-scale',
  '--card-chip-inset-factor',
  '--chip-unit-fluid',
]

const prefersReducedMotion = (): boolean =>
  typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches

/** A cloned <video>/<canvas> is blank, so paint the frame the original shows into a canvas instead. */
function freezeMediaFrames(source: HTMLElement, clone: HTMLElement): void {
  const sources = Array.from(source.querySelectorAll('video, canvas')) as Array<HTMLVideoElement | HTMLCanvasElement>
  const copies = Array.from(clone.querySelectorAll('video, canvas')) as Array<HTMLVideoElement | HTMLCanvasElement>
  sources.forEach((original, index) => {
    const copy = copies[index]
    if (!copy || copy.tagName !== original.tagName) return
    const isVideo = original instanceof HTMLVideoElement
    const width = isVideo ? original.videoWidth : original.width
    const height = isVideo ? original.videoHeight : original.height
    if (isVideo && original.readyState < 2) {
      copy.removeAttribute('autoplay')
      return
    }
    if (!(width > 0) || !(height > 0)) return
    const canvas = document.createElement('canvas')
    canvas.width = width
    canvas.height = height
    canvas.className = copy.className
    canvas.setAttribute('style', copy.getAttribute('style') ?? '')
    if (isVideo) canvas.style.objectFit = window.getComputedStyle(original).objectFit
    try {
      canvas.getContext('2d')?.drawImage(original, 0, 0, width, height)
      copy.replaceWith(canvas)
    } catch {
      // Leave the copy as is; a blank frame is better than a broken menu.
    }
  })
}

/** Height of the card's picture in layout px; the whole card when it has no separate preview. */
function cardPreviewHeight(source: HTMLElement, origin: StageRect): number {
  const preview = source.querySelector('.item_preview')
  if (!(preview instanceof HTMLElement)) return origin.height
  const height = preview.getBoundingClientRect().height
  return height > 0 ? Math.min(height, origin.height) : origin.height
}

/** Drops the title band and progress strip so a stacked card is only its picture. */
function cropCloneToPreview(clone: HTMLElement, previewHeight: number): void {
  for (const node of Array.from(clone.querySelectorAll('.description, .item-playback-progress'))) {
    node.remove()
  }
  clone.style.height = `${previewHeight}px`
  const wrapper = clone.querySelector('.item_wrapper') as HTMLElement | null
  if (wrapper) wrapper.style.height = '100%'
}

function cloneCard(
  source: HTMLElement,
  origin: StageRect,
  previewOnly = false,
  previewHeight = origin.height,
): HTMLElement {
  const clone = source.cloneNode(true) as HTMLElement
  clone.removeAttribute('draggable')
  clone.removeAttribute('id')
  for (const node of Array.from(clone.querySelectorAll('[id]'))) node.removeAttribute('id')
  clone.setAttribute('aria-hidden', 'true')
  // The copy is taken mid right-click: drop the focus/cursor outline the click just set and the click
  // ripple that has only started (it would stay frozen and tint the card), so the card looks at rest.
  clone.classList.remove(...TRANSIENT_ITEM_CLASSES)
  for (const node of Array.from(clone.querySelectorAll('.v-ripple__container'))) node.remove()
  // Select mode tints the picture and puts a check on it; the stack behind says "selection" instead.
  for (const node of Array.from(clone.querySelectorAll('.item-select-overlay'))) node.remove()
  clone.style.width = `${origin.width}px`
  clone.style.height = `${origin.height}px`
  clone.style.margin = '0'
  const sourceStyle = window.getComputedStyle(source)
  for (const name of INHERITED_CARD_VARS) {
    const value = sourceStyle.getPropertyValue(name).trim()
    if (value) clone.style.setProperty(name, value)
  }
  freezeMediaFrames(source, clone)
  // Over the dimmed page a transparent (or faintly tinted) card would show the backdrop through.
  const sourceWrapper = source.querySelector('.item_wrapper')
  const cloneWrapper = clone.querySelector('.item_wrapper') as HTMLElement | null
  if (sourceWrapper && cloneWrapper) {
    const background = opaqueCardBackground(window.getComputedStyle(sourceWrapper).backgroundColor)
    cloneWrapper.style.setProperty('background', background, 'important')
  }
  if (previewOnly) cropCloneToPreview(clone, previewHeight)
  return clone
}

export function createContextMenuStage() {
  let backdrop: HTMLDivElement | null = null
  let holder: HTMLDivElement | null = null
  let source: HTMLElement | null = null
  let target: StageLayout | null = null
  /** One shadow under the whole stage: the lifted card and the details unfolded under it. */
  let shadow: HTMLDivElement | null = null
  let shadowBaseHeight = 0
  let closing = false
  let closeTimer: ReturnType<typeof setTimeout> | null = null

  const preventWheel = (event: Event) => event.preventDefault()

  const finish = () => {
    if (closeTimer) clearTimeout(closeTimer)
    closeTimer = null
    backdrop?.removeEventListener('wheel', preventWheel)
    backdrop?.remove()
    holder?.remove()
    source?.removeAttribute(LIFTED_ATTR)
    setBodyStageOpen(false)
    backdrop = null
    holder = null
    source = null
    target = null
    shadow = null
    closing = false
  }

  const transformFor = (from: {left: number, top: number}, layout: StageLayout) =>
    `translate(${layout.card.left - from.left}px, ${layout.card.top - from.top}px) scale(${layout.scale})`

  const createBackdrop = (): HTMLDivElement => {
    const el = document.createElement('div')
    el.className = 'context-menu-stage-backdrop'
    el.setAttribute('aria-hidden', 'true')
    el.addEventListener('wheel', preventWheel, {passive: false})
    return el
  }

  /** Only dims the page — for targets that have no card to lift (tag chips show their own card). */
  const openBackdrop = () => {
    if (backdrop && !holder && !closing) return
    finish()
    const nextBackdrop = createBackdrop()
    document.body.append(nextBackdrop)
    backdrop = nextBackdrop
    void nextBackdrop.offsetWidth
    nextBackdrop.classList.add('is-open')
    setBodyStageOpen(true)
  }

  /** Shows the card at `layout`; calling it again for the card already on stage is a no-op. */
  /**
   * `bodyCut` is how much of the card (in its own, unscaled px) lies under the preview: the detail card
   * covers it with rounded corners, so the copy is clipped there once the details have unfolded.
   */
  const open = (
    el: HTMLElement,
    origin: StageRect,
    layout: StageLayout,
    selection?: StageSelection | null,
    bodyCut = 0,
  ) => {
    if (source === el && holder && !closing) return
    finish()

    const nextHolder = document.createElement('div')
    nextHolder.className = 'context-menu-stage-card'
    Object.assign(nextHolder.style, {
      left: `${origin.left}px`,
      top: `${origin.top}px`,
      width: `${origin.width}px`,
      height: `${origin.height}px`,
    })
    if (selection && selection.count > 1) {
      const previewHeight = cardPreviewHeight(el, origin)
      nextHolder.style.setProperty('--stage-stack-height', `${previewHeight}px`)
      const layers = selection.others.slice(0, MAX_STACKED)
      while (layers.length < Math.min(MAX_STACKED, selection.count - 1)) layers.push(null)
      const poses = selectionPileBehindPoses(layers.length, selection.seed ?? selection.count)
      // Farthest first, so the nearest layer is drawn last, right under the lifted card.
      layers.reverse().forEach((other, index) => {
        const layer = document.createElement('div')
        const pose = poses[index]
        layer.className = `context-menu-stage-stack context-menu-stage-stack--${layers.length - index}`
        if (pose) {
          layer.style.setProperty('--pile-rotate', `${pose.rotate}deg`)
          layer.style.setProperty('--pile-x', `${pose.x}%`)
          layer.style.setProperty('--pile-y', `${pose.y}%`)
          layer.style.setProperty('--pile-brightness', String(pose.brightness))
          layer.dataset.pileTransform = selectionPileTransform(pose)
        }
        if (typeof other === 'string') {
          const image = document.createElement('img')
          image.alt = ''
          image.style.cssText = 'display:block;width:100%;height:100%;object-fit:cover;border-radius:14px'
          image.onerror = () => {
            image.remove()
            layer.classList.add('context-menu-stage-stack--blank')
          }
          image.src = other
          layer.append(image)
        } else if (other) layer.append(cloneCard(other, origin, true, previewHeight))
        else layer.classList.add('context-menu-stage-stack--blank')
        nextHolder.append(layer)
      })
    }
    // The card's own shadow is drawn in its scaled space and is cut off with its body once the
    // details have unfolded; this layer casts one shadow for the card and its details together.
    const nextShadow = document.createElement('div')
    nextShadow.className = 'context-menu-stage-shadow'
    nextShadow.style.height = `${origin.height}px`
    nextShadow.style.setProperty('--stage-scale', String(layout.scale))
    nextHolder.append(nextShadow)
    const card = cloneCard(el, origin)
    card.classList.add('context-menu-stage-top')
    if (bodyCut > 0) {
      card.style.setProperty('--stage-body-cut', `${bodyCut}px`)
      card.classList.add('context-menu-stage-top--body')
    }
    nextHolder.append(card)
    if (selection && selection.count > 1) {
      const badge = document.createElement('div')
      badge.className = 'context-menu-stage-count'
      // The holder is scaled up; keep the badge at its normal size on screen.
      badge.style.setProperty('--stage-scale', String(layout.scale))
      const icon = document.createElement('i')
      icon.className = 'mdi mdi-check-all'
      badge.append(icon, document.createTextNode(String(selection.count)))
      nextHolder.append(badge)
    }

    const nextBackdrop = createBackdrop()
    document.body.append(nextBackdrop, nextHolder)
    el.setAttribute(LIFTED_ATTR, '')
    backdrop = nextBackdrop
    holder = nextHolder
    source = el
    target = layout
    shadow = nextShadow
    shadowBaseHeight = origin.height

    // Commit the start position before moving, so the transition actually runs.
    void nextHolder.offsetWidth
    nextHolder.classList.add('is-open')
    nextBackdrop.classList.add('is-open')
    setBodyStageOpen(true)
    nextHolder.style.transform = transformFor(origin, layout)
  }

  /**
   * Stretches the stage shadow down to `bottom` (viewport px): the bottom edge of the details under
   * the card. It never gets shorter than the card itself.
   */
  const fitShadow = (bottom: number) => {
    if (!shadow || !target || closing || !(target.scale > 0)) return
    const height = Math.max(shadowBaseHeight, (bottom - target.card.top) / target.scale)
    shadow.style.height = `${height}px`
  }

  /** Sends the card back to its place in the grid (or fades it if the card is gone), then cleans up. */
  const close = () => {
    if (closing || (!holder && !backdrop)) return
    if (prefersReducedMotion()) {
      finish()
      return
    }
    if (!holder) {
      closing = true
      backdrop?.classList.remove('is-open')
    setBodyStageOpen(false)
      closeTimer = setTimeout(finish, CLOSE_DURATION_MS)
      return
    }
    closing = true
    backdrop?.classList.remove('is-open')
    setBodyStageOpen(false)
    holder.classList.add('is-closing')
    if (shadow) shadow.style.height = `${shadowBaseHeight}px`

    const home = source?.isConnected ? source.getBoundingClientRect() : null
    if (home && home.width > 0 && target) {
      // The grid may have moved meanwhile: re-anchor the copy at the card's current place without a
      // visible jump, then let it travel home.
      holder.style.transition = 'none'
      holder.style.left = `${home.left}px`
      holder.style.top = `${home.top}px`
      holder.style.transform = transformFor(home, target)
      void holder.offsetWidth
      holder.style.transition = ''
      holder.style.transform = 'none'
    } else {
      holder.style.opacity = '0'
    }
    closeTimer = setTimeout(settle, CLOSE_DURATION_MS)
  }

  /**
   * Swapping the copy for the real card in one frame flickers: the card hidden until now may need a
   * frame or two to paint (image decode/raster). Show the real card under the copy first, then fade
   * the copy out on top of it.
   */
  const settle = () => {
    source?.removeAttribute(LIFTED_ATTR)
    const fading = holder
    if (!fading) {
      finish()
      return
    }
    fading.style.transition = `opacity ${SETTLE_FADE_MS}ms ease`
    requestAnimationFrame(() => requestAnimationFrame(() => {
      if (holder === fading) fading.style.opacity = '0'
    }))
    closeTimer = setTimeout(finish, SETTLE_FADE_MS + 60)
  }

  return {
    open,
    openBackdrop,
    fitShadow,
    close,
    finish,
    isActive: () => holder != null && !closing,
  }
}
