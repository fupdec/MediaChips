import { ref } from 'vue'

/** Lightweight shell flag so AppPreloader does not import the full player store at startup. */
export const isPlayerUiActive = ref(false)

/**
 * Mount the Player tree on first play (or standalone player window).
 * Stays true for the rest of the session so teardown/IPC stay stable.
 */
export const shouldMountPlayer = ref(false)

let pendingPlayVideo: unknown | null = null

export function ensurePlayerMounted() {
  shouldMountPlayer.value = true
}

/** Stash until Player session registers its eventBus listener; cleared when handled. */
export function stashPlayVideo(data: unknown) {
  ensurePlayerMounted()
  pendingPlayVideo = data
}

export function clearStashedPlayVideo() {
  pendingPlayVideo = null
}

export function takeStashedPlayVideo() {
  const data = pendingPlayVideo
  pendingPlayVideo = null
  return data
}
