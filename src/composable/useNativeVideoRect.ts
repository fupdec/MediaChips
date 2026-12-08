import {onBeforeUnmount, watch, type Ref} from 'vue'
import {setNativeVideoRect} from '@/services/nativePlayer'

const HIDDEN = {x: 0, y: 0, w: 0, h: 0, cx: 0, cy: 0, cw: 0, ch: 0}
const HOLE_VAR = '--mpv-hole'

/** The host is usually square inside a rounded, clipping player: use the nearest rounded ancestor. */
function roundedCornerRadius(el: HTMLElement): number {
  let node: HTMLElement | null = el
  for (let depth = 0; node && depth < 6; depth++, node = node.parentElement) {
    const radius = parseFloat(getComputedStyle(node).borderTopLeftRadius) || 0
    if (radius > 0) return radius
  }
  return 0
}

function clearHoleVar() {
  document.documentElement.style.removeProperty(HOLE_VAR)
}

/**
 * Keeps the native mpv view glued to a DOM block. The view lives below the web layer, so the
 * block only reserves the space; it is polled every frame because layout changes (resize, panels
 * opening, fullscreen) have no single event, and only sends when the rectangle changes.
 *
 * Embedded main-window hole punch is gone (it collapsed the vibrancy sidebar). This still
 * clears `--mpv-hole` so a leftover value from an older build cannot clip the shell.
 */
export function useNativeVideoRect(
  hostEl: Ref<HTMLElement | null>,
  active: Ref<boolean>,
) {
  let frame = 0
  let last = ''

  const tick = () => {
    const el = hostEl.value
    if (el) {
      const r = el.getBoundingClientRect()
      const radius = roundedCornerRadius(el)
      // Compare against the renderer's own viewport, so delayed IPC still describes the layout
      // correctly while the native frame is already at a different size.
      const fitWidth = Number(Math.abs(r.left) < 1 && Math.abs(r.right - window.innerWidth) < 1)
      const fitHeight = Number(Math.abs(r.top) < 1 && Math.abs(r.bottom - window.innerHeight) < 1)
      const key = [r.left, r.top, r.width, r.height, window.innerWidth, window.innerHeight, radius, fitWidth, fitHeight].map(Math.round).join(',')
      if (key !== last) {
        last = key
        setNativeVideoRect({x: r.left, y: r.top, w: r.width, h: r.height, cx: r.left, cy: r.top, cw: r.width, ch: r.height, r: radius, fitWidth, fitHeight})
        clearHoleVar()
      }
    }
    frame = requestAnimationFrame(tick)
  }

  const stop = () => {
    cancelAnimationFrame(frame)
    frame = 0
    last = ''
    window.mpvAPI?.setBlurRegions?.([])
    clearHoleVar()
  }

  watch(active, (on) => {
    stop()
    if (on) tick()
    else setNativeVideoRect(HIDDEN)
  }, {immediate: true})

  onBeforeUnmount(() => {
    stop()
    setNativeVideoRect(HIDDEN)
  })
}
