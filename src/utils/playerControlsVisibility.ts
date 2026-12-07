export function canAutoHidePlayerControls(state: {
  active: boolean
  fullscreen: boolean
  paused: boolean
  mouseOverControls: boolean
  trimMode: boolean
  studioMode: boolean
  markAdding: boolean
}) {
  return state.active && state.fullscreen && !state.paused
    && !state.mouseOverControls && !state.trimMode && !state.studioMode && !state.markAdding
}
