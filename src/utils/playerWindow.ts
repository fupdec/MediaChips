import type { RouteLocationNormalizedLoaded } from 'vue-router'
import {getTauriShellAPI, isTauriShell} from '@/services/tauriShell'

type PlayerRouteLike = Pick<RouteLocationNormalizedLoaded, 'query'> | RouteLocationNormalizedLoaded

function hasDesktopPlayerShell(): boolean {
  return Boolean(window.electronAPI) || isTauriShell()
}

export function isStandalonePlayerRoute(route: PlayerRouteLike | null | undefined): boolean {
  if (!route?.query?.player) return false
  return hasDesktopPlayerShell()
}

export function openSeparatePlayer(data: Record<string, unknown>): boolean {
  if (window.electronAPI?.send) {
    window.electronAPI.send('open-player', data)
    return true
  }
  const tauri = getTauriShellAPI()
  if (!tauri) return false
  void tauri.invoke('open-player', data).catch((error) => {
    console.warn('Tauri open-player failed:', error)
  })
  return true
}

export function canOpenSeparatePlayer() {
  return hasDesktopPlayerShell()
}

export async function destroySeparatePlayerWindow(): Promise<void> {
  if (window.electronAPI?.invoke) {
    await window.electronAPI.invoke('destroyPlayer')
    return
  }
  const tauri = getTauriShellAPI()
  if (!tauri) return
  await tauri.invoke('destroyPlayer')
}

export async function closeSeparatePlayerWindow(): Promise<void> {
  if (window.electronAPI?.invoke) {
    await window.electronAPI.invoke('closePlayer')
    return
  }
  const tauri = getTauriShellAPI()
  if (!tauri) return
  await tauri.invoke('closePlayer')
}
