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
  | {kind: 'blocked'}
  | {kind: 'miss'}

/** Change per request without changing the answer: auth, cache busting, client ids. */
const VOLATILE_QUERY_PARAMS = new Set(['token', '_t', '_', 'cv', '_nocache'])

const READ_METHODS = new Set(['GET', 'HEAD', 'OPTIONS'])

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
 * then anything recorded for that route. Writes nobody recorded are refused (the demo is read-only).
 */
export function createDemoFixtureIndex(set: DemoFixtureSet): DemoFixtureIndex {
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

  return {
    resolve(request) {
      const method = (request.method || 'GET').toUpperCase()
      const path = normalizeDemoPath(request.url)
      const query = normalizeDemoQuery(request.url)
      const body = canonicalDemoBody(request.body)
      const entry = exact.get(exactKey(method, path, query, body))
        ?? byQuery.get(queryKey(method, path, query))
        ?? byPath.get(pathKey(method, path))
      if (entry) return {kind: 'hit', status: entry.status, data: structuredClone(entry.data)}
      return READ_METHODS.has(method) ? {kind: 'miss'} : {kind: 'blocked'}
    },
  }
}

export function isDemoFixtureSet(value: unknown): value is DemoFixtureSet {
  if (!value || typeof value !== 'object') return false
  const set = value as Partial<DemoFixtureSet>
  return set.version === DEMO_FIXTURES_VERSION && Array.isArray(set.entries)
}
