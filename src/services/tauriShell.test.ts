import {afterEach, describe, expect, it, vi} from 'vitest'
import {invokeDesktopShell, isTauriShell, sendDesktopShell} from '@/services/tauriShell'

function mockTauri(invoke = vi.fn().mockResolvedValue(undefined)) {
  ;(window as unknown as {__TAURI_INTERNALS__?: {invoke: typeof invoke}}).__TAURI_INTERNALS__ = {
    invoke,
  }
  return invoke
}

describe('tauriShell', () => {
  afterEach(() => {
    delete (window as unknown as {__TAURI_INTERNALS__?: unknown}).__TAURI_INTERNALS__
    delete (window as unknown as {electronAPI?: unknown}).electronAPI
  })

  it('detects the Tauri shell via __TAURI_INTERNALS__', () => {
    expect(isTauriShell()).toBe(false)
    mockTauri()
    expect(isTauriShell()).toBe(true)
  })

  it('maps main-app-ready to the shell reveal command', async () => {
    const invoke = mockTauri()
    await invokeDesktopShell('main-app-ready')
    expect(invoke).toHaveBeenCalledWith('main_app_ready', {payload: null})
  })

  it('sendDesktopShell routes main-app-ready through Tauri when Electron is absent', () => {
    const invoke = mockTauri()
    sendDesktopShell('main-app-ready')
    expect(invoke).toHaveBeenCalledWith('main_app_ready', {payload: null})
  })
})
