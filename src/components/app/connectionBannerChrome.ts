export type ConnectionBannerChrome = 'none' | 'mac-traffic-lights' | 'win-caption'

export interface ConnectionBannerChromeInput {
  /** macOS draws its traffic lights over the page in the top-left corner. */
  macTrafficLightsVisible: boolean
  /** Windows custom chrome: the page draws its own caption buttons in the top-right corner. */
  winElectronUi: boolean
  fullscreen: boolean
}

/**
 * The banner sits on the top edge of a frameless window, so it must leave the window controls
 * uncovered and keep the window draggable. Fullscreen hides both kinds of controls.
 */
export function resolveConnectionBannerChrome(input: ConnectionBannerChromeInput): ConnectionBannerChrome {
  if (input.fullscreen) return 'none'
  if (input.winElectronUi) return 'win-caption'
  if (input.macTrafficLightsVisible) return 'mac-traffic-lights'
  return 'none'
}
