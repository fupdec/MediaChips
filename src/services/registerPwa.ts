import {isTauriShell} from '@/services/tauriShell'

/**
 * Register the PWA service worker in browser/LAN hosts only.
 * Electron and Tauri already load the same SPA over localhost and must not own
 * a SW: a cached app shell would outlive app updates.
 */
export async function registerPwa(): Promise<void> {
  if (typeof window === 'undefined') return
  if (window.electronAPI) return
  if (!('serviceWorker' in navigator)) return
  if (isTauriShell()) {
    await dropServiceWorkers()
    return
  }

  try {
    const {registerSW} = await import('virtual:pwa-register')
    registerSW({immediate: true})
  } catch (error) {
    console.warn('PWA service worker registration skipped:', error)
  }
}

/** Unregister workers left by earlier desktop builds and drop their app-shell cache. */
async function dropServiceWorkers(): Promise<void> {
  try {
    const registrations = await navigator.serviceWorker.getRegistrations()
    if (!registrations.length) return
    await Promise.all(registrations.map((registration) => registration.unregister()))
    if ('caches' in window) {
      const keys = await caches.keys()
      await Promise.all(keys.map((key) => caches.delete(key)))
    }
  } catch (error) {
    console.warn('Could not remove the service worker:', error)
  }
}

/**
 * Drop the installed app-shell cache and reload so phones pick up a new build.
 * Safe to call when no service worker is present (still busts the URL).
 */
export async function forceClearAppShellCache(): Promise<void> {
  if (typeof window === 'undefined') return

  if ('serviceWorker' in navigator) {
    const registrations = await navigator.serviceWorker.getRegistrations()
    await Promise.all(registrations.map((registration) => registration.unregister()))
  }

  if ('caches' in window) {
    const keys = await caches.keys()
    await Promise.all(keys.map((key) => caches.delete(key)))
  }

  const url = new URL(window.location.href)
  url.searchParams.set('_nocache', String(Date.now()))
  window.location.replace(url.toString())
}
