import {computed} from 'vue'
import {detectAppPlatform} from '@/composable/useAppPlatform'
import {useMainWindowFullscreen} from '@/composable/useMainWindowFullscreen'
import {isMacDesktopShell, isWinElectronUi} from '@/utils/electronUi'

export interface MacTrafficLightsInput {
  isMac: boolean
  macDesktopShell: boolean
  /** Windows chrome forced on a Mac (`MEDIA_CHIPS_WIN_UI=1`) brings its own system bar. */
  winElectronUi: boolean
  fullscreen: boolean
}

/**
 * The main window on macOS hides its title bar and draws the traffic lights over the page
 * (electron/mainWindow.ts), so the page must keep that corner free. Fullscreen hides them.
 */
export function macTrafficLightsVisible(input: MacTrafficLightsInput): boolean {
  return input.isMac && input.macDesktopShell && !input.winElectronUi && !input.fullscreen
}

export function useMacTrafficLights() {
  const {isMac} = detectAppPlatform()
  const macDesktopShell = isMacDesktopShell()
  const winElectronUi = isWinElectronUi()
  const {isFullscreen} = useMainWindowFullscreen()

  const trafficLightsVisible = computed(() => macTrafficLightsVisible({
    isMac,
    macDesktopShell,
    winElectronUi,
    fullscreen: isFullscreen.value,
  }))

  return {trafficLightsVisible}
}
