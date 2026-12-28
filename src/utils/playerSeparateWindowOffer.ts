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

/**
 * The "open unsupported videos in the system player" setting applies to local videos only.
 * The separate player window keeps its own settings store, so the switch stays in the in-app player.
 */
export function canOfferSystemPlayerSetting(input: {
  isPlayerWindow: boolean
  isAudioMode: boolean
  isRemote: boolean
  fileExists: boolean
  playbackError: boolean
}): boolean {
  return (
    !input.isPlayerWindow
    && !input.isAudioMode
    && !input.isRemote
    && input.fileExists
    && input.playbackError
  )
}

/**
 * Whether a failure means "this player cannot decode the file". A remote source reports an
 * unreachable file with the same code (4) as an unknown format, so there the codec has to confirm it.
 */
export function isUnsupportedFormatFailure(input: {
  errorCode: number | null | undefined
  codecUnsupported: boolean
  isRemote: boolean
}): boolean {
  return input.codecUnsupported
    || input.errorCode === 3
    || (input.errorCode === 4 && !input.isRemote)
}
