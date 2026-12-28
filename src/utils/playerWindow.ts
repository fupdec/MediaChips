import {mediaIpcPayload} from '@/utils/mediaIpcPayload'
import type { RouteLocationNormalizedLoaded } from 'vue-router'
import { getAuthToken, getMediaToken } from '@/services/authSession'

type PlayerRouteLike = Pick<RouteLocationNormalizedLoaded, 'query'> | RouteLocationNormalizedLoaded

export function isStandalonePlayerRoute(route: PlayerRouteLike | null | undefined): boolean {
  if (!route?.query?.player) return false
  return Boolean(window.electronAPI)
}

export function openSeparatePlayer(data: Record<string, unknown>): boolean {
  if (!window.electronAPI?.send) return false

  // The player window has its own sessionStorage; without the token a password-protected
  // server refuses it the video.
  const authToken = getAuthToken()
  const mediaToken = getMediaToken()
  window.electronAPI.send('open-player', mediaIpcPayload(authToken ? {...data, authToken, ...(mediaToken ? {mediaToken} : {})} : data))
  return true
}

export function canOpenSeparatePlayer() {
  return Boolean(window.electronAPI?.send)
}

export async function destroySeparatePlayerWindow(): Promise<void> {
  if (!window.electronAPI?.invoke) return
  await window.electronAPI.invoke('destroyPlayer')
}
