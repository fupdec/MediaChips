import type { BrowserWindow as BrowserWindowInstance } from 'electron'
import { app, powerMonitor, session, webContents } from 'electron'
import os from 'os'
import path from 'path'

import { initAppUpdater } from './electron/autoUpdater'
import { registerMediaDragIpc } from './electron/mediaDrag'
import {
  createAppTrayController,
  isTraySupportedPlatform,
} from './electron/appTray'
import { createAppMenuController } from './electron/appMenu'
import { createMenuActionDelivery } from './electron/menuActionDelivery'
import {
  createAppLifecycleController,
  resolveElectronConfigPath,
  shouldDisableHardwareAcceleration,
  supportsGpuToggle,
} from './electron/appLifecycle'
import { createLoadingWindowController } from './electron/loadingWindow'
import { createMainWindowController } from './electron/mainWindow'
import { isLinuxUiPreview, toLinuxUserAgent } from './electron/linuxUiPreview'
import { createPlayerWindowController } from './electron/playerWindow'
import { registerShellIpc } from './electron/shellIpc'
import { registerDeviceDownloadIpc } from './electron/deviceDownload'
import { registerBridgeIpc } from './electron/bridgeIpc'
import { createMpvNativeController, isNativePlayerEnabled } from './electron/mpvNative'
import { registerWindowChromeIpc } from './electron/windowChromeIpc'
import { installIpcSenderGuard, setTrustedRendererUrl } from './electron/ipcSenderGuard'
import { watchMenuGlass } from './electron/menuGlass'
import { clearStaleServiceWorkers } from './electron/serviceWorkerCleanup'
import {
  createWindowBoundsPersistence,
  type WindowBoundsConfig,
} from './electron/windowBounds'
import {
  bindRendererLoadRetry as bindRendererLoadRetryImpl,
  buildLoadingPageUrl,
  buildRendererUrl,
  createWaitForBackend,
  createZoomController,
  sendConfigToWindow as sendConfigToWindowImpl,
} from './electron/rendererBootstrap'
import {
  createServerProcessSupervisor,
  resolveElectronDataDir,
} from './electron/serverProcess'
import {
  STARTUP_T0_ENV,
  logStartupMark,
  resolveStartupT0,
} from './shared/startupTimeline'
import {
  createDefaultConfig,
  loadConfigFile,
  saveConfigFile,
  type ConfigFileRecord,
} from './app/server/configFile'
import { resolveListenPort } from './app/server/ports'
import { attachLogDir, initAppLog } from './app/server/appLog'

type ServerWindowConfig = {
  win?: WindowBoundsConfig
  player?: WindowBoundsConfig
  minimizeToTray?: string
}

type ShellConfig = ConfigFileRecord & ServerWindowConfig

process.electron_app = app

// One clock for Electron, API child and renderer cold-start marks (as early as practical).
const startupT0 = resolveStartupT0(process.env)
process.env[STARTUP_T0_ENV] = String(startupT0)
logStartupMark('electron process start', startupT0)

// Mirrors console output into <data dir>/logs/main.log (shown next to server.log in Settings → About).
initAppLog('main', app.getVersion())

if (app.isPackaged) {
  process.env.NODE_ENV = 'production'
}

// Claim the single-instance lock before starting the HTTP server so a second
// launch exits immediately instead of racing on the listen port / prompts.
const gotTheLock = app.requestSingleInstanceLock()

if (!gotTheLock) {
  console.warn('MediaChips is already running. Exiting second instance.')
  process.exit(0)
}

// Opt-in escape hatch for broken GPU drivers (Windows, and Linux e.g. Nvidia + Wayland).
if (
  supportsGpuToggle(process.platform)
  && shouldDisableHardwareAcceleration(process.env.MEDIA_CHIPS_DISABLE_GPU)
) {
  app.disableHardwareAcceleration()
  console.log('[gpu] hardware acceleration disabled via MEDIA_CHIPS_DISABLE_GPU')
}

// Keep Portable/installer taskbar grouping on the MediaChips identity (not Electron's default).
if (process.platform === 'win32') {
  app.setAppUserModelId('com.mediachips.app')
}

const isWindows = os.type() === 'Windows_NT'
// MEDIA_CHIPS_LINUX_UI=1 — preview Linux chrome (OS-framed window, Linux UA) on macOS/Windows.
const linuxUiPreview = isLinuxUiPreview(process.env, process.platform)
if (linuxUiPreview) app.userAgentFallback = toLinuxUserAgent(app.userAgentFallback)
// MEDIA_CHIPS_WIN_UI=1 — preview Windows frameless chrome (SystemBar) on macOS/Linux.
const useWinElectronFrame = (isWindows && !linuxUiPreview) || process.env.MEDIA_CHIPS_WIN_UI === '1'

// Packaged Electron builds do not set NODE_ENV=production; rely on app.isPackaged.
const isDevelopment = !app.isPackaged && process.env.NODE_ENV !== 'production'
const devLog = (...args: unknown[]) => {
  if (isDevelopment) console.log(...args)
}
// Vite is opt-in so `npx electron .` serves the built UI from the embedded backend.
const useViteDevServer = isDevelopment && process.env.MEDIA_CHIPS_VITE_DEV === '1'

const appRoot = path.join(__dirname)
const configPath = resolveElectronConfigPath({
  portableExecutableDir: process.env.PORTABLE_EXECUTABLE_DIR,
  userDataPath: app.getPath('userData'),
})
const dataDir = resolveElectronDataDir({
  portableExecutableDir: process.env.PORTABLE_EXECUTABLE_DIR,
  userDataPath: app.getPath('userData'),
})

attachLogDir(path.join(dataDir, 'logs'))

watchMenuGlass(app, () => webContents.getAllWebContents())

app.on('child-process-gone', (_event, details) => {
  console.error(
    `[crash] child process gone: type=${details.type} reason=${details.reason} exitCode=${details.exitCode}`
    + (details.name ? ` name=${details.name}` : ''),
  )
})
app.on('render-process-gone', (_event, _webContents, details) => {
  console.error(`[crash] renderer gone: reason=${details.reason} exitCode=${details.exitCode}`)
})
void app.whenReady().then(async () => {
  try {
    const info = await app.getGPUInfo('basic') as {gpuDevice?: Array<Record<string, unknown>>}
    const devices = (info.gpuDevice || []).map(device => ({
      vendorId: device.vendorId,
      deviceId: device.deviceId,
      active: device.active,
      driverVersion: device.driverVersion,
    }))
    console.log(`[gpu] devices=${JSON.stringify(devices)} features=${JSON.stringify(app.getGPUFeatureStatus())}`)
  } catch (error) {
    console.warn('[gpu] could not read GPU info:', error)
  }
})

const loaded = loadConfigFile(configPath)
const shellConfig: ShellConfig = (loaded.config || createDefaultConfig()) as ShellConfig
shellConfig.port = resolveListenPort(shellConfig.port)

/** Renderer-facing payload from GET /api/config (preferred once the child is up). */
let apiConfigCache: Record<string, unknown> | null = null

function syncPortFromConfigFile(): number {
  const fresh = loadConfigFile(configPath).config
  if (fresh?.port != null) {
    shellConfig.port = resolveListenPort(fresh.port)
  }
  if (fresh && typeof fresh.minimizeToTray === 'string') {
    shellConfig.minimizeToTray = fresh.minimizeToTray
  }
  return resolveListenPort(shellConfig.port)
}

async function refreshApiConfigCache(): Promise<void> {
  const port = syncPortFromConfigFile()
  try {
    const response = await fetch(`http://127.0.0.1:${port}/api/config`)
    if (!response.ok) return
    apiConfigCache = await response.json() as Record<string, unknown>
  } catch (error) {
    console.warn('Failed to refresh API config cache:', error)
  }
}

function getShellConfigForRenderer(): Record<string, unknown> {
  if (apiConfigCache) {
    return {
      ...apiConfigCache,
      win: shellConfig.win,
      player: shellConfig.player,
    }
  }
  return shellConfig as unknown as Record<string, unknown>
}

const apiSupervisor = createServerProcessSupervisor({
  appRoot,
  dataDir,
  resourcesPath: process.resourcesPath,
  startupT0,
})

try {
  apiSupervisor.start()
  logStartupMark('API process spawned', startupT0)
} catch (error) {
  console.error('Failed to start MediaChips API server process:', error)
  app.quit()
  process.exit(1)
}

const waitForBackendInner = createWaitForBackend({
  getPort: () => syncPortFromConfigFile(),
})

const waitForBackend = async (port: number, timeoutMs?: number) => {
  const pingStartedAt = Date.now()
  await waitForBackendInner(port, timeoutMs)
  console.log(
    `[startup] /api/ping ok (+${Date.now() - startupT0}ms, wait ${Date.now() - pingStartedAt}ms)`,
  )
  await refreshApiConfigCache()
}

async function isBackendReachable(timeoutMs = 2000): Promise<boolean> {
  const port = syncPortFromConfigFile()
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), timeoutMs)
  try {
    const response = await fetch(`http://127.0.0.1:${port}/api/ping`, {
      signal: controller.signal,
    })
    return response.ok
  } catch {
    return false
  } finally {
    clearTimeout(timer)
  }
}

async function restartBackendAndWait(timeoutMs = 30000): Promise<boolean> {
  const ok = await apiSupervisor.restart()
  if (!ok) return false
  await waitForBackend(syncPortFromConfigFile(), timeoutMs)
  return isBackendReachable(2000)
}

async function ensureBackendAfterResume(): Promise<void> {
  if (apiSupervisor.isStopping()) return
  if (await isBackendReachable(1500)) return
  console.warn('[startup] Backend unreachable after resume; restarting API process')
  await restartBackendAndWait(20000)
}

const {
  readStoredWindowBounds,
  bindWindowBoundsPersistence,
  flushWindowBounds,
} = createWindowBoundsPersistence({
  getStore: () => shellConfig,
  getConfigPath: () => configPath,
  saveConfig: (targetPath) => {
    // shellConfig is a snapshot from the start of the app: writing all of it would undo everything
    // the server has saved since then (libraries, license, settings).
    const current = loadConfigFile(targetPath).config ?? shellConfig
    saveConfigFile(targetPath, {...current, win: shellConfig.win, player: shellConfig.player})
  },
})

const getRendererUrl = (search = '') => {
  const port = useViteDevServer
    ? Number(process.env.VITE_DEV_SERVER_PORT || 3000)
    : syncPortFromConfigFile()
  return buildRendererUrl({port, search})
}

// Every ipcMain handler registered below refuses frames outside the renderer origin.
// The port comes from the cached config (no file read per IPC call); the windows
// refresh it via syncPortFromConfigFile() before each load.
installIpcSenderGuard()
setTrustedRendererUrl(() => buildRendererUrl({
  port: useViteDevServer
    ? Number(process.env.VITE_DEV_SERVER_PORT || 3000)
    : resolveListenPort(shellConfig.port),
}))

const getLoadingPageUrl = () => buildLoadingPageUrl({
  appRoot,
  useViteDevServer,
})

const {bindZoomChangedListener, setWebContentsZoomFactor} = createZoomController()

const sendConfigToWindow = (browserWindow: BrowserWindowInstance) => {
  sendConfigToWindowImpl(browserWindow, getShellConfigForRenderer())
}

const bindRendererLoadRetry = (
  webContents: Electron.WebContents,
  getUrl: () => string,
) => {
  bindRendererLoadRetryImpl(webContents, getUrl, {
    useViteDevServer,
    waitForBackend,
    getPort: () => syncPortFromConfigFile(),
  })
}

const loadingWindow = createLoadingWindowController({
  getMainWindow: () => mainWindow.getWindow(),
  getLoadingPageUrl,
  getAppRoot: () => appRoot,
  onReadyLog: () => {
    logStartupMark('main window revealed', startupT0)
    devLog('App ready')
  },
})

const {
  createLoadingWindow,
  hideLoadingWindow,
  revealMainWindow,
  bindMainWindowLoadedHandler,
} = loadingWindow

const nativePlayerEnabled = isNativePlayerEnabled(shellConfig as unknown as Record<string, unknown>)
const mpvNative = createMpvNativeController({
  enabled: nativePlayerEnabled,
  appRoot,
  resourcesPath: process.resourcesPath,
})
mpvNative.registerIpc()
app.on('before-quit', () => mpvNative.destroyAll())

const mainWindow = createMainWindowController({
  // mpv runs only in the separate player window; keep the main window opaque for HTML5.
  transparentWindow: false,
  isWindows,
  useWinElectronFrame,
  useNativeTitleBar: linuxUiPreview,
  isDevelopment,
  getAppRoot: () => appRoot,
  getRendererUrl,
  readStoredWindowBounds,
  bindWindowBoundsPersistence,
  bindRendererLoadRetry,
  sendConfigToWindow,
  bindZoomChangedListener,
  isMaximizedPreferred: () => Boolean(shellConfig.win?.maximized),
  shouldHideOnClose: () => appLifecycle.shouldHideOnClose(),
  resetRevealState: () => loadingWindow.resetRevealState(),
  bindMainWindowLoadedHandler,
  waitForBackend,
  getBackendPort: () => syncPortFromConfigFile(),
})

const {createWindow, showMainWindow} = mainWindow

const menuActionDelivery = createMenuActionDelivery({
  getMainWindow: () => mainWindow.getWindow(),
  showMainWindow: () => showMainWindow(),
})

const appMenu = createAppMenuController({
  getMainWindow: () => mainWindow.getWindow(),
  onLock: () => appLifecycle.lockApp(),
  sendMenuAction: (action) => menuActionDelivery.send(action),
})
appMenu.install()
appMenu.registerIpc()

const appTray = createAppTrayController({
  platform: process.platform,
  getMainWindow: () => mainWindow.getWindow(),
  showMainWindow: () => showMainWindow(),
  sendMenuAction: (action) => menuActionDelivery.send(action),
  onLock: () => appLifecycle.lockApp(),
  quitApp: () => appLifecycle.quitApp(),
  setIsQuitting: (value) => { appLifecycle.setIsQuitting(value) },
  getAppRoot: () => appRoot,
  onLocaleChange: (locale) => appMenu.setLocale(locale),
})
appTray.registerIpc()
appTray.installDockMenu()
if (typeof appTray.installWindowsJumpList === 'function') {
  appTray.installWindowsJumpList()
}

const playerWindow = createPlayerWindowController({
  transparentWindow: nativePlayerEnabled && (!isWindows || mpvNative.getAvailability().available),
  isWindows,
  getAppRoot: () => appRoot,
  getRendererUrl,
  readStoredWindowBounds,
  bindWindowBoundsPersistence,
  bindRendererLoadRetry,
  sendConfigToWindow,
  bindZoomChangedListener,
  isPlayerMaximizedPreferred: () => Boolean(shellConfig.player?.maximized),
  isMainWindowRevealed: () => loadingWindow.isMainWindowRevealed(),
  isQuitting: () => appLifecycle.isQuitting(),
})
playerWindow.registerIpc()

const appLifecycle = createAppLifecycleController({
  supportsTray: isTraySupportedPlatform(process.platform),
  getPort: () => syncPortFromConfigFile(),
  getConfig: () => getShellConfigForRenderer(),
  isMinimizeToTrayPreferred: () => shellConfig.minimizeToTray === '1',
  waitForBackend,
  createLoadingWindow,
  hideLoadingWindow,
  createWindow,
  getMainWindow: () => mainWindow.getWindow(),
  setMinimizeToTray: (enabled) => { appTray.setMinimizeToTray(enabled) },
  destroyTray: () => appTray.destroyTray(),
  ensureTray: () => appTray.ensureTray(),
  hasTrayIcon: () => appTray.hasTrayIcon(),
  destroyPlayerWindow: () => playerWindow.destroyPlayerWindow(),
  // Locking: a stopped but visible player would stay on the screen as an empty window.
  stopPlayerPlayback: () => playerWindow.closePlayer(),
  schedulePlayerWarmup: () => playerWindow.schedulePlayerWarmup(),
  revealMainWindow,
  closeServerListener: () => {
    apiSupervisor.stop()
    // The server saves its own copy of the config, with the bounds this session started with.
    flushWindowBounds()
  },
  initAppUpdater: () => initAppUpdater({
    getWindow: () => mainWindow.getWindow(),
    // Clicking Install must close every window (no hide-to-tray) without waiting for Squirrel's event.
    setInstallingUpdate: (value) => { appLifecycle.setIsQuitting(value) },
  }),
  getMinimizeToTray: () => appTray.getMinimizeToTray(),
  flushPendingMenuAction: () => menuActionDelivery.flush(),
  handleJumpListAction: (action) => appTray.handleJumpListAction(action),
  clearStaleServiceWorkers: () => clearStaleServiceWorkers(session.defaultSession),
  logStartup: (message) => { console.log(message) },
  startupT0,
})

function focusMainWindow() {
  const win = mainWindow.getWindow()
  if (!win || win.isDestroyed()) return
  if (win.isMinimized()) win.restore()
  win.show()
  win.focus()
}

registerWindowChromeIpc({
  getMainWindow: () => mainWindow.getWindow(),
  getPlayerWindow: () => playerWindow.getWindow(),
  focusMainWindow,
  setWebContentsZoomFactor,
  beforeRelaunch: () => { apiSupervisor.stop() },
  restartBackend: () => restartBackendAndWait(30000),
})
registerShellIpc({ log: devLog })
registerDeviceDownloadIpc()
registerMediaDragIpc()
registerBridgeIpc({
  getMainWindow: () => mainWindow.getWindow(),
  getPlayerWindow: () => playerWindow.getWindow(),
  closePlayer: (onHidden) => playerWindow.closePlayer(onHidden),
  focusMainWindow,
})

powerMonitor.on('resume', () => {
  void ensureBackendAfterResume()
})

appLifecycle.register()
