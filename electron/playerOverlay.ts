import type {BrowserWindow} from 'electron'
import {getPlayerFrame} from './playerFrame'

/** Separate player BrowserWindows (macOS single window, Windows transparent overlay). */
const playerOverlays = new WeakSet<object>()

/** Remember the HTML player window so mpv never attaches to the main library window. */
export function registerPlayerOverlay(win: object): void {
  playerOverlays.add(win)
}

export function isPlayerOverlayWindow(win: BrowserWindow | null | undefined): boolean {
  if (!win) return false
  return playerOverlays.has(win) || Boolean(getPlayerFrame(win))
}
