/**
 * Lazy chunks of the app bar. The bar itself and the pieces it always shows (search,
 * notifications, tabs) are separate chunks; loading them only when each one renders makes a
 * waterfall (shell -> AppBar -> its children), so the header popped in piece by piece well after
 * the window appeared. `prefetchAppBarChunks` starts all of them at once while startup still
 * waits for settings and locale, and the async components then resolve from the module cache.
 */
export const loadAppBar = () => import('@/components/app/AppBar.vue')
export const loadGlobalSearch = () => import('@/components/app/appbar/GlobalSearch.vue')
export const loadNotifications = () => import('@/components/app/appbar/Notifications.vue')
export const loadAppBarTabs = () => import('@/components/app/appbar/Tabs.vue')

export const APP_BAR_CHUNK_LOADERS: ReadonlyArray<() => Promise<unknown>> = [
  loadAppBar,
  loadGlobalSearch,
  loadNotifications,
  loadAppBarTabs,
]

/** Starts every loader in parallel; a failed prefetch is retried by the component that renders it. */
export function prefetchChunks(loaders: ReadonlyArray<() => Promise<unknown>>): void {
  for (const load of loaders) {
    try {
      void load().catch(() => {})
    } catch {
      // A loader that throws synchronously is retried on render too.
    }
  }
}

export function prefetchAppBarChunks(): void {
  prefetchChunks(APP_BAR_CHUNK_LOADERS)
}
