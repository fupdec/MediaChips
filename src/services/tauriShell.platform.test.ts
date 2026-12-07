import {afterEach, describe, expect, it, vi} from 'vitest'
import {
  isMacTauriShell,
  isTauriShell,
  isWinTauriShell,
  tauriShellDragRegion,
} from '@/services/tauriShell'

function mockTauri(invoke = vi.fn()) {
  ;(window as unknown as {__TAURI_INTERNALS__?: {invoke: typeof invoke}}).__TAURI_INTERNALS__ = {
    invoke,
  }
}

function mockUserAgent(ua: string) {
  vi.stubGlobal('navigator', {userAgent: ua})
}

describe('tauri shell platform', () => {
  afterEach(() => {
    delete (window as unknown as {__TAURI_INTERNALS__?: unknown}).__TAURI_INTERNALS__
    vi.unstubAllGlobals()
  })

  it('detects the Tauri shell', () => {
    mockUserAgent('Mozilla/5.0')
    expect(isTauriShell()).toBe(false)
    mockTauri()
    expect(isTauriShell()).toBe(true)
  })

  it('tells macOS and Windows Tauri apart for chrome hooks', () => {
    mockTauri()
    mockUserAgent('Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0) AppleWebKit/537.36')
    expect(isMacTauriShell()).toBe(true)
    expect(isWinTauriShell()).toBe(false)

    mockUserAgent('Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36')
    expect(isMacTauriShell()).toBe(false)
    expect(isWinTauriShell()).toBe(true)
  })

  it('exposes the Tauri drag-region attribute only in the shell', () => {
    mockUserAgent('Mozilla/5.0')
    expect(tauriShellDragRegion()).toBeUndefined()
    mockTauri()
    expect(tauriShellDragRegion()).toEqual({'data-tauri-drag-region': 'deep'})
  })
})