import {computed} from 'vue'
import {useMacTrafficLights} from '@/composable/useMacTrafficLights'
import {useMainWindowFullscreen} from '@/composable/useMainWindowFullscreen'
import {isWinElectronUi} from '@/utils/electronUi'

/** Title-bar band where traffic lights / caption buttons live (mac titlebar / SystemBar). */
export const WINDOW_CHROME_HEIGHT = 48
/** macOS traffic lights width (78) + dialog header start pad (12). */
export const TRAFFIC_LIGHTS_ZONE_WIDTH = 90
/** Windows caption (3×46) + drag strip, matching AppBar windows-caption-space. */
export const WIN_CAPTION_ZONE_WIDTH = 170

export interface WinCaptionVisibleInput {
  winElectronUi: boolean
  fullscreen: boolean
}

/** Windows custom caption buttons sit fixed top-right; native fullscreen hides them. */
export function winCaptionVisible(input: WinCaptionVisibleInput): boolean {
  return input.winElectronUi && !input.fullscreen
}

export interface DialogHeaderTrafficLightsInsetInput {
  trafficLightsVisible: boolean
  headerTop: number
  headerLeft: number
  chromeHeight?: number
  trafficZoneWidth?: number
}

/** True when the header sits in the top band and overlaps the traffic-light corner. */
export function dialogHeaderNeedsTrafficLightsInset(
  input: DialogHeaderTrafficLightsInsetInput,
): boolean {
  if (!input.trafficLightsVisible) return false
  const chromeHeight = input.chromeHeight ?? WINDOW_CHROME_HEIGHT
  const trafficZoneWidth = input.trafficZoneWidth ?? TRAFFIC_LIGHTS_ZONE_WIDTH
  return input.headerTop < chromeHeight && input.headerLeft < trafficZoneWidth
}

export interface DialogHeaderWinCaptionInsetInput {
  winCaptionVisible: boolean
  headerTop: number
  headerRight: number
  windowWidth: number
  chromeHeight?: number
  captionWidth?: number
}

/** True when the header sits in the top band and overlaps the Windows caption corner. */
export function dialogHeaderNeedsWinCaptionInset(
  input: DialogHeaderWinCaptionInsetInput,
): boolean {
  if (!input.winCaptionVisible) return false
  const chromeHeight = input.chromeHeight ?? WINDOW_CHROME_HEIGHT
  const captionWidth = input.captionWidth ?? WIN_CAPTION_ZONE_WIDTH
  return input.headerTop < chromeHeight && input.headerRight > input.windowWidth - captionWidth
}

/**
 * Insets for frameless window chrome: macOS traffic lights (top-left) and Windows
 * caption buttons (top-right). Consumers pad their flush-top bars when these are true.
 */
export function useWindowChromeInsets() {
  const {trafficLightsVisible} = useMacTrafficLights()
  const {isFullscreen} = useMainWindowFullscreen()
  const winElectronUi = isWinElectronUi()

  const winCaptionVisibleRef = computed(() => winCaptionVisible({
    winElectronUi,
    fullscreen: isFullscreen.value,
  }))

  return {
    trafficLightsVisible,
    winCaptionVisible: winCaptionVisibleRef,
  }
}
