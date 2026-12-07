/**
 * Minimal desktop bridge for the Tauri shell (`src-tauri/src/shell.rs`).
 *
 * The SPA stays in browser mode under Tauri (no `window.electronAPI`), but the
 * desktop-chrome channels it already speaks — OS notifications, taskbar
 * progress, tray/minimize-to-tray, shell locale, tray menu actions — are mapped
 * onto Tauri commands and the shell's `mediachips:shell-ipc` DOM events.
 *
 * On Windows the shell window has no native frame, like the Electron one: the
 * SPA draws its own caption buttons and menu (`isWinElectronUi`), routes their
 * channels here, and `installTauriWindowDrag` turns `-webkit-app-region: drag`
 * areas into window drags.
 */
type TauriInternals = {
  invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>
}

const COMMANDS: Record<string, string> = {
  showOsNotification: 'show_os_notification',
  isMainWindowFocused: 'is_main_window_focused',
  setProgressBar: 'set_progress_bar',
  setDockBadge: 'set_dock_badge',
  'set-minimize-to-tray': 'set_minimize_to_tray_cmd',
  'set-shell-locale': 'set_shell_locale',
  minimize: 'window_minimize',
  maximize: 'window_maximize',
  unmaximize: 'window_unmaximize',
  closeApp: 'window_close',
  isMainFullscreen: 'window_is_fullscreen',
  toggleMainFullscreen: 'window_toggle_fullscreen',
  startDragging: 'window_start_dragging',
}

export const TAURI_SHELL_EVENT = 'mediachips:shell-ipc'

function internals(): TauriInternals | undefined {
  if (typeof window === 'undefined') return undefined
  return (window as unknown as {__TAURI_INTERNALS__?: TauriInternals}).__TAURI_INTERNALS__
}

export function isTauriShell(): boolean {
  return typeof internals()?.invoke === 'function'
}

export type TauriShellAPI = {
  invoke: (channel: string, payload?: unknown) => Promise<unknown>
  on: (channel: string, callback: (...args: unknown[]) => void) => () => void
}

const api: TauriShellAPI = {
  invoke(channel, payload) {
    const cmd = COMMANDS[channel]
    const tauri = internals()
    if (!cmd || !tauri) {
      return Promise.reject(new Error(`Channel ${channel} is not available in the Tauri shell`))
    }
    return tauri.invoke(cmd, {payload: payload ?? null})
  },
  on(channel, callback) {
    const listener = (event: Event) => {
      const detail = (event as CustomEvent<{channel?: string; args?: unknown[]}>).detail
      if (detail?.channel !== channel) return
      callback(...(Array.isArray(detail.args) ? detail.args : []))
    }
    window.addEventListener(TAURI_SHELL_EVENT, listener)
    return () => window.removeEventListener(TAURI_SHELL_EVENT, listener)
  },
}

export function getTauriShellAPI(): TauriShellAPI | undefined {
  return isTauriShell() ? api : undefined
}

/** Tauri shell on Windows: frameless window with the SPA's own caption. */
export function isWinTauriShell(): boolean {
  return isTauriShell() && navigator.userAgent.toLowerCase().includes('windows')
}

type DesktopBridge = {
  invoke?: (channel: string, ...args: unknown[]) => Promise<unknown>
  send?: (channel: string, ...args: unknown[]) => void
}

function electronBridge(): DesktopBridge | undefined {
  return (window as unknown as {electronAPI?: DesktopBridge}).electronAPI
}

/** Window-chrome invoke: Electron IPC when present, else the Tauri shell command. */
export function invokeDesktopShell(channel: string, payload?: unknown): Promise<unknown> {
  const electron = electronBridge()
  if (electron?.invoke) {
    return payload === undefined ? electron.invoke(channel) : electron.invoke(channel, payload)
  }
  const tauri = getTauriShellAPI()
  if (!tauri || !COMMANDS[channel]) return Promise.resolve(undefined)
  return tauri.invoke(channel, payload).catch((error) => {
    console.warn(`Tauri shell ${channel} failed:`, error)
    return undefined
  })
}

/** Window-chrome fire-and-forget (Electron `send`), e.g. `closeApp`. */
export function sendDesktopShell(channel: string, payload?: unknown): void {
  const electron = electronBridge()
  if (electron?.send) {
    if (payload === undefined) electron.send(channel)
    else electron.send(channel, payload)
    return
  }
  void invokeDesktopShell(channel, payload)
}

const INTERACTIVE_SELECTOR = [
  'button', 'a', 'input', 'textarea', 'select', 'label',
  "[role='button']", "[role='tab']", "[role='menuitem']", "[contenteditable='true']",
].join(',')

/**
 * Mirrors Chromium's frameless-window hit testing: the nearest ancestor with an
 * explicit `app-region` decides, and form controls/links never start a drag.
 */
export function resolveDragRegion(
  target: Element | null,
  readRegion: (el: Element) => string,
): boolean {
  for (let el = target; el; el = el.parentElement) {
    if (el.matches(INTERACTIVE_SELECTOR)) return false
    const region = readRegion(el).trim()
    if (region === 'no-drag') return false
    if (region === 'drag') return true
  }
  return false
}

function computedAppRegion(el: Element): string {
  const style = getComputedStyle(el)
  return style.getPropertyValue('-webkit-app-region') || style.getPropertyValue('app-region')
}

let dragInstalled = false

/** Make `-webkit-app-region: drag` areas move the frameless Tauri window (Windows). */
export function installTauriWindowDrag(): void {
  if (dragInstalled || !isWinTauriShell()) return
  dragInstalled = true
  document.addEventListener('mousedown', (event) => {
    if (event.button !== 0) return
    if (!resolveDragRegion(event.target as Element | null, computedAppRegion)) return
    event.preventDefault()
    if (event.detail === 2) {
      // Double-click on a caption toggles maximize, like a native title bar.
      void getTauriShellAPI()?.invoke('maximize', {toggle: true})
      return
    }
    void invokeDesktopShell('startDragging')
  })
}
