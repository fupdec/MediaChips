/**
 * When native mpv chrome classes (`mpv-native-active` / `-window`) and transparent shells
 * may stay on the document. They must follow an open native session in the *separate*
 * player window only — never the main library window. Embedded hole punch
 * (`mpv-native-embedded` / `--mpv-hole`) collapsed the vibrancy sidebar.
 */
export function isMpvNativeChromeActive(input: {
  nativeEngine: boolean
  playerActive: boolean
  standaloneWindow: boolean
}): boolean {
  // Main window: never apply mpv chrome, even if a leftover nativeEngine flag survives.
  if (!input.standaloneWindow) return false
  return input.nativeEngine
}

/**
 * Native mpv runs only in the separate player window. The in-app dialog stays on HTML5 so
 * the main window never takes the video hole / transparent shells that broke the sidebar.
 * A VR view reads the frames of an HTML5 <video>, so such a video leaves mpv in the separate window too.
 */
export function shouldPreferNativePlayer(input: {
  standaloneWindow: boolean
  isAudio: boolean
  isVr: boolean
}): boolean {
  return input.standaloneWindow && !input.isAudio && !input.isVr
}
