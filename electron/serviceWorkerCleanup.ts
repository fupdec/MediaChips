import type {Session} from 'electron'

/**
 * The window loads the same SPA over http://localhost:<port> that browsers and the LAN PWA use.
 * The renderer never registers the PWA service worker in Electron (src/services/registerPwa.ts),
 * but a worker that got registered in the desktop profile anyway keeps controlling the window:
 * after an update the first launch shows the previous build from its cache, and only the next
 * launch shows the new one. Electron must not own a service worker, so drop any worker and its
 * caches before the main window loads.
 */
export const STALE_SERVICE_WORKER_STORAGES = ['serviceworkers', 'cachestorage'] as const

export async function clearStaleServiceWorkers(
  session: Pick<Session, 'clearStorageData'>,
  logWarn: (message: string) => void = (message) => console.warn(message),
): Promise<void> {
  try {
    await session.clearStorageData({storages: [...STALE_SERVICE_WORKER_STORAGES]})
  } catch (error) {
    // A failure only means an old worker may still serve a cached build once; never block startup.
    logWarn(`Clearing stale service workers failed: ${error instanceof Error ? error.message : String(error)}`)
  }
}
