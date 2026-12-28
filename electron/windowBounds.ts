import {screen, type BrowserWindow} from 'electron'
import {saveConfigFile} from '../app/server/configFile'

export type WindowBoundsConfig = {
  height?: number
  width?: number
  x?: number
  y?: number
  maximized?: boolean
}

export type WindowBoundsKind = 'win' | 'player'

export type DisplayWorkArea = {
  x: number
  y: number
  width: number
  height: number
}

export type DisplayLike = {
  workArea: DisplayWorkArea
}

export type WindowBoundsStore = Partial<Record<WindowBoundsKind, WindowBoundsConfig>>

/**
 * Keep a window on a visible display work area. Pure aside from optional
 * display providers (defaults to Electron `screen`).
 */
export function clampWindowBounds(
  bounds: {x: number; y: number; width: number; height: number},
  {
    getDisplays = () => screen.getAllDisplays() as DisplayLike[],
    getPrimaryWorkArea = () => screen.getPrimaryDisplay().workArea as DisplayWorkArea,
  }: {
    getDisplays?: () => DisplayLike[]
    getPrimaryWorkArea?: () => DisplayWorkArea
  } = {},
) {
  const width = Math.max(400, Math.round(bounds.width) || 1280)
  const height = Math.max(300, Math.round(bounds.height) || 720)
  const displays = getDisplays()
  const intersects = displays.some((display) => {
    const area = display.workArea
    return (
      bounds.x < area.x + area.width
      && bounds.x + width > area.x
      && bounds.y < area.y + area.height
      && bounds.y + height > area.y
    )
  })

  if (intersects && Number.isFinite(bounds.x) && Number.isFinite(bounds.y)) {
    return {x: Math.round(bounds.x), y: Math.round(bounds.y), width, height}
  }

  const workArea = getPrimaryWorkArea()
  return {
    x: Math.round(workArea.x + Math.max(0, (workArea.width - width) / 2)),
    y: Math.round(workArea.y + Math.max(0, (workArea.height - height) / 2)),
    width,
    height,
  }
}

export function createWindowBoundsPersistence(deps: {
  getStore: () => WindowBoundsStore
  getConfigPath: () => string
  saveConfig?: (configPath: string, store: WindowBoundsStore) => void
}) {
  const saveTimers: Partial<Record<WindowBoundsKind, ReturnType<typeof setTimeout>>> = {}
  let changed = false
  const saveConfig = deps.saveConfig || ((configPath, store) => {
    saveConfigFile(configPath, store)
  })

  function readStoredWindowBounds(
    kind: WindowBoundsKind,
    fallbackWidth: number,
    fallbackHeight: number,
  ) {
    const stored = deps.getStore()[kind] || {}
    return clampWindowBounds({
      x: typeof stored.x === 'number' ? stored.x : Number.NaN,
      y: typeof stored.y === 'number' ? stored.y : Number.NaN,
      width: typeof stored.width === 'number' ? stored.width : fallbackWidth,
      height: typeof stored.height === 'number' ? stored.height : fallbackHeight,
    })
  }

  function persistWindowBounds(kind: WindowBoundsKind, browserWindow: BrowserWindow) {
    if (!browserWindow || browserWindow.isDestroyed()) return

    // Normal bounds: a maximized, full-screen or minimized window must reopen at its own size.
    const bounds = typeof browserWindow.getNormalBounds === 'function'
      ? browserWindow.getNormalBounds()
      : browserWindow.getBounds()

    const store = deps.getStore()
    // Full screen and minimized are temporary and hide whether the window was maximized before.
    const isMaximized = browserWindow.isFullScreen() || browserWindow.isMinimized()
      ? Boolean(store[kind]?.maximized)
      : browserWindow.isMaximized()
    store[kind] = {
      ...(store[kind] || {}),
      x: bounds.x,
      y: bounds.y,
      width: bounds.width,
      height: bounds.height,
      maximized: isMaximized,
    }

    changed = true
    save()
  }

  function save() {
    try {
      saveConfig(deps.getConfigPath(), deps.getStore())
    } catch (error) {
      console.warn('Failed to persist window bounds:', error)
    }
  }

  /** Write the bounds changed in this session once more, e.g. over a config saved by the server. */
  function flushWindowBounds() {
    for (const timer of Object.values(saveTimers)) clearTimeout(timer)
    if (changed) save()
  }

  function schedulePersistWindowBounds(kind: WindowBoundsKind, browserWindow: BrowserWindow) {
    const existing = saveTimers[kind]
    if (existing) clearTimeout(existing)
    saveTimers[kind] = setTimeout(() => {
      persistWindowBounds(kind, browserWindow)
    }, 400)
  }

  function bindWindowBoundsPersistence(kind: WindowBoundsKind, browserWindow: BrowserWindow) {
    const schedule = () => schedulePersistWindowBounds(kind, browserWindow)
    browserWindow.on('move', schedule)
    browserWindow.on('resize', schedule)
    browserWindow.on('maximize', schedule)
    browserWindow.on('unmaximize', schedule)
  }

  return {
    readStoredWindowBounds,
    persistWindowBounds,
    schedulePersistWindowBounds,
    bindWindowBoundsPersistence,
    flushWindowBounds,
  }
}
