import {describe, it, expect, beforeEach, afterEach, vi} from 'vitest'
import {ref} from 'vue'
import {usePlayerWindowBridge} from '@/composable/usePlayerWindowBridge'
import {clearAuthToken, getAuthToken, getMediaToken} from '@/services/authSession'
import type { MediaItem } from '@/types/stores'
import type { ElectronBridgeAPI } from '@shared/electron/ipc'

function mockElectronApi(partial: Partial<ElectronBridgeAPI>): ElectronBridgeAPI {
  return partial as ElectronBridgeAPI
}

const routeRef = ref<{ query: Record<string, string> }>({query: {}})
const appState = {app_title: 'MediaChips Test', isLocked: false}
const playerState = {mediaWindowTitle: ''}
const {emitMock, refreshLockedConfigMock} = vi.hoisted(() => ({emitMock: vi.fn(), refreshLockedConfigMock: vi.fn()}))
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
  default: {$emit: emitMock},
  useEventBus: () => ({
    emit: emitMock,
  }),
}))

vi.mock('@/services/configService', () => ({refreshLockedConfig: refreshLockedConfigMock}))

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

  it('takes over the main window login before playing', async () => {
    const listeners = new Map<string, (...args: unknown[]) => void>()
    window.electronAPI = mockElectronApi({
      on: vi.fn((event: string, handler: (...args: unknown[]) => void) => {
        listeners.set(event, handler)
        return vi.fn()
      }),
    })
    let configReady = () => {}
    refreshLockedConfigMock.mockImplementation(() => new Promise<void>((resolve) => { configReady = resolve }))
    appState.isLocked = true
    const onPlayVideo = vi.fn()
    usePlayerWindowBridge().attach({onPlayVideo, onStopPlaying: vi.fn()})
    const play = (id: number) => listeners.get('play-video')?.(null, {video: {id}, videos: [], time: 0, authToken: 'session-1', mediaToken: 'media-' + id})

    try {
      play(1)
      expect(getAuthToken()).toBe('session-1')
      expect(onPlayVideo).not.toHaveBeenCalled()
      configReady()
      await vi.waitFor(() => expect(onPlayVideo).toHaveBeenCalledWith({id: 1}, [], 0))
      expect(appState.isLocked).toBe(false)
      expect(emitMock).toHaveBeenCalledExactlyOnceWith('app:authenticated')

      // Stopped while the session is still being set up: the video must not start afterwards.
      play(2)
      expect(getMediaToken()).toBe('media-2')
      listeners.get('stop-playing-video')?.()
      configReady()
      await new Promise((resolve) => setTimeout(resolve))
      expect(onPlayVideo).toHaveBeenCalledTimes(1)
    } finally {
      clearAuthToken()
    }
  })

  it('asks the main process to hide the window only in standalone mode', () => {
    const invoke = vi.fn(async () => undefined)
    window.electronAPI = mockElectronApi({invoke: invoke as never})
    expect(usePlayerWindowBridge().requestWindowClose()).toBe(false)
    expect(invoke).not.toHaveBeenCalled()

    routeRef.value = {query: {player: 'true'}}
    expect(usePlayerWindowBridge().requestWindowClose()).toBe(true)
    expect(invoke).toHaveBeenCalledExactlyOnceWith('closePlayer')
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
