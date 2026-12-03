import {computed, onScopeDispose, watch, type Ref} from 'vue'
import {detectAppPlatform} from '@/composable/useAppPlatform'
import {getElectronAPI} from '@/services/electronBridge'
import {isPlayerUiActive} from '@/utils/playerShellState'
import {isWinElectronUi} from '@/utils/electronUi'

export interface MacVibrancyInput {
  sidebarChrome: boolean
  isMac: boolean
  isElectron: boolean
  winElectronUi: boolean
  /** The player draws native video under the page; the material would cover it. */
  playerActive: boolean
}

export function macVibrancyWanted(input: MacVibrancyInput): boolean {
  return input.sidebarChrome
    && input.isMac
    && input.isElectron
    && !input.winElectronUi
    && !input.playerActive
}

/**
 * macOS window look for the sidebar chrome: the translucent system sidebar material behind a
 * see-through sidebar (`html.mac-vibrancy`), and the dimmed look of an inactive window
 * (`html.window-inactive`), like native apps.
 */
export function useMacWindowChrome(sidebarChrome: Ref<boolean>) {
  const {isMac, isElectron} = detectAppPlatform()
  const winElectronUi = isWinElectronUi()
  const root = document.documentElement

  const macChrome = computed(() => sidebarChrome.value && isMac && isElectron && !winElectronUi)
  const vibrancy = computed(() => macVibrancyWanted({
    sidebarChrome: sidebarChrome.value,
    isMac,
    isElectron,
    winElectronUi,
    playerActive: isPlayerUiActive.value,
  }))

  let requested: boolean | null = null
  watch(vibrancy, (on) => {
    root.classList.toggle('mac-vibrancy', on)
    if (requested === on) return
    // Nothing to undo on the first run when the material was never asked for.
    if (requested === null && !on) return
    requested = on
    void getElectronAPI()?.invoke?.('setMainWindowVibrancy', on)?.catch(() => {
      // Older shells without the channel keep the opaque look.
    })
  }, {immediate: true})

  const syncFocus = () => {
    root.classList.toggle('window-inactive', macChrome.value && !document.hasFocus())
  }
  watch(macChrome, syncFocus, {immediate: true})
  window.addEventListener('focus', syncFocus)
  window.addEventListener('blur', syncFocus)

  onScopeDispose(() => {
    window.removeEventListener('focus', syncFocus)
    window.removeEventListener('blur', syncFocus)
    root.classList.remove('mac-vibrancy', 'window-inactive')
    if (requested) void getElectronAPI()?.invoke?.('setMainWindowVibrancy', false)?.catch(() => {})
  })
}
