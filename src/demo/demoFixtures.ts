/**
 * Recorded API responses for the website demo build (MEDIA_CHIPS_DEMO=1).
 *
 * scripts/record-demo-fixtures.mjs drives the real server over a demo library and stores every
 * /api response here; the demo transport answers the UI from this set instead of a backend.
 * Pure logic only: no axios, window or Vue, so it is unit tested in isolation.
 */

export const DEMO_FIXTURES_VERSION = 1

export interface DemoFixtureEntry {
  method: string
  /** Request URL as the browser sent it; only its path and query are used. */
  url: string
  /** Raw request body (usually JSON text), null when there was none. */
  body?: string | null
  status: number
  data: unknown
}

export interface DemoFixtureSet {
  version: number
  recordedAt?: string
  entries: DemoFixtureEntry[]
}

/** Library file path (as sent in `/api/get-file?url=`) -> site path of the recorded copy. Read by demo-sw.js. */
export type DemoFilesManifest = Record<string, string>

export interface DemoRequest {
  method?: string
  url: string
  body?: unknown
}

export type DemoResolution =
  | {kind: 'hit'; status: number; data: unknown}
  /** A write nobody recorded, kept in this tab's memory so the UI behaves as if it was saved. */
  | {kind: 'accepted'; status: number; data: unknown}
  | {kind: 'blocked'}
  | {kind: 'miss'}

/** Change per request without changing the answer: auth, cache busting, client ids. */
const VOLATILE_QUERY_PARAMS = new Set(['token', '_t', '_', 'cv', '_nocache'])

const READ_METHODS = new Set(['GET', 'HEAD', 'OPTIONS'])

/**
 * Writes that need a real backend (files, imports, background jobs, remote sources, plugins, libraries,
 * backups): the demo refuses them. Every other write (rating, favorite, tags, markers, playlists, view
 * settings) is accepted in memory.
 */
const DENIED_WRITE_PATHS = [
  /^\/api\/(task|tasksbackups|libraryreset|plugin|watchedfolder|mediatypesinwatchedfolders)(\/|$)/,
  /^\/api\/(drive|cloud-accounts|nas|webdav|sources?|source-catalog|copy-discovery|media-copies|remote-processing)(\/|$)/,
  /^\/api\/(stash|jellyfin|plex|emby|tmdb|scraper|web-video|metadata-transfer|original-operations)(\/|$)/,
  /^\/api\/(switch-database|auth|transcode|check-files?|resolve-path|browse|media-roots)(\/|$)/,
  /^\/api\/background-tasks\/(?!heavy-leases)/,
]

export function isDemoDeniedWrite(path: string): boolean {
  return DENIED_WRITE_PATHS.some((pattern) => pattern.test(path))
}

const UPDATE_CONFIG_PATH = '/api/update-config'
const CONFIG_PATH = '/api/config'
/** App config a visitor cannot change in the demo: libraries and the license. */
const LOCKED_CONFIG_KEYS = new Set(['databases', 'registration'])

/** Where app config changes (seen hints, language, zoom) live between reloads of the demo. */
export interface DemoConfigStore {
  load(): Record<string, unknown> | null
  save(patch: Record<string, unknown>): void
}

export interface DemoFixtureIndexOptions {
  configStore?: DemoConfigStore
}

/** `PUT /api/Media/12` -> 12: an update of one stored record. */
function entityId(path: string): number | null {
  const match = /^\/api\/[a-z]+\/(\d+)$/.exec(path)
  return match ? Number(match[1]) : null
}

function parseBody(body: unknown): unknown {
  if (typeof body !== 'string') return body
  try {
    return JSON.parse(body)
  } catch {
    return body
  }
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return Object.prototype.toString.call(value) === '[object Object]'
}

/**
 * Field updates remembered per record id. They are laid over every later response, on objects with that
 * id that already have all the updated fields, so a rating survives leaving and reopening a page.
 */
export function createDemoEdits() {
  const patches = new Map<number, Record<string, unknown>>()
  let nextId = 900_000

  function apply(value: unknown): unknown {
    if (!patches.size) return value
    if (Array.isArray(value)) {
      value.forEach(apply)
    } else if (isPlainObject(value)) {
      const patch = typeof value.id === 'number' ? patches.get(value.id) : undefined
      if (patch && Object.keys(patch).every((key) => key in value)) Object.assign(value, patch)
      Object.values(value).forEach(apply)
    }
    return value
  }

  function accept(method: string, path: string, rawBody: unknown): unknown {
    const body = parseBody(rawBody)
    const id = entityId(path)
    if (id !== null && (method === 'PUT' || method === 'PATCH') && isPlainObject(body)) {
      const scalars = Object.fromEntries(Object.entries(body).filter(([, v]) => v === null || typeof v !== 'object'))
      patches.set(id, {...patches.get(id), ...scalars})
      return {id, ...body}
    }
    if (method === 'POST' && isPlainObject(body)) return {id: nextId++, ...body}
    return isPlainObject(body) || Array.isArray(body) ? body : {}
  }

  return {apply, accept}
}

export function isDemoApiPath(pathname: string): boolean {
  return /^\/api(?:\/|$)/i.test(pathname)
}

function parseUrl(url: string): URL {
  return new URL(url, 'http://demo.invalid')
}

export function normalizeDemoPath(url: string): string {
  const pathname = parseUrl(url).pathname.replace(/\/+$/, '') || '/'
  return pathname.toLowerCase()
}

export function normalizeDemoQuery(url: string): string {
  const params = [...parseUrl(url).searchParams.entries()]
    .filter(([key]) => !VOLATILE_QUERY_PARAMS.has(key))
    .sort(([a, av], [b, bv]) => (a === b ? av.localeCompare(bv) : a.localeCompare(b)))
  return new URLSearchParams(params).toString()
}

function sortDeep(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(sortDeep)
  if (value && typeof value === 'object') {
    const out: Record<string, unknown> = {}
    for (const key of Object.keys(value as Record<string, unknown>).sort()) {
      const item = (value as Record<string, unknown>)[key]
      if (item !== undefined) out[key] = sortDeep(item)
    }
    return out
  }
  return value
}

/** Same JSON for the same payload, whatever the key order or whether it arrived as a string. */
export function canonicalDemoBody(body: unknown): string {
  if (body === undefined || body === null || body === '') return ''
  let value = body
  if (typeof body === 'string') {
    try {
      value = JSON.parse(body)
    } catch {
      return body
    }
  }
  if (typeof value !== 'object') return JSON.stringify(value)
  // FormData, Blob, ArrayBuffer and friends never match a recorded JSON body.
  const tag = Object.prototype.toString.call(value)
  if (tag !== '[object Object]' && tag !== '[object Array]') return ''
  return JSON.stringify(sortDeep(value))
}

function exactKey(method: string, path: string, query: string, body: string): string {
  return `${method} ${path}?${query} ${body}`
}

function queryKey(method: string, path: string, query: string): string {
  return `${method} ${path}?${query}`
}

function pathKey(method: string, path: string): string {
  return `${method} ${path}`
}

export interface DemoFixtureIndex {
  resolve(request: DemoRequest): DemoResolution
}

/**
 * Answers a request with the closest recorded response: the same body, then the same query,
 * then anything recorded for that route. Unrecorded writes are kept in memory (createDemoEdits),
 * except the ones only a real backend can do.
 */
/** The page a list request asks for (`{page: 2, limit: 24, ...}`), 1 when it names none. */
function requestedPage(body: unknown): number {
  const value = parseBody(body)
  const page = isPlainObject(value) ? Number(value.page) : NaN
  return Number.isInteger(page) && page > 0 ? page : 1
}

/** An unrecorded later page of a list is its end, not the first page again (that loops infinite scroll). */
function emptyPage(data: unknown): unknown {
  return isPlainObject(data) && Array.isArray(data.items) ? {...data, items: []} : null
}

export function createDemoFixtureIndex(set: DemoFixtureSet, options: DemoFixtureIndexOptions = {}): DemoFixtureIndex {
  const exact = new Map<string, DemoFixtureEntry>()
  const byQuery = new Map<string, DemoFixtureEntry>()
  const byPath = new Map<string, DemoFixtureEntry>()

  for (const entry of set.entries) {
    const method = entry.method.toUpperCase()
    const path = normalizeDemoPath(entry.url)
    const query = normalizeDemoQuery(entry.url)
    // The same request recorded twice: the later answer reflects the state after the page settled.
    exact.set(exactKey(method, path, query, canonicalDemoBody(entry.body)), entry)
    // An unrecorded body (another filter, a later page): the first answer is the default view.
    if (!byQuery.has(queryKey(method, path, query))) byQuery.set(queryKey(method, path, query), entry)
    if (!byPath.has(pathKey(method, path))) byPath.set(pathKey(method, path), entry)
  }

  const edits = createDemoEdits()
  let configPatch: Record<string, unknown> = {}
  try {
    configPatch = {...options.configStore?.load()}
  } catch {
    configPatch = {}
  }

  return {
    resolve(request) {
      const method = (request.method || 'GET').toUpperCase()
      const path = normalizeDemoPath(request.url)
      const query = normalizeDemoQuery(request.url)
      const write = !READ_METHODS.has(method)
      if (write && isDemoDeniedWrite(path)) return {kind: 'blocked'}

      if (path === UPDATE_CONFIG_PATH && write) {
        const body = parseBody(request.body)
        if (!isPlainObject(body) || Object.keys(body).some((key) => LOCKED_CONFIG_KEYS.has(key))) return {kind: 'blocked'}
        configPatch = {...configPatch, ...body}
        try {
          options.configStore?.save(configPatch)
        } catch {
          // Private mode or a full storage: the change still lasts until the tab is closed.
        }
        return {kind: 'accepted', status: 200, data: {ok: true}}
      }

      const body = canonicalDemoBody(request.body)
      const accepted = write ? edits.accept(method, path, request.body) : undefined
      // Lists and searches are POSTs too: those fall back to the route's recorded answer. Another body for
      // PUT/PATCH/DELETE is another change, not the recorded one.
      const change = write && method !== 'POST'
      const exactHit = exact.get(exactKey(method, path, query, body))
      const recorded = exactHit
        ?? (change ? undefined : byQuery.get(queryKey(method, path, query)) ?? byPath.get(pathKey(method, path)))
      if (recorded && !exactHit && requestedPage(request.body) > 1) {
        const end = emptyPage(recorded.data)
        if (end) return {kind: 'hit', status: recorded.status, data: end}
      }
      if (recorded) {
        const data = edits.apply(structuredClone(recorded.data))
        const config = path === CONFIG_PATH && method === 'GET' && isPlainObject(data) ? {...data, ...configPatch} : data
        return {kind: 'hit', status: recorded.status, data: config}
      }
      if (write) return {kind: 'accepted', status: 200, data: accepted}
      return {kind: 'miss'}
    },
  }
}

export function isDemoFixtureSet(value: unknown): value is DemoFixtureSet {
  if (!value || typeof value !== 'object') return false
  const set = value as Partial<DemoFixtureSet>
  return set.version === DEMO_FIXTURES_VERSION && Array.isArray(set.entries)
}
