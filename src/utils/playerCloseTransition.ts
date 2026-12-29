import {ref} from 'vue'

/** Longest wait for the dialog: a hidden or minimized window may never report the end of its animation. */
export const PLAYER_CLOSE_FALLBACK_MS = 600

/**
 * Lets the player dialog animate out with its last picture. Dropping the source or resetting the
 * state first would flash a black frame (and resize an audio player) in a dialog still on screen.
 */
export function createPlayerCloseTransition(fallbackMs = PLAYER_CLOSE_FALLBACK_MS) {
  const closing = ref(false)
  let pending: Promise<boolean> | null = null
  let settle: ((left: boolean) => void) | null = null

  /** Hides the dialog; true once it has left, false when a new video was opened meanwhile. */
  const start = (): Promise<boolean> => {
    if (pending) return pending
    closing.value = true
    pending = new Promise<boolean>((resolve) => {
      const timer = setTimeout(() => settle?.(true), fallbackMs)
      settle = (left) => {
        clearTimeout(timer)
        settle = null
        pending = null
        resolve(left)
      }
    })
    return pending
  }
  const finish = () => settle?.(true)
  const cancel = () => {
    closing.value = false
    settle?.(false)
  }
  /** The player is inactive now, so the dialog no longer needs hiding. */
  const reset = () => { closing.value = false }

  return {closing, start, finish, cancel, reset}
}
