import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {effectScope, nextTick, ref, type EffectScope} from 'vue'
import {useOutsideDoubleClickClose} from '@/composable/useOutsideDoubleClickClose'
import {PLAYER_CLICK_SHAKE_MS, PLAYER_OUTSIDE_DOUBLE_CLICK_MS} from '@/utils/playerOutsideClose'

describe('useOutsideDoubleClickClose', () => {
  const enabled = ref(true)
  const close = vi.fn()
  let scope: EffectScope
  let dialog: ReturnType<typeof useOutsideDoubleClickClose>

  beforeEach(() => {
    vi.useFakeTimers()
    enabled.value = true
    close.mockClear()
    scope = effectScope()
    dialog = scope.run(() => useOutsideDoubleClickClose({enabled: () => enabled.value, close}))!
  })

  afterEach(() => {
    scope.stop()
    vi.useRealTimers()
  })

  it('only hints after a single click', () => {
    dialog.onClickOutside()
    vi.advanceTimersByTime(PLAYER_OUTSIDE_DOUBLE_CLICK_MS)
    expect(dialog.hintVisible.value).toBe(true)
    expect(close).not.toHaveBeenCalled()
  })

  it('closes on a double-click once the shake is over, without a hint', () => {
    dialog.onClickOutside()
    dialog.onClickOutside()
    expect(close).not.toHaveBeenCalled()
    vi.advanceTimersByTime(PLAYER_CLICK_SHAKE_MS)
    expect(close).toHaveBeenCalledTimes(1)
    vi.advanceTimersByTime(PLAYER_OUTSIDE_DOUBLE_CLICK_MS)
    expect(dialog.hintVisible.value).toBe(false)
  })

  it('does nothing while closing is not allowed', () => {
    enabled.value = false
    dialog.onClickOutside()
    dialog.onClickOutside()
    vi.advanceTimersByTime(PLAYER_OUTSIDE_DOUBLE_CLICK_MS)
    expect(close).not.toHaveBeenCalled()
    expect(dialog.hintVisible.value).toBe(false)
  })

  it('takes the hint away when closing becomes unavailable', async () => {
    dialog.onClickOutside()
    vi.advanceTimersByTime(PLAYER_OUTSIDE_DOUBLE_CLICK_MS)
    enabled.value = false
    await nextTick()
    expect(dialog.hintVisible.value).toBe(false)
  })
})
