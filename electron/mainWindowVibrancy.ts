import os from 'os'

/** The part of BrowserWindow this module needs; keeps it testable without Electron. */
export interface VibrancyWindow {
  isDestroyed(): boolean
  setVibrancy?(type: 'under-window' | 'sidebar' | null): void
  setBackgroundMaterial?(material: 'auto' | 'none' | 'mica' | 'acrylic' | 'tabbed'): void
  getBackgroundColor(): string
  setBackgroundColor(color: string): void
}

const TRANSPARENT = '#00000000'
const originalBackground = new WeakMap<VibrancyWindow, string>()

/** Windows 11 22H2+ — Electron's setBackgroundMaterial is a no-op or fails earlier. */
export function supportsWindowsSidebarMaterial(
  platform: NodeJS.Platform = process.platform,
  release: string = os.release(),
): boolean {
  if (platform !== 'win32') return false
  const parts = release.split('.')
  const build = Number(parts[2])
  return Number.isFinite(build) && build >= 22621
}

function rememberBackground(win: VibrancyWindow) {
  if (!originalBackground.has(win)) originalBackground.set(win, win.getBackgroundColor())
}

function restoreBackground(win: VibrancyWindow) {
  const original = originalBackground.get(win)
  if (original !== undefined) {
    win.setBackgroundColor(original)
    originalBackground.delete(win)
  }
}

/**
 * Live system backdrop behind the page (real desktop / windows behind the glass).
 * macOS: NSVisualEffectView via setVibrancy('under-window') — blurs the desktop behind the window
 * (sidebar material alone often reads as a flat grey wash once Chromium paints over it).
 * Windows 11 22H2+: Acrylic via setBackgroundMaterial.
 * The renderer keeps a frosted drawer tint and an opaque content column so flex layout stays stable.
 */
export function applyMainWindowVibrancy(
  win: VibrancyWindow | null,
  enabled: unknown,
  platform: NodeJS.Platform = process.platform,
  release: string = os.release(),
): boolean {
  if (!win || win.isDestroyed()) return false
  const on = enabled === true

  if (platform === 'darwin') {
    if (typeof win.setVibrancy !== 'function') return false
    if (on) {
      rememberBackground(win)
      win.setBackgroundColor(TRANSPARENT)
      // under-window samples whatever is behind the window (desktop / other apps).
      win.setVibrancy('under-window')
      return true
    }
    win.setVibrancy(null)
    restoreBackground(win)
    return false
  }

  if (platform === 'win32') {
    if (!supportsWindowsSidebarMaterial(platform, release)) return false
    if (typeof win.setBackgroundMaterial !== 'function') return false
    try {
      if (on) {
        rememberBackground(win)
        // Clear fill so Acrylic samples the desktop; do not flip BrowserWindow.transparent.
        win.setBackgroundColor(TRANSPARENT)
        win.setBackgroundMaterial('acrylic')
        return true
      }
      win.setBackgroundMaterial('none')
      restoreBackground(win)
      return false
    } catch {
      restoreBackground(win)
      return false
    }
  }

  return false
}
