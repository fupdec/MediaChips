import {ref} from 'vue'

export const NOW_PLAYING_BROADCAST_CHANNEL = 'mediachips-now-playing'

const nowPlayingMediaId = ref<number | null>(null)
/** Media handed to the system player, mpv or IINA; they never report back to the app. */
const externalPlayingMediaId = ref<number | null>(null)
let externalPlayingTimer: ReturnType<typeof setTimeout> | null = null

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

/** Our own player's update. Opening a video there replaces the one last sent to an external player. */
function applyNowPlayingMediaId(next: number | null): void {
  if (nowPlayingMediaId.value !== next) nowPlayingMediaId.value = next
  if (next != null) clearExternalPlayingMedia()
}

/** Whether a grid card's media is open in the in-app, separate or external player. */
export function isMediaNowPlaying(id: unknown): boolean {
  const mediaId = normalizeMediaId(id)
  return mediaId != null
    && (mediaId === nowPlayingMediaId.value || mediaId === externalPlayingMediaId.value)
}

/**
 * Mark media opened in an external player. Closing that player cannot be detected, so the mark
 * lasts until another video opens or the media's duration (in seconds) has passed.
 */
export function setExternalPlayingMedia(id: unknown, duration?: unknown): void {
  clearExternalPlayingMedia()
  const mediaId = normalizeMediaId(id)
  externalPlayingMediaId.value = mediaId
  const seconds = Number(duration)
  if (mediaId == null || !Number.isFinite(seconds) || seconds <= 0) return
  externalPlayingTimer = setTimeout(clearExternalPlayingMedia, seconds * 1000)
}

/** With an id, clears only that media, so a late failure cannot unmark a newer video. */
export function clearExternalPlayingMedia(id?: number): void {
  if (id != null && externalPlayingMediaId.value !== id) return
  if (externalPlayingTimer != null) clearTimeout(externalPlayingTimer)
  externalPlayingTimer = null
  externalPlayingMediaId.value = null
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
  applyNowPlayingMediaId(next)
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
    applyNowPlayingMediaId(normalizeMediaId(event?.data?.mediaId))
  }
  ch.addEventListener('message', onMessage)
  return () => {
    ch.removeEventListener('message', onMessage)
    listening = false
  }
}

export function resetNowPlayingMediaForTests(): void {
  nowPlayingMediaId.value = null
  clearExternalPlayingMedia()
  channel?.close()
  channel = null
  listening = false
}
