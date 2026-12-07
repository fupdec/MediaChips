/**
 * Safety net for macOS `quitAndInstall`.
 *
 * Squirrel.Mac installs the update by closing every window and then terminating the app. If anything
 * cancels a window close on the way (hide-to-tray, a vetoing close handler, a window created during
 * shutdown), Electron silently drops the restart and the app keeps running with the update pending.
 * ShipIt is already waiting for the process to exit (it is armed as soon as the update is staged), so a
 * plain `app.quit()` still installs the update. Arm this when `before-quit-for-update` fires.
 */
export type UpdateQuitWatchdogDeps = {
  quit: () => void
  log: (message: string) => void
  setTimer: (callback: () => void, ms: number) => { unref?: () => void } | unknown
  clearTimer: (handle: unknown) => void
  timeoutMs?: number
}

export const UPDATE_QUIT_TIMEOUT_MS = 8_000

export function createUpdateQuitWatchdog(deps: UpdateQuitWatchdogDeps) {
  let handle: unknown = null
  let exiting = false

  function arm(): void {
    if (handle || exiting) return
    const timeoutMs = deps.timeoutMs ?? UPDATE_QUIT_TIMEOUT_MS
    handle = deps.setTimer(() => {
      handle = null
      if (exiting) return
      deps.log(`[updater] app still running ${timeoutMs}ms after quitAndInstall; forcing app.quit() so the staged update installs`)
      deps.quit()
    }, timeoutMs)
  }

  /** Call on `will-quit`: the app is really exiting, nothing to rescue. */
  function markExiting(): void {
    exiting = true
    if (handle) {
      deps.clearTimer(handle)
      handle = null
    }
  }

  return {arm, markExiting, isArmed: () => handle !== null}
}
