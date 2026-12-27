import {
  app,
  BrowserWindow,
  ipcMain,
  Notification,
  shell,
  type IpcMainInvokeEvent,
} from 'electron'
import {emitMainWindowUserFacingState, isBrowserWindowUserFacing} from './windowFocus'
import {resolveRelaunchExecPath} from './relaunchExecPath'
import {resolveChromeWindow} from './playerFrame'
import {getSidebarWallpaperBackdrop} from './desktopWallpaper'
import {applyMainWindowVibrancy} from './mainWindowVibrancy'
import {applyNativeThemeSource} from './nativeThemeSource'
import {lockPlayerWindowBackground} from './playerWindowBackground'
import {evaluateFileServe} from '../api/services/fileServePolicy'
import {isBrowsableServePath, realPathOrSelf} from '../api/services/servePathAccess'
import {isPathInside} from '../api/utils/isPathInside'
import os from 'os'

function isAllowedRevealPath(target: string): boolean {
  if (!target || !evaluateFileServe(target).allowed) return false
  if (isBrowsableServePath(target)) return true
  return isPathInside(os.homedir(), realPathOrSelf(target))
}

/** Exit code scripts/electron-dev.mjs treats as "start Electron again" (keep in sync with it). */
const DEV_RELAUNCH_EXIT_CODE = 75

export {emitMainWindowUserFacingState, isBrowserWindowUserFacing}
export {resolveRelaunchExecPath}

export function registerWindowChromeIpc(deps: {
  getMainWindow: () => BrowserWindow | null
  getPlayerWindow: () => BrowserWindow | null
  focusMainWindow: () => void
  setWebContentsZoomFactor: (webContents: Electron.WebContents, factor: unknown) => number
  /** Stop API child / other resources before quit so the relaunched instance can bind the port. */
  beforeRelaunch?: () => void
  /** Restart the local API child and wait until /api/ping succeeds. */
  restartBackend?: () => Promise<boolean>
}) {
  ipcMain.handle('setZoomFactor', (event: IpcMainInvokeEvent, factor: unknown) => {
    const browserWindow = BrowserWindow.fromWebContents(event.sender)
    if (!browserWindow || browserWindow.isDestroyed()) return 1
    return deps.setWebContentsZoomFactor(browserWindow.webContents, factor)
  })

  ipcMain.handle('getZoomFactor', (event: IpcMainInvokeEvent) => {
    const browserWindow = BrowserWindow.fromWebContents(event.sender)
    if (!browserWindow || browserWindow.isDestroyed()) return 1
    return browserWindow.webContents.getZoomFactor()
  })

  ipcMain.handle('toggleDevTools', () => {
    if (app.isPackaged) return
    const win = deps.getMainWindow()
    if (win && !win.isDestroyed()) {
      win.webContents.toggleDevTools()
    }
  })

  ipcMain.handle('maximize', (_event: IpcMainInvokeEvent, args: unknown) => {
    if (args === 'player') {
      resolveChromeWindow(deps.getPlayerWindow())?.maximize()
    } else {
      deps.getMainWindow()?.maximize()
    }
  })

  ipcMain.handle('unmaximize', (_event: IpcMainInvokeEvent, args: unknown) => {
    if (args === 'player') {
      resolveChromeWindow(deps.getPlayerWindow())?.unmaximize()
    } else {
      deps.getMainWindow()?.unmaximize()
    }
  })

  ipcMain.handle('minimize', (_event: IpcMainInvokeEvent, args: unknown) => {
    if (args === 'player') {
      resolveChromeWindow(deps.getPlayerWindow())?.minimize()
    } else {
      deps.getMainWindow()?.minimize()
    }
  })

  ipcMain.handle('focusMainWindow', () => {
    const win = deps.getMainWindow()
    if (!win || win.isDestroyed()) return false
    if (win.isMinimized()) win.restore()
    win.show()
    win.focus()
    return true
  })

  ipcMain.handle('isMainWindowFocused', () => {
    return isBrowserWindowUserFacing(deps.getMainWindow())
  })

  ipcMain.handle('setMainWindowVibrancy', (event: IpcMainInvokeEvent, enabled: unknown) => {
    const win = deps.getMainWindow()
    // Only the main window's own page may change its material.
    if (!win || win.isDestroyed() || event.sender !== win.webContents) return false
    return applyMainWindowVibrancy(win, enabled)
  })

  ipcMain.handle('getSidebarWallpaperBackdrop', (event: IpcMainInvokeEvent) => {
    const win = deps.getMainWindow()
    if (!win || win.isDestroyed() || event.sender !== win.webContents) return null
    return getSidebarWallpaperBackdrop(win)
  })

  // Process-wide: any renderer may sync, so sidebar vibrancy/Acrylic tracks app theme.
  ipcMain.handle('setNativeThemeSource', (_event: IpcMainInvokeEvent, source: unknown) => {
    const applied = applyNativeThemeSource(source)
    // Light theme must not bleach the player window fill behind video.
    if (applied) lockPlayerWindowBackground(deps.getPlayerWindow())
    return applied
  })

  ipcMain.handle('showOsNotification', (_event: IpcMainInvokeEvent, raw: unknown) => {
    const payload = (raw && typeof raw === 'object') ? raw as Record<string, unknown> : {}
    const title = String(payload.title || '').trim() || 'MediaChips'
    const body = String(payload.body || '').trim()
    const silent = Boolean(payload.silent)

    if (!Notification.isSupported()) {
      return {success: false, supported: false, error: 'Notifications are not supported'}
    }

    try {
      const notification = new Notification({
        title,
        body,
        silent,
      })
      const revealPath = String(payload.revealPath || '').trim()
      notification.on('click', () => {
        deps.focusMainWindow()
        if (revealPath && isAllowedRevealPath(revealPath)) {
          try {
            shell.showItemInFolder(revealPath)
          } catch (error) {
            console.warn('Failed to reveal exported file from OS notification:', error)
          }
        }
      })
      notification.show()
      return {success: true, supported: true}
    } catch (error) {
      return {
        success: false,
        supported: true,
        error: error instanceof Error ? error.message : String(error),
      }
    }
  })

  ipcMain.handle('setDockBadge', (_event: IpcMainInvokeEvent, raw: unknown) => {
    const count = typeof raw === 'number'
      ? raw
      : Number((raw as {count?: unknown} | null)?.count ?? 0)
    const normalized = Number.isFinite(count) ? Math.max(0, Math.floor(count)) : 0

    if (process.platform === 'darwin' && app.dock) {
      app.dock.setBadge(normalized > 0 ? String(normalized) : '')
      return true
    }

    // Windows overlay badge is limited; keep API no-op success so renderer can call unconditionally.
    return true
  })

  ipcMain.handle('setProgressBar', (_event: IpcMainInvokeEvent, raw: unknown) => {
    const win = deps.getMainWindow()
    if (!win || win.isDestroyed()) return false

    let value: number | null = null
    if (typeof raw === 'number') {
      value = raw
    } else if (raw && typeof raw === 'object' && 'value' in (raw as object)) {
      const next = (raw as {value: unknown}).value
      value = next == null ? null : Number(next)
    }

    if (value == null || !Number.isFinite(value) || value < 0) {
      win.setProgressBar(-1)
      return true
    }

    win.setProgressBar(Math.min(1, Math.max(0, value)))
    return true
  })

  ipcMain.handle('relaunch', () => {
    try {
      deps.beforeRelaunch?.()
    } catch (error) {
      console.warn('beforeRelaunch failed:', error)
    }
    // Under `npm run electron` the dev launcher owns the process (and Vite): ask it to start Electron
    // again instead of relaunching on our own, which would leave the new instance without Vite.
    if (process.env.MEDIA_CHIPS_DEV_LAUNCHER === '1') {
      app.once('will-quit', () => app.exit(DEV_RELAUNCH_EXIT_CODE))
      app.quit()
      return
    }
    app.relaunch({
      execPath: resolveRelaunchExecPath(),
      args: process.argv.slice(1),
    })
    app.quit()
  })

  ipcMain.handle('restart-backend', async () => {
    if (!deps.restartBackend) {
      return {ok: false, error: 'restartBackend is not configured'}
    }
    try {
      const ok = await deps.restartBackend()
      return {ok}
    } catch (error) {
      return {
        ok: false,
        error: error instanceof Error ? error.message : String(error),
      }
    }
  })

  ipcMain.handle('toggleMainFullscreen', () => {
    const win = deps.getMainWindow()
    if (!win || win.isDestroyed()) return false
    win.setFullScreen(!win.isFullScreen())
    return win.isFullScreen()
  })

  ipcMain.handle('isMainFullscreen', () => {
    const win = deps.getMainWindow()
    if (!win || win.isDestroyed()) return false
    return win.isFullScreen()
  })
}

