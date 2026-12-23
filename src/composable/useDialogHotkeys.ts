import {onBeforeUnmount, onMounted} from 'vue'

const NOT_A_DIALOG = '.v-tooltip, .v-snackbar, .v-overlay--contained'

/**
 * True when no other open overlay sits above this one. Vuetify numbers overlays by opening order in the inline
 * z-index, so the last opened one wins; tooltips and snackbars never own the keyboard.
 */
export function isTopOverlay(overlay: Element, {ignoreMenus = false} = {}): boolean {
  if (!overlay.classList.contains('v-overlay--active')) return false
  const layer = (el: Element) => Number((el as HTMLElement).style?.zIndex) || 0
  let top: Element = overlay
  for (const other of document.querySelectorAll('.v-overlay--active')) {
    if (other.matches(NOT_A_DIALOG) || (ignoreMenus && other.matches('.v-menu'))) continue
    if (layer(other) > layer(top)) top = other
  }
  return top === overlay
}

/** By physical key too, so the shortcut also works in non-Latin layouts (Ctrl+Ы). */
const isSaveHotkey = (event: KeyboardEvent) =>
  (event.metaKey || event.ctrlKey) && !event.altKey && !event.shiftKey
  && (event.key.toLowerCase() === 's' || event.code === 'KeyS')

/**
 * Keyboard of one dialog: Esc and Ctrl/⌘+S act only on the top one.
 * Non-persistent dialogs already close on Esc through Vuetify, so `canEscape` should be true only for persistent ones.
 */
export function useDialogHotkeys(opts: {
  /** Any element inside the dialog. */
  element: () => Element | null | undefined
  canEscape?: () => boolean
  onEscape?: () => void
  /** Returns the save action, or nothing when the dialog has none. */
  save?: () => (() => void) | undefined
}) {
  const overlayOf = () => opts.element()?.closest('.v-overlay') ?? null
  // Decided before any other listener runs: by the time the event bubbles, a menu above may already be closed.
  let ownsEscape = false

  function onCapture(event: KeyboardEvent) {
    ownsEscape = false
    if (event.key !== 'Escape' || event.isComposing) return
    const overlay = overlayOf()
    ownsEscape = !!overlay && isTopOverlay(overlay)
  }

  function onBubble(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      // defaultPrevented / stopPropagation: a field inside the dialog used this Esc itself.
      if (!ownsEscape || event.defaultPrevented || !opts.canEscape?.()) return
      // Vuetify would answer Esc in a persistent dialog with a shake.
      event.stopPropagation()
      opts.onEscape?.()
      return
    }
    if (!isSaveHotkey(event)) return
    const save = opts.save?.()
    const overlay = save && overlayOf()
    if (!save || !overlay || !isTopOverlay(overlay, {ignoreMenus: true})) return
    event.preventDefault()
    if (!event.repeat) save()
  }

  onMounted(() => {
    window.addEventListener('keydown', onCapture, true)
    document.addEventListener('keydown', onBubble)
  })
  onBeforeUnmount(() => {
    window.removeEventListener('keydown', onCapture, true)
    document.removeEventListener('keydown', onBubble)
  })
}
