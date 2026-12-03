/** The part of BrowserWindow this module needs; keeps it testable without Electron. */
export interface VibrancyWindow {
  isDestroyed(): boolean
  setVibrancy(type: 'sidebar' | null): void
  getBackgroundColor(): string
  setBackgroundColor(color: string): void
}

const TRANSPARENT = '#00000000'
const originalBackground = new WeakMap<VibrancyWindow, string>()

/**
 * macOS only: put the system sidebar material behind the page. The page itself decides where it
 * shows (transparent sidebar, opaque content), so the window and web contents background must be
 * clear while it is on; the original background comes back when it is turned off, because the
 * player hides the material to keep the native video surface visible.
 */
export function applyMainWindowVibrancy(
  win: VibrancyWindow | null,
  enabled: unknown,
  platform: NodeJS.Platform = process.platform,
): boolean {
  if (platform !== 'darwin' || !win || win.isDestroyed()) return false
  const on = enabled === true
  if (on) {
    if (!originalBackground.has(win)) originalBackground.set(win, win.getBackgroundColor())
    win.setBackgroundColor(TRANSPARENT)
    win.setVibrancy('sidebar')
    return true
  }
  win.setVibrancy(null)
  const original = originalBackground.get(win)
  if (original !== undefined) {
    win.setBackgroundColor(original)
    originalBackground.delete(win)
  }
  return false
}
