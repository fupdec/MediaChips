import {onScopeDispose, ref} from 'vue'
import {PLAYER_OUTSIDE_DOUBLE_CLICK_MS} from '@/utils/playerOutsideClose'

/** How long the hint stays on the scrim. */
export const OUTSIDE_CLOSE_HINT_MS = 3000

/**
 * Visibility of the "double-click to close" hint after a blocked scrim click.
 * It waits out the double-click window, so people who already double-click never see it flash.
 */
export function useOutsideCloseHint() {
  const visible = ref(false)
  let timer: ReturnType<typeof setTimeout> | undefined

  const hide = () => {
    clearTimeout(timer)
    visible.value = false
  }

  const scheduleHide = () => {
    clearTimeout(timer)
    timer = setTimeout(hide, OUTSIDE_CLOSE_HINT_MS)
  }

  const show = () => {
    if (visible.value) {
      scheduleHide()
      return
    }
    clearTimeout(timer)
    timer = setTimeout(() => {
      visible.value = true
      scheduleHide()
    }, PLAYER_OUTSIDE_DOUBLE_CLICK_MS)
  }

  onScopeDispose(hide)

  return {visible, show, hide}
}
