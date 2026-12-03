import {readonly, ref, type Ref} from 'vue'

/** Hover this long before the hidden sidebar slides out (a mouse passing by does not open it). */
export const SIDEBAR_PEEK_OPEN_DELAY = 120
/** The pointer has to rest at the left edge of the window a bit longer: it often passes there on its way somewhere. */
export const SIDEBAR_PEEK_EDGE_OPEN_DELAY = 250
/** Width of the invisible strip along the left edge of the window that opens the peek. */
export const SIDEBAR_PEEK_EDGE_WIDTH = 6
/** Grace period after the pointer leaves, so a quick trip outside does not close it. */
export const SIDEBAR_PEEK_CLOSE_DELAY = 320
/** Marks the element whose hover opens the peek (the header toggle). */
export const SIDEBAR_PEEK_TRIGGER_ATTR = 'data-sidebar-peek-trigger'

/** Places whose hover opens or keeps the peek open: the header toggle, the left edge of the window and the sidebar itself. */
export type SidebarPeekSource = 'toggle' | 'edge' | 'drawer'

export interface SidebarPeekOptions {
  /** While this holds (a menu opened from the sidebar is up) the peek stays open. */
  isHeld?: () => boolean
  /** Whether a pointer event target is the trigger; the default looks for SIDEBAR_PEEK_TRIGGER_ATTR. */
  isTrigger?: (target: EventTarget | null) => boolean
  /** Subscribes to pointer moves anywhere in the window; returns the unsubscribe. */
  onPointerMove?: (listener: (target: EventTarget | null) => void) => () => void
}

export interface SidebarPeek {
  open: Readonly<Ref<boolean>>
  enter: (source: SidebarPeekSource) => void
  leave: (source: SidebarPeekSource) => void
  /**
   * Ends a peek at once. With `suppressHover` (the sidebar was just hidden, often with the pointer
   * still on the toggle) hovering does nothing until the pointer has been somewhere else.
   */
  close: (options?: {suppressHover?: boolean}) => void
}

function anyMenuOpen(): boolean {
  if (typeof document === 'undefined') return false
  return document.querySelector('.v-menu.v-overlay--active') !== null
}

function isTriggerElement(target: EventTarget | null): boolean {
  return typeof Element !== 'undefined'
    && target instanceof Element
    && target.closest(`[${SIDEBAR_PEEK_TRIGGER_ATTR}]`) !== null
}

function listenPointerMove(listener: (target: EventTarget | null) => void): () => void {
  if (typeof document === 'undefined') return () => {}
  const handler = (event: PointerEvent) => listener(event.target)
  document.addEventListener('pointermove', handler, {passive: true})
  return () => document.removeEventListener('pointermove', handler)
}

/**
 * Hover-to-peek for the hidden sidebar, like the Claude app: resting on the header toggle or at the
 * left edge of the window slides the sidebar out over the page; it hides again shortly after the pointer leaves both of them.
 */
export function createSidebarPeek(options: SidebarPeekOptions = {}): SidebarPeek {
  const isHeld = options.isHeld ?? anyMenuOpen
  const isTrigger = options.isTrigger ?? isTriggerElement
  const onPointerMove = options.onPointerMove ?? listenPointerMove
  const open = ref(false)
  const hovered = new Set<SidebarPeekSource>()
  let openTimer: ReturnType<typeof setTimeout> | null = null
  let closeTimer: ReturnType<typeof setTimeout> | null = null
  let stopSuppression: (() => void) | null = null

  function clearOpenTimer(): void {
    if (openTimer) clearTimeout(openTimer)
    openTimer = null
  }

  function clearCloseTimer(): void {
    if (closeTimer) clearTimeout(closeTimer)
    closeTimer = null
  }

  function endSuppression(): void {
    stopSuppression?.()
    stopSuppression = null
  }

  function scheduleClose(): void {
    clearCloseTimer()
    closeTimer = setTimeout(() => {
      closeTimer = null
      if (hovered.size > 0) return
      if (isHeld()) {
        scheduleClose()
        return
      }
      open.value = false
    }, SIDEBAR_PEEK_CLOSE_DELAY)
  }

  function enter(source: SidebarPeekSource): void {
    if (stopSuppression) return
    hovered.add(source)
    clearCloseTimer()
    if (open.value || openTimer) return
    openTimer = setTimeout(() => {
      openTimer = null
      if (hovered.size > 0) open.value = true
    }, source === 'edge' ? SIDEBAR_PEEK_EDGE_OPEN_DELAY : SIDEBAR_PEEK_OPEN_DELAY)
  }

  function leave(source: SidebarPeekSource): void {
    hovered.delete(source)
    if (hovered.size > 0) return
    clearOpenTimer()
    if (open.value) scheduleClose()
  }

  function close({suppressHover = false} = {}): void {
    clearOpenTimer()
    clearCloseTimer()
    hovered.clear()
    open.value = false
    endSuppression()
    if (!suppressHover) return
    // Hovers count again once the pointer is seen anywhere but the toggle.
    stopSuppression = onPointerMove((target) => {
      if (!isTrigger(target)) endSuppression()
    })
  }

  return {open: readonly(open), enter, leave, close}
}

let shared: SidebarPeek | null = null

/** One peek for the whole window: the sidebar and the header toggle drive the same state. */
export function useSidebarPeek(): SidebarPeek {
  shared ??= createSidebarPeek()
  return shared
}
