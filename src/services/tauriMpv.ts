/**
 * `window.mpvAPI` shim for the Tauri shell.
 *
 * Mirrors Electron's preload bridge (`electron/preload.ts`) so
 * `nativePlayer.ts` / settings keep using the same contract without branching.
 * Commands map to snake_case Tauri handlers; events arrive as `mpv:event` over
 * `mediachips:shell-ipc`.
 */

import type {MpvBridgeAPI} from '@shared/electron/window'
import {getTauriShellAPI, isTauriShell} from '@/services/tauriShell'

type TauriInternals = {
  invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>
}

function internals(): TauriInternals | undefined {
  if (typeof window === 'undefined') return undefined
  return (window as unknown as {__TAURI_INTERNALS__?: TauriInternals}).__TAURI_INTERNALS__
}

function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const tauri = internals()
  if (!tauri) return Promise.reject(new Error('Tauri internals unavailable'))
  return tauri.invoke(cmd, args) as Promise<T>
}

function buildApi(): MpvBridgeAPI {
  return {
    availability: () => invoke('mpv_availability', {}),
    init: (options) => invoke('mpv_init', {options: options ?? null}),
    destroy: () => invoke('mpv_destroy', {}),
    tracks: () => invoke('mpv_tracks', {}),
    screenshot: () => invoke('mpv_screenshot', {}),
    command: (command) => invoke('mpv_command', {command}),
    setProperty: (name, value) => invoke('mpv_set_property', {name, value}),
    setRect: (rect) => {
      void invoke('mpv_rect', {rect})
    },
    onEvent: (callback) => {
      const api = getTauriShellAPI()
      if (!api) return () => {}
      return api.on('mpv:event', (...args: unknown[]) => {
        const raw = args[0]
        if (typeof raw !== 'string') return
        try {
          callback(JSON.parse(raw) as Record<string, unknown>)
        } catch {
          // Ignore malformed events (same as Electron preload).
        }
      })
    },
  }
}

/** Install `window.mpvAPI` when running inside the Tauri shell (no-op elsewhere). */
export function installTauriMpvApi(): void {
  if (!isTauriShell()) return
  if (window.mpvAPI) return
  window.mpvAPI = buildApi()
}
