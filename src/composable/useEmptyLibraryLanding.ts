import router from '@/router'
import { useAppStore } from '@/stores/app'
import { typedApi } from '@/services/typedApi'
import { ensureStarterMeta } from '@/services/ensureStarterMeta'
import { isManagedMediaType } from '@/utils/mediaType'

/** Returns true when the active database has no media rows. */
export async function isLibraryEmpty(): Promise<boolean> {
  try {
    const {data} = await typedApi.getHomeExtendedStats()
    return Number(data?.total || 0) === 0
  } catch (error) {
    console.error('Failed to check empty library:', error)
    return false
  }
}

/** Ensure starter Tags exist for the current (possibly new) empty database. */
export async function ensureSilentStarterMetaForEmptyLibrary(): Promise<void> {
  const app = useAppStore()
  const mediaTypeIds = (app.mediaTypes || [])
    .filter(isManagedMediaType)
    .map((mediaType) => Number(mediaType.id))
    .filter((id) => id > 0)

  if (!mediaTypeIds.length) return

  try {
    await ensureStarterMeta({mediaTypeIds})
  } catch (error) {
    console.error('Failed to ensure starter meta for empty library:', error)
  }
}

/**
 * Empty libraries stay on Home (choose-folder CTA lives there).
 * Still seeds starter meta; does not yank the user into /media.
 */
export async function navigateToLibraryIfEmpty(): Promise<void> {
  if (!(await isLibraryEmpty())) return

  await ensureSilentStarterMetaForEmptyLibrary()

  const route = router.currentRoute.value
  if (
    route.path === '/'
    || route.path === '/media'
    || route.path === '/meta'
    || route.path === '/settings'
    || route.path === '/drive-spike'
  ) {
    return
  }

  await router.replace('/')
}

/**
 * After app ready / DB switch: empty libraries land on Home with starter meta.
 * Non-empty libraries keep the caller’s navigation (usually Home).
 */
export async function landEmptyLibraryAfterReady(): Promise<void> {
  if (!(await isLibraryEmpty())) return
  await navigateToLibraryIfEmpty()
}
