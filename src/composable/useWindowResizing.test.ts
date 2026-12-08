import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createApp, defineComponent, h, nextTick, type App} from 'vue'
import {WINDOW_RESIZE_SETTLE_MS, isWindowResizingNow, pulseLayoutResizing, useWindowResizing} from './useWindowResizing'

describe('useWindowResizing', () => {
  let app: App | undefined
  let host: HTMLElement

  beforeEach(() => {
    vi.useFakeTimers()
    document.documentElement.classList.remove('is-resizing')
    host = document.createElement('div')
    document.body.append(host)
  })

  afterEach(() => {
    app?.unmount()
    app = undefined
    host.remove()
    vi.useRealTimers()
    document.documentElement.classList.remove('is-resizing')
  })

  it('marks html.is-resizing while the window is dragged and clears after settle', async () => {
    app = createApp(defineComponent({
      setup() {
        useWindowResizing()
        return () => h('div')
      },
    }))
    app.mount(host)
    await nextTick()

    expect(isWindowResizingNow()).toBe(false)
    window.dispatchEvent(new Event('resize'))
    expect(isWindowResizingNow()).toBe(true)
    expect(document.documentElement.classList.contains('is-resizing')).toBe(true)

    vi.advanceTimersByTime(WINDOW_RESIZE_SETTLE_MS - 1)
    expect(isWindowResizingNow()).toBe(true)

    window.dispatchEvent(new Event('resize'))
    vi.advanceTimersByTime(WINDOW_RESIZE_SETTLE_MS)
    expect(isWindowResizingNow()).toBe(false)
    expect(document.documentElement.classList.contains('is-resizing')).toBe(false)
  })

  it('pulseLayoutResizing freezes layout the same way for panel toggles', () => {
    pulseLayoutResizing()
    expect(isWindowResizingNow()).toBe(true)
    vi.advanceTimersByTime(WINDOW_RESIZE_SETTLE_MS)
    expect(isWindowResizingNow()).toBe(false)
  })
})
