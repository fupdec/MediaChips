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
  try {
    const {data} = await typedApi.matchScraperScenesBatch({mediaIds})
    for (const item of data.results) {
      if (item.data) out.set(item.mediaId, item.data as SceneScraperScene[])
    }
  } catch (error) {
    // Prefetch is an optimisation only: every file still falls back to its own lookup.
    console.warn('Batch fingerprint lookup failed:', extractApiErrorMessage(error))
  }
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
