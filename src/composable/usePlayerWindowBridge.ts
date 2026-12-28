import {mediaIpcPayload} from '@/utils/mediaIpcPayload'
import { computed } from 'vue'
import { useRoute } from 'vue-router'
import { useAppStore } from '@/stores/app'
import { usePlayerStore } from '@/stores/player'
import {useItemsListSync} from '@/composable/itemsListSync'
import { subscribeElectronIpc } from '@/utils/electronIpc'
import { isStandalonePlayerRoute } from '@/utils/playerWindow'
import { getAuthToken, setAuthToken } from '@/services/authSession'
import { refreshLockedConfig } from '@/services/configService'
import eventBus from '@/utils/eventBus'
import type { MediaItem } from '@/types/stores'
import type { PlayVideoPayload } from '@/services/electronBridge'
import type {
  PlayerWindowBridgeAttachOptions,
  UsePlayerWindowBridgeOptions,
} from '@/types/player'

export function usePlayerWindowBridge({
  onInvalidPlayData,
}: UsePlayerWindowBridgeOptions = {}) {
  const route = useRoute()
  const appStore = useAppStore()
  const playerStore = usePlayerStore()
  const listSync = useItemsListSync()

  const isPlayerWindow = computed(() => isStandalonePlayerRoute(route))

  const buildPlayerWindowTitle = (item: MediaItem | null | undefined) => {
    const base = appStore.app_title || 'MediaChips'
    const fileName = item?.basename || item?.name
    return fileName ? `${base} - ${fileName}` : base
  }

  const updatePlayerWindowTitle = (item: MediaItem) => {
    if (!isPlayerWindow.value) return
    const title = buildPlayerWindowTitle(item)
    playerStore.mediaWindowTitle = title
    document.title = title
  }

  const resetPlayerWindowTitle = () => {
    if (!isPlayerWindow.value) return
    playerStore.mediaWindowTitle = ''
    document.title = appStore.app_title || 'MediaChips'
  }

  const updateItemVideo = (
    id: number | string,
    patch?: Record<string, unknown>,
  ) => {
    const data = {
      ids: [id],
      type: 'media',
      ...(patch ? {patch} : {}),
    }

    if (isPlayerWindow.value && window.electronAPI?.send) {
      window.electronAPI.send('getItemsFromDb', mediaIpcPayload(data))
    } else {
      listSync.getItemsFromDb(data)
    }
  }

  const exitElectronFullscreenIfNeeded = () => {
    const isMacos = navigator.platform.indexOf('Mac') > -1
    if (window.os && isMacos && window.electronAPI?.send) {
      window.electronAPI.send('setFullScreen', false)
    }
  }

  /** Asks the main process to stop and hide the player window; false when this is not one. */
  const requestWindowClose = () => {
    if (!isPlayerWindow.value || !window.electronAPI?.invoke) return false
    void window.electronAPI.invoke('closePlayer')
    return true
  }

  let cleanups: Array<() => void> = []

  const detach = () => {
    cleanups.forEach((cleanup) => cleanup())
    cleanups = []
  }

  /** Take over the main window's login before the first request for the video. */
  const adoptSession = async (token: string, mediaToken?: string) => {
    const changed = getAuthToken() !== token
    // Media credentials can rotate independently of the login session.
    setAuthToken(token, mediaToken)
    try {
      await refreshLockedConfig()
    } catch (error) {
      console.warn('Failed to refresh config in the player window:', error)
    }
    if (!changed) return
    appStore.isLocked = false
    eventBus.$emit('app:authenticated')
  }

  const attach = ({ onPlayVideo, onStopPlaying }: PlayerWindowBridgeAttachOptions) => {
    detach()

    if (window.electronAPI?.on) {
      let latestPlay = 0
      cleanups.push(() => { latestPlay++ })
      const handlePlayVideo = async (...args: unknown[]) => {
        const data = args[1] as PlayVideoPayload | undefined
        const play = ++latestPlay
        if (data?.authToken) {
          await adoptSession(data.authToken, data.mediaToken)
          // Another video was opened (or playback stopped) while the session was being set up.
          if (play !== latestPlay) return
        }
        if (data?.video) {
          onPlayVideo(data.video as MediaItem, (data.videos ?? []) as MediaItem[], data.time)
          return
        }
        onInvalidPlayData?.()
      }

      const handleStopPlaying = () => {
        latestPlay += 1
        onStopPlaying()
      }

      cleanups.push(subscribeElectronIpc('play-video', handlePlayVideo))
      cleanups.push(subscribeElectronIpc('stop-playing-video', handleStopPlaying))
    }
  }

  return {
    isPlayerWindow,
    updateItemVideo,
    updatePlayerWindowTitle,
    resetPlayerWindowTitle,
    exitElectronFullscreenIfNeeded,
    requestWindowClose,
    attach,
    detach,
  }
}
