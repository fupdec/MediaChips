import {onBeforeUnmount, watch, type Ref} from 'vue'
import {setNativeVideoRect} from '@/services/nativePlayer'
import {collectNativeBlurRegions} from '@/utils/nativeVideoBlur'
import {nativeVideoHolePath} from '@/utils/nativeVideoHole'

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

/**
 * Keeps the native mpv view glued to a DOM block. The view lives below the web layer, so the
 * block only reserves the space; it is polled every frame because layout changes (resize, panels
 * opening, fullscreen) have no single event, and only sends when the rectangle changes.
 *
 * With `punchHole`, the same rectangle is published as the `--mpv-hole` CSS variable, which the
 * stylesheet uses to cut the app UI and the dialog scrim out above the video (main-window player).
 */
export function useNativeVideoRect(
  hostEl: Ref<HTMLElement | null>,
  active: Ref<boolean>,
  punchHole?: Ref<boolean>,
) {
  const setHole = (rect: {x: number; y: number; w: number; h: number; r?: number} | null) => {
    const root = document.documentElement
    if (rect && punchHole?.value) {
      root.style.setProperty(HOLE_VAR, nativeVideoHolePath({width: window.innerWidth, height: window.innerHeight}, rect))
    } else {
      root.style.removeProperty(HOLE_VAR)
    }
  }

  let frame = 0
  let last = ''
  let lastBlur = ''
  let nextBlur = 0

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
        setHole({x: r.left, y: r.top, w: r.width, h: r.height, r: radius})
        lastBlur = ''
        nextBlur = 0
      }
      // Layout is measured at 10 Hz; video blur itself runs on every mpv frame on the GPU.
      if (document.documentElement.classList.contains('mpv-native-blur') && performance.now() >= nextBlur) {
        nextBlur = performance.now() + 100
        const root = el.closest<HTMLElement>('.player') ?? el
        const regions = collectNativeBlurRegions(root)
        // Vuetify can teleport menus outside #player; they still need the video as a backdrop.
        for (const overlay of document.querySelectorAll<HTMLElement>('.v-overlay--active')) {
          if (!root.contains(overlay) && !overlay.contains(root)) {
            regions.push(...collectNativeBlurRegions(overlay))
          }
        }
        regions.splice(256)
        const key = JSON.stringify(regions)
        if (key !== lastBlur) {
          lastBlur = key
          window.mpvAPI?.setBlurRegions?.(regions)
        }
      }
    }
    frame = requestAnimationFrame(tick)
  }

  const stop = () => {
    cancelAnimationFrame(frame)
    frame = 0
    last = ''
    lastBlur = ''
    nextBlur = 0
    window.mpvAPI?.setBlurRegions?.([])
    setHole(null)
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
