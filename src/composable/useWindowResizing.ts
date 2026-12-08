import {onBeforeUnmount, onMounted, readonly, ref} from 'vue'

/** How long after the last window `resize` before cards reflow and shadows return. */
export const WINDOW_RESIZE_SETTLE_MS = 150

const resizing = ref(false)
let settleTimer: ReturnType<typeof setTimeout> | null = null
let listenerCount = 0

function setResizing(active: boolean) {
  if (resizing.value === active) return
  resizing.value = active
  if (typeof document === 'undefined') return
  document.documentElement.classList.toggle('is-resizing', active)
}

/** Freeze card reflow/paint until the layout change settles (window drag or panel toggle). */
export function pulseLayoutResizing(settleMs = WINDOW_RESIZE_SETTLE_MS) {
  setResizing(true)
  if (settleTimer) clearTimeout(settleTimer)
  settleTimer = setTimeout(() => {
    settleTimer = null
    setResizing(false)
  }, settleMs)
}

function onWindowResize() {
  pulseLayoutResizing()
}

/**
 * Shared window-resize gate: freezes card `--card-width` updates and strips
 * expensive card paint (shadows / transitions) until the drag settles.
 * Mount once from the app shell; multiple mounts share one listener.
 */
export function useWindowResizing() {
  onMounted(() => {
    if (typeof window === 'undefined') return
    listenerCount += 1
    if (listenerCount === 1) {
      window.addEventListener('resize', onWindowResize, {passive: true})
    }
  })

  onBeforeUnmount(() => {
    if (typeof window === 'undefined') return
    listenerCount = Math.max(0, listenerCount - 1)
    if (listenerCount > 0) return
    window.removeEventListener('resize', onWindowResize)
    if (settleTimer) {
      clearTimeout(settleTimer)
      settleTimer = null
    }
    setResizing(false)
  })

  return {isWindowResizing: readonly(resizing), pulseLayoutResizing}
}

/** Non-Vue readers (grid layout) — same ref as the composable. */
export function isWindowResizingNow(): boolean {
  return resizing.value
}

export function getWindowResizingRef() {
  return readonly(resizing)
}
