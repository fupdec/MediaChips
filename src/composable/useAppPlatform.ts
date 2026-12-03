import { useAppStore } from '@/stores/app'

/** Operating system the UI runs on. Independent from the runtime and the window size. */
export type AppOs = 'mac' | 'win' | 'linux' | 'ios' | 'android' | 'other'

/** How the UI is hosted: Electron shell, installed PWA or a plain browser tab. */
export type AppEnv = 'electron' | 'pwa' | 'browser'

export interface AppPlatform {
  os: AppOs
  env: AppEnv
  isElectron: boolean
  /** Desktop macOS only; iPhone/iPad report "Mac OS X" in their UA but are `ios`. */
  isMac: boolean
  isWin: boolean
  isLinux: boolean
  isIos: boolean
  isAndroid: boolean
}

function defaultMaxTouchPoints(): number {
  return typeof navigator !== 'undefined' ? navigator.maxTouchPoints || 0 : 0
}

function defaultStandalone(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false
  try {
    return window.matchMedia('(display-mode: standalone)').matches
  } catch {
    return false
  }
}

export function detectOs(userAgent: string, maxTouchPoints = 0): AppOs {
  const ua = userAgent.toLowerCase()
  if (/iphone|ipad|ipod/.test(ua)) return 'ios'
  if (ua.includes('android')) return 'android'
  if (ua.includes('windows')) return 'win'
  if (ua.includes('macintosh') || ua.includes('mac os x')) {
    // iPadOS Safari requests the desktop site with a Mac UA; only touch gives it away.
    return maxTouchPoints > 1 ? 'ios' : 'mac'
  }
  if (ua.includes('linux') || ua.includes('x11')) return 'linux'
  return 'other'
}

export function detectAppPlatform(
  userAgent = navigator.userAgent.toLowerCase(),
  maxTouchPoints = defaultMaxTouchPoints(),
  standalone = defaultStandalone(),
): AppPlatform {
  const ua = userAgent.toLowerCase()
  const isElectron = ua.includes(' electron/')
  // Electron always reports the real desktop OS; touch screens there must not turn macOS into iOS.
  const os = detectOs(ua, isElectron ? 0 : maxTouchPoints)
  const env: AppEnv = isElectron ? 'electron' : standalone ? 'pwa' : 'browser'
  return {
    os,
    env,
    isElectron,
    isMac: os === 'mac',
    isWin: os === 'win',
    isLinux: os === 'linux',
    isIos: os === 'ios',
    isAndroid: os === 'android',
  }
}

/** Classes for the root element so styles can follow the OS and the host separately. */
export function platformClasses(platform: Pick<AppPlatform, 'os' | 'env'>): string[] {
  return [`os-${platform.os}`, `env-${platform.env}`]
}

export function useAppPlatform() {
  const store = useAppStore()
  const platform = detectAppPlatform()

  store.isElectron = platform.isElectron

  return platform
}
