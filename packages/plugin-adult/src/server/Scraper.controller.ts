import fs from 'fs'
import path from 'path'
import type { ApiDb } from '../../../../api/types/db'
import { apiErrorMessage } from '../../../../api/types/errors'
import type { ApiRequest, ApiResponse } from '../../../../api/types/http'
import { getRequestBody } from '../../../../api/types/http'
import { createMediaRepository } from '../../../../api/db/repositories/media'
import { createVideoMetadataRepository } from '../../../../api/db/repositories/videoMetadata'
import { createSceneIdentificationsRepository } from '../../../../api/db/repositories/sceneIdentifications'
import { SCENE_PROVIDER_TPDB } from '../utils/sceneProvider'
import { computeOshashForPath } from '../../../../api/services/oshash'
import { applyTpdbSceneMarkersToMedia } from '../../../../api/services/sceneScraperMarkers'
import {
  findTpdbScenesByOshash,
  findTpdbScenesByOshashBatch,
  fetchTpdbSceneMarkers,
  searchTpdbPerformers,
  fetchTpdbPerformer,
  searchTpdbScenes,
  searchTpdbSites,
  fetchTpdbSite,
  isTpdbRateLimited,
  type TpdbScene,
} from './theporndbApi'
import { buildSceneSearchTerms, parseMediaFilename, rankTextMatches } from './sceneMatchCascade'
import {
  getCamGirlFinderSimilar,
  searchCamGirlFinderByImage,
  searchCamGirlFinderByUrl,
  searchCamGirlFinderModels,
} from './camgirlfinderApi'
import {
  flattenSimilarPredictions,
  mapFaceSearchJobToPerformers,
  mapNameSearchAccountsToPerformers,
} from './camgirlfinderMap'
import {
  adultPluginDisabledMessage,
  isAdultPluginEnabled,
  isTpdbConfigured,
  resolveTpdbApiKey,
  tpdbKeyMissingMessage,
} from './tpdbApiKey'

interface SceneSearchRequestBody {
  query?: string
  limit?: number
}

interface SceneMatchRequestBody {
  mediaId?: number | string
  query?: string
  limit?: number
  skipFingerprint?: boolean
}

interface SceneIdentificationsRequestBody {
  items?: Array<{
    mediaId?: number | string
    status?: 'matched' | 'not_found'
    sceneId?: string | null
    method?: string | null
    confidence?: number | null
  }>
}

interface SceneMatchBatchRequestBody {
  mediaIds?: Array<number | string>
}

interface SceneMarkersRequestBody {
  sceneId?: string
}

interface SceneMarkersApplyRequestBody {
  sceneId?: string
  mediaId?: number | string
  merge?: 'merge' | 'replace'
  markerMetaId?: number | string | null
}

interface CamGirlFinderSearchRequestBody {
  mode?: 'face' | 'name'
  query?: string
  cropPath?: string
  imageUrl?: string
  platform?: string
  gender?: string
  includeSimilar?: boolean
  limit?: number
}

function resolveSafeDbFilePath(dbPath: string, relativePath: string): string | null {
  const root = path.resolve(dbPath)
  const absolute = path.resolve(root, relativePath)
  const relative = path.relative(root, absolute)
  if (!relative || relative.startsWith('..') || path.isAbsolute(relative)) {
    return null
  }
  return absolute
}

function parseLimit(value: unknown, fallback = 24): number {
  const limit = value == null ? fallback : Number(value)
  if (!Number.isFinite(limit)) return fallback
  return Math.min(Math.max(limit, 1), 50)
}

function parsePage(value: unknown, fallback = 1): number {
  const page = value == null ? fallback : Number(value)
  if (!Number.isFinite(page)) return fallback
  return Math.max(1, Math.floor(page))
}

async function resolveMediaOshash(
  db: ApiDb,
  media: {id: unknown; path?: unknown; oshash?: unknown},
): Promise<string | null> {
  const existing = String(media.oshash || '').trim()
  if (existing) return existing

  const mediaPath = String(media.path || '')
  if (!mediaPath) return null

  try {
    const oshash = await computeOshashForPath(mediaPath)
    createMediaRepository(db.drizzle).updateById(Number(media.id), {oshash})
    return oshash
  } catch {
    return null
  }
}

function rejectIfPluginDisabled(db: ApiDb, res: ApiResponse): boolean {
  if (isAdultPluginEnabled(db)) return false
  res.status(503).send({message: adultPluginDisabledMessage()})
  return true
}

function rejectIfKeyMissing(db: ApiDb, res: ApiResponse): boolean {
  if (isTpdbConfigured(db)) return false
  res.status(503).send({message: tpdbKeyMissingMessage()})
  return true
}

function sendTpdbFailure(res: ApiResponse, err: unknown, fallback: string) {
  const message = apiErrorMessage(err) || fallback
  if (isTpdbRateLimited(err) || (err as {code?: string})?.code === 'rate_limited') {
    res.status(429).send({message, code: 'rate_limited'})
    return
  }
  res.status(500).send({message})
}

export default function (db: ApiDb) {
  const mediaRepo = createMediaRepository(db.drizzle)
  const videoMetaRepo = createVideoMetadataRepository(db.drizzle)
  const identificationsRepo = createSceneIdentificationsRepository(db.drizzle)
  const tpdbCtx = {db}

  const searchPerformers = async function (req: ApiRequest, res: ApiResponse) {
    try {
      if (rejectIfPluginDisabled(db, res)) return
      if (rejectIfKeyMissing(db, res)) return

      const query = req.query || {}
      const performerId = String(query.performerId || '').trim()
      if (performerId) {
        res.status(200).send(await fetchTpdbPerformer(performerId, tpdbCtx))
        return
      }
      const q = String(query.q || '').trim()
      const gender = String(query.gender || '').trim()
      const page = parsePage(query.page)
      const perPage = parseLimit(query.per_page ?? query.perPage, 24)

      const payload = await searchTpdbPerformers({
        q: q || undefined,
        gender: gender || undefined,
        page,
        perPage,
      }, tpdbCtx)

      res.status(200).send(payload)
    } catch (err: unknown) {
      sendTpdbFailure(res, err, 'Failed to search performers on ThePornDB.')
    }
  }

  const searchSites = async function (req: ApiRequest, res: ApiResponse) {
    try {
      if (rejectIfPluginDisabled(db, res)) return
      if (rejectIfKeyMissing(db, res)) return

      const query = req.query || {}
      const siteId = String(query.siteId || '').trim()
      if (siteId) {
        res.status(200).send(await fetchTpdbSite(siteId, tpdbCtx))
        return
      }

      const q = String(query.q || '').trim()
      if (!q) {
        res.status(400).send({message: 'q or siteId is required'})
        return
      }

      res.status(200).send(await searchTpdbSites({
        q,
        page: parsePage(query.page),
        perPage: parseLimit(query.per_page ?? query.perPage, 24),
      }, tpdbCtx))
    } catch (err: unknown) {
      sendTpdbFailure(res, err, 'Failed to search sites on ThePornDB.')
    }
  }

  const searchScenes = async function (req: ApiRequest, res: ApiResponse) {
    try {
      if (rejectIfPluginDisabled(db, res)) return
      if (rejectIfKeyMissing(db, res)) return

      const body = getRequestBody<SceneSearchRequestBody>(req)
      const query = String(body.query || '').trim()

      if (!query) {
        res.status(400).send({message: 'query is required'})
        return
      }

      const scenes = await searchTpdbScenes(query, {
        limit: parseLimit(body.limit),
      }, tpdbCtx)

      res.status(200).send({
        matchMethod: 'search',
        data: scenes,
      })
    } catch (err: unknown) {
      sendTpdbFailure(res, err, 'Failed to search scenes on ThePornDB.')
    }
  }

  const matchScenes = async function (req: ApiRequest, res: ApiResponse) {
    try {
      if (rejectIfPluginDisabled(db, res)) return
      if (rejectIfKeyMissing(db, res)) return

      const body = getRequestBody<SceneMatchRequestBody>(req)
      const mediaId = Number(body.mediaId)
      const query = String(body.query || '').trim()
      const limit = parseLimit(body.limit)

      if (!Number.isFinite(mediaId) || mediaId <= 0) {
        res.status(400).send({message: 'mediaId is required'})
        return
      }

      const media = mediaRepo.findById(mediaId)
      if (!media) {
        res.status(404).send({message: 'Media not found'})
        return
      }

      const oshash = await resolveMediaOshash(db, media)
      const hashScenes = oshash && !body.skipFingerprint
        ? await findTpdbScenesByOshash(oshash, tpdbCtx)
        : []

      if (hashScenes.length) {
        res.status(200).send({
          matchMethod: 'oshash',
          oshash,
          data: hashScenes.slice(0, limit),
        })
        return
      }

      // No fingerprint hit: search by the parsed file name and rank by confidence.
      const parsed = parseMediaFilename(media)
      let found: TpdbScene[] = []
      for (const term of buildSceneSearchTerms(parsed, query)) {
        found = await searchTpdbScenes(term, {limit}, tpdbCtx)
        if (found.length) break
      }

      const ranked = rankTextMatches({
        scenes: found,
        parsed,
        durationSec: videoMetaRepo.findByMediaId(mediaId)?.duration,
        limit,
      })

      res.status(200).send({
        matchMethod: 'search',
        oshash,
        data: ranked.data,
        matches: ranked.matches,
        autoApplySceneId: ranked.autoApplySceneId,
      })
    } catch (err: unknown) {
      sendTpdbFailure(res, err, 'Failed to match scenes on ThePornDB.')
    }
  }

  const matchScenesBatch = async function (req: ApiRequest, res: ApiResponse) {
    try {
      if (rejectIfPluginDisabled(db, res)) return
      if (rejectIfKeyMissing(db, res)) return

      const body = getRequestBody<SceneMatchBatchRequestBody>(req)
      const mediaIds = [...new Set((body.mediaIds || []).map(Number))]
        .filter((id) => Number.isFinite(id) && id > 0)
        .slice(0, 50)

      if (!mediaIds.length) {
        res.status(400).send({message: 'mediaIds is required'})
        return
      }

      const hashes: Array<{mediaId: number; oshash: string}> = []
      const unknown: number[] = []
      for (const mediaId of mediaIds) {
        const media = mediaRepo.findById(mediaId)
        const oshash = media ? await resolveMediaOshash(db, media) : null
        if (oshash) hashes.push({mediaId, oshash})
        else unknown.push(mediaId)
      }

      const groups = hashes.length
        ? await findTpdbScenesByOshashBatch(hashes.map((item) => item.oshash), tpdbCtx)
        : []

      res.status(200).send({
        results: [
          ...hashes.map(({mediaId, oshash}, index) => ({
            mediaId,
            oshash,
            data: groups ? groups[index] : null,
          })),
          ...unknown.map((mediaId) => ({mediaId, oshash: null, data: null})),
        ],
      })
    } catch (err: unknown) {
      sendTpdbFailure(res, err, 'Failed to match scenes on ThePornDB.')
    }
  }

  /** Remember lookup outcomes so "identify the rest" skips files that were already handled. */
  const recordIdentifications = async function (req: ApiRequest, res: ApiResponse) {
    try {
      if (rejectIfPluginDisabled(db, res)) return

      const body = getRequestBody<SceneIdentificationsRequestBody>(req)
      const items = (body.items || [])
        .map((item) => ({
          mediaId: Number(item.mediaId),
          provider: SCENE_PROVIDER_TPDB,
          status: item.status === 'matched' ? 'matched' as const : 'not_found' as const,
          // A "not found" outcome has no scene.
          sceneId: item.status === 'matched' ? item.sceneId ?? null : null,
          method: item.method ?? null,
          confidence: item.confidence ?? null,
        }))
        .filter((item) => Number.isFinite(item.mediaId) && item.mediaId > 0)
        // Ignore ids that no longer exist instead of failing the whole batch on the foreign key.
        .filter((item) => mediaRepo.findById(item.mediaId))

      identificationsRepo.upsertMany(items)
      res.status(200).send({recorded: items.length})
    } catch (err: unknown) {
      res.status(500).send({message: apiErrorMessage(err) || 'Failed to record scene lookups.'})
    }
  }

  const getUnidentified = function (req: ApiRequest, res: ApiResponse) {
    try {
      if (rejectIfPluginDisabled(db, res)) return

      const query = req.query || {}
      const mediaTypeId = Number(query.mediaTypeId)
      if (!Number.isFinite(mediaTypeId) || mediaTypeId <= 0) {
        res.status(400).send({message: 'mediaTypeId is required'})
        return
      }

      const includeNotFound = String(query.includeNotFound ?? '') === '1'
      res.status(200).send({
        ids: identificationsRepo.findUnidentifiedMediaIds({
          provider: SCENE_PROVIDER_TPDB,
          mediaTypeId,
          includeNotFound,
        }),
      })
    } catch (err: unknown) {
      res.status(500).send({message: apiErrorMessage(err) || 'Failed to list unidentified media.'})
    }
  }

  const getIdentificationStats = function (req: ApiRequest, res: ApiResponse) {
    try {
      if (rejectIfPluginDisabled(db, res)) return

      const mediaTypeId = Number((req.query || {}).mediaTypeId)
      res.status(200).send(identificationsRepo.getStats({
        provider: SCENE_PROVIDER_TPDB,
        mediaTypeId: Number.isFinite(mediaTypeId) && mediaTypeId > 0 ? mediaTypeId : null,
      }))
    } catch (err: unknown) {
      res.status(500).send({message: apiErrorMessage(err) || 'Failed to read identification statistics.'})
    }
  }

  const status = function (_req: ApiRequest, res: ApiResponse) {
    if (rejectIfPluginDisabled(db, res)) return

    const {source} = resolveTpdbApiKey(db)
    res.status(200).send({
      configured: Boolean(source),
      source,
    })
  }

  const getSceneMarkers = async function (req: ApiRequest, res: ApiResponse) {
    try {
      if (rejectIfPluginDisabled(db, res)) return
      if (rejectIfKeyMissing(db, res)) return

      const body = getRequestBody<SceneMarkersRequestBody>(req)
      const sceneId = String(body.sceneId || '').trim()

      if (!sceneId) {
        res.status(400).send({message: 'sceneId is required'})
        return
      }

      const markers = await fetchTpdbSceneMarkers(sceneId, tpdbCtx)
      res.status(200).send({ data: markers })
    } catch (err: unknown) {
      sendTpdbFailure(res, err, 'Failed to fetch scene markers from ThePornDB.')
    }
  }

  const applySceneMarkers = async function (req: ApiRequest, res: ApiResponse) {
    try {
      if (rejectIfPluginDisabled(db, res)) return
      if (rejectIfKeyMissing(db, res)) return

      const body = getRequestBody<SceneMarkersApplyRequestBody>(req)
      const sceneId = String(body.sceneId || '').trim()
      const mediaId = Number(body.mediaId)
      const merge = body.merge === 'replace' ? 'replace' : 'merge'

      if (!sceneId) {
        res.status(400).send({message: 'sceneId is required'})
        return
      }

      if (!Number.isFinite(mediaId) || mediaId <= 0) {
        res.status(400).send({message: 'mediaId is required'})
        return
      }

      const markerMetaIdRaw = body.markerMetaId
      let markerMetaId: number | null = null
      if (markerMetaIdRaw != null && markerMetaIdRaw !== '') {
        const id = Number(markerMetaIdRaw)
        if (Number.isFinite(id) && id > 0) {
          markerMetaId = id
        }
      }

      const result = await applyTpdbSceneMarkersToMedia({
        db,
        sceneId,
        mediaId,
        merge,
        markerMetaId,
      })

      res.status(200).send(result)
    } catch (err: unknown) {
      res.status(500).send({
        message: apiErrorMessage(err) || 'Failed to import scene markers.',
      })
    }
  }

  const searchCamGirlFinder = async function (req: ApiRequest, res: ApiResponse) {
    try {
      if (rejectIfPluginDisabled(db, res)) return

      const body = getRequestBody<CamGirlFinderSearchRequestBody>(req)
      const query = String(body.query || '').trim()
      const cropPath = String(body.cropPath || '').trim()
      const imageUrl = String(body.imageUrl || '').trim()
      const platform = String(body.platform || '').trim()
      const gender = String(body.gender || '').trim()
      const includeSimilar = body.includeSimilar !== false
      const limit = parseLimit(body.limit, 24)
      const mode = body.mode === 'name' || body.mode === 'face'
        ? body.mode
        : (cropPath || imageUrl ? 'face' : 'name')

      if (mode === 'face') {
        if (!cropPath && !imageUrl) {
          res.status(400).send({message: 'cropPath or imageUrl is required for face search'})
          return
        }

        let job
        if (cropPath) {
          const dbPath = String(db.path || '').trim()
          if (!dbPath) {
            res.status(500).send({message: 'Database path is unavailable'})
            return
          }

          const absoluteCrop = resolveSafeDbFilePath(dbPath, cropPath)
          if (!absoluteCrop) {
            res.status(400).send({message: 'Invalid cropPath'})
            return
          }
          if (!fs.existsSync(absoluteCrop)) {
            res.status(404).send({message: 'Face crop not found'})
            return
          }

          const image = fs.readFileSync(absoluteCrop)
          job = await searchCamGirlFinderByImage(image, path.basename(absoluteCrop))
        } else {
          job = await searchCamGirlFinderByUrl(imageUrl)
        }

        if (job.status === 'noface') {
          res.status(200).send({
            mode: 'face',
            jobId: job.id,
            status: job.status,
            data: [],
            message: 'No face detected in the image',
          })
          return
        }

        if (job.status === 'failed') {
          res.status(502).send({
            message: job.error || 'CamGirlFinder face search failed',
          })
          return
        }

        res.status(200).send({
          mode: 'face',
          jobId: job.id,
          status: job.status,
          duration: job.duration,
          urls: job.urls,
          data: mapFaceSearchJobToPerformers(job, {limit}),
        })
        return
      }

      if (query.length < 3) {
        res.status(400).send({message: 'query must be at least 3 characters'})
        return
      }

      const accounts = await searchCamGirlFinderModels({
        model: query,
        platform: platform || undefined,
        gender: gender || undefined,
      })

      const similarByAccount: Record<string, ReturnType<typeof flattenSimilarPredictions>> = {}
      if (includeSimilar) {
        const top = accounts.slice(0, Math.min(5, accounts.length))
        await Promise.all(top.map(async (account) => {
          try {
            const similar = await getCamGirlFinderSimilar(account.platform, account.name)
            similarByAccount[`${String(account.platform).toLowerCase()}::${String(account.name).toLowerCase()}`] =
              flattenSimilarPredictions(similar)
          } catch {
            // Name search still works without similar accounts.
          }
        }))
      }

      res.status(200).send({
        mode: 'name',
        data: mapNameSearchAccountsToPerformers(accounts, {
          similarByAccount,
          limit,
        }),
      })
    } catch (err: unknown) {
      res.status(500).send({
        message: apiErrorMessage(err) || 'Failed to search CamGirlFinder.',
      })
    }
  }

  return {
    searchPerformers,
    searchSites,
    searchScenes,
    matchScenes,
    matchScenesBatch,
    recordIdentifications,
    getUnidentified,
    getIdentificationStats,
    status,
    getSceneMarkers,
    applySceneMarkers,
    searchCamGirlFinder,
  }
}
