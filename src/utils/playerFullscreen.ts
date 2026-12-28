/**
 * Toggles the player's fullscreen flag together with the document.
 * The target is fixed up front: `fullscreenchange` / `leave-full-screen` may reset the flag while
 * the exit is still pending, and negating it afterwards would mark a windowed player as fullscreen.
 */
export async function togglePlayerFullscreen(deps: {
  isFullscreen: () => boolean
  setFullscreen: (value: boolean) => void
  enter: () => Promise<void> | void
  exit: () => Promise<void> | void
}): Promise<void> {
  if (deps.isFullscreen()) {
    await deps.exit()
    deps.setFullscreen(false)
    return
  }
  deps.setFullscreen(true)
  try {
    await deps.enter()
  } catch (error) {
    deps.setFullscreen(false)
    console.warn('Failed to enter player fullscreen', error)
  }
}
