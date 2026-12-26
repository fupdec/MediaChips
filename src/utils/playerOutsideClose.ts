/** Max gap between the two scrim clicks that close the playing HTML player. */
export const PLAYER_OUTSIDE_DOUBLE_CLICK_MS = 400

/** Vuetify `animateClick` duration on a persistent overlay. */
export const PLAYER_CLICK_SHAKE_MS = 150

export function createDelayedClose(options: {
  delayMs: number
  close: () => void
  schedule?: (fn: () => void, ms: number) => ReturnType<typeof setTimeout>
  cancelSchedule?: (id: ReturnType<typeof setTimeout>) => void
}) {
  const schedule = options.schedule ?? ((fn, ms) => setTimeout(fn, ms))
  const cancelSchedule = options.cancelSchedule ?? ((id) => clearTimeout(id))
  let timer: ReturnType<typeof setTimeout> | null = null

  return {
    request() {
      if (timer != null) return
      timer = schedule(() => {
        timer = null
        options.close()
      }, options.delayMs)
    },
    cancel() {
      if (timer == null) return
      cancelSchedule(timer)
      timer = null
    },
  }
}

export function createOutsideDoubleClickCloser(options: {
  windowMs?: number
  now?: () => number
} = {}) {
  const windowMs = options.windowMs ?? PLAYER_OUTSIDE_DOUBLE_CLICK_MS
  const now = options.now ?? (() => Date.now())
  let lastAt = 0

  return {
    /** True on the second click inside the double-click window. */
    registerClick(): boolean {
      const at = now()
      if (lastAt && at - lastAt <= windowMs) {
        lastAt = 0
        return true
      }
      lastAt = at
      return false
    },
    reset() {
      lastAt = 0
    },
  }
}

/**
 * Paused + windowed already closes on a single scrim click (dialog is not persistent).
 * While playing, only a double-click on the scrim should stop playback.
 * Fullscreen has no usable scrim, and Escape already leaves it first.
 */
export function shouldCloseHtmlPlayerOnOutsideClick(options: {
  paused: boolean
  fullscreen: boolean
  isDoubleClick: boolean
}): boolean {
  if (options.fullscreen || options.paused) return false
  return options.isDoubleClick
}
