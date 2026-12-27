import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {effectScope, ref} from 'vue'
import {useLingering} from './useLingering'

describe('useLingering', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  const setup = () => {
    const active = ref(false)
    const scope = effectScope()
    const present = scope.run(() => useLingering(active, 200))!
    return {active, present, scope}
  }

  it('starts with the element and outlives it by the given time', () => {
    const {active, present} = setup()
    expect(present.value).toBe(false)
    active.value = true
    expect(present.value).toBe(true)
    active.value = false
    vi.advanceTimersByTime(199)
    expect(present.value).toBe(true)
    vi.advanceTimersByTime(1)
    expect(present.value).toBe(false)
  })

  it('is not cut off by an earlier leave after coming back', () => {
    const {active, present} = setup()
    active.value = true
    active.value = false
    vi.advanceTimersByTime(100)
    active.value = true
    vi.advanceTimersByTime(500)
    expect(present.value).toBe(true)
  })

  it('drops its timer with the scope', () => {
    const {active, scope} = setup()
    active.value = true
    active.value = false
    scope.stop()
    expect(vi.getTimerCount()).toBe(0)
  })
})
