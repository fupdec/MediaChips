/**
 * `MEDIA_CHIPS_LINUX_UI=1` previews the Linux window chrome on macOS/Windows: an ordinary
 * OS-framed window (no hidden title bar, no traffic lights) and a renderer that believes it
 * runs on Linux. The renderer reads the OS from the user agent (src/composable/useAppPlatform.ts),
 * so the preview swaps the platform part of the UA instead of threading a flag through the UI.
 */
export function isLinuxUiPreview(env: NodeJS.ProcessEnv, platform: NodeJS.Platform): boolean {
  return platform !== 'linux' && env.MEDIA_CHIPS_LINUX_UI === '1' && env.MEDIA_CHIPS_WIN_UI !== '1'
}

const LINUX_UA_PLATFORM = '(X11; Linux x86_64)'

/** Replace the first `(...)` platform token of a Chromium UA with the Linux desktop one. */
export function toLinuxUserAgent(userAgent: string): string {
  return userAgent.replace(/\([^)]*\)/, LINUX_UA_PLATFORM)
}
