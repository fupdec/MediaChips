import axios from 'axios'
import type { ApiDb } from '../../../../api/types/db'
import { cleanTpdbApiKey, resolveTpdbApiKey } from './tpdbApiKey'

const TPDB_GRAPHQL_URL = 'https://theporndb.net/graphql'
const TPDB_REST_URL = 'https://api.theporndb.net'

/**
 * TPDB caps around 240 req/min ("Too Many Attempts"). Bulk scrape also fans out into
 * text-search terms + markers + performer enrich, so stay far under the ceiling.
 */
const TPDB_MIN_INTERVAL_MS = process.env.VITEST ? 0 : 2000
const TPDB_MAX_PER_MINUTE = process.env.VITEST ? 10_000 : 40
const TPDB_MAX_RETRIES = 4
const TPDB_RATE_LIMIT_COOLDOWN_MS = 65_000

let tpdbRequestChain: Promise<void> = Promise.resolve()
let tpdbLastRequestAt = 0
let tpdbCooldownUntil = 0
const tpdbRequestTimes: number[] = []

async function sleep(ms: number) {
  await new Promise((resolve) => setTimeout(resolve, ms))
}

export function isTpdbRateLimited(err: unknown): boolean {
  if (axios.isAxiosError(err) && err.response?.status === 429) return true
  const message = err instanceof Error ? err.message : String(err || '')
  return /too many attempts|rate limit(?:ed)?|status code 429/i.test(message)
}

export function tpdbRetryAfterMs(err: unknown, attempt: number): number {
  if (axios.isAxiosError(err)) {
    const header = err.response?.headers?.['retry-after'] ?? err.response?.headers?.['Retry-After']
    const seconds = Number(header)
    if (Number.isFinite(seconds) && seconds > 0) {
      return Math.min(Math.ceil(seconds * 1000), 120_000)
    }
  }
  // Per-minute bucket: wait out the window, then a little longer on later attempts.
  return Math.min(TPDB_RATE_LIMIT_COOLDOWN_MS + attempt * 20_000, 120_000)
}

/** After a 429, block the whole queue until the minute window can reset. */
export function noteTpdbRateLimit(err?: unknown): void {
  const delay = process.env.VITEST ? 0 : tpdbRetryAfterMs(err ?? new Error('Too Many Attempts.'), 0)
  tpdbCooldownUntil = Math.max(tpdbCooldownUntil, Date.now() + delay)
  // Drop recent stamps so we do not immediately refill the window after the cool-down.
  tpdbRequestTimes.length = 0
}

function pruneTpdbRequestTimes(now: number) {
  while (tpdbRequestTimes.length && now - tpdbRequestTimes[0] >= 60_000) {
    tpdbRequestTimes.shift()
  }
}

/** Serialize outbound TPDB calls and keep a rolling per-minute budget. */
async function scheduleTpdbSlot(): Promise<void> {
  const run = tpdbRequestChain.then(async () => {
    for (;;) {
      const now = Date.now()
      pruneTpdbRequestTimes(now)
      const cooldownWait = Math.max(0, tpdbCooldownUntil - now)
      const gapWait = Math.max(0, tpdbLastRequestAt + TPDB_MIN_INTERVAL_MS - now)
      const windowWait = tpdbRequestTimes.length >= TPDB_MAX_PER_MINUTE
        ? Math.max(0, 60_000 - (now - tpdbRequestTimes[0]) + 50)
        : 0
      const wait = Math.max(cooldownWait, gapWait, windowWait)
      if (!wait) break
      await sleep(wait)
    }
    const stamped = Date.now()
    tpdbLastRequestAt = stamped
    tpdbRequestTimes.push(stamped)
  })
  tpdbRequestChain = run.then(() => undefined, () => undefined)
  await run
}

async function withTpdbRetry<T>(operation: () => Promise<T>): Promise<T> {
  let lastError: unknown
  for (let attempt = 0; attempt < TPDB_MAX_RETRIES; attempt++) {
    try {
      await scheduleTpdbSlot()
      return await operation()
    } catch (err) {
      lastError = err
      if (isTpdbRateLimited(err)) {
        // Always cool the queue — including the final attempt — so the next media
        // item does not immediately re-hit a hot limit.
        noteTpdbRateLimit(err)
        if (attempt < TPDB_MAX_RETRIES - 1) {
          const delay = process.env.VITEST ? 0 : tpdbRetryAfterMs(err, attempt)
          if (delay) await sleep(delay)
          continue
        }
      }
      throw toTpdbError(err)
    }
  }
  throw toTpdbError(lastError)
}

const SCENE_FIELDS = `
  id
  title
  date
  release_date
  duration
  details
  code
  images {
    url
    width
    height
  }
  studio {
    id
    name
  }
  performers {
    performer {
      id
      name
      gender
    }
  }
  tags {
    id
    name
  }
`

const SEARCH_SCENE_QUERY = `
  query SearchScene($term: String!, $limit: Int) {
    searchScene(term: $term, limit: $limit) {
      ${SCENE_FIELDS}
    }
  }
`

const FIND_SCENES_BY_FINGERPRINTS_QUERY = `
  query FindScenesByFingerprints($fingerprints: [[FingerprintQueryInput!]!]) {
    findScenesBySceneFingerprints(fingerprints: $fingerprints) {
      ${SCENE_FIELDS}
    }
  }
`

export interface TpdbSceneImage {
  url?: string
  width?: number
  height?: number
}

export interface TpdbScenePerformer {
  id?: string
  name?: string
  gender?: string | null
}

export interface TpdbScenePerformerAppearance {
  performer?: TpdbScenePerformer
}

export interface TpdbSceneTag {
  id?: string
  name?: string
}

export interface TpdbSceneStudio {
  id?: string
  name?: string
}

export interface TpdbScene {
  id: string
  title?: string
  date?: string | null
  release_date?: string | null
  duration?: number | null
  details?: string | null
  code?: string | null
  images?: TpdbSceneImage[]
  studio?: TpdbSceneStudio | null
  performers?: TpdbScenePerformerAppearance[]
  tags?: TpdbSceneTag[]
}

export interface TpdbMarker {
  title?: string
  start_time?: number | string | null
  end_time?: number | string | null
}

export interface TpdbPerformerSearchParams {
  q?: string
  gender?: string
  page?: number
  perPage?: number
}

export interface TpdbSiteSearchParams {
  q?: string
  page?: number
  perPage?: number
}

export interface TpdbSite {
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

interface TpdbSceneRestResponse {
  data?: {
    markers?: TpdbMarker[] | null
  } | null
}

interface TpdbSearchGraphqlResponse {
  data?: {
    searchScene?: TpdbScene[] | null
  }
  errors?: Array<{ message?: string }>
}

interface TpdbFingerprintGraphqlResponse {
  data?: {
    findScenesBySceneFingerprints?: TpdbScene[][] | null
  }
  errors?: Array<{ message?: string }>
}

type TpdbRequestContext = {
  db?: ApiDb | null
  apiKey?: string
}

function resolveApiKey(ctx?: TpdbRequestContext): string {
  const explicit = cleanTpdbApiKey(ctx?.apiKey)
  if (explicit) return explicit
  return resolveTpdbApiKey(ctx?.db).key
}

function normalizeOshash(value: string): string {
  return String(value || '').trim().toLowerCase()
}

function flattenFingerprintMatches(groups: TpdbScene[][] | null | undefined): TpdbScene[] {
  if (!groups?.length) return []

  const seen = new Set<string>()
  const scenes: TpdbScene[] = []

  for (const group of groups) {
    for (const scene of group || []) {
      if (!scene?.id || seen.has(scene.id)) continue
      seen.add(scene.id)
      scenes.push(scene)
    }
  }

  return scenes
}

async function postTpdbGraphql<T>(
  query: string,
  variables: Record<string, unknown>,
  ctx?: TpdbRequestContext,
): Promise<T> {
  const apiKey = resolveApiKey(ctx)

  if (!apiKey) {
    throw new Error('ThePornDB API key is not configured')
  }

  return withTpdbRetry(async () => {
    const response = await axios.post<T & { errors?: Array<{ message?: string }> }>(
      TPDB_GRAPHQL_URL,
      {query, variables},
      {
        timeout: 30000,
        headers: {
          'Content-Type': 'application/json',
          Authorization: `Bearer ${apiKey}`,
        },
        validateStatus: (status) => status >= 200 && status < 300,
      },
    )

    const graphqlErrors = response.data?.errors
    if (graphqlErrors?.length) {
      throw new Error(
        graphqlErrors.map((item) => item.message).filter(Boolean).join('; ') || 'GraphQL error',
      )
    }

    return response.data
  })
}

export async function searchTpdbScenes(
  term: string,
  {limit = 24}: {limit?: number} = {},
  ctx?: TpdbRequestContext,
): Promise<TpdbScene[]> {
  const response = await postTpdbGraphql<TpdbSearchGraphqlResponse>(
    SEARCH_SCENE_QUERY,
    {term, limit},
    ctx,
  )

  return response.data?.searchScene || []
}

export async function findTpdbScenesByOshash(
  oshash: string,
  ctx?: TpdbRequestContext,
): Promise<TpdbScene[]> {
  const hash = normalizeOshash(oshash)
  if (!hash) return []

  const response = await postTpdbGraphql<TpdbFingerprintGraphqlResponse>(
    FIND_SCENES_BY_FINGERPRINTS_QUERY,
    {
      fingerprints: [[{
        hash,
        algorithm: 'OSHASH',
      }]],
    },
    ctx,
  )

  return flattenFingerprintMatches(response.data?.findScenesBySceneFingerprints)
}

/**
 * The provider answers one scene list per fingerprint group, in request order. If the
 * counts differ we cannot tell which list belongs to which file, so the caller must not
 * trust any of them (returns null instead of guessing).
 */
export function alignFingerprintGroups(
  groups: TpdbScene[][] | null | undefined,
  expected: number,
): TpdbScene[][] | null {
  if (!Array.isArray(groups) || groups.length !== expected) return null
  return groups.map((group) => flattenFingerprintMatches([group || []]))
}

/** One request for many files. Result index i belongs to `oshashes[i]`; null = unknown. */
export async function findTpdbScenesByOshashBatch(
  oshashes: string[],
  ctx?: TpdbRequestContext,
): Promise<TpdbScene[][] | null> {
  const hashes = oshashes.map(normalizeOshash)
  if (!hashes.length || hashes.some((hash) => !hash)) return null

  const response = await postTpdbGraphql<TpdbFingerprintGraphqlResponse>(
    FIND_SCENES_BY_FINGERPRINTS_QUERY,
    {fingerprints: hashes.map((hash) => [{hash, algorithm: 'OSHASH'}])},
    ctx,
  )

  return alignFingerprintGroups(response.data?.findScenesBySceneFingerprints, hashes.length)
}

export function normalizeTpdbMarkerTime(value: unknown): number | null {
  if (value == null || value === '') return null

  const numeric = Number(value)
  if (Number.isFinite(numeric)) {
    return Math.max(0, Math.floor(numeric))
  }

  const parts = String(value).trim().split(':').map((part) => Number(part))
  if (parts.some((part) => !Number.isFinite(part))) return null

  if (parts.length === 3) {
    return Math.max(0, Math.floor(parts[0] * 3600 + parts[1] * 60 + parts[2]))
  }

  if (parts.length === 2) {
    return Math.max(0, Math.floor(parts[0] * 60 + parts[1]))
  }

  return null
}

export function parseTpdbMarkers(markers: TpdbMarker[] | null | undefined) {
  const parsed: Array<{ title: string; time: number; end: number | null }> = []

  for (const marker of markers || []) {
    const time = normalizeTpdbMarkerTime(marker.start_time)
    if (time == null) continue

    const title = String(marker.title || '').trim() || 'Marker'
    const endValue = normalizeTpdbMarkerTime(marker.end_time)
    const end = endValue != null && endValue > time ? endValue : null

    parsed.push({ title, time, end })
  }

  return parsed
}

async function getTpdbRest<T>(path: string, ctx?: TpdbRequestContext): Promise<T> {
  const apiKey = resolveApiKey(ctx)
  if (!apiKey) {
    throw new Error('ThePornDB API key is not configured')
  }

  return withTpdbRetry(async () => {
    const response = await axios.get<T>(
      `${TPDB_REST_URL}${path}`,
      {
        timeout: 30000,
        headers: {
          Authorization: `Bearer ${apiKey}`,
          Accept: 'application/json',
        },
        validateStatus: (status) => status >= 200 && status < 300,
      },
    )

    return response.data
  })
}

/** Turns upstream auth/rate-limit failures into an actionable message instead of a bare axios status line. */
export function toTpdbError(err: unknown): Error {
  const status = axios.isAxiosError(err) ? err.response?.status : undefined
  if (status === 401 || status === 403) {
    const error = new Error(
      `ThePornDB rejected the API key (HTTP ${status}). Check that the key in Settings → Adult is valid and has not expired.`,
    )
    ;(error as Error & {cause?: unknown}).cause = err
    return error
  }
  if (status === 429 || isTpdbRateLimited(err)) {
    const error = new Error(
      'ThePornDB rate limit reached. Wait a moment and retry the failed items.',
    )
    ;(error as Error & {cause?: unknown; code?: string}).cause = err
    ;(error as Error & {code?: string}).code = 'rate_limited'
    return error
  }
  return err instanceof Error ? err : new Error(String(err))
}

export function buildTpdbPerformersPath(params: TpdbPerformerSearchParams = {}): string {
  const query = new URLSearchParams()
  const q = String(params.q || '').trim()
  const gender = String(params.gender || '').trim()
  const page = params.page == null ? undefined : Number(params.page)
  const perPage = params.perPage == null ? undefined : Number(params.perPage)

  if (q) query.set('q', q)
  if (gender) query.set('gender', gender)
  if (page != null && Number.isFinite(page) && page > 0) {
    query.set('page', String(Math.floor(page)))
  }
  if (perPage != null && Number.isFinite(perPage) && perPage > 0) {
    query.set('per_page', String(Math.min(Math.max(Math.floor(perPage), 1), 100)))
  }

  const qs = query.toString()
  return qs ? `/performers?${qs}` : '/performers'
}

export async function searchTpdbPerformers(
  params: TpdbPerformerSearchParams = {},
  ctx?: TpdbRequestContext,
): Promise<unknown> {
  return getTpdbRest(buildTpdbPerformersPath(params), ctx)
}

/** Search results contain only a preview of the performer's posters. */
export async function fetchTpdbPerformer(identifier: string, ctx?: TpdbRequestContext) {
  const response = await getTpdbRest<{data?: Record<string, unknown>}>(
    `/performers/${encodeURIComponent(identifier)}`,
    ctx,
  )
  return {data: response.data ? [response.data] : []}
}

export function buildTpdbSitesPath(params: TpdbSiteSearchParams = {}): string {
  const query = new URLSearchParams()
  const q = String(params.q || '').trim()
  const page = params.page == null ? undefined : Number(params.page)
  const perPage = params.perPage == null ? undefined : Number(params.perPage)

  if (q) query.set('q', q)
  if (page != null && Number.isFinite(page) && page > 0) {
    query.set('page', String(Math.floor(page)))
  }
  if (perPage != null && Number.isFinite(perPage) && perPage > 0) {
    query.set('per_page', String(Math.min(Math.max(Math.floor(perPage), 1), 100)))
  }

  const qs = query.toString()
  return qs ? `/sites?${qs}` : '/sites'
}

export async function searchTpdbSites(
  params: TpdbSiteSearchParams = {},
  ctx?: TpdbRequestContext,
): Promise<{data?: TpdbSite[]}> {
  return getTpdbRest<{data?: TpdbSite[]}>(buildTpdbSitesPath(params), ctx)
}

export async function fetchTpdbSite(identifier: string, ctx?: TpdbRequestContext) {
  const response = await getTpdbRest<{data?: TpdbSite}>(
    `/sites/${encodeURIComponent(identifier)}`,
    ctx,
  )
  return {data: response.data ? [response.data] : []}
}

export async function fetchTpdbSceneMarkers(sceneId: string, ctx?: TpdbRequestContext) {
  const id = String(sceneId || '').trim()
  if (!id) return []

  const response = await getTpdbRest<TpdbSceneRestResponse>(
    `/scenes/${encodeURIComponent(id)}`,
    ctx,
  )
  return parseTpdbMarkers(response.data?.markers)
}

export {
  flattenFingerprintMatches,
  normalizeOshash,
}
