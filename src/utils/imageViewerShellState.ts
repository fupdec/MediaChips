import {ref} from 'vue'

/**
 * Mount the ImageViewer tree on first open. Stays true for the rest of the
 * session so a later close does not drop the eventBus listener.
 */
export const shouldMountImageViewer = ref(false)

let pendingViewImage: unknown | null = null

export function ensureImageViewerMounted() {
  shouldMountImageViewer.value = true
}

/** Stash until ImageViewer registers its eventBus listener; cleared when handled. */
export function stashViewImage(data: unknown) {
  ensureImageViewerMounted()
  pendingViewImage = data
}

export function clearStashedViewImage() {
  pendingViewImage = null
}

export function takeStashedViewImage() {
  const data = pendingViewImage
  pendingViewImage = null
  return data
}
