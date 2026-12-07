import {detectAppPlatform} from '@/composable/useAppPlatform'
import {isTauriShell, isWinTauriShell} from '@/services/tauriShell'

function isElectronRenderer(): boolean {
  return navigator.userAgent.toLowerCase().includes(' electron/')
}

export function isRealWinElectron(): boolean {
  const ua = navigator.userAgent.toLowerCase()
  return ua.includes('windows') && isElectronRenderer()
}

/** True when the app should render Windows custom chrome (SystemBar + window buttons). */
export function isWinElectronUi(): boolean {
  if (isRealWinElectron()) return true
  // The Windows Tauri shell is frameless too and uses the same caption.
  if (isWinTauriShell()) return true
  if (!isElectronRenderer()) return false
  return window.appInfo?.forceWinUi === true
}

/** Desktop Electron shell (Windows / macOS / Linux) — tray settings apply here. */
export function isDesktopElectronUi(): boolean {
  return isElectronRenderer()
}

/** macOS Electron or Tauri main window — traffic lights draw over the page (`mainWindow.ts`). */
export function isMacDesktopShell(): boolean {
  const {isMac, isElectron} = detectAppPlatform()
  return isMac && (isElectron || isTauriShell())
}

export type WindowsCaptionStyle = 'win10' | 'win11'

/** First Windows 11 build: Windows 11 still reports version 10.0, only the build tells them apart. */
const WIN11_FIRST_BUILD = 22000

/**
 * Which native caption-button look to imitate. Windows 10 (build < 22000) gets the MDL2 buttons;
 * Windows 11 and anything unknown (UI preview on macOS/Linux) get the Fluent ones.
 */
export function resolveWindowsCaptionStyle(platform?: string, systemVersion?: string): WindowsCaptionStyle {
  if (platform !== 'win32' || !systemVersion) return 'win11'
  const build = Number(systemVersion.split('.')[2])
  if (!Number.isFinite(build)) return 'win11'
  return build < WIN11_FIRST_BUILD ? 'win10' : 'win11'
}

export function currentWindowsCaptionStyle(): WindowsCaptionStyle {
  const osApi = typeof window === 'undefined' ? undefined : window.osAPI
  return resolveWindowsCaptionStyle(osApi?.platform, osApi?.systemVersion)
}
