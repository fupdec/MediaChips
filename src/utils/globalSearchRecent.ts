const STORAGE_KEY = 'mediachips.globalSearch.recentQueries'
export const GLOBAL_SEARCH_RECENT_LIMIT = 8
export const GLOBAL_SEARCH_RECENT_MIN_LENGTH = 2

function readStorage(): unknown {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (!raw) return []
    return JSON.parse(raw)
  } catch {
    return []
  }
}

function writeStorage(queries: string[]): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(queries))
  } catch {
    // ignore quota / private mode
  }
}

/** Normalize and keep only usable recent search strings. */
export function sanitizeRecentQueries(input: unknown, limit = GLOBAL_SEARCH_RECENT_LIMIT): string[] {
  if (!Array.isArray(input)) return []
  const seen = new Set<string>()
  const out: string[] = []
  for (const entry of input) {
    const text = String(entry ?? '').trim()
    if (text.length < GLOBAL_SEARCH_RECENT_MIN_LENGTH) continue
    const key = text.toLowerCase()
    if (seen.has(key)) continue
    seen.add(key)
    out.push(text)
    if (out.length >= limit) break
  }
  return out
}

export function loadRecentQueries(limit = GLOBAL_SEARCH_RECENT_LIMIT): string[] {
  return sanitizeRecentQueries(readStorage(), limit)
}

/** Prepend a query and persist. Returns the updated list. */
export function rememberRecentQuery(
  query: string,
  previous: readonly string[] = loadRecentQueries(),
  limit = GLOBAL_SEARCH_RECENT_LIMIT,
): string[] {
  const text = String(query || '').trim()
  if (text.length < GLOBAL_SEARCH_RECENT_MIN_LENGTH) {
    return sanitizeRecentQueries(previous, limit)
  }
  const next = sanitizeRecentQueries([text, ...previous], limit)
  writeStorage(next)
  return next
}
