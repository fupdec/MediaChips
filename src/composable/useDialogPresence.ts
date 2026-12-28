import {onScopeDispose, ref} from 'vue'

const CONTAINER = 'v-overlay-container'

/**
 * Whether any Vuetify dialog is open. A `body:has(.v-dialog…)` selector would say the same, but it makes
 * Chrome recalculate the styles of the whole page on every DOM change (see hasSelectorAnchors.test.ts).
 * Only the overlay roots are observed, so changes inside a dialog cost nothing.
 */
export function useDialogPresence() {
  const dialogOpen = ref(false)
  let container: Element | null = null

  const update = () => {
    dialogOpen.value = [...(container?.children ?? [])].some(el =>
      el.classList.contains('v-dialog') && el.classList.contains('v-overlay--active'))
  }

  const overlays = new MutationObserver((records) => {
    if (records.some(record => record.type === 'childList')) watchOverlays()
    update()
  })

  // Vuetify adds the container to <body> with the first overlay.
  const body = new MutationObserver(findContainer)

  function watchOverlays() {
    overlays.disconnect()
    if (!container) return
    overlays.observe(container, {childList: true})
    for (const el of container.children) overlays.observe(el, {attributes: true, attributeFilter: ['class']})
  }

  function findContainer() {
    const next = document.body.querySelector(`:scope > .${CONTAINER}`)
    if (next === container) return
    container = next
    watchOverlays()
    update()
  }

  body.observe(document.body, {childList: true})
  findContainer()

  onScopeDispose(() => {
    body.disconnect()
    overlays.disconnect()
  })

  return dialogOpen
}
