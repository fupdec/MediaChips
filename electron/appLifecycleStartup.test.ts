/**
 * @vitest-environment node
 */
import {beforeEach, describe, expect, it, vi} from 'vitest'
import {createAppLifecycleController} from './appLifecycle'

const handlers = vi.hoisted(() => new Map<string, (...args: unknown[]) => unknown>())

vi.mock('electron', () => ({
  app: {on: (event: string, handler: (...args: unknown[]) => unknown) => { handlers.set(event, handler) }},
  autoUpdater: {on: (event: string, handler: (...args: unknown[]) => unknown) => { handlers.set(`updater:${event}`, handler) }},
  dialog: {showErrorBox: vi.fn()},
  ipcMain: {handle: vi.fn(), on: vi.fn()},
}))

type LifecycleDeps = Parameters<typeof createAppLifecycleController>[0]

function makeDeps(overrides: Partial<LifecycleDeps> = {}) {
  return {
    supportsTray: false,
    getPort: () => 12321,
    getConfig: () => ({}),
    isMinimizeToTrayPreferred: () => false,
    waitForBackend: vi.fn(async () => {}),
    createLoadingWindow: vi.fn(),
    hideLoadingWindow: vi.fn(),
    createWindow: vi.fn(),
    getMainWindow: () => null,
    setMinimizeToTray: vi.fn(),
    destroyTray: vi.fn(),
    destroyPlayerWindow: vi.fn(),
    stopPlayerPlayback: vi.fn(),
    schedulePlayerWarmup: vi.fn(),
    revealMainWindow: vi.fn(),
    closeServerListener: vi.fn(),
    initAppUpdater: vi.fn(),
    getMinimizeToTray: () => false,
    logStartup: vi.fn(),
    ...overrides,
  } satisfies LifecycleDeps
}

describe('startup on ready', () => {
  beforeEach(() => handlers.clear())

  it('opens the main window only after stale service workers are cleared', async () => {
    const order: string[] = []
    let finishCleanup!: () => void
    const deps = makeDeps({
      clearStaleServiceWorkers: vi.fn(() => new Promise<void>((resolve) => {
        finishCleanup = () => { order.push('cleanup'); resolve() }
      })),
      createWindow: vi.fn(() => { order.push('window') }),
    })
    createAppLifecycleController(deps).register()

    const ready = handlers.get('ready')!() as Promise<void>
    // The backend is ready, but the window must still wait for the cleanup.
    await new Promise((resolve) => setTimeout(resolve, 0))
    expect(deps.createWindow).not.toHaveBeenCalled()

    finishCleanup()
    await ready
    expect(order).toEqual(['cleanup', 'window'])
    expect(deps.clearStaleServiceWorkers).toHaveBeenCalledTimes(1)
  })

  it('starts the cleanup alongside the backend instead of after it', async () => {
    let backendWaiting = false
    const deps = makeDeps({
      waitForBackend: vi.fn(async () => { backendWaiting = true }),
      clearStaleServiceWorkers: vi.fn(async () => { expect(backendWaiting).toBe(false) }),
    })
    createAppLifecycleController(deps).register()
    await handlers.get('ready')!()
    expect(deps.createWindow).toHaveBeenCalledTimes(1)
  })

  it('still opens the window when no cleanup is configured', async () => {
    const deps = makeDeps()
    createAppLifecycleController(deps).register()
    await handlers.get('ready')!()
    expect(deps.createWindow).toHaveBeenCalledTimes(1)
  })

  it('logs splash/backend/window marks against the shared startup clock', async () => {
    const logs: string[] = []
    const startupT0 = Date.now() - 250
    const deps = makeDeps({
      startupT0,
      logStartup: (message) => { logs.push(message) },
    })
    createAppLifecycleController(deps).register()
    await handlers.get('ready')!()
    expect(logs.some((line) => line.startsWith('[startup] app.ready (+'))).toBe(true)
    expect(logs.some((line) => line.startsWith('[startup] splash shown (+'))).toBe(true)
    expect(logs.some((line) => line.startsWith('[startup] backend ready (+'))).toBe(true)
    expect(logs.some((line) => line.startsWith('[startup] main window created (+'))).toBe(true)
    for (const line of logs) {
      const match = / \(\+(\d+)ms\)$/.exec(line)
      expect(match).toBeTruthy()
      expect(Number(match![1])).toBeGreaterThanOrEqual(250)
    }
  })
})

describe('quit for an update', () => {
  beforeEach(() => handlers.clear())

  it('stops hiding to the tray as soon as quitAndInstall starts closing windows', () => {
    const deps = makeDeps({
      supportsTray: true,
      getMinimizeToTray: () => true,
      hasTrayIcon: () => true,
    })
    const controller = createAppLifecycleController(deps)
    controller.register()
    expect(controller.shouldHideOnClose()).toBe(true)

    // Electron closes all windows before emitting `before-quit` during quitAndInstall.
    handlers.get('updater:before-quit-for-update')!()

    expect(controller.isQuitting()).toBe(true)
    expect(controller.shouldHideOnClose()).toBe(false)
    expect(deps.destroyTray).toHaveBeenCalledTimes(1)
    expect(deps.closeServerListener).toHaveBeenCalledTimes(1)
  })
})
