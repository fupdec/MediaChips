import {apiClient} from '../apiClient'
import {API_ROUTES} from '@shared/api/routes'
import {
  parseCamGirlFinderSearchResponse,
  parseSceneScraperMarkersApplyResult,
  parseSceneScraperMatchBatchResponse,
  parseSceneScraperUnidentifiedResponse,
  parseSceneScraperIdentificationStats,
  parseSceneScraperMarkersResponse,
  parseSceneScraperSearchResponse,
  parseScraperPerformerSearchResponse,
} from '@shared/schemas'
import {validated} from './validate'

export interface ScraperSiteProfile {
  id?: number | string
  uuid?: string
  name?: string
  short_name?: string
  url?: string
  description?: string
  logo?: string
  favicon?: string
  poster?: string
}

export const scrapersApi = {
  searchScraperPerformers(params: {gender?: string; page?: number; q?: string; performerId?: string} = {}) {
    return apiClient.get(API_ROUTES.scraperSearchPerformers, {params}).then((res) => ({
      ...res,
      data: validated(parseScraperPerformerSearchResponse, res.data),
    }))
  },

  searchScraperSites(params: {q?: string; page?: number; siteId?: string} = {}) {
    return apiClient.get<{data?: ScraperSiteProfile[]}>(API_ROUTES.scraperSearchSites, {params})
  },

  searchScraperScenes(body: {query: string; limit?: number}) {
    return apiClient.post(API_ROUTES.scraperSearchScenes, body).then((res) => ({
      ...res,
      data: validated(parseSceneScraperSearchResponse, res.data),
    }))
  },

  recordSceneIdentifications(body: {
    items: Array<{
      mediaId: number
      status: 'matched' | 'not_found'
      sceneId?: string | null
      method?: 'oshash' | 'search' | 'review' | 'manual' | null
      confidence?: number | null
    }>
  }) {
    return apiClient.post(API_ROUTES.scraperSceneIdentifications, body)
  },

  getSceneIdentificationStats(params: {mediaTypeId?: number} = {}) {
    return apiClient.get(API_ROUTES.scraperIdentificationStats, {params}).then((res) => ({
      ...res,
      data: validated(parseSceneScraperIdentificationStats, res.data),
    }))
  },

  getSceneScraperStatus() {
    return apiClient.get<{configured: boolean; source: string | null}>(API_ROUTES.scraperScenesStatus)
  },

  getUnidentifiedScenes(params: {mediaTypeId: number; includeNotFound?: boolean}) {
    return apiClient.get(API_ROUTES.scraperScenesUnidentified, {
      params: {mediaTypeId: params.mediaTypeId, includeNotFound: params.includeNotFound ? 1 : 0},
    }).then((res) => ({
      ...res,
      data: validated(parseSceneScraperUnidentifiedResponse, res.data),
    }))
  },

  matchScraperScenesBatch(body: {mediaIds: number[]}) {
    return apiClient.post(API_ROUTES.scraperMatchScenesBatch, body).then((res) => ({
      ...res,
      data: validated(parseSceneScraperMatchBatchResponse, res.data),
    }))
  },

  matchScraperScenes(body: {mediaId: number; query?: string; limit?: number; skipFingerprint?: boolean}) {
    return apiClient.post(API_ROUTES.scraperMatchScenes, body).then((res) => ({
      ...res,
      data: validated(parseSceneScraperSearchResponse, res.data),
    }))
  },

  fetchSceneMarkers(sceneId: string) {
    return apiClient.post(API_ROUTES.scraperSceneMarkers, {sceneId}).then((res) => ({
      ...res,
      data: validated(parseSceneScraperMarkersResponse, res.data),
    }))
  },

  applySceneMarkers(body: {
    sceneId: string
    mediaId: number
    merge?: 'merge' | 'replace'
    markerMetaId?: number | null
  }) {
    return apiClient.post(API_ROUTES.scraperSceneMarkersApply, body).then((res) => ({
      ...res,
      data: validated(parseSceneScraperMarkersApplyResult, res.data),
    }))
  },

  searchCamGirlFinder(body: Record<string, unknown>) {
    return apiClient.post(API_ROUTES.scraperCamGirlFinderSearch, body).then((res) => ({
      ...res,
      data: validated(parseCamGirlFinderSearchResponse, res.data),
    }))
  },
}
