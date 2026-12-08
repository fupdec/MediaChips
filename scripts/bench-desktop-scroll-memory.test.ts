import {describe, expect, it} from 'vitest'
import {scrollProgress, scrollStopReason} from './bench-desktop-scroll-memory.mjs'

describe('scrollStopReason', () => {
  it('stops at the requested absolute progress', () => {
    expect(scrollStopReason(180, 190000, 600, 420)).toBe('target')
    expect(scrollStopReason(180, 190000, 600, 400)).toBe(null)
    expect(scrollProgress(420, 180)).toBe(600)
  })

  it('stops when the library is exhausted before the target', () => {
    expect(scrollStopReason(120, 120, 600, 0)).toBe('exhausted')
  })
})
