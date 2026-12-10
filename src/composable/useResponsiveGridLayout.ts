import {
  computed,
  onBeforeUnmount,
  ref,
  watch,
  type ComputedRef,
  type Ref,
} from 'vue'
import {debounce} from '@/utils/debounce'
import {getGridLayoutStyle, type GridLayoutOptions} from '@/utils/gridLayout'
import {getWindowResizingRef} from '@/composable/useWindowResizing'

/** After the last live width change, wait this long before remounting retained cards. */
export const GRID_WIDTH_SETTLE_MS = 120

export function useResponsiveGridLayout(
  layoutRef: Ref<HTMLElement | null>,
  layoutOptions: Ref<GridLayoutOptions> | ComputedRef<GridLayoutOptions>,
) {
  const containerWidth = ref(0)
  const settledContainerWidth = ref(0)
  const isWindowResizing = getWindowResizingRef()

  const gridStyle = computed(() => {
    const style = getGridLayoutStyle({
      ...layoutOptions.value,
      containerWidth: containerWidth.value,
    })
    // Until ResizeObserver reports a width the cards use a fallback size and would
    // jump to the real one (a layout shift). Hidden boxes keep their layout but are
    // not painted or counted; the measure arrives before the next paint. Reading
    // clientWidth here instead would force a layout on mount.
    return containerWidth.value > 0 ? style : {...style, visibility: 'hidden'}
  })

  let resizeObserver: ResizeObserver | null = null
  let pendingWidth: number | null = null

  const publishSettled = debounce((width: number) => {
    settledContainerWidth.value = width
  }, GRID_WIDTH_SETTLE_MS)

  const commitWidth = (width: number) => {
    if (containerWidth.value !== width) containerWidth.value = width
    // First measured width settles immediately so layout-key is ready without reading clientWidth.
    if (settledContainerWidth.value === 0) settledContainerWidth.value = width
    else publishSettled(width)
  }

  // While the window is being dragged, keep the last card width so the grid does
  // not reflow on every pixel. Apply the latest size once when resize settles.
  const applyWidth = (width: number) => {
    if (isWindowResizing.value) {
      pendingWidth = width
      return
    }
    pendingWidth = null
    commitWidth(width)
  }

  watch(isWindowResizing, (resizing) => {
    if (resizing || pendingWidth == null) return
    const width = pendingWidth
    pendingWidth = null
    commitWidth(width)
  })

  const measure = () => {
    applyWidth(layoutRef.value?.clientWidth || 0)
  }

  const bindObserver = (el: HTMLElement) => {
    unbindObserver()
    if (typeof ResizeObserver === 'undefined') {
      const width = el.clientWidth || 0
      containerWidth.value = width
      settledContainerWidth.value = width
      return
    }

    // Do not read clientWidth here: that forces layout on mount. ResizeObserver
    // delivers the first width before paint; until then cards stay visibility:hidden.
    resizeObserver = new ResizeObserver((entries) => {
      const entry = entries.find(entry => entry.target === el)
      if (entry) applyWidth(entry.contentRect.width)
    })
    resizeObserver.observe(el)
  }

  const unbindObserver = () => {
    resizeObserver?.disconnect()
    resizeObserver = null
    pendingWidth = null
    publishSettled.cancel()
  }

  watch(layoutRef, (el) => {
    if (el) bindObserver(el)
    else unbindObserver()
  }, {immediate: true})

  onBeforeUnmount(unbindObserver)

  return {gridStyle, containerWidth, settledContainerWidth, measure}
}
