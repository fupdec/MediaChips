import {onScopeDispose, watch} from 'vue'
import {useOutsideCloseHint} from '@/composable/useOutsideCloseHint'
import {
  createDelayedClose,
  createOutsideDoubleClickCloser,
  PLAYER_CLICK_SHAKE_MS,
} from '@/utils/playerOutsideClose'

/**
 * Closes a persistent dialog on a scrim double-click and hints at it after a single click.
 * Only for dialogs where closing by accident costs nothing: no unsaved input, no running work.
 * Bind `onClickOutside` to `@click:outside` and `hintVisible` to `OutsideCloseHint`.
 */
export function useOutsideDoubleClickClose(options: {
  /** Whether a double-click may close the dialog now; also false once it is closed. */
  enabled: () => boolean
  close: () => void
}) {
  const doubleClick = createOutsideDoubleClickCloser()
  const hint = useOutsideCloseHint()
  // click:outside runs before Vuetify starts the shake of a blocked click; let it finish.
  const closeAfterShake = createDelayedClose({
    delayMs: PLAYER_CLICK_SHAKE_MS,
    close: () => {
      if (options.enabled()) options.close()
    },
  })

  const reset = () => {
    doubleClick.reset()
    hint.hide()
    closeAfterShake.cancel()
  }

  watch(options.enabled, (enabled) => {
    if (!enabled) reset()
  })
  onScopeDispose(reset)

  const onClickOutside = () => {
    if (!options.enabled()) return
    if (doubleClick.registerClick()) {
      hint.hide()
      closeAfterShake.request()
      return
    }
    hint.show()
  }

  return {hintVisible: hint.visible, onClickOutside}
}
