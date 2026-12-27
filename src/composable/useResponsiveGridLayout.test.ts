import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createApp, defineComponent, h, nextTick, ref} from 'vue'
import {GRID_FIRST_SIZE_SETTLE_MS, GRID_WIDTH_SETTLE_MS, useResponsiveGridLayout} from './useResponsiveGridLayout'
import {WINDOW_RESIZE_SETTLE_MS, useWindowResizing} from './useWindowResizing'

let resizeCallback: ResizeObserverCallback | null = null

beforeEach(() => {
  vi.useFakeTimers()
  document.documentElement.classList.remove('is-resizing')
  vi.stubGlobal('ResizeObserver', class {
    constructor(callback: ResizeObserverCallback) {
      resizeCallback = callback
    }
    observe() {}
    disconnect() {}
  })
})

afterEach(() => {
  resizeCallback = null
  vi.useRealTimers()
  vi.unstubAllGlobals()
  document.documentElement.classList.remove('is-resizing')
})

describe('useResponsiveGridLayout', () => {
  it('updates live width immediately and settles layout-key width after idle', async () => {
    const el = document.createElement('div')
    Object.defineProperty(el, 'clientWidth', {configurable: true, get: () => 800})
    const layoutRef = ref<HTMLElement | null>(null)
    let layout!: ReturnType<typeof useResponsiveGridLayout>
    const app = createApp(defineComponent({
      setup() {
        layout = useResponsiveGridLayout(layoutRef, ref({size: 3}))
        return () => h('div')
      },
    }))
    const host = document.createElement('div')
    document.body.append(host)
    app.mount(host)

    layoutRef.value = el
    await nextTick()
    resizeCallback?.([{
      target: el,
      contentRect: {width: 800} as DOMRectReadOnly,
    } as ResizeObserverEntry], {} as ResizeObserver)
    expect(layout.containerWidth.value).toBe(800)
    expect(layout.settledContainerWidth.value).toBe(800)

    resizeCallback?.([{
      target: el,
      contentRect: {width: 820} as DOMRectReadOnly,
    } as ResizeObserverEntry], {} as ResizeObserver)
    expect(layout.containerWidth.value).toBe(820)
    expect(layout.settledContainerWidth.value).toBe(800)

    resizeCallback?.([{
      target: el,
      contentRect: {width: 840} as DOMRectReadOnly,
    } as ResizeObserverEntry], {} as ResizeObserver)
    expect(layout.containerWidth.value).toBe(840)
    expect(layout.settledContainerWidth.value).toBe(800)

    await vi.advanceTimersByTimeAsync(GRID_WIDTH_SETTLE_MS)
    expect(layout.settledContainerWidth.value).toBe(840)

    app.unmount()
    host.remove()
  })

  it('freezes card width while the window is resizing and applies once after settle', async () => {
    const el = document.createElement('div')
    Object.defineProperty(el, 'clientWidth', {configurable: true, get: () => 800})
    const layoutRef = ref<HTMLElement | null>(null)
    let layout!: ReturnType<typeof useResponsiveGridLayout>
    const app = createApp(defineComponent({
      setup() {
        useWindowResizing()
        layout = useResponsiveGridLayout(layoutRef, ref({size: 3}))
        return () => h('div')
      },
    }))
    const host = document.createElement('div')
    document.body.append(host)
    app.mount(host)
    await nextTick()

    layoutRef.value = el
    await nextTick()
    resizeCallback?.([{
      target: el,
      contentRect: {width: 800} as DOMRectReadOnly,
    } as ResizeObserverEntry], {} as ResizeObserver)
    expect(layout.containerWidth.value).toBe(800)

    window.dispatchEvent(new Event('resize'))
    resizeCallback?.([{
      target: el,
      contentRect: {width: 900} as DOMRectReadOnly,
    } as ResizeObserverEntry], {} as ResizeObserver)
    resizeCallback?.([{
      target: el,
      contentRect: {width: 950} as DOMRectReadOnly,
    } as ResizeObserverEntry], {} as ResizeObserver)

    expect(layout.containerWidth.value).toBe(800)

    await vi.advanceTimersByTimeAsync(WINDOW_RESIZE_SETTLE_MS)
    expect(layout.containerWidth.value).toBe(950)

    app.unmount()
    host.remove()
  })

  it('does not animate the card scale from the fallback to the first measured size', async () => {
    const el = document.createElement('div')
    const layoutRef = ref<HTMLElement | null>(el)
    let layout!: ReturnType<typeof useResponsiveGridLayout>
    const app = createApp(defineComponent({
      setup() {
        layout = useResponsiveGridLayout(layoutRef, ref({size: 3}))
        return () => h('div')
      },
    }))
    app.mount(document.createElement('div'))
    expect(layout.gridStyle.value).toMatchObject({visibility: 'hidden', transition: 'none'})

    resizeCallback?.([{
      target: el,
      contentRect: {width: 800} as DOMRectReadOnly,
    } as ResizeObserverEntry], {} as ResizeObserver)
    expect(layout.gridStyle.value.visibility).toBeUndefined()
    expect(layout.gridStyle.value.transition).toBe('none')

    await vi.advanceTimersByTimeAsync(GRID_FIRST_SIZE_SETTLE_MS)
    expect(layout.gridStyle.value.transition).toBeUndefined()

    app.unmount()
  })
})
