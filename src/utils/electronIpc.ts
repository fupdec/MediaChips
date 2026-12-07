import type { IpcOnChannel } from '@shared/electron/ipc'
import { getTauriShellAPI } from '@/services/tauriShell'

export function subscribeElectronIpc<C extends IpcOnChannel>(
  channel: C,
  callback: (...args: unknown[]) => void,
): () => void {
  if (window.electronAPI?.on) return window.electronAPI.on(channel, callback)
  return getTauriShellAPI()?.on(channel, callback) ?? (() => {})
}
