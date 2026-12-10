/**
 * When the in-app HTML player fails on a reachable video, Electron can reopen
 * the same item in the separate mpv window (any codec) and close the dialog.
 */
export function canOfferSeparatePlayerFromHtmlError(input: {
  canOpenSeparatePlayer: boolean
  isPlayerWindow: boolean
  isAudioMode: boolean
  fileExists: boolean
  playbackError: boolean
}): boolean {
  return (
    input.canOpenSeparatePlayer
    && !input.isPlayerWindow
    && !input.isAudioMode
    && input.fileExists
    && input.playbackError
  )
}
