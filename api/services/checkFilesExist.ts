import { access } from 'fs/promises'
import { normalizeMediaPath } from '../utils/normalizeUserPath'
import { resolveExistingPath } from './contentHash'
import { isVirtualZipPath, zipEntryExists } from './zipGallery'
import { mapWithConcurrency } from './thumbEncoding'
import {isRemoteMediaPath} from '../../shared/remoteMedia'
import {getVolumeRoot} from '../../shared/volumeRoot'

const MAX_BATCH_SIZE = 100
/**
 * Cap parallel FS checks well below the libuv threadpool size (see SERVER_UV_THREADPOOL_SIZE).
 * Each check holds a pool thread for as long as the disk takes to answer: on a sleeping NAS
 * share or spun-down drive that is 100+ ms, and checks that fill the pool stall every thumbnail
 * read queued behind them. The result only styles cards (missing-file look), so it may lag.
 */
export const CHECK_FILES_EXIST_CONCURRENCY = 4

/** How long a drive / share answer is reused across grid batches. */
export const VOLUME_ROOT_CACHE_TTL_MS = 10_000

type VolumeAccess = (root: string) => Promise<boolean>

const defaultVolumeAccess: VolumeAccess = (root) => access(root).then(() => true, () => false)

let volumeAccess = defaultVolumeAccess
const volumeCache = new Map<string, {available: boolean; expiresAt: number}>()
const volumeInFlight = new Map<string, Promise<boolean>>()

/** Tests only: swap the drive probe and forget cached answers. */
export function setVolumeAccessForTests(probe: VolumeAccess | null): void {
  volumeAccess = probe ?? defaultVolumeAccess
  clearVolumeRootCache()
}

export function clearVolumeRootCache(): void {
  volumeCache.clear()
  volumeInFlight.clear()
}

/**
 * One probe per drive / share, shared by concurrent batches. An unplugged drive answers
 * once for all of its files, and a hung share blocks one thread instead of one per file.
 */
async function isVolumeAvailable(root: string, now = Date.now()): Promise<boolean> {
  const cached = volumeCache.get(root)
  if (cached && cached.expiresAt > now) return cached.available

  const pending = volumeInFlight.get(root)
  if (pending) return pending

  const probe = volumeAccess(root).then((available) => {
    volumeCache.set(root, {available, expiresAt: Date.now() + VOLUME_ROOT_CACHE_TTL_MS})
    return available
  }).finally(() => {
    volumeInFlight.delete(root)
  })
  volumeInFlight.set(root, probe)
  return probe
}

/**
 * Whether the drive / share holding `path` answers within `timeoutMs`. For quiet background work (metadata
 * backfill) that should skip a hung or unplugged share instead of waiting on every file of it. A slow answer
 * counts as unavailable now; the probe keeps running and its real answer is cached for the next caller.
 * Paths without a drive root (the system disk, relative paths) are treated as available.
 */
export async function isMediaVolumeResponsive(path: string, timeoutMs = 2_000): Promise<boolean> {
  const root = getVolumeRoot(normalizeMediaPath(path))
  if (!root) return true
  let timer: ReturnType<typeof setTimeout> | undefined
  const late = new Promise<boolean>((resolve) => {
    timer = setTimeout(() => resolve(false), timeoutMs)
    timer.unref?.()
  })
  try {
    return await Promise.race([isVolumeAvailable(root), late])
  } finally {
    clearTimeout(timer)
  }
}

export async function checkFilesExist(paths: string[]): Promise<Record<string, boolean>> {
  const uniquePaths = [...new Set(
    paths
      .filter((path): path is string => typeof path === 'string' && path.length > 0)
      .slice(0, MAX_BATCH_SIZE),
  )]

  const results: Record<string, boolean> = {}
  const fileChecks: Array<{path: string; normalized: string; root: string | null}> = []

  for (const path of uniquePaths) {
    if (isRemoteMediaPath(path)) {
      results[path] = true
      continue
    }
    const normalized = normalizeMediaPath(path)
    // A ZIP entry's root is its archive's drive; the entry check reads the archive anyway.
    const root = getVolumeRoot(normalized)
    fileChecks.push({path, normalized, root})
  }

  const roots = [...new Set(fileChecks.map((entry) => entry.root).filter((root): root is string => Boolean(root)))]
  const rootAvailable = new Map<string, boolean>()
  await mapWithConcurrency(roots, CHECK_FILES_EXIST_CONCURRENCY, async (root) => {
    rootAvailable.set(root, await isVolumeAvailable(root))
  })

  const pending = fileChecks.filter((entry) => {
    if (entry.root && rootAvailable.get(entry.root) === false) {
      results[entry.path] = false
      return false
    }
    return true
  })

  await mapWithConcurrency(pending, CHECK_FILES_EXIST_CONCURRENCY, async ({path, normalized}) => {
    if (isVirtualZipPath(normalized)) {
      results[path] = await zipEntryExists(normalized)
      return
    }
    const resolved = normalized ? await resolveExistingPath(normalized) : null
    results[path] = Boolean(resolved)
  })

  return results
}

export { MAX_BATCH_SIZE }
