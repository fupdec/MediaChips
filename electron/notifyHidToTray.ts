import type {BrowserWindow} from 'electron'

/** Tell the renderer the main window was hidden into the tray (first-run toast). */
export function notifyHidToTray(win: BrowserWindow | null | undefined): void {
  if (!win || win.isDestroyed()) return
  try {
    win.webContents.send('hid-to-tray')
  } catch (error) {
    console.warn('hid-to-tray notify failed:', error)
  }
}
