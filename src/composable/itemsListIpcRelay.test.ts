import {afterEach, describe, expect, it, vi} from 'vitest'
import type {ElectronBridgeAPI} from '@shared/electron/ipc'
import {subscribeItemsListIpcRelay} from '@/composable/itemsListIpcRelay'

type Listener = (...args: unknown[]) => void

/** Mirrors electron/preload.ts: generic channels call the listener with the payload only. */
function installPreloadLikeBridge() {
  const listeners = new Map<string, Set<Listener>>()
  window.electronAPI = {
    on: (channel: string, callback: Listener) => {
      if (!listeners.has(channel)) listeners.set(channel, new Set())
      listeners.get(channel)!.add(callback)
      return () => listeners.get(channel)?.delete(callback)
    },
  } as unknown as ElectronBridgeAPI
  return (channel: string, payload: unknown) => {
    listeners.get(channel)?.forEach((listener) => listener(payload))
  }
}

describe('subscribeItemsListIpcRelay', () => {
  afterEach(() => {
    delete (window as {electronAPI?: unknown}).electronAPI
  })

  it('passes the relayed payloads from the player window to the card list', () => {
    const deliver = installPreloadLikeBridge()
    const handlers = {
      getItemsFromDb: vi.fn(),
      updateVideoFrames: vi.fn(),
      removeEntitiesFromState: vi.fn(),
    }
    subscribeItemsListIpcRelay(handlers)

    deliver('getItemsFromDb', {ids: [7], type: 'media'})
    deliver('updateVideoFrames', 7)
    deliver('removeEntitiesFromState', {ids: [8], type: 'media'})

    expect(handlers.getItemsFromDb).toHaveBeenCalledWith({ids: [7], type: 'media'})
    expect(handlers.updateVideoFrames).toHaveBeenCalledWith(7)
    expect(handlers.removeEntitiesFromState).toHaveBeenCalledWith({ids: [8], type: 'media'})
  })

  it('ignores empty payloads and stops after unsubscribe', () => {
    const deliver = installPreloadLikeBridge()
    const handlers = {
      getItemsFromDb: vi.fn(),
      updateVideoFrames: vi.fn(),
      removeEntitiesFromState: vi.fn(),
    }
    const unsubscribe = subscribeItemsListIpcRelay(handlers)

    deliver('getItemsFromDb', undefined)
    deliver('updateVideoFrames', 'nope')
    expect(handlers.getItemsFromDb).not.toHaveBeenCalled()
    expect(handlers.updateVideoFrames).not.toHaveBeenCalled()

    unsubscribe()
    deliver('getItemsFromDb', {ids: [1], type: 'media'})
    expect(handlers.getItemsFromDb).not.toHaveBeenCalled()
  })
})
