import {afterEach, expect, it, vi} from 'vitest'
import {isAboveEdge, observeScrollEdge} from './scrollEdge'

const entry = (isIntersecting: boolean, height = 1) => ({
  isIntersecting, boundingClientRect: {height} as DOMRectReadOnly,
})

afterEach(() => { vi.unstubAllGlobals() })

it('counts an element as above the line only when it is laid out', () => {
  expect(isAboveEdge(entry(true))).toBe(false)
  expect(isAboveEdge(entry(false))).toBe(true)
  expect(isAboveEdge(entry(false, 0))).toBe(false)
})

it('watches a line below the scroller top and ignores the bottom edge', () => {
  let options: IntersectionObserverInit | undefined
  let notify!: (entries: unknown[]) => void
  const disconnect = vi.fn()
  vi.stubGlobal('IntersectionObserver', class {
    constructor(callback: (entries: unknown[]) => void, init: IntersectionObserverInit) {
      notify = callback
      options = init
    }
    observe() {}
    disconnect = disconnect
  })
  const onChange = vi.fn()
  const stop = observeScrollEdge(document.createElement('div'), 56, onChange)
  expect(options?.rootMargin).toBe('-56px 0px 100000px 0px')

  // Several crossings in one frame: only the last one counts.
  notify([entry(false), entry(true)])
  expect(onChange.mock.calls).toEqual([[false]])
  stop()
  expect(disconnect).toHaveBeenCalledOnce()
})
