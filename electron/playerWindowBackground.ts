import {getPlayerFrame} from './playerFrame'

/** Opaque black fill for the Windows frame / opaque HTML5 player shell. */
export const PLAYER_WINDOW_BACKGROUND = '#000000'

/** Fully clear fill so native mpv under Chromium stays visible. */
export const PLAYER_WINDOW_CLEAR = '#00000000'

export type PlayerBackgroundWindow = {
  isDestroyed(): boolean
  getBackgroundColor(): string
  setBackgroundColor(color: string): void
}

/** Windows created with `transparent: true` for native video under the page. */
const clearPlayerWindows = new WeakSet<object>()

/** Remember that this BrowserWindow must stay fully clear (native mpv under Chromium). */
export function markPlayerWindowClear(win: object): void {
  clearPlayerWindows.add(win)
}

/** Electron stores transparent fills as #AARRGGBB with alpha 00 (also rgba(...,0)). */
export function isFullyTransparentColor(color: string): boolean {
  const value = color.trim().toLowerCase()
  if (value === 'transparent' || value === '#0000') return true
  if (/^#[0-9a-f]{8}$/.test(value)) return value.slice(1, 3) === '00'
  const rgba = value.match(/^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*([\d.]+))?\s*\)$/)
  if (rgba) return Number(rgba[4] ?? 1) === 0
  return false
}

/**
 * Keep the separate player window's system fill correct after theme sync.
 * Native-video overlays must stay fully clear — light theme / nativeTheme must never
 * opaque them (black or white both hide the picture under Chromium).
 * The Windows frame (when present) stays black for letterboxing behind the overlay.
 */
export function lockPlayerWindowBackground(overlay: PlayerBackgroundWindow | null): void {
  if (!overlay || overlay.isDestroyed()) return
  const frame = getPlayerFrame(overlay as Parameters<typeof getPlayerFrame>[0])
  if (frame && !frame.window.isDestroyed()) {
    frame.window.setBackgroundColor(PLAYER_WINDOW_BACKGROUND)
  }
  if (
    clearPlayerWindows.has(overlay)
    || frame
    || isFullyTransparentColor(overlay.getBackgroundColor())
  ) {
    overlay.setBackgroundColor(PLAYER_WINDOW_CLEAR)
    return
  }
  overlay.setBackgroundColor(PLAYER_WINDOW_BACKGROUND)
}

