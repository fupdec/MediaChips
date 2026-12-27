import {parseCloudMediaPath} from '@shared/cloudAccounts'
import { API_ROUTES } from '@shared/api/routes'
import { normalizePastedFilePath } from '@/utils/filePathInput'
import { buildApiUrl, getApiBaseUrl } from '@/services/apiClient'
import { getMediaToken } from '@/services/authSession'
import { typedApi } from '@/services/typedApi'
import { checkFileExistsElectron, isElectron } from '@/services/electronBridge'
import { queueFileExistenceCheck } from '@/utils/fileExistenceBatcher'
import { isViteDevProxyMode } from '@/utils/apiBaseUrl'
import {parseDriveMediaPath} from '@shared/cloudDrive'
import {isNasMediaPath, isRemoteMediaPath} from '@shared/remoteMedia'
import {getVolumeRoot} from '@shared/volumeRoot'

const NEGATIVE_CACHE_TTL_MS = 60_000
const POSITIVE_CACHE_TTL_MS = 5 * 60_000
// Large mosaics scroll through tens of thousands of cards; a small cache re-checked
// every file when scrolling back.
const FILE_EXISTS_CACHE_MAX = 20_000
const VOLUME_ROOT_CACHE_TTL_MS = 10_000

const negativeCache = new Map<string, number>()
const positiveCache = new Map<string, number>()

function trimCache(map: Map<string, number>, max = FILE_EXISTS_CACHE_MAX) {
  while (map.size > max) {
    const oldest = map.keys().next().value
    if (oldest === undefined) break
    map.delete(oldest)
  }
}

const volumeRootCache = new Map<string, {available: boolean; expiresAt: number}>()
const volumeRootInFlight = new Map<string, Promise<boolean | null>>()

/**
 * Electron: one IPC probe per drive / share (cached briefly) instead of one per card.
 * null = could not tell (no bridge); callers then check the file itself.
 */
async function isVolumeRootAvailable(root: string): Promise<boolean | null> {
  const cached = volumeRootCache.get(root)
  if (cached && cached.expiresAt > Date.now()) return cached.available

  const pending = volumeRootInFlight.get(root)
  if (pending) return pending

  const probe = checkFileExistsElectron(root).then((available) => {
    if (available !== null) {
      volumeRootCache.set(root, {available, expiresAt: Date.now() + VOLUME_ROOT_CACHE_TTL_MS})
    }
    return available
  }).finally(() => {
    volumeRootInFlight.delete(root)
  })
  volumeRootInFlight.set(root, probe)
  return probe
}

function getCachedNegativeResult(filePath: string) {
  const expiresAt = negativeCache.get(filePath)
  if (!expiresAt) return null
  if (Date.now() >= expiresAt) {
    negativeCache.delete(filePath)
    return null
  }
  return false
}

function getCachedPositiveResult(filePath: string) {
  const expiresAt = positiveCache.get(filePath)
  if (!expiresAt) return null
  if (Date.now() >= expiresAt) {
    positiveCache.delete(filePath)
    return null
  }
  return true
}

function rememberNegativeResult(filePath: string) {
  negativeCache.delete(filePath)
  negativeCache.set(filePath, Date.now() + NEGATIVE_CACHE_TTL_MS)
  positiveCache.delete(filePath)
  trimCache(negativeCache)
}

function rememberPositiveResult(filePath: string) {
  positiveCache.delete(filePath)
  positiveCache.set(filePath, Date.now() + POSITIVE_CACHE_TTL_MS)
  negativeCache.delete(filePath)
  trimCache(positiveCache)
}

export function invalidateFileExistsCache(filePath?: string) {
  if (filePath) {
    negativeCache.delete(filePath)
    positiveCache.delete(filePath)
    return
  }

  negativeCache.clear()
  positiveCache.clear()
  volumeRootCache.clear()
}

function canCheckFileViaApi() {
  // Vite dev uses an empty base URL so /api goes through the proxy.
  return isViteDevProxyMode() || Boolean(getApiBaseUrl())
}

async function checkFileExistsRemote(filePath: string) {
  if (!canCheckFileViaApi()) return false

  try {
    const response = await typedApi.checkFileExists(filePath)
    const exists = response.data?.exists === true
    if (exists) rememberPositiveResult(filePath)
    else rememberNegativeResult(filePath)
    return exists
  } catch {}

  try {
    const response = await typedApi.resolvePath(filePath)
    const exists = Boolean(response.data?.exists)
    if (exists) rememberPositiveResult(filePath)
    else rememberNegativeResult(filePath)
    return exists
  } catch {
    // Transient API/cold-start failures must not paint the whole grid as missing
    // (desaturated “black” cards) for NEGATIVE_CACHE_TTL_MS.
    return true
  }
}

export async function checkFileExists(filePath: string) {
  // URL-backed library entries are resolved on playback, not probed on disk.
  if (isRemoteMediaPath(filePath)) return true
  const normalized = normalizePastedFilePath(filePath)
  filePath = typeof normalized === 'string' ? normalized : filePath
  if (!filePath) return false

  const cachedNegative = getCachedNegativeResult(filePath)
  if (cachedNegative === false) return false

  const cachedPositive = getCachedPositiveResult(filePath)
  if (cachedPositive === true) return true

  // Drive / share gone: every file on it is missing, no per-file request needed.
  // The server's batch check does the same for browser and NAS clients.
  const volumeRoot = isElectron() ? getVolumeRoot(filePath) : null
  if (volumeRoot && volumeRoot !== filePath) {
    if (await isVolumeRootAvailable(volumeRoot) === false) {
      rememberNegativeResult(filePath)
      return false
    }
  }

  // Prefer batched HTTP like the browser; IPC only when the API is unavailable.
  if (canCheckFileViaApi()) {
    try {
      const exists = await queueFileExistenceCheck(filePath)
      if (exists) rememberPositiveResult(filePath)
      else rememberNegativeResult(filePath)
      return exists
    } catch {
      return checkFileExistsRemote(filePath)
    }
  }

  const electronResult = await checkFileExistsElectron(filePath)
  if (electronResult !== null) {
    if (electronResult) rememberPositiveResult(filePath)
    else rememberNegativeResult(filePath)
    return electronResult
  }

  return false
}

// Bump when /api/get-file caching semantics change so browsers drop stale
// responses previously stored under older Cache-Control policies.
const GET_FILE_CACHE_VERSION = '5'

export function buildLocalFileUrl(
  imgPath: string,
  outside?: boolean,
  cacheBust: boolean | number = false,
  options?: {maxEdge?: number},
): string {
  const cloud = parseCloudMediaPath(imgPath)
  if (cloud) {
    const params = new URLSearchParams({key: cloud.resourceKey})
    const token = getMediaToken()
    if (token) params.set('token', token)
    return buildApiUrl(`/api/cloud-accounts/${cloud.connectionId}/stream?${params}`)
  }
  const driveFileId = parseDriveMediaPath(imgPath)
  if (driveFileId) {
    const token = getMediaToken()
    return buildApiUrl(`/api/drive/files/${driveFileId}/stream`) + (token ? `?token=${encodeURIComponent(token)}` : '')
  }
  const params = new URLSearchParams()
  if (isNasMediaPath(imgPath)) {
    params.set('path', imgPath)
    const token = getMediaToken()
    if (token) params.set('token', token)
    return buildApiUrl(`/api/nas/image?${params.toString()}`)
  }
  params.set('url', imgPath)
  params.set('cv', GET_FILE_CACHE_VERSION)
  if (outside) params.set('outside', '1')
  if (cacheBust === true) params.set('_t', String(Date.now()))
  else if (typeof cacheBust === 'number' && Number.isFinite(cacheBust)) {
    params.set('_t', String(cacheBust))
  }
  const maxEdge = Number(options?.maxEdge)
  if (Number.isFinite(maxEdge) && maxEdge >= 64 && maxEdge <= 8192) {
    params.set('maxEdge', String(Math.round(maxEdge)))
  }

  const token = getMediaToken()
  if (token) params.set('token', token)

  return buildApiUrl(`${API_ROUTES.getFile}?${params.toString()}`)
}

export function getLocalImage(
  imgPath: string,
  outside?: boolean,
  cacheBust: boolean | number = false,
) {
  if (!imgPath) return '/images/unavailable.png'

  return buildLocalFileUrl(imgPath, outside, cacheBust)
}

export async function createThumb(
  timestamp: number,
  inputPath: string,
  outputPath: string,
  width: number,
  overwrite?: boolean,
) {
  return typedApi.createThumb({
    timestamp,
    inputPath,
    outputPath,
    width,
    overwrite,
  })
}

export async function deleteLocalFile(filePath: string) {
  return typedApi.deleteLocalFile(filePath)
}

function resolveCreateImageUrl(image: string): string | null {
  const trimmed = image?.trim()
  if (!trimmed) return null
  if (/^https?:\/\//i.test(trimmed)) return trimmed
  if (/^\/\//.test(trimmed)) return `https:${trimmed}`
  return null
}

function sleep(ms: number) {
  return new Promise((resolve) => setTimeout(resolve, ms))
}

/** createImage historically returned 201; tolerate 200. Soft-fail path uses 202. */
export function isCreateImageSuccessStatus(status: number | undefined): boolean {
  return status === 201 || status === 200
}

export async function createImage(
  image: string,
  outputPath: string,
  sizes?: unknown,
) {
  const url = resolveCreateImageUrl(image)
  const maxAttempts = url ? 3 : 1
  let lastResponse

  for (let attempt = 1; attempt <= maxAttempts; attempt++) {
    lastResponse = await typedApi.createImage({
      image,
      outputPath,
      url,
      sizes,
    })

    if (isCreateImageSuccessStatus(lastResponse.status)) {
      return lastResponse
    }

    if (attempt < maxAttempts) {
      await sleep(400 * attempt)
    }
  }

  return lastResponse!
}

/** Save the app's placeholder poster when a scraper has no usable image. */
export async function createUnavailableImage(
  outputPath: string,
  sizes?: unknown,
) {
  return createImage('/images/unavailable.png', outputPath, sizes)
}
