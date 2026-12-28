import os from 'os'
import {bindWindowSystemInfo} from './windowSystemInfo'
import {bindCaptionDoubleClick} from './captionDoubleClick'
import {bindNavigationGuard} from './navigationGuard'
import {bindRoundedWindow} from './roundedWindow'
import {bindPlayerFrame, createPlayerFrame, overlayWindowOptions, type PlayerFrame} from './playerFrame'
import path from 'path'
import {
  BrowserWindow,
  ipcMain,
  type BrowserWindowConstructorOptions,
  type IpcMainEvent,
} from 'electron'
import type {WindowBoundsKind} from './windowBounds'
import {resolveWindowIconPath} from './windowIcon'
import {markPlayerWindowClear} from './playerWindowBackground'
import {registerPlayerOverlay} from './playerOverlay'

const FULLSCREEN_EXIT_TIMEOUT_MS = 2000

export type PlayerWindowController = {
  getWindow: () => BrowserWindow | null
  createPlayerWindow: () => BrowserWindow
  destroyPlayerWindow: () => void
  schedulePlayerWarmup: () => void
  stopPlayerPlayback: () => void
  /** Stop playback and hide the window; `onHidden` runs once it is off the screen. */
  closePlayer: (onHidden?: () => void) => void
  registerIpc: () => void
}

export function createPlayerWindowController(deps: {
  isWindows: boolean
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
  isPlayerMaximizedPreferred: () => boolean
  isMainWindowRevealed: () => boolean
  /** While the app quits the window must really close instead of being hidden for the next video. */
  isQuitting: () => boolean
  /** Native video sits under the web view, so the window must be transparent. */
  transparentWindow?: boolean
}): PlayerWindowController {
  let player: BrowserWindow | null = null
  /** Windows native player: the system-decorated window the transparent player window sits on. */
  const useFrame = deps.isWindows && Boolean(deps.transparentWindow)
  let frame: PlayerFrame | null = null
  let pendingPlayerPayload: unknown = null
  let isPlayerRendererReady = false
  let playerWarmupTimer: ReturnType<typeof setTimeout> | null = null
  let suppressPlayerWarmup = false
  let cancelPendingHide: (() => void) | null = null

  function getPlayerWindowOptions(): BrowserWindowConstructorOptions {
    const bounds = deps.readStoredWindowBounds('player', 1280, 720)
    const appRoot = deps.getAppRoot()
    return {
      frame: false,
      thickFrame: deps.isWindows,
      show: false,
      x: bounds.x,
      y: bounds.y,
      height: bounds.height,
      width: bounds.width,
      titleBarStyle: 'hidden',
      trafficLightPosition: os.type() === 'Darwin' ? {x: 12, y: 8} : undefined,
      backgroundColor: deps.transparentWindow ? '#00000000' : '#000000',
      ...(deps.transparentWindow ? {transparent: true} : {}),
      icon: resolveWindowIconPath(appRoot),
      webPreferences: {
        preload: path.join(appRoot, 'electron/preload.js'),
        contextIsolation: true,
        sandbox: true,
        nodeIntegration: false,
        webSecurity: true,
        backgroundThrottling: false,
        // Windows frame mode: fullscreen is applied to the frame, not to this window.
        disableHtmlFullscreenWindowResize: useFrame,
      },
    }
  }

  function stopPlayerPlayback() {
    pendingPlayerPayload = null
    if (player && !player.isDestroyed()) {
      player.webContents.send('stop-playing-video')
    }
  }

  /**
   * Show the window, restoring the maximized state. `maximize()` also shows a hidden window, so it
   * must not run for the warm-up window created in the background (it would pop up on its own).
   */
  function showPlayerWindow(browserWindow: BrowserWindow) {
    // Another video was opened while the window was still leaving full screen to be hidden.
    cancelPendingHide?.()
    sendVisibility(browserWindow, true)
    if (frame && !frame.window.isDestroyed()) {
      const frameWindow = frame.window
      if (frameWindow.isMinimized()) frameWindow.restore()
      if (frameWindow.isVisible() && browserWindow.isVisible()) return
      if (deps.isPlayerMaximizedPreferred() && !frameWindow.isMaximized()) frameWindow.maximize()
      frameWindow.show()
      if (!frame.nativeSync) browserWindow.setBounds(frameWindow.getContentBounds())
      browserWindow.show()
      return
    }
    // A minimized window counts as visible on Windows and stays in the taskbar without this.
    if (browserWindow.isMinimized()) browserWindow.restore()
    if (browserWindow.isVisible()) return
    if (deps.isPlayerMaximizedPreferred() && !browserWindow.isMaximized()) browserWindow.maximize()
    browserWindow.show()
  }

  function deliverPlayerPayload(data: unknown) {
    if (!player || player.isDestroyed()) return

    deps.sendConfigToWindow(player)
    player.webContents.send('play-video', data)
    showPlayerWindow(player)
    player.focus()
  }

  function schedulePlayerWarmup() {
    if (playerWarmupTimer || !deps.isMainWindowRevealed()) return

    playerWarmupTimer = setTimeout(() => {
      playerWarmupTimer = null
      if (!player || player.isDestroyed()) {
        createPlayerWindow()
      }
    }, 30_000)
  }

  function sendVisibility(browserWindow: BrowserWindow, visible: boolean) {
    if (!browserWindow.isDestroyed()) browserWindow.webContents.send(visible ? 'focus' : 'blur')
  }

  function setupPlayerWindowEvents(browserWindow: BrowserWindow) {
    deps.bindWindowBoundsPersistence('player', frame && !frame.window.isDestroyed() ? frame.window : browserWindow)

    browserWindow.on('maximize', () => {
      browserWindow.webContents.send('maximize')
    })

    browserWindow.on('unmaximize', () => {
      browserWindow.webContents.send('unmaximize')
    })

    // The system close button, Cmd+W and Alt+F4 hide the window like our own close button does: the
    // page finishes saving the position and the next video opens without starting the page again.
    browserWindow.on('close', (event) => {
      if (deps.isQuitting()) {
        stopPlayerPlayback()
        return
      }
      event.preventDefault()
      closePlayer()
    })

    browserWindow.on('closed', () => {
      cancelPendingHide?.()
      player = null
      frame = null
      isPlayerRendererReady = false
      pendingPlayerPayload = null
      if (suppressPlayerWarmup) {
        suppressPlayerWarmup = false
        return
      }
      schedulePlayerWarmup()
    })

    browserWindow.on('enter-full-screen', () => {
      browserWindow.webContents.send('enter-full-screen')
    })

    browserWindow.on('leave-full-screen', () => {
      browserWindow.webContents.send('leave-full-screen')
    })

    // The page runs without background throttling and pauses its CSS animations by these events.
    // Visibility, not focus: a player next to another window is still being watched.
    const shell = frame && !frame.window.isDestroyed() ? frame.window : browserWindow
    for (const name of ['show', 'restore'] as const) {
      shell.on(name as 'show', () => sendVisibility(browserWindow, true))
    }
    for (const name of ['hide', 'minimize'] as const) {
      shell.on(name as 'hide', () => sendVisibility(browserWindow, false))
    }

    // A reloaded page listens again only after its own `player-ready`.
    browserWindow.webContents.on('did-start-navigation', (details) => {
      if (details.isMainFrame && !details.isSameDocument) isPlayerRendererReady = false
    })

    // A dead page can neither play nor report ready: drop the window so the next video gets a new one.
    browserWindow.webContents.on('render-process-gone', () => {
      isPlayerRendererReady = false
      setImmediate(() => {
        if (!browserWindow.isDestroyed()) browserWindow.destroy()
      })
    })

    browserWindow.webContents.on('did-finish-load', () => {
      deps.sendConfigToWindow(browserWindow)
    })

    deps.bindZoomChangedListener(browserWindow)
  }

  function createPlayerWindow() {
    if (player && !player.isDestroyed()) return player

    isPlayerRendererReady = false
    const search = useFrame ? '?player=true&frame=native' : '?player=true'
    if (useFrame) {
      const bounds = deps.readStoredWindowBounds('player', 1280, 720)
      frame = createPlayerFrame({
        x: bounds.x,
        y: bounds.y,
        width: bounds.width,
        height: bounds.height,
        title: 'MediaChips',
        icon: resolveWindowIconPath(deps.getAppRoot()),
      })
      player = new BrowserWindow({
        ...getPlayerWindowOptions(),
        ...overlayWindowOptions(frame),
        ...frame.window.getContentBounds(),
      })
      bindPlayerFrame(player, frame, () => closePlayer())
    } else {
      player = new BrowserWindow(getPlayerWindowOptions())
    }
    // So mpv:init can refuse the main library window on every platform.
    registerPlayerOverlay(player)
    // Native video sits under Chromium: theme sync must never opaque this window.
    if (deps.transparentWindow) markPlayerWindowClear(player)
    setupPlayerWindowEvents(player)
    if (!useFrame) {
      bindCaptionDoubleClick(player, Boolean(deps.transparentWindow))
      bindRoundedWindow(player, Boolean(deps.transparentWindow))
    }
    bindNavigationGuard(player.webContents, () => deps.getRendererUrl(search))
    deps.bindRendererLoadRetry(player.webContents, () => deps.getRendererUrl(search))
    bindWindowSystemInfo(player.webContents)
    player.loadURL(deps.getRendererUrl(search))
    return player
  }

  function destroyPlayerWindow() {
    if (playerWarmupTimer) {
      clearTimeout(playerWarmupTimer)
      playerWarmupTimer = null
    }

    stopPlayerPlayback()

    if (frame) frame.allowClose = true
    if (player && !player.isDestroyed()) {
      suppressPlayerWarmup = true
      player.destroy()
    }
    if (frame && !frame.window.isDestroyed()) frame.window.destroy()

    frame = null
    player = null
    isPlayerRendererReady = false
    pendingPlayerPayload = null
  }

  function closePlayer(onHidden?: () => void) {
    stopPlayerPlayback()
    cancelPendingHide?.()
    const hide = () => {
      if (player && !player.isDestroyed()) player.hide()
      if (frame && !frame.window.isDestroyed()) frame.window.hide()
      onHidden?.()
    }
    const current = player
    if (!current || current.isDestroyed() || frame || !current.isFullScreen()) {
      hide()
      return
    }

    // Hiding a window that is still full screen leaves an empty black space on macOS.
    const finish = () => {
      cancelPendingHide?.()
      hide()
    }
    // The system may never report the end of the transition; the window must not stay open for that.
    const timer = setTimeout(finish, FULLSCREEN_EXIT_TIMEOUT_MS)
    cancelPendingHide = () => {
      cancelPendingHide = null
      clearTimeout(timer)
      if (!current.isDestroyed()) current.removeListener('leave-full-screen', finish)
    }
    current.once('leave-full-screen', finish)
    current.setFullScreen(false)
  }

  function registerIpc() {
    ipcMain.handle('closePlayer', () => {
      closePlayer()
    })

    ipcMain.handle('destroyPlayer', () => {
      destroyPlayerWindow()
    })

    ipcMain.on('player-ready', (event: IpcMainEvent) => {
      if (!player || player.isDestroyed() || event.sender !== player.webContents) return

      isPlayerRendererReady = true
      sendVisibility(player, player.isVisible())

      if (pendingPlayerPayload) {
        deliverPlayerPayload(pendingPlayerPayload)
        pendingPlayerPayload = null
      }
    })

    ipcMain.on('open-player', (_event: IpcMainEvent, data: Record<string, unknown>) => {
      if (!player || player.isDestroyed()) {
        pendingPlayerPayload = data
        createPlayerWindow()
        return
      }

      if (isPlayerRendererReady) {
        deliverPlayerPayload(data)
        return
      }

      pendingPlayerPayload = data
      showPlayerWindow(player)
    })

    ipcMain.on('stop-playing-video', stopPlayerPlayback)

    ipcMain.on('setFullScreen', () => {
      player?.setFullScreen(false)
    })
  }

  return {
    getWindow: () => player,
    createPlayerWindow,
    destroyPlayerWindow,
    schedulePlayerWarmup,
    stopPlayerPlayback,
    closePlayer,
    registerIpc,
  }
}
