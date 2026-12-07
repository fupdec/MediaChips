import {invokeDesktopShell} from '@/services/tauriShell'
import {isMacTauriShell} from '@/services/tauriShell'

let scheduled = false

/** Coalesce traffic-light sync to one IPC per frame (vibrancy + first paint used to spam the shell). */
export function scheduleMacTrafficLightSync(): void {
  if (!isMacTauriShell() || scheduled) return
  scheduled = true
  requestAnimationFrame(() => {
    scheduled = false
    void invokeDesktopShell('syncMacTrafficLights')
  })
}

/** @internal Vitest-only */
export function resetMacTrafficLightSyncForTests(): void {
  scheduled = false
}