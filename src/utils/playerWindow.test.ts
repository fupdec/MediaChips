import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest'
import type { ElectronBridgeAPI } from '@shared/electron/ipc'
import {
  isStandalonePlayerRoute,
  openSeparatePlayer,
  canOpenSeparatePlayer,
  destroySeparatePlayerWindow,
  closeSeparatePlayerWindow,
} from '@/utils/playerWindow'

function mockElectronApi(partial: Partial<ElectronBridgeAPI>): ElectronBridgeAPI {
  return partial as ElectronBridgeAPI
}

function mockTauri(invoke = vi.fn().mockResolvedValue(undefined)) {
  ;(window as unknown as {__TAURI_INTERNALS__?: {invoke: typeof invoke}}).__TAURI_INTERNALS__ = {
    invoke,
  }
  return invoke
}

describe('playerWindow', () => {
  const originalElectronApi = window.electronAPI

  beforeEach(() => {
    delete window.electronAPI
    delete (window as unknown as {__TAURI_INTERNALS__?: unknown}).__TAURI_INTERNALS__
  })

  afterEach(() => {
    if (originalElectronApi === undefined) {
      delete window.electronAPI
    } else {
      window.electronAPI = originalElectronApi
    }
    delete (window as unknown as {__TAURI_INTERNALS__?: unknown}).__TAURI_INTERNALS__
  })

  describe('isStandalonePlayerRoute', () => {
    it('returns false without player query param', () => {
      expect(isStandalonePlayerRoute({ query: {} })).toBe(false)
    })

    it('returns true in electron when player query is set', () => {
      window.electronAPI = mockElectronApi({ send: vi.fn() })
      expect(isStandalonePlayerRoute({ query: { player: 'true' } })).toBe(true)
    })

    it('returns true in Tauri when player query is set', () => {
      mockTauri()
      expect(isStandalonePlayerRoute({ query: { player: 'true' } })).toBe(true)
    })

    it('returns false in browser even with player query', () => {
      expect(isStandalonePlayerRoute({ query: { player: 'true' } })).toBe(false)
    })
  })

  describe('openSeparatePlayer', () => {
    it('returns false in browser', () => {
      expect(openSeparatePlayer({ video: { id: 1 } })).toBe(false)
    })

    it('sends open-player through electron', () => {
      const payload = { video: { id: 1 }, videos: [], time: 0 }
      window.electronAPI = mockElectronApi({ send: vi.fn() })

      expect(openSeparatePlayer(payload)).toBe(true)
      expect(window.electronAPI!.send).toHaveBeenCalledWith('open-player', payload)
    })

    it('invokes open-player through Tauri', () => {
      const invoke = mockTauri()
      const payload = { video: { id: 2 }, videos: [], time: 1 }

      expect(openSeparatePlayer(payload)).toBe(true)
      expect(invoke).toHaveBeenCalledWith('open_player', { payload })
    })
  })

  describe('canOpenSeparatePlayer', () => {
    it('is false in browser', () => {
      expect(canOpenSeparatePlayer()).toBe(false)
    })

    it('is true in electron', () => {
      window.electronAPI = mockElectronApi({ send: vi.fn() })
      expect(canOpenSeparatePlayer()).toBe(true)
    })

    it('is true in Tauri', () => {
      mockTauri()
      expect(canOpenSeparatePlayer()).toBe(true)
    })
  })

  describe('destroySeparatePlayerWindow', () => {
    it('does nothing in browser', async () => {
      await expect(destroySeparatePlayerWindow()).resolves.toBeUndefined()
    })

    it('invokes destroyPlayer in electron', async () => {
      const invoke = vi.fn().mockResolvedValue(undefined)
      window.electronAPI = mockElectronApi({ invoke })

      await destroySeparatePlayerWindow()

      expect(invoke).toHaveBeenCalledWith('destroyPlayer')
    })

    it('invokes destroy_player in Tauri', async () => {
      const invoke = mockTauri()
      await destroySeparatePlayerWindow()
      expect(invoke).toHaveBeenCalledWith('destroy_player', { payload: null })
    })
  })

  describe('closeSeparatePlayerWindow', () => {
    it('invokes close_player in Tauri', async () => {
      const invoke = mockTauri()
      await closeSeparatePlayerWindow()
      expect(invoke).toHaveBeenCalledWith('close_player', { payload: null })
    })
  })
})
