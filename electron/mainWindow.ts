import os from 'os'
import {bindWindowSystemInfo} from './windowSystemInfo'
import path from 'path'
import {
  app,
  BrowserWindow,
  type BrowserWindow as BrowserWindowInstance,
  type BrowserWindowConstructorOptions,
} from 'electron'
import {bindCaptionDoubleClick} from './captionDoubleClick'
import {bindNavigationGuard} from './navigationGuard'
import {notifyHidToTray} from './notifyHidToTray'
import {bindRoundedWindow} from './roundedWindow'
import {emitMainWindowUserFacingState} from './windowFocus'
import type {WindowBoundsKind} from './windowBounds'
import {resolveWindowIconPath} from './windowIcon'

export type MainWindowController = {
  getWindow: () => BrowserWindow | null
  createWindow: () => BrowserWindow
  showMainWindow: () => void
}

export function createMainWindowController(deps: {
  isWindows: boolean
  useWinElectronFrame: boolean
  /** Keep the OS title bar on macOS too (Linux UI preview) instead of the hidden one with traffic lights. */
  useNativeTitleBar?: boolean
  isDevelopment: boolean
  getAppRoot: () => string
  getRendererUrl: (search?: string) => string
  readStoredWindowBounds: (
    kind: WindowBoundsKind,
    fallbackWidth: number,
    fallbackHeight: number,
  ) => {x: number; y: number; width: number; height: number}
  bindWindowBoundsPersistence: (kind: WindowBoundsKind, browserWindow: BrowserWindow) => void
  bindRendererLoadRetry: (webContents: Electron.WebContents, getUrl: () => string) => void
  sendConfigToWindow: (browserWindow: BrowserWindow) => void
  bindZoomChangedListener: (browserWindow: BrowserWindow) => void
  isMaximizedPreferred: () => boolean
  shouldHideOnClose: () => boolean
  resetRevealState: () => void
  bindMainWindowLoadedHandler: (mainWindow: BrowserWindow) => void
  waitForBackend: (port: number, timeoutMs?: number) => Promise<void>
  getBackendPort: () => number
  /** Native video sits under the web view, so the window must be transparent. */
  transparentWindow?: boolean
}): MainWindowController {
  let win: BrowserWindow | null = null

  function getMainWindowOptions(): BrowserWindowConstructorOptions {
    const bounds = deps.readStoredWindowBounds('win', 1280, 720)
    const appRoot = deps.getAppRoot()
    const useWinElectronFrame = deps.useWinElectronFrame
    const macHiddenTitleBar = os.type() === 'Darwin' && !useWinElectronFrame && !deps.useNativeTitleBar
    return {
      show: false,
      x: bounds.x,
      y: bounds.y,
      height: bounds.height,
      width: bounds.width,
      frame: !useWinElectronFrame,
      thickFrame: useWinElectronFrame,
      autoHideMenuBar: useWinElectronFrame,
      titleBarStyle: (macHiddenTitleBar ? 'hidden' : 'default') as 'hidden' | 'default',
      // y=17 puts the ~14pt buttons on the centre line of the 48px header row (y=15 sat them 2pt high).
      trafficLightPosition: macHiddenTitleBar ? {x: 18, y: 17} : undefined,
      backgroundColor: deps.transparentWindow ? '#00000000' : '#333',
      ...(deps.transparentWindow ? {transparent: true} : {}),
      icon: resolveWindowIconPath(appRoot),
      webPreferences: {
        preload: path.join(appRoot, 'electron/preload.js'),
        contextIsolation: true,
        sandbox: true,
        nodeIntegration: false,
        webSecurity: true,
        backgroundThrottling: false,
      },
    }
  }

  function setupMainWindowEvents(mainWindow: BrowserWindow) {
    deps.bindWindowBoundsPersistence('win', mainWindow)

    mainWindow.on('close', (event: Electron.Event) => {
      if (deps.shouldHideOnClose()) {
        event.preventDefault()
        mainWindow.hide()
        notifyHidToTray(mainWindow)
      }
    })

    mainWindow.on('closed', () => {
      if (process.platform !== 'darwin') app.quit()
      else win = null
    })

    mainWindow.on('maximize', () => {
      mainWindow.webContents.send('maximize')
    })
    mainWindow.on('unmaximize', () => {
      mainWindow.webContents.send('unmaximize')
    })
    mainWindow.on('enter-full-screen', () => {
      mainWindow.webContents.send('enter-full-screen')
    })
    mainWindow.on('leave-full-screen', () => {
      mainWindow.webContents.send('leave-full-screen')
    })

    const emitFacing = () => emitMainWindowUserFacingState(mainWindow)
    mainWindow.on('blur', emitFacing)
    mainWindow.on('focus', emitFacing)
    mainWindow.on('show', emitFacing)
    mainWindow.on('hide', emitFacing)
    mainWindow.on('minimize', emitFacing)
    mainWindow.on('restore', emitFacing)
    // macOS Spaces / fullscreen apps: window can stay "alive" but be occluded on another desktop.
    ;(mainWindow as BrowserWindowInstance & {
      on(event: 'occlusion-state-changed', listener: () => void): BrowserWindowInstance
    }).on('occlusion-state-changed', emitFacing)

    deps.bindZoomChangedListener(mainWindow)
    deps.bindMainWindowLoadedHandler(mainWindow)
    mainWindow.webContents.on('did-finish-load', () => {
      deps.sendConfigToWindow(mainWindow)
      if (deps.isDevelopment) {
        // mainWindow.webContents.openDevTools();
      }
    })
  }

  function createWindow() {
    // Allow reveal again when the window is recreated after close (e.g. macOS Dock click).
    deps.resetRevealState()

    win = new BrowserWindow(getMainWindowOptions())
    bindWindowSystemInfo(win.webContents)
    if (deps.isMaximizedPreferred()) {
      win.maximize()
    }
    setupMainWindowEvents(win)
    bindCaptionDoubleClick(win, Boolean(deps.transparentWindow))
    bindRoundedWindow(win, Boolean(deps.transparentWindow))
    bindNavigationGuard(win.webContents, () => deps.getRendererUrl())
    deps.bindRendererLoadRetry(win.webContents, () => deps.getRendererUrl())
    win.loadURL(deps.getRendererUrl())
    return win
  }

  function showMainWindow() {
    if (!win || win.isDestroyed()) {
      void deps.waitForBackend(deps.getBackendPort(), 600000).then(() => createWindow())
      return
    }
    if (win.isMinimized()) win.restore()
    win.show()
    win.focus()
  }

  return {
    getWindow: () => win,
    createWindow,
    showMainWindow,
  }
}
