import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {effectScope, type EffectScope} from 'vue'
import {OUTSIDE_CLOSE_HINT_MS, useOutsideCloseHint} from '@/composable/useOutsideCloseHint'
import {PLAYER_OUTSIDE_DOUBLE_CLICK_MS} from '@/utils/playerOutsideClose'

describe('useOutsideCloseHint', () => {
  let scope: EffectScope
  let hint: ReturnType<typeof useOutsideCloseHint>

  beforeEach(() => {
    vi.useFakeTimers()
    scope = effectScope()
    hint = scope.run(() => useOutsideCloseHint())!
  })

  afterEach(() => {
    scope.stop()
    vi.useRealTimers()
  })

  it('appears after the double-click window and then goes away', () => {
    hint.show()
    expect(hint.visible.value).toBe(false)
    vi.advanceTimersByTime(PLAYER_OUTSIDE_DOUBLE_CLICK_MS)
    expect(hint.visible.value).toBe(true)
    vi.advanceTimersByTime(OUTSIDE_CLOSE_HINT_MS)
    expect(hint.visible.value).toBe(false)
  })

  it('never appears when a second click closes the dialog', () => {
    hint.show()
    vi.advanceTimersByTime(PLAYER_OUTSIDE_DOUBLE_CLICK_MS - 1)
    hint.hide()
    vi.advanceTimersByTime(OUTSIDE_CLOSE_HINT_MS)
    expect(hint.visible.value).toBe(false)
  })

  it('stays longer when the scrim is clicked again', () => {
    hint.show()
    vi.advanceTimersByTime(PLAYER_OUTSIDE_DOUBLE_CLICK_MS + OUTSIDE_CLOSE_HINT_MS - 1)
    hint.show()
    vi.advanceTimersByTime(OUTSIDE_CLOSE_HINT_MS - 1)
    expect(hint.visible.value).toBe(true)
    vi.advanceTimersByTime(1)
    expect(hint.visible.value).toBe(false)
  })

  it('drops a pending hint with its scope', () => {
    hint.show()
    scope.stop()
    vi.advanceTimersByTime(PLAYER_OUTSIDE_DOUBLE_CLICK_MS)
    expect(hint.visible.value).toBe(false)
  })
})
