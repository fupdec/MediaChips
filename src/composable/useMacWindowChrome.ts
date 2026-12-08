import {computed, onScopeDispose, watch, type Ref} from 'vue'
import {detectAppPlatform} from '@/composable/useAppPlatform'
import {getElectronAPI} from '@/services/electronBridge'
import {isRealWinElectron, isWinElectronUi} from '@/utils/electronUi'

export interface SidebarVibrancyInput {
  sidebarChrome: boolean
  isMac: boolean
  isWin: boolean
  isElectron: boolean
  /** Windows chrome preview on macOS/Linux — no Acrylic/vibrancy API there. */
  winUiPreview: boolean
  /**
   * @deprecated Native mpv no longer runs in the main window. Kept optional for call sites.
   */
  playerActive?: boolean
}

/** @deprecated Use SidebarVibrancyInput. */
export type MacVibrancyInput = SidebarVibrancyInput

/**
 * Live vibrancy / Acrylic is off: clear window fill + dialog scrims kept collapsing
 * the drawer. Sidebar chrome stays opaque.
 */
export function sidebarVibrancyWanted(_input: SidebarVibrancyInput): boolean {
  return false
}

/** @deprecated Use sidebarVibrancyWanted. */
export function macVibrancyWanted(input: SidebarVibrancyInput): boolean {
  return sidebarVibrancyWanted(input)
}

function clearVibrancyClass(root: HTMLElement) {
  root.classList.remove('sidebar-vibrancy', 'mac-vibrancy', 'sidebar-wallpaper-blur')
}

function clearWallpaperVars(root: HTMLElement) {
  root.style.removeProperty('--mc-sidebar-wallpaper')
  root.style.removeProperty('--mc-wp-screen-x')
  root.style.removeProperty('--mc-wp-screen-y')
  root.style.removeProperty('--mc-wp-screen-w')
  root.style.removeProperty('--mc-wp-screen-h')
  root.style.removeProperty('--mc-wp-win-x')
  root.style.removeProperty('--mc-wp-win-y')
}

/**
 * Desktop sidebar chrome (opaque drawer) and the dimmed look of an inactive window
 * (`html.window-inactive`). Does not enable system vibrancy / Acrylic.
 */
export function useMacWindowChrome(sidebarChrome: Ref<boolean>) {
  const {isMac, isElectron} = detectAppPlatform()
  const isWin = isRealWinElectron()
  const winElectronUi = isWinElectronUi()
  const winUiPreview = winElectronUi && !isWin
  const root = document.documentElement

  // Strip leftover mpv hole/chrome, vibrancy, and wallpaper frost from HMR sessions.
  const isStandalonePlayer = typeof window !== 'undefined'
    && window.location.search.includes('player=true')
  if (!isStandalonePlayer) {
    root.classList.remove(
      'mpv-native-active',
      'mpv-native-window',
      'mpv-native-embedded',
      'sidebar-wallpaper-blur',
      'sidebar-vibrancy',
      'mac-vibrancy',
    )
    root.style.removeProperty('--mpv-hole')
    clearWallpaperVars(root)
    void getElectronAPI()?.invoke?.('setMainWindowVibrancy', false)?.catch(() => {})
  }

  const desktopChrome = computed(() => (
    sidebarChrome.value
    && isElectron
    && !winUiPreview
    && (isMac || isWin)
  ))

  const syncFocus = () => {
    root.classList.toggle('window-inactive', desktopChrome.value && !document.hasFocus())
  }
  watch(desktopChrome, (on) => {
    root.classList.toggle('sidebar-chrome-shell', on)
    clearVibrancyClass(root)
    clearWallpaperVars(root)
    syncFocus()
  }, {immediate: true})

  window.addEventListener('focus', syncFocus)
  window.addEventListener('blur', syncFocus)

  onScopeDispose(() => {
    window.removeEventListener('focus', syncFocus)
    window.removeEventListener('blur', syncFocus)
    clearVibrancyClass(root)
    clearWallpaperVars(root)
    root.classList.remove('window-inactive', 'sidebar-chrome-shell')
    void getElectronAPI()?.invoke?.('setMainWindowVibrancy', false)?.catch(() => {})
  })
}
