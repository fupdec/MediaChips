export function canAutoHidePlayerControls(state: {
  active: boolean
  paused: boolean
  mouseOverControls: boolean
  trimMode: boolean
  studioMode: boolean
  markAdding: boolean
}) {
  return state.active && !state.paused
    && !state.mouseOverControls && !state.trimMode && !state.studioMode && !state.markAdding
}

/** Hide the cursor only over a clean frame — keep it while status / up-next overlays are on screen. */
export function shouldHidePlayerCursor(state: {
  controlsVisible: boolean
  hasStatusOverlay: boolean
  hasUpNext: boolean
}) {
  return !state.controlsVisible && !state.hasStatusOverlay && !state.hasUpNext
}
