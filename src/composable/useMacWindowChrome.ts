import {computed, onScopeDispose, watch, type Ref} from 'vue'
import {useTheme} from 'vuetify'
import {useSettingsStore} from '@/stores/settings'
import {detectAppPlatform} from '@/composable/useAppPlatform'
import {isMacTauriShell, invokeDesktopShell} from '@/services/tauriShell'
import {isPlayerUiActive} from '@/utils/playerShellState'
import {isMacDesktopShell, isWinElectronUi} from '@/utils/electronUi'
import {scheduleMacTrafficLightSync} from '@/composable/macTrafficLightSync'

export interface MacVibrancyInput {
  sidebarChrome: boolean
  isMac: boolean
  macDesktopShell: boolean
  winElectronUi: boolean
  /** The player draws native video under the page; the material would cover it. */
  playerActive: boolean
}

export function macVibrancyWanted(input: MacVibrancyInput): boolean {
  return input.sidebarChrome
    && input.isMac
    && input.macDesktopShell
    && !input.winElectronUi
    && !input.playerActive
}

/**
 * macOS window look for the sidebar chrome: the translucent system sidebar material behind a
 * see-through sidebar (`html.mac-vibrancy`), and the dimmed look of an inactive window
 * (`html.window-inactive`), like native apps.
 */
export function useMacWindowChrome(sidebarChrome: Ref<boolean>) {
  const {isMac} = detectAppPlatform()
  const macDesktopShell = isMacDesktopShell()
  const winElectronUi = isWinElectronUi()
  const theme = useTheme()
  const settings = useSettingsStore()
  const systemTheme = computed(() => settings.system_dark_mode === '1')
  const dark = computed(() => theme.global.current.value.dark)
  const root = document.documentElement

  const macChrome = computed(() => sidebarChrome.value && isMac && macDesktopShell && !winElectronUi)
  const vibrancy = computed(() => macVibrancyWanted({
    sidebarChrome: sidebarChrome.value,
    isMac,
    macDesktopShell,
    winElectronUi,
    playerActive: isPlayerUiActive.value,
  }))

  let requested: boolean | null = null
  watch([vibrancy, dark, systemTheme], ([on, isDark, followSystem]) => {
    root.classList.toggle('mac-vibrancy', on)
    // Nothing to undo on the first run when the material was never asked for.
    if (requested === null && !on) return
    requested = on
    // An explicit native appearance also overrides prefers-color-scheme in WKWebView.
    // Leave it unset in system mode so OS changes keep reaching the theme listener.
    const payload = followSystem ? {enabled: on} : {enabled: on, dark: isDark}
    void invokeDesktopShell('setMainWindowVibrancy', isMacTauriShell() ? payload : on).catch(() => {
      // Older shells without the channel keep the opaque look.
    }).finally(() => { scheduleMacTrafficLightSync() })
  }, {immediate: true})

  watch(macChrome, (on) => {
    if (on) scheduleMacTrafficLightSync()
  })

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
    if (requested) void invokeDesktopShell('setMainWindowVibrancy', false).catch(() => {})
  })
}
