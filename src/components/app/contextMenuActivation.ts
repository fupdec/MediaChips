// Guards context-menu items against accidental activation.
// Items used to fire on any `mouseup`, so the release of the right button that opened the menu,
// or the tail of a double click, could run an action (even a destructive one) under the cursor.
// An item now runs only for a full primary-button press that started on that same item,
// and not within a short moment after the menu appeared.

export const CONTEXT_MENU_ACTIVATION_DELAY_MS = 300

type PointerLike = Pick<MouseEvent, 'button' | 'currentTarget'>

export function createContextMenuActivationGuard(
  now: () => number = () => performance.now(),
  delayMs = CONTEXT_MENU_ACTIVATION_DELAY_MS,
) {
  let openedAt = Number.NEGATIVE_INFINITY
  let pressedOn: EventTarget | null = null

  return {
    opened() {
      openedAt = now()
      pressedOn = null
    },
    press(event: PointerLike) {
      const ready = now() - openedAt >= delayMs
      pressedOn = ready && event.button === 0 ? event.currentTarget : null
    },
    release(event: PointerLike): boolean {
      const ok = event.button === 0 && pressedOn != null && pressedOn === event.currentTarget
      pressedOn = null
      return ok
    },
  }
}
