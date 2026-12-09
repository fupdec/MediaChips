import {typedApi} from '@/services/typedApi'
import {
  parseSceneScraperMarkersApplyResult,
  parseSceneScraperMarkersResponse,
  parseSceneScraperSearchResponse,
} from '../schemas/sceneScraper'
import type {
  SceneScraperScene,
  SceneScraperMarkersApplyResult,
  SceneScraperMarkersResponse,
  SceneScraperSearchResponse,
} from '../types/sceneScraper'
import axios from 'axios'
import {isTpdbRateLimitError, sleepMs, tpdbBatchRetryDelayMs} from '../utils/tpdbRateLimit'

function extractApiErrorMessage(error: unknown): string {
  if (axios.isAxiosError(error)) {
    const message = error.response?.data?.message
    if (typeof message === 'string' && message.trim()) return message
  }

  if (error instanceof Error && error.message) return error.message
  return 'Scene search failed'
}

export async function searchScraperScenes(
  query: string,
  {limit = 24}: {limit?: number} = {},
): Promise<SceneScraperSearchResponse> {
  try {
    const {data} = await typedApi.searchScraperScenes({query, limit})
    return parseSceneScraperSearchResponse(data)
  } catch (error) {
    throw new Error(extractApiErrorMessage(error), {cause: error})
  }
}

/** Fingerprint hits for many files in one request: mediaId -> scenes (`[]` miss, absent = unknown). */
export async function matchScraperScenesBatch(
  mediaIds: number[],
): Promise<Map<number, SceneScraperScene[]>> {
  const out = new Map<number, SceneScraperScene[]>()
  if (!mediaIds.length) return out

  const maxAttempts = 4
  let lastError: unknown
  for (let attempt = 0; attempt < maxAttempts; attempt++) {
    try {
      const {data} = await typedApi.matchScraperScenesBatch({mediaIds})
      for (const item of data.results) {
        // Keep confirmed misses (`[]`); only skip null/undefined (unknown → per-file lookup).
        if (Array.isArray(item.data)) out.set(item.mediaId, item.data as SceneScraperScene[])
      }
      return out
    } catch (error) {
      lastError = error
      const message = extractApiErrorMessage(error)
      // Never fall through to N individual fingerprint lookups on a hot rate limit —
      // that stampede is what turns a short pause into hundreds of failed items.
      if (isTpdbRateLimitError(error) || isTpdbRateLimitError(new Error(message))) {
        if (attempt < maxAttempts - 1) {
          await sleepMs(tpdbBatchRetryDelayMs(attempt))
          continue
        }
        throw new Error(message, {cause: error})
      }
      console.warn('Batch fingerprint lookup failed:', message)
      return out
    }
  }
  if (lastError) throw lastError
  return out
}

export async function matchScraperScenes({
  mediaId,
  query,
  limit = 24,
  skipFingerprint = false,
}: {
  mediaId: number
  query?: string
  limit?: number
  skipFingerprint?: boolean
}): Promise<SceneScraperSearchResponse> {
  try {
    const {data} = await typedApi.matchScraperScenes({mediaId, query, limit, skipFingerprint})
    return parseSceneScraperSearchResponse(data)
  } catch (error) {
    throw new Error(extractApiErrorMessage(error), {cause: error})
  }
}

export async function fetchSceneMarkers(sceneId: string): Promise<SceneScraperMarkersResponse> {
  try {
    const {data} = await typedApi.fetchSceneMarkers(sceneId)
    return parseSceneScraperMarkersResponse(data)
  } catch (error) {
    throw new Error(extractApiErrorMessage(error), {cause: error})
  }
}

export async function applySceneMarkersFromTpdb({
  sceneId,
  mediaId,
  merge = 'merge',
  markerMetaId = null,
}: {
  sceneId: string
  mediaId: number
  merge?: 'merge' | 'replace'
  markerMetaId?: number | null
}): Promise<SceneScraperMarkersApplyResult> {
  try {
    const {data} = await typedApi.applySceneMarkers({
      sceneId,
      mediaId,
      merge,
      markerMetaId,
    })
    return parseSceneScraperMarkersApplyResult(data)
  } catch (error) {
    throw new Error(extractApiErrorMessage(error), {cause: error})
  }
}
