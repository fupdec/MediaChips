import { useAppStore } from '@/stores/app'
import { typedApi } from '@/services/typedApi'
import { ensureStarterMeta } from '@/services/ensureStarterMeta'
import { isManagedMediaType } from '@/utils/mediaType'

// Bootstrap and Home can mount together. Share only the in-flight read for this library.
let pending: {path: string; request: Promise<number>} | undefined

export function initialLibraryTotal(): Promise<number> {
  const path = useAppStore().dbPath
  if (pending && pending.path === path) return pending.request
  const request = typedApi.getHomeExtendedStats()
    .then(({data}) => Number(data.total))
    .finally(() => {
      if (pending?.request === request) pending = undefined
    })
  pending = {path, request}
  return request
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

/** Seed defaults without changing the route requested by the user. */
export async function prepareEmptyLibrary(): Promise<void> {
  const app = useAppStore()
  const path = app.dbPath
  try {
    if (await initialLibraryTotal() === 0 && path === app.dbPath) {
      await ensureSilentStarterMetaForEmptyLibrary()
    }
  } catch (error) {
    console.error('Failed to check empty library:', error)
  }
}
