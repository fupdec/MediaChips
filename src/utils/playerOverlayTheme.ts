/**
 * Player chrome sits on top of video, so it stays dark for contrast in both the embedded
 * player and the separate window. App Light/Dark still drives the window fill and OS chrome.
 */
export function resolvePlayerOverlayTheme(_input: {
  standalone: boolean
  appDark: boolean
}): 'dark' | 'light' {
  return 'dark'
}
