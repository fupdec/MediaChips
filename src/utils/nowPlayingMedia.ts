import {readonly, ref} from 'vue'

export const NOW_PLAYING_BROADCAST_CHANNEL = 'mediachips-now-playing'

const nowPlayingMediaId = ref<number | null>(null)

let channel: BroadcastChannel | null = null
let listening = false

function normalizeMediaId(id: unknown): number | null {
  const n = Number(id)
  return Number.isFinite(n) && n > 0 ? n : null
}

/** Id to paint on grid cards: playlist cursor first, then the loaded media object. */
export function resolveNowPlayingMediaId(player: {
  active: boolean
  nowPlaying: number
  playlist: Array<{id?: unknown} | null | undefined>
  media?: {id?: unknown} | null
}): number | null {
  if (!player.active) return null
  return normalizeMediaId(player.playlist[player.nowPlaying]?.id ?? player.media?.id)
}

function ensureChannel(): BroadcastChannel | null {
  if (typeof BroadcastChannel === 'undefined') return null
  if (!channel) channel = new BroadcastChannel(NOW_PLAYING_BROADCAST_CHANNEL)
  return channel
}

/** Shared id for grid cards in this window (in-app player or relay from the separate player). */
export function useNowPlayingMediaId() {
  return readonly(nowPlayingMediaId)
}

/** @internal Vitest / direct reads */
export function getNowPlayingMediaId(): number | null {
  return nowPlayingMediaId.value
}

/**
 * Publish the media currently open in the player. Local state updates immediately;
 * other windows (main grid vs separate player) hear it over BroadcastChannel.
 */
export function setNowPlayingMediaId(id: unknown, options?: {broadcast?: boolean}): void {
  const next = normalizeMediaId(id)
  if (nowPlayingMediaId.value !== next) nowPlayingMediaId.value = next
  if (options?.broadcast === false) return
  try {
    ensureChannel()?.postMessage({mediaId: next})
  } catch {
    // Channel may be closed during teardown.
  }
}

/** Main window: apply now-playing updates from the separate player window. */
export function installNowPlayingMediaListener(): () => void {
  if (listening) return () => {}
  const ch = ensureChannel()
  if (!ch) return () => {}
  listening = true
  const onMessage = (event: MessageEvent<{mediaId?: unknown}>) => {
    const next = normalizeMediaId(event?.data?.mediaId)
    if (nowPlayingMediaId.value !== next) nowPlayingMediaId.value = next
  }
  ch.addEventListener('message', onMessage)
  return () => {
    ch.removeEventListener('message', onMessage)
    listening = false
  }
}

export function resetNowPlayingMediaForTests(): void {
  nowPlayingMediaId.value = null
  channel?.close()
  channel = null
  listening = false
}
