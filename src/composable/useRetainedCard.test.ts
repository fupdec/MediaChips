import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createApp, defineComponent, h, nextTick, onUnmounted, ref, type App} from 'vue'
import RetainedItem from '@/components/items/RetainedItem.vue'
import {shouldRetainDistantCards} from '@/composable/useRetainedCard'

describe('shouldRetainDistantCards', () => {
  it('enables media shells for standard, timeline and list on the regular path', () => {
    // View is not part of the gate; timeline (2) and list (5) still go through RetainedItem.
    expect(shouldRetainDistantCards('media')).toBe(true)
  })

  it('keeps tag grids disabled', () => {
    expect(shouldRetainDistantCards('tag')).toBe(false)
  })
})

let app: App | undefined
let host: HTMLElement
let intersection: IntersectionObserverCallback
let resize: ResizeObserverCallback
let unmounts: number
let intersectionInstances: number
const disconnect = vi.fn()
const unobserve = vi.fn()

beforeEach(() => {
  vi.useFakeTimers()
  unmounts = 0
  intersectionInstances = 0
  vi.stubGlobal('IntersectionObserver', class {
    constructor(callback: IntersectionObserverCallback) {
      intersection = callback
      intersectionInstances++
    }
    observe() {}
    unobserve = unobserve
    disconnect = disconnect
  })
  vi.stubGlobal('ResizeObserver', class {
    constructor(callback: ResizeObserverCallback) { resize = callback }
    observe() {}
    unobserve = unobserve
    disconnect = disconnect
  })
  host = document.createElement('main')
  host.className = 'main-scroll'
  document.body.append(host)
})

afterEach(() => {
  app?.unmount()
  app = undefined
  host.remove()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.clearAllMocks()
})

async function setup(count = 1) {
  const enabled = ref(true)
  const content = ref('Original metadata')
  const layoutKey = ref(1)
  const Card = defineComponent({setup() {
    onUnmounted(() => { unmounts++ })
    return () => h('article', [h('button', content.value)])
  }})
  app = createApp({setup: () => () => Array.from({length: count}, (_, id) =>
    h(RetainedItem, {key: id, itemId: id, enabled: enabled.value, layoutKey: layoutKey.value}, () => h(Card)))})
  app.mount(host)
  await nextTick()
  return {enabled, content, layoutKey, el: host.querySelector<HTMLElement>('.retained-item')!}
}

function visibility(el: Element, visible: boolean, height = 318.5) {
  intersection([{target: el, isIntersecting: visible, boundingClientRect: {height}} as IntersectionObserverEntry], {} as IntersectionObserver)
}

function measurement(el: Element, width = 300, height = 318.5) {
  resize([{target: el, contentRect: {width, height}, borderBoxSize: [{blockSize: height}]} as ResizeObserverEntry], {} as ResizeObserver)
}

describe('retained natural-height cards', () => {
  it('releases distant slot components and restores current data in the same layout shell', async () => {
    const {el, content} = await setup()
    measurement(el)
    visibility(el, false)
    await vi.advanceTimersByTimeAsync(500)
    await nextTick()
    expect(unmounts).toBe(1)
    expect(el.style.minHeight).toBe('318.5px')
    expect(el.querySelector('article')).toBeNull()
    expect(el.dataset.itemId).toBe('0') // Keyboard navigation can still find the placeholder.
    content.value = 'Edited while offscreen'
    visibility(el, true)
    await vi.advanceTimersByTimeAsync(500)
    await nextTick()
    expect(host.querySelector('.retained-item')).toBe(el)
    expect(el.style.minHeight).toBe('')
    expect(el.textContent).toBe('Edited while offscreen')
    expect(el.dataset.itemId).toBeUndefined()
  })

  it('keeps focus and drag state alive, then suspends after focus leaves or drag ends', async () => {
    const {el} = await setup()
    el.querySelector('button')!.focus()
    visibility(el, false)
    await vi.advanceTimersByTimeAsync(500)
    await nextTick()
    expect(unmounts).toBe(0)
    el.querySelector('button')!.blur()
    await vi.advanceTimersByTimeAsync(500)
    await nextTick()
    expect(unmounts).toBe(1)
    visibility(el, true)
    await vi.advanceTimersByTimeAsync(500)
    await nextTick()
    el.querySelector('article')!.dispatchEvent(new Event('dragstart', {bubbles: true}))
    visibility(el, false)
    await vi.advanceTimersByTimeAsync(500)
    await nextTick()
    expect(unmounts).toBe(1)
    el.dispatchEvent(new Event('dragend', {bubbles: true}))
    await vi.advanceTimersByTimeAsync(500)
    await nextTick()
    expect(unmounts).toBe(2)
  })

  it('remeasures sleeping cards after width changes rather than keeping stale wrapped heights', async () => {
    const {el} = await setup()
    measurement(el)
    visibility(el, false)
    await vi.advanceTimersByTimeAsync(500)
    await nextTick()
    vi.spyOn(el, 'getBoundingClientRect').mockReturnValue({height: 420} as DOMRect)
    measurement(el, 220)
    await vi.advanceTimersByTimeAsync(500)
    await nextTick()
    await vi.advanceTimersByTimeAsync(500)
    await nextTick()
    expect(el.style.minHeight).toBe('420px')
    expect(el.querySelector('article')).toBeNull()
  })

  it('shares observers and disconnects them when the last shell is removed', async () => {
    await setup(20)
    expect(intersectionInstances).toBe(1)
    app!.unmount()
    app = undefined
    expect(unobserve).toHaveBeenCalledTimes(40)
    expect(disconnect).toHaveBeenCalledTimes(2)
  })

  it('retains the final stretched height of a progressively completed row', async () => {
    const {el} = await setup()
    visibility(el, false, 240)
    measurement(el, 300, 360)
    await vi.advanceTimersByTimeAsync(500)
    await nextTick()
    expect(el.style.minHeight).toBe('360px')
    measurement(el, 300, 390)
    await nextTick()
    expect(el.style.minHeight).toBe('390px')
  })

  it('cancels eviction on a quick return and releases pending timers on disposal', async () => {
    const {el} = await setup()
    visibility(el, false)
    await vi.advanceTimersByTimeAsync(250)
    visibility(el, true)
    await vi.advanceTimersByTimeAsync(500)
    expect(unmounts).toBe(0)
    visibility(el, false)
    app!.unmount()
    app = undefined
    expect(vi.getTimerCount()).toBe(0)
  })

  it('preserves expanded metadata and the context-menu target while offscreen', async () => {
    const {el} = await setup()
    el.querySelector('button')!.setAttribute('aria-expanded', 'true')
    visibility(el, false)
    await vi.advanceTimersByTimeAsync(500)
    expect(unmounts).toBe(0)
    el.querySelector('button')!.removeAttribute('aria-expanded')
    el.querySelector('article')!.classList.add('item--context-target')
    visibility(el, false)
    await vi.advanceTimersByTimeAsync(500)
    expect(unmounts).toBe(0)
  })

  it('drops stale row heights when the parent grid changes columns without changing card width', async () => {
    const {el, layoutKey} = await setup()
    measurement(el, 300, 390)
    visibility(el, false, 390)
    await vi.advanceTimersByTimeAsync(500)
    await nextTick()
    expect(el.style.minHeight).toBe('390px')
    layoutKey.value++
    await nextTick()
    expect(el.querySelector('article')).not.toBeNull()
    expect(el.style.minHeight).toBe('')
    measurement(el, 300, 280)
    visibility(el, false, 280)
    await vi.advanceTimersByTimeAsync(500)
    await nextTick()
    expect(el.style.minHeight).toBe('280px')
  })

  it('does not suspend an unmeasured card, and restores ordinary rendering when disabled', async () => {
    const {el, enabled} = await setup()
    visibility(el, false, 0)
    await vi.advanceTimersByTimeAsync(500)
    await nextTick()
    expect(unmounts).toBe(0)
    measurement(el)
    await vi.advanceTimersByTimeAsync(500)
    await nextTick()
    expect(unmounts).toBe(1)
    enabled.value = false
    await vi.advanceTimersByTimeAsync(500)
    await nextTick()
    expect(host.querySelector('.retained-item')).toBeNull()
    expect(host.querySelector('article')).not.toBeNull()
  })
})
