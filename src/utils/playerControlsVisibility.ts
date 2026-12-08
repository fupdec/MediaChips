export function canAutoHidePlayerControls(state: {
  active: boolean
  paused: boolean
  mouseOverControls: boolean
  trimMode: boolean
  studioMode: boolean
  markAdding: boolean
  fullscreen: boolean
  /**
   * Separate Electron player window under a transparent web layer:
   * windowed mouse hit-testing is flaky there, so only auto-hide in fullscreen.
   * The in-app HTML5 dialog can still idle-hide while windowed.
   */
  fragilePointerSurface?: boolean
}) {
  const modeOk = state.fullscreen || !state.fragilePointerSurface
  return state.active && modeOk && !state.paused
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

/**
 * The control chrome uses pointer-events:none with hit targets only on the timeline/buttons,
 * so mouseenter/leave on the card miss the gradient and gaps. Treat the whole chrome rect
 * (and open player menus) as "over controls" so auto-hide does not fire under the cursor.
 */
export function isPointerOverPlayerControls(
  clientX: number,
  clientY: number,
  controlsEl: Element | null | undefined,
): boolean {
  if (!controlsEl) return false
  const rect = controlsEl.getBoundingClientRect()
  return clientX >= rect.left && clientX <= rect.right
    && clientY >= rect.top && clientY <= rect.bottom
}

/** Settings / file menus use content-class="player-menu-card" and stay open after the pointer leaves the bar. */
export function isPlayerChromeMenuOpen(root: ParentNode | Document = document): boolean {
  return Boolean(root.querySelector('.v-overlay--active .player-menu-card'))
}
