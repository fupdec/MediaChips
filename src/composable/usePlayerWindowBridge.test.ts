import {describe, it, expect, beforeEach, afterEach, vi} from 'vitest'
import {ref} from 'vue'
import {usePlayerWindowBridge} from '@/composable/usePlayerWindowBridge'
import type { MediaItem } from '@/types/stores'
import type { ElectronBridgeAPI } from '@shared/electron/ipc'

function mockElectronApi(partial: Partial<ElectronBridgeAPI>): ElectronBridgeAPI {
  return partial as ElectronBridgeAPI
}

const routeRef = ref<{ query: Record<string, string> }>({query: {}})
const appState = {app_title: 'MediaChips Test'}
const playerState = {mediaWindowTitle: ''}
const emitMock = vi.fn()
const getItemsFromDbMock = vi.fn()

vi.mock('vue-router', () => ({
  useRoute: () => routeRef.value,
}))

vi.mock('@/stores/settings', () => ({
  useSettingsStore: () => ({}),
}))

vi.mock('@/stores/app', () => ({
  useAppStore: () => appState,
}))

vi.mock('@/stores/player', () => ({
  usePlayerStore: () => playerState,
}))

vi.mock('@/utils/eventBus', () => ({
  useEventBus: () => ({
    emit: emitMock,
  }),
}))

vi.mock('@/composable/itemsListSync', () => ({
  useItemsListSync: () => ({
    getItemsFromDb: getItemsFromDbMock,
  }),
}))

describe('usePlayerWindowBridge', () => {
  const originalElectronApi = window.electronAPI
  const originalOs = window.os

  beforeEach(() => {
    routeRef.value = {query: {}}
    appState.app_title = 'MediaChips Test'
    playerState.mediaWindowTitle = ''
    document.title = 'initial'
    emitMock.mockReset()
    getItemsFromDbMock.mockReset()
    delete window.electronAPI
    delete window.os
  })

  afterEach(() => {
    if (originalElectronApi === undefined) delete window.electronAPI
    else window.electronAPI = originalElectronApi

    if (originalOs === undefined) delete window.os
    else window.os = originalOs
  })

  it('detects standalone player route in electron', () => {
    routeRef.value = {query: {player: 'true'}}
    window.electronAPI = mockElectronApi({send: vi.fn()})

    const {isPlayerWindow} = usePlayerWindowBridge()
    expect(isPlayerWindow.value).toBe(true)
  })

  it('does not treat browser player query as standalone', () => {
    routeRef.value = {query: {player: 'true'}}

    const {isPlayerWindow} = usePlayerWindowBridge()
    expect(isPlayerWindow.value).toBe(false)
  })

  it('updates document title in standalone mode', () => {
    routeRef.value = {query: {player: 'true'}}
    window.electronAPI = mockElectronApi({send: vi.fn()})

    const {updatePlayerWindowTitle, resetPlayerWindowTitle} = usePlayerWindowBridge()
    updatePlayerWindowTitle({id: 1, name: 'clip.mp4'} as MediaItem)

    expect(document.title).toBe('MediaChips Test - clip.mp4')
    expect(playerState.mediaWindowTitle).toBe('MediaChips Test - clip.mp4')

    resetPlayerWindowTitle()
    expect(document.title).toBe('MediaChips Test')
    expect(playerState.mediaWindowTitle).toBe('')
  })

  it('loads items through list sync in inline mode', () => {
    const {updateItemVideo} = usePlayerWindowBridge()
    updateItemVideo(42)

    expect(getItemsFromDbMock).toHaveBeenCalledWith({
      ids: [42],
      type: 'media',
    })
    expect(emitMock).not.toHaveBeenCalled()
  })

  it('loads items through list sync with optional patch', () => {
    const {updateItemVideo} = usePlayerWindowBridge()
    updateItemVideo(42, {time: 123})

    expect(getItemsFromDbMock).toHaveBeenCalledWith({
      ids: [42],
      type: 'media',
      patch: {time: 123},
    })
    expect(emitMock).not.toHaveBeenCalled()
  })

  it('sends getItemsFromDb through electron in standalone mode', () => {
    routeRef.value = {query: {player: 'true'}}
    const send = vi.fn()
    window.electronAPI = mockElectronApi({send})

    const {updateItemVideo} = usePlayerWindowBridge()
    updateItemVideo(7, {time: 45})

    expect(send).toHaveBeenCalledWith('getItemsFromDb', {
      ids: [7],
      type: 'media',
      patch: {time: 45},
    })
    expect(getItemsFromDbMock).not.toHaveBeenCalled()
    expect(emitMock).not.toHaveBeenCalled()
  })

  it('attaches electron play and stop handlers', () => {
    const listeners = new Map<string, (...args: unknown[]) => void>()
    const unsubscribes: Array<() => void> = []
    window.electronAPI = mockElectronApi({
      on: vi.fn((event: string, handler: (...args: unknown[]) => void) => {
        listeners.set(event, handler)
        const unsubscribe = vi.fn()
        unsubscribes.push(unsubscribe)
        return unsubscribe
      }),
    })

    const onPlayVideo = vi.fn()
    const onStopPlaying = vi.fn()
    const onInvalidPlayData = vi.fn()
    const {attach, detach} = usePlayerWindowBridge({onInvalidPlayData})

    attach({onPlayVideo, onStopPlaying})

    listeners.get('play-video')?.(null, {video: {id: 1}, videos: [], time: 0})
    expect(onPlayVideo).toHaveBeenCalledWith({id: 1}, [], 0)

    listeners.get('play-video')?.(null, {})
    expect(onInvalidPlayData).toHaveBeenCalled()

    listeners.get('stop-playing-video')?.()
    expect(onStopPlaying).toHaveBeenCalled()

    detach()
    expect(unsubscribes).toHaveLength(2)
    unsubscribes.forEach((unsubscribe) => {
      expect(unsubscribe).toHaveBeenCalledTimes(1)
    })
  })

  it('accepts Tauri shell-ipc play payload without an event arg', () => {
    const shellListeners: Array<(event: Event) => void> = []
    ;(window as unknown as {__TAURI_INTERNALS__?: {invoke: () => Promise<unknown>}}).__TAURI_INTERNALS__ = {
      invoke: vi.fn(),
    }
    const onSpy = vi.spyOn(window, 'addEventListener').mockImplementation((type, handler) => {
      if (type === 'mediachips:shell-ipc' && typeof handler === 'function') {
        shellListeners.push(handler as (event: Event) => void)
      }
    })

    const onPlayVideo = vi.fn()
    const onStopPlaying = vi.fn()
    const {attach, detach} = usePlayerWindowBridge()
    attach({onPlayVideo, onStopPlaying})
    expect(shellListeners).toHaveLength(2)

    const dispatch = (channel: string, args: unknown[]) => {
      const event = new CustomEvent('mediachips:shell-ipc', {detail: {channel, args}})
      for (const listener of shellListeners) listener(event)
    }

    dispatch('play-video', [{video: {id: 9}, videos: [], time: 3}])
    expect(onPlayVideo).toHaveBeenCalledWith({id: 9}, [], 3)

    dispatch('stop-playing-video', [])
    expect(onStopPlaying).toHaveBeenCalled()

    detach()
    onSpy.mockRestore()
    delete (window as unknown as {__TAURI_INTERNALS__?: unknown}).__TAURI_INTERNALS__
  })

  it('exits electron fullscreen on macOS when needed', () => {
    window.os = 'darwin'
    window.electronAPI = mockElectronApi({send: vi.fn()})
    vi.stubGlobal('navigator', {platform: 'MacIntel'})

    const {exitElectronFullscreenIfNeeded} = usePlayerWindowBridge()
    exitElectronFullscreenIfNeeded()

    expect(window.electronAPI.send).toHaveBeenCalledWith('setFullScreen', false)

    vi.unstubAllGlobals()
  })
})
